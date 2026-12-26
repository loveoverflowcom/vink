use tracing::instrument::WithSubscriber;
use tracing_subscriber::layer::SubscriberExt;

use super::super::analytics_search::Statements;
use super::*;

const AUDIT: &str = "/api/v1/staff/system/audit";
const STATUS: &str = "/api/v1/staff/system/status";
const REASON: &str = "RAW_PRIVATE_DRAFT TOKEN_CANARY OTP_CANARY SECRET_CANARY";
const STAFF_ACTOR: Uuid = dev_seed::OTHER_PRINCIPAL;

async fn get(app: &Router, endpoint: &str) -> (StatusCode, Value) {
    let (status, cache, body) =
        call(app, "GET", endpoint, Some(STAFF_ACTOR), Some(ORIGIN), None).await;
    assert_eq!(cache.as_deref(), Some("no-store"));
    (status, json(&body))
}

async fn seat(pool: &PgPool, principal: Uuid) {
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "COOKIE_CANARY_DB_URL_CANARY",
        PrincipalId::from_uuid(principal),
        Some(REASON),
    )
    .await
    .unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_system_audit_is_authorized_paginated_and_redacted(pool: PgPool) {
    let app = app(&pool).await;
    seat(&pool, STAFF_ACTOR).await;
    let author = dev_seed::SAMPLE_AUTHOR;
    sqlx::query("UPDATE working_drafts SET document = jsonb_set(document, '{source}', to_jsonb($2::text)) WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK).bind("PRIVATE_DOCUMENT_BODY_CANARY").execute(&pool).await.unwrap();
    let (status, _, body) = call(
        &app,
        "POST",
        "/api/v1/staff/admin-seats",
        Some(STAFF_ACTOR),
        Some(ORIGIN),
        Some(json!({"principal_id":author, "reason":REASON})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    for (key, value, expected_version) in
        [("work_review_policy", "human", 1), ("mode", "paused", 2)]
    {
        let (status, _, body) = call(
            &app,
            "POST",
            "/api/v1/staff/moderation/automation/mode",
            Some(STAFF_ACTOR),
            Some(ORIGIN),
            Some(json!({(key):value, "expected_version":expected_version, "reason":REASON})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    // The time tie spans multiple sources and two events in the same source.
    sqlx::query("UPDATE moderation_automation_audit SET created_at = '2026-12-04 10:00:00Z'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE moderation_admin_audit SET created_at = '2026-12-04 10:00:00Z'")
        .execute(&pool)
        .await
        .unwrap();

    let query = format!(
        "{AUDIT}?actor={STAFF_ACTOR}&from=2026-12-04T10:00:00Z&until=2026-12-04T10:00:01Z&limit=1"
    );
    let mut cursor = None;
    for expected in ["automation_paused", "work_policy_changed", "seat_added"] {
        let endpoint = cursor.as_ref().map_or_else(
            || query.clone(),
            |cursor| format!("{query}&cursor={cursor}"),
        );
        let (status, page) = get(&app, &endpoint).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["action_kind"], expected);
        assert_eq!(items[0]["actor_id"], STAFF_ACTOR.to_string());
        assert_eq!(items[0]["occurred_at"], "2026-12-04T10:00:00Z");
        let mut fields: Vec<_> = items[0].as_object().unwrap().keys().collect();
        fields.retain(|field| *field != "target_person");
        fields.sort();
        assert_eq!(
            fields,
            [
                "action_kind",
                "actor",
                "actor_id",
                "actor_role",
                "occurred_at",
                "related_id",
                "result",
                "target_id",
                "target_type"
            ]
        );
        let acted_on = items[0].get("target_person").map(|p| &p["principal_id"]);
        let expected_person = json!(author);
        assert_eq!(
            acted_on,
            (expected == "seat_added").then_some(&expected_person)
        );
        let wire = page.to_string();
        for private in [
            REASON,
            "RAW_PRIVATE_DRAFT",
            "PRIVATE_DOCUMENT_BODY_CANARY",
            "SECRET_CANARY",
            "TOKEN_CANARY",
            "OTP_CANARY",
            "COOKIE_CANARY",
            "DB_URL_CANARY",
            "reason",
            "operator",
            "document",
        ] {
            assert!(
                !wire.contains(private),
                "{private} escaped the audit projection"
            );
        }
        cursor = page["next_cursor"].as_str().map(str::to_owned);
        if expected == "automation_paused" {
            let renamed = format!(
                "{query}&target_type=automation&cursor={}",
                cursor.as_deref().unwrap()
            );
            assert_eq!(
                get(&app, &renamed).await.0,
                StatusCode::UNPROCESSABLE_ENTITY
            );
            let other_reader = format!("{query}&cursor={}", cursor.as_deref().unwrap());
            assert_eq!(
                call(&app, "GET", &other_reader, Some(author), Some(ORIGIN), None)
                    .await
                    .0,
                StatusCode::UNPROCESSABLE_ENTITY
            );
        }
    }
    assert!(cursor.is_none());

    let endpoint = format!("{AUDIT}?action_kind=work_policy_changed&target_type=automation");
    let (status, page) = get(&app, &endpoint).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let mut fixture: Value = serde_json::from_str(include_str!(
        "../../../contracts/http/v1/fixtures/staff.system.audit.json"
    ))
    .unwrap();
    fixture["items"][0]["actor_id"] = json!(STAFF_ACTOR);
    let name: String = sqlx::query_scalar("SELECT display_name FROM principals WHERE id = $1")
        .bind(STAFF_ACTOR)
        .fetch_one(&pool)
        .await
        .unwrap();
    fixture["items"][0]["actor"] =
        json!({"principal_id":STAFF_ACTOR,"display_name":name,"standing":"active"});
    assert_eq!(page, fixture);
    for suffix in [
        "target_type=draft",
        "action_kind=sql",
        "actor=delegate",
        "limit=101",
        "cursor=invalid",
        "from=2026-12-04T10:00:01Z&until=2026-12-04T10:00:00Z",
    ] {
        assert_eq!(
            get(&app, &format!("{AUDIT}?{suffix}")).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let (_, outside) = get(&app, &format!("{AUDIT}?until=2026-12-04T10:00:00Z")).await;
    assert!(outside["items"].as_array().unwrap().is_empty());
}

/// #1349 AC-08: naming everyone on a full page costs the same statements as naming one person.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_system_audit_names_a_full_page_in_constant_statements(pool: PgPool) {
    let app = app(&pool).await;
    seat(&pool, STAFF_ACTOR).await;
    for sql in [
        "INSERT INTO principals(id,display_name) SELECT md5('audit-'||n)::uuid,'Người '||n FROM generate_series(1,200) n",
        // One Admin acts on themselves a hundred times, then a hundred Admins on a hundred others.
        "INSERT INTO moderation_admin_audit(id,operator,action,principal_id,admin_id,created_at)
         SELECT gen_random_uuid(),'test','add',md5('audit-1')::uuid,md5('audit-1')::uuid,'2026-12-05' FROM generate_series(1,100)",
        "INSERT INTO moderation_admin_audit(id,operator,action,principal_id,admin_id,created_at)
         SELECT gen_random_uuid(),'test','add',md5('audit-'||n+100)::uuid,md5('audit-'||n)::uuid,'2026-12-06' FROM generate_series(1,100) n",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let statements = Statements::default();
    let dispatch = tracing::Dispatch::new(tracing_subscriber::registry().with(statements.clone()));
    let mut sent = Vec::new();
    for (day, people) in [(5, 1), (6, 200)] {
        let next = day + 1;
        let path = format!(
            "{AUDIT}?from=2026-12-0{day}T00:00:00Z&until=2026-12-0{next}T00:00:00Z&limit=100"
        );
        let (status, page) = async {
            // Warm the connection and sqlx's lazy callsites under this subscriber first.
            get(&app, &path).await;
            tracing::callsite::rebuild_interest_cache();
            *statements.0.lock().unwrap() = 0;
            get(&app, &path).await
        }
        .with_subscriber(dispatch.clone())
        .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 100);
        let mut named = std::collections::BTreeSet::new();
        for item in items {
            for (person, id) in [("actor", "actor_id"), ("target_person", "target_id")] {
                assert_eq!(item[person]["principal_id"], item[id]);
                named.insert(item[person]["display_name"].as_str().unwrap());
            }
        }
        assert_eq!(named.len(), people);
        sent.push(*statements.0.lock().unwrap());
    }
    assert!(sent[0] > 0, "the page itself sends statements");
    assert_eq!(sent[0], sent[1]);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_system_status_reports_only_safe_operational_facts(pool: PgPool) {
    use vink_app::domain::moderation::automation::EvaluatorReadiness;

    seed(&pool).await;
    seat(&pool, STAFF_ACTOR).await;
    let state = AppState::new(
        Vink::new(PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::NotConfigured)),
        Arc::new(HeaderIdentity),
        ORIGIN,
        std::path::Path::new("target/site"),
    )
    .with_staff(Some(StaffEntrance::new(
        STAFF_ORIGIN,
        IdentityClient::new(PathBuf::from("/SECRET_SOCKET_CANARY"), 0),
        false,
    )))
    .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
        pool.clone(),
    )))));
    let app = router(state);
    let (status, _, body) = call(
        &app,
        "POST",
        "/api/v1/staff/moderation/automation/mode",
        Some(STAFF_ACTOR),
        Some(ORIGIN),
        Some(json!({"work_review_policy":"human", "expected_version":1, "reason":REASON})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    sqlx::query("INSERT INTO notification_events (id, event_type, schema_version, source_owner, dedup_key,
        activation_epoch, envelope, payload_digest) VALUES
        ($1,'notification.invalidation',1,'principal','audit-fixture-a',1,'{\"secret\":\"OUTBOX_TOKEN_CANARY\"}',repeat('a',64)),
        ($2,'notification.invalidation',1,'principal','audit-fixture-b',1,'{}',repeat('b',64))")
        .bind(Uuid::from_u128(101)).bind(Uuid::from_u128(102)).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO notification_deliveries (event_id, state, outcome, finished_at)
        VALUES ($1, 'dead', 'test_failure', now()), ($2, 'dead', 'test_failure', now())",
    )
    .bind(Uuid::from_u128(101))
    .bind(Uuid::from_u128(102))
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = get(&app, STATUS).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        serde_json::from_str::<Value>(include_str!(
            "../../../contracts/http/v1/fixtures/staff.system.status.json"
        ))
        .unwrap()
    );
}
