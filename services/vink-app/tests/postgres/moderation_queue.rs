//! #205: real PostgreSQL, HTTP, domain-oracle parity and measured sparse queues.
use super::*;
use vink_app::domain::moderation::authority::ReviewActor;
use vink_app::domain::moderation::authority::{ReviewCapability, ReviewTarget};
use vink_app::persistence::{appeals, moderation, moderation_directory};

const WORKS: &str = "/api/v1/moderation/works/queue/page";
const APPEALS: &str = "/api/v1/staff/moderation/appeals/page";
fn id(n: i32) -> Uuid {
    Uuid::from_u128(10_000 + n as u128)
}
async fn corpus(pool: &PgPool, n: i32) {
    dev_seed::apply(pool).await.unwrap();
    // IDs and identical timestamps intentionally put authorized rows behind many denied rows.
    for sql in [
        "INSERT INTO works(id,owner_id) SELECT ('00000000-0000-0000-0000-' || lpad(to_hex(10000+i),12,'0'))::uuid,$2 FROM generate_series(1,$1) i",
        "INSERT INTO revisions(id,work_id,title,document,content_hash,created_by) SELECT id,id,'[Mẫu] Queue ỹ ỷ', '{\"format\":\"default\",\"source\":\"Hàng chờ mẫu\"}',repeat('a',64),$1 FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
        "INSERT INTO work_publications(work_id,audience,lifecycle,generation,intent_revision_id,intent_generation,ever_public,public_epoch,policy_version) SELECT id,'public','active',2,id,2,'{}',0,1 FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
        "INSERT INTO work_revision_moderation(work_id,revision_id,moderation,decision_version,policy_version) SELECT id,id,'pending',1,1 FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
        "INSERT INTO moderation_cases(id,subject_kind,work_id,revision_id,content_digest,decision_version,target_content_owner,target_work_owner,origin,version,state,created_at) SELECT id,'work_revision',id,id,repeat('a',64),1,$1,$1,'automation_paused',1,'queued','2026-11-16T00:00:00Z' FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
        "INSERT INTO revisions(id,work_id,title,document,content_hash,created_by) SELECT md5(id::text || ':appeal')::uuid,id,'[Mẫu] Phản đối', '{\"format\":\"default\",\"source\":\"Bản đã bị từ chối\"}',repeat('b',64),$1 FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
        "INSERT INTO work_revision_moderation(work_id,revision_id,moderation,decision_version,policy_version,provenance_kind,policy_reason_code) SELECT id,md5(id::text || ':appeal')::uuid,'rejected',2,1,'ai_rejected','safety_policy' FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
        "INSERT INTO work_appeals(id,work_id,revision_id,content_digest,decision_version,appellant_id,decided_by,created_at) SELECT id,id,md5(id::text || ':appeal')::uuid,repeat('b',64),2,$1,'evaluator','2026-11-16T00:00:00Z' FROM works WHERE id<> '33333333-3333-4333-8333-333333333333'::uuid",
    ] {
        // First statement has a count parameter; the others deliberately use only author.
        if sql.contains("generate_series") {
            sqlx::query(sql)
                .bind(n)
                .bind(dev_seed::SAMPLE_AUTHOR)
                .execute(pool)
                .await
                .unwrap();
        } else if sql.contains("$1") {
            sqlx::query(sql)
                .bind(dev_seed::SAMPLE_AUTHOR)
                .execute(pool)
                .await
                .unwrap();
        } else {
            sqlx::query(sql).execute(pool).await.unwrap();
        }
    }
}
async fn grant(
    pool: &PgPool,
    actor: Uuid,
    scope: Option<Uuid>,
    group: bool,
    expired: bool,
) -> Uuid {
    let gid = Uuid::now_v7();
    sqlx::query("INSERT INTO moderation_grants(id,grantee_kind,grantee_id,capability,scope_kind,scope_work_id,expires_at,origin) VALUES ($1,$2,$3,'works',$4,$5,CASE WHEN $6 THEN now()-interval '1 second' ELSE NULL END,'admin')")
    .bind(gid).bind(if group {"group"} else {"principal"}).bind(actor).bind(if scope.is_some(){"work"}else{"global"}).bind(scope).bind(expired).execute(pool).await.unwrap();
    gid
}
async fn page(app: &Router, path: &str, actor: Uuid) -> Value {
    let (status, cache, body) = call(app, "GET", path, Some(actor), None, None).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    json(&body)
}
async fn refused(app: &Router, path: &str, actor: Uuid, status: StatusCode) {
    let (s, cache, body) = call(app, "GET", path, Some(actor), None, None).await;
    assert_eq!(s, status, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert!(json(&body).get("items").is_none());
}
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_queue_pages_filter_before_limit_and_recheck_live_authority(pool: PgPool) {
    let app = app(&pool).await;
    corpus(&pool, 120).await;
    let actor = dev_seed::OTHER_PRINCIPAL;
    let g = Uuid::now_v7();
    sqlx::query("INSERT INTO moderation_groups(id,name,created_by) VALUES ($1,'[Mẫu] group',$2)")
        .bind(g)
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO moderation_group_members(group_id,principal_id,added_by) VALUES ($1,$2,$2)",
    )
    .bind(g)
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();
    for n in 111..=120 {
        grant(&pool, g, Some(id(n)), true, false).await;
        grant(&pool, actor, Some(id(n)), false, true).await;
    }
    grant(&pool, g, Some(id(111)), true, false).await; // duplicate grants must never duplicate rows
    grant(&pool, actor, Some(id(1)), false, true).await;
    refused(&app, WORKS, actor, StatusCode::FORBIDDEN).await;
    let remaining = appoint(&pool, actor).await;
    sqlx::query(
        "UPDATE moderation_cases SET state='closed',close_reason='superseded' WHERE id < $1",
    )
    .bind(id(111))
    .execute(&pool)
    .await
    .unwrap();
    // Same domain oracle as commands, evaluated independently against every target.
    let mut conn = pool.acquire().await.unwrap();
    let now = time::OffsetDateTime::now_utc();
    let d = moderation_directory::load_moderation_directory(&mut conn, now)
        .await
        .unwrap();
    drop(conn);
    let expected: Vec<_> = (1..=120)
        .filter(|n| {
            *n >= 111
                && d.resolve(
                    PrincipalId::from_uuid(actor),
                    &ReviewTarget {
                        capability: ReviewCapability::Works,
                        work: WorkId::from_uuid(id(*n)),
                        content_owner: PrincipalId::from_uuid(dev_seed::SAMPLE_AUTHOR),
                        work_owner: PrincipalId::from_uuid(dev_seed::SAMPLE_AUTHOR),
                    },
                    now,
                )
                .is_ok()
        })
        .map(id)
        .collect();
    let first = page(&app, &format!("{WORKS}?limit=3"), actor).await;
    assert_eq!(first["items"].as_array().unwrap().len(), 3);
    assert_eq!(first["items"][0]["id"], id(111).to_string());
    assert!(first.get("total").is_none());
    let cursor = first["next_cursor"].as_str().unwrap();
    // Complete a static corpus with stable same-timestamp order, no duplicates or gaps.
    let mut seen = Vec::new();
    let mut p = first.clone();
    loop {
        seen.extend(
            p["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| Uuid::parse_str(r["id"].as_str().unwrap()).unwrap()),
        );
        let Some(c) = p["next_cursor"].as_str() else {
            break;
        };
        p = page(&app, &format!("{WORKS}?limit=3&cursor={c}"), actor).await;
    }
    assert_eq!(seen, expected);
    for query in [
        "limit=0",
        "limit=101",
        "limit=a",
        "q=a",
        "limit=1&limit=1",
        "cursor=%",
        "cursor=zz",
        "limit=%ff",
    ] {
        refused(
            &app,
            &format!("{WORKS}?{query}"),
            actor,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }
    refused(
        &app,
        &format!("{APPEALS}?limit=3&cursor={cursor}"),
        actor,
        StatusCode::FORBIDDEN,
    )
    .await;
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(actor),
        None,
    )
    .await
    .unwrap();
    refused(
        &app,
        &format!("{APPEALS}?limit=3&cursor={cursor}"),
        actor,
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    refused(
        &app,
        &format!("{WORKS}?limit=4&cursor={cursor}"),
        actor,
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    refused(
        &app,
        &format!("{WORKS}?limit=3&cursor={cursor}"),
        dev_seed::SAMPLE_AUTHOR,
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    // Anchor disappears and another case is claimed/private: position is independent of row existence.
    sqlx::query("UPDATE moderation_cases SET state='closed',close_reason='superseded' WHERE id=$1")
        .bind(id(113))
        .execute(&pool)
        .await
        .unwrap();
    let path = format!("/api/v1/moderation/works/cases/{}/claim", id(114));
    let (status, _, body) = call(
        &app,
        "POST",
        &path,
        Some(actor),
        Some(ORIGIN),
        Some(json!({"expected_version":1})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    sqlx::query("UPDATE work_publications SET audience='private',intent_revision_id=NULL,intent_generation=NULL WHERE work_id=$1")
        .bind(id(115))
        .execute(&pool)
        .await
        .unwrap();
    let next = page(&app, &format!("{WORKS}?limit=3&cursor={cursor}"), actor).await;
    assert_eq!(next["items"][0]["id"], id(114).to_string());
    assert_eq!(next["items"][1]["id"], id(116).to_string());

    sqlx::query("DELETE FROM moderation_group_members WHERE group_id=$1")
        .bind(g)
        .execute(&pool)
        .await
        .unwrap();
    let narrowed = page(&app, &format!("{WORKS}?limit=3&cursor={cursor}"), actor).await;
    assert_eq!(narrowed["items"], next["items"]);
    assert_eq!(narrowed["authority_key"], first["authority_key"]);
    sqlx::query("UPDATE moderation_grants SET expires_at=now() WHERE id=$1")
        .bind(remaining)
        .execute(&pool)
        .await
        .unwrap();
    refused(
        &app,
        &format!("{WORKS}?limit=3&cursor={cursor}"),
        actor,
        StatusCode::FORBIDDEN,
    )
    .await;
    vink_app::persistence::revoke_moderator(&pool, PrincipalId::from_uuid(actor))
        .await
        .unwrap();
    let live = appoint(&pool, actor).await;
    sqlx::query("UPDATE moderation_cases SET state='queued',close_reason=NULL WHERE id < $1")
        .bind(id(111))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        page(&app, WORKS, actor).await["items"]
            .as_array()
            .unwrap()
            .len(),
        50
    );
    assert_eq!(
        page(&app, &format!("{WORKS}?limit=100"), actor).await["items"]
            .as_array()
            .unwrap()
            .len(),
        100
    );
    let response = exchange(
        &app,
        Request::builder()
            .uri("/api/v1/moderation/works/queue?limit=1")
            .header("x-test-principal", actor.to_string())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert!(
        response.headers()[header::LINK]
            .to_str()
            .unwrap()
            .contains("rel=\"next\"")
    );
    let legacy: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(legacy.as_array().unwrap().len(), 1);

    assert_eq!(
        page(&app, &format!("{WORKS}?limit=3&cursor={cursor}"), actor).await["items"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    sqlx::query("UPDATE moderation_grants SET revoked=true WHERE id=$1")
        .bind(live)
        .execute(&pool)
        .await
        .unwrap();
    refused(&app, WORKS, actor, StatusCode::FORBIDDEN).await;
    appoint(&pool, actor).await;
    sqlx::query("INSERT INTO principal_suspensions(id,principal_id,reason) VALUES ($1,$2,'test')")
        .bind(Uuid::now_v7())
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    // Resolver may refuse suspended standing before queue authorization; either is still no-store.
    let (s, cache, _) = call(&app, "GET", WORKS, Some(actor), None, None).await;
    assert!(s == StatusCode::FORBIDDEN);
    assert_eq!(cache.as_deref(), Some("no-store"));
}
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_queue_admin_appeal_paging_recusal_and_seat_revocation(pool: PgPool) {
    let app = app(&pool).await;
    corpus(&pool, 7).await;
    let actor = dev_seed::OTHER_PRINCIPAL;
    let mut conn = pool.acquire().await.unwrap();
    moderation::add_admin_seat(&mut conn, "test", PrincipalId::from_uuid(actor), None)
        .await
        .unwrap();
    drop(conn);
    // Admins also recuse, and lifecycle excludes private/tombstoned targets before lookahead.
    sqlx::query("UPDATE moderation_cases SET target_content_owner=$1 WHERE id=$2")
        .bind(actor)
        .bind(id(1))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE work_appeals SET appellant_id=$1 WHERE id=$2")
        .bind(actor)
        .bind(id(1))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE work_publications SET audience='private',intent_revision_id=NULL,intent_generation=NULL WHERE work_id=$1")
        .bind(id(2))
        .execute(&pool)
        .await
        .unwrap();
    for path in ["/api/v1/staff/moderation/works/queue/page", APPEALS] {
        // Legacy array clients must explicitly follow Link; ignoring it sees only page one.
        let mut uri = format!("{}?limit=2", path.strip_suffix("/page").unwrap());
        let mut legacy_ids = Vec::new();
        loop {
            let response = exchange(
                &app,
                Request::builder()
                    .uri(&uri)
                    .header(
                        header::COOKIE,
                        format!("{STAFF_SESSION_COOKIE}=staff-{actor}"),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let next = response.headers().get(header::LINK).map(|h| {
                h.to_str()
                    .unwrap()
                    .strip_prefix('<')
                    .unwrap()
                    .split_once('>')
                    .unwrap()
                    .0
                    .to_owned()
            });
            let body: Value =
                serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                    .unwrap();
            let items = body.as_array().unwrap();
            assert!(items.len() <= 2);
            legacy_ids.extend(items.iter().map(|r| r["id"].as_str().unwrap().to_owned()));
            assert!(
                legacy_ids.len() <= 5,
                "legacy continuation must make progress"
            );
            if let Some(next) = next {
                assert!(
                    !items.is_empty(),
                    "an empty page cannot advertise continuation"
                );
                assert!(next.starts_with("/api/v1/staff/moderation/"), "{next}");
                uri = next;
            } else {
                break;
            }
        }
        assert_eq!(
            legacy_ids,
            (3..=7).map(|n| id(n).to_string()).collect::<Vec<_>>()
        );
        let first = page(&app, &format!("{path}?limit=2"), actor).await;
        assert_eq!(first["items"][0]["id"], id(3).to_string());
        let c = first["next_cursor"].as_str().unwrap();
        let next = page(&app, &format!("{path}?limit=2&cursor={c}"), actor).await;
        assert_eq!(next["items"][0]["id"], id(5).to_string());
        let last = page(
            &app,
            &format!(
                "{path}?limit=2&cursor={}",
                next["next_cursor"].as_str().unwrap()
            ),
            actor,
        )
        .await;
        assert_eq!(last["items"].as_array().unwrap().len(), 1);
        assert!(last["next_cursor"].is_null());
    }
    let first = page(&app, &format!("{APPEALS}?limit=2"), actor).await;
    let c = first["next_cursor"].as_str().unwrap();
    sqlx::query("UPDATE work_appeals SET state='closed',close_reason='superseded' WHERE id=$1")
        .bind(id(4))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        page(&app, &format!("{APPEALS}?limit=2&cursor={c}"), actor).await["items"][0]["id"],
        id(5).to_string()
    );
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id=$1")
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    refused(
        &app,
        &format!("{APPEALS}?limit=2&cursor={c}"),
        actor,
        StatusCode::FORBIDDEN,
    )
    .await;
    refused(
        &app,
        &format!("/api/v1/staff/moderation/appeals/{}", id(5)),
        actor,
        StatusCode::FORBIDDEN,
    )
    .await;
}
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_queue_large_sparse_query_plans(pool: PgPool) {
    let app = app(&pool).await;
    corpus(&pool, 6000).await;
    let actor = dev_seed::OTHER_PRINCIPAL;
    grant(&pool, actor, Some(id(5999)), false, false).await;
    refused(&app, WORKS, actor, StatusCode::FORBIDDEN).await;
    appoint(&pool, actor).await;
    sqlx::raw_sql("ANALYZE moderation_cases; ANALYZE work_publications; ANALYZE revisions; ANALYZE work_appeals;").execute(&pool).await.unwrap();
    assert_eq!(
        page(&app, &format!("{WORKS}?limit=1"), actor).await["items"][0]["id"],
        id(1).to_string()
    );
    let sql = format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        moderation::WORK_QUEUE_SQL
    );
    let plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(actor)
        .bind(false)
        .bind(vec![id(5999)])
        .bind(None::<time::OffsetDateTime>)
        .bind(None::<Uuid>)
        .bind(2i64)
        .bind(false)
        .bind(None::<&str>)
        .bind(None::<&str>)
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("WORK_SPARSE_PLAN={plan}");
    let sql = format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        moderation::WORK_QUEUE_SQL
    );
    let global_plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(actor)
        .bind(true)
        .bind(Vec::<Uuid>::new())
        .bind(None::<time::OffsetDateTime>)
        .bind(None::<Uuid>)
        .bind(51i64)
        .bind(false)
        .bind(None::<&str>)
        .bind(None::<&str>)
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("WORK_GLOBAL_PLAN={global_plan}");
    assert!(!global_plan.to_string().contains("principal_suspensions"));

    // Staff alone probes the active suspension. Give the planner a real history to skip.
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason, lifted_at)
                 SELECT gen_random_uuid(), $1, 'Đã mở', now() FROM generate_series(1, 1000)",
    )
    .bind(dev_seed::SAMPLE_AUTHOR)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("ANALYZE principal_suspensions")
        .execute(&pool)
        .await
        .unwrap();
    let staff_plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        moderation::WORK_QUEUE_SQL
    )))
    .bind(actor)
    .bind(true)
    .bind(Vec::<Uuid>::new())
    .bind(None::<time::OffsetDateTime>)
    .bind(None::<Uuid>)
    .bind(51i64)
    .bind(true)
    .bind(None::<&str>)
    .bind(None::<&str>)
    .fetch_one(&pool)
    .await
    .unwrap();
    println!("WORK_STAFF_PLAN={staff_plan}");
    assert_eq!(staff_plan[0]["Plan"]["Actual Rows"], 51);
    assert!(
        staff_plan
            .to_string()
            .contains("principal_suspensions_active_key")
    );
    let staff_filtered_plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        moderation::WORK_QUEUE_SQL
    )))
    .bind(actor)
    .bind(true)
    .bind(Vec::<Uuid>::new())
    .bind(None::<time::OffsetDateTime>)
    .bind(None::<Uuid>)
    .bind(51i64)
    .bind(true)
    .bind(Some("admin"))
    .bind(Some("bot"))
    .fetch_one(&pool)
    .await
    .unwrap();
    println!("WORK_STAFF_FILTERED_PLAN={staff_filtered_plan}");
    assert_eq!(staff_filtered_plan[0]["Plan"]["Actual Rows"], 0);
    assert_eq!(global_plan[0]["Plan"]["Actual Rows"], 51);
    assert!(
        global_plan
            .to_string()
            .contains("moderation_cases_work_queue_order")
    );
    let at = time::OffsetDateTime::from_unix_timestamp(1794787200).unwrap();
    let sql = format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        moderation::WORK_QUEUE_SQL
    );
    let deep: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(actor)
        .bind(true)
        .bind(Vec::<Uuid>::new())
        .bind(Some(at))
        .bind(Some(id(5900)))
        .bind(51i64)
        .bind(false)
        .bind(None::<&str>)
        .bind(None::<&str>)
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("WORK_DEEP_PLAN={deep}");
    assert_eq!(deep[0]["Plan"]["Actual Rows"], 51);

    assert_eq!(plan[0]["Plan"]["Actual Rows"], 1);
    let sql = format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        appeals::APPEAL_QUEUE_SQL
    );
    let plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(actor)
        .bind(None::<time::OffsetDateTime>)
        .bind(None::<Uuid>)
        .bind(51i64)
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("APPEAL_PLAN={plan}");
    let sql = format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}",
        appeals::APPEAL_QUEUE_SQL
    );
    let deep: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(actor)
        .bind(Some(at))
        .bind(Some(id(5900)))
        .bind(51i64)
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("APPEAL_DEEP_PLAN={deep}");
    assert_eq!(deep[0]["Plan"]["Actual Rows"], 51);

    assert_eq!(plan[0]["Plan"]["Actual Rows"], 51);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_queue_custom_plans_are_scoped_to_each_read_transaction(pool: PgPool) {
    use vink_app::domain::moderation_queue::{QueueKind, QueueQuery};
    corpus(&pool, 12).await;
    let actor = PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL);
    moderation::add_admin_seat(&mut pool.acquire().await.unwrap(), "test", actor, None)
        .await
        .unwrap();
    // Exercise the production persistence entrypoints on one repeatedly reused connection.
    let pinned = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    sqlx::query("SET plan_cache_mode = force_generic_plan")
        .execute(&pinned)
        .await
        .unwrap();
    for _ in 0..8 {
        let works = QueueQuery::parse(actor, QueueKind::Works, Some("2"), None).unwrap();
        let appeals = QueueQuery::parse(actor, QueueKind::Appeals, Some("2"), None).unwrap();
        assert_eq!(
            moderation::list_open_work_cases(&pinned, ReviewActor::Admin(actor), &works)
                .await
                .unwrap()
                .0
                .len(),
            3
        );
        assert_eq!(
            appeals::list_open(&pinned, actor, &appeals)
                .await
                .unwrap()
                .len(),
            3
        );
    }
    for statement in [moderation::WORK_QUEUE_SQL, appeals::APPEAL_QUEUE_SQL] {
        let (custom, generic): (i64, i64) = sqlx::query_as(
            "SELECT custom_plans, generic_plans FROM pg_prepared_statements WHERE statement = $1",
        )
        .bind(statement)
        .fetch_one(&pinned)
        .await
        .unwrap();
        assert!(
            custom >= 8,
            "queue must plan with the actual actor and cursor: {custom}"
        );
        assert_eq!(
            generic, 0,
            "queue must not reuse an unselective generic plan"
        );
    }
    let mode: String = sqlx::query_scalar("SHOW plan_cache_mode")
        .fetch_one(&pinned)
        .await
        .unwrap();
    assert_eq!(
        mode, "force_generic_plan",
        "SET LOCAL must not leak into the pool"
    );
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id = $1")
        .bind(actor.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let works = QueueQuery::parse(actor, QueueKind::Works, None, None).unwrap();
    assert!(
        moderation::list_open_work_cases(&pinned, ReviewActor::Admin(actor), &works)
            .await
            .is_err()
    );
    let appeals = QueueQuery::parse(actor, QueueKind::Appeals, None, None).unwrap();
    assert!(appeals::list_open(&pinned, actor, &appeals).await.is_err());
    let mode: String = sqlx::query_scalar("SHOW plan_cache_mode")
        .fetch_one(&pinned)
        .await
        .unwrap();
    assert_eq!(
        mode, "force_generic_plan",
        "refusal must restore session planning too"
    );
    pinned.close().await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn protobuf_product_moderation_authority_recusal_conflict_and_staff_isolation(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::{
        common_pb, moderation_pb, vink::staff::moderation::v1::AppealPage,
    };

    let app = app(&pool).await;
    corpus(&pool, 3).await;
    let moderator = dev_seed::OTHER_PRINCIPAL;
    let owner = dev_seed::SAMPLE_AUTHOR;
    appoint(&pool, moderator).await;
    appoint(&pool, owner).await;
    grant(&pool, moderator, None, false, false).await;
    grant(&pool, owner, None, false, false).await;

    // 1. Product moderator reads queue page in Protobuf (`no-store`).
    let (s_q, h_q, b_q) = send_raw_request(
        &app,
        "GET",
        WORKS,
        Some(moderator),
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_q, StatusCode::OK);
    assert_eq!(h_q[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_q[header::CACHE_CONTROL], "no-store");
    let page = moderation_pb::WorkModerationPage::decode(b_q.as_slice()).unwrap();
    assert_eq!(page.items.len(), 3);

    // 2. Claim succeeds in Protobuf; stale expected_version returns 409 version_conflict.
    let claim_path = format!("/api/v1/moderation/works/cases/{}/claim", id(1));
    let claim_v1 = moderation_pb::CaseExpectedVersionRequest {
        expected_version: Some(1),
    }
    .encode_to_vec();
    let (s_claim, h_claim, b_claim) = send_raw_request(
        &app,
        "POST",
        &claim_path,
        Some(moderator),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        claim_v1.clone(),
    )
    .await;
    assert_eq!(s_claim, StatusCode::OK);
    assert_eq!(h_claim[header::CONTENT_TYPE], "application/protobuf");
    let claimed = moderation_pb::CaseStatus::decode(b_claim.as_slice()).unwrap();
    assert_eq!(claimed.version, 2);

    let (s_stale, h_stale, b_stale) = send_raw_request(
        &app,
        "POST",
        &claim_path,
        Some(moderator),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        claim_v1.clone(),
    )
    .await;
    assert_eq!(s_stale, StatusCode::CONFLICT);
    assert_eq!(h_stale[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(b_stale.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "case_version_stale"
    );

    // 3. Recusal: work owner with moderator grant cannot act on their own work (403 in Protobuf).
    let own_claim_path = format!("/api/v1/moderation/works/cases/{}/claim", id(2));
    let (s_recuse, h_recuse, b_recuse) = send_raw_request(
        &app,
        "POST",
        &own_claim_path,
        Some(owner),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        claim_v1,
    )
    .await;
    assert_eq!(s_recuse, StatusCode::FORBIDDEN);
    assert_eq!(h_recuse[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(b_recuse.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "recused"
    );

    // 4. Wrong session purpose: Staff cookie alone on Product route is refused (401 Protobuf).
    let staff_cookie = format!("{STAFF_SESSION_COOKIE}=staff-{moderator}");
    let (s_wrong, h_wrong, b_wrong) = send_raw_request(
        &app,
        "GET",
        WORKS,
        None,
        &[
            ("cookie", &staff_cookie),
            ("accept", "application/protobuf"),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(s_wrong, StatusCode::UNAUTHORIZED);
    assert_eq!(h_wrong[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(b_wrong.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "unauthenticated"
    );

    // 5. Staff negotiates its own schema after PR 06 and retains the JSON projection.
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "fixture",
        PrincipalId::from_uuid(moderator),
        None,
    )
    .await
    .unwrap();
    let (s_staff, h_staff, b_staff) = send_raw_request(
        &app,
        "GET",
        APPEALS,
        Some(moderator),
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_staff, StatusCode::OK);
    assert_eq!(h_staff[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_staff[header::CACHE_CONTROL], "no-store");
    assert_eq!(h_staff[header::VARY], "Accept");
    let protobuf = AppealPage::decode(b_staff.as_slice()).unwrap();

    let (status, headers, body) = send_raw_request(
        &app,
        "GET",
        APPEALS,
        Some(moderator),
        &[("accept", "application/json")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::VARY], "Accept");
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["authority_key"], protobuf.authority_key);
    assert_eq!(protobuf.items.len(), 3);
    let json_ids: Vec<_> = json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        json_ids,
        protobuf
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>()
    );
}

/// #1298: the Moderator card shows the author and the opening of the exact submitted revision.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_queue_and_case_name_the_author_of_the_submitted_revision(pool: PgPool) {
    let app = app(&pool).await;
    corpus(&pool, 1).await;
    let (author, actor) = (dev_seed::SAMPLE_AUTHOR, dev_seed::OTHER_PRINCIPAL);
    appoint(&pool, actor).await;
    let case = format!("/api/v1/moderation/works/cases/{}", id(1));
    let name: String = sqlx::query_scalar("SELECT display_name FROM principals WHERE id = $1")
        .bind(author)
        .fetch_one(&pool)
        .await
        .unwrap();

    let card = page(&app, WORKS, actor).await["items"][0].clone();
    assert_eq!(card["author_name"], name);
    assert_eq!(card["excerpt"], "Hàng chờ mẫu");
    assert!(
        card.get("avatar").is_none(),
        "no avatar is not a default one"
    );
    assert!(page(&app, &case, actor).await.get("avatar").is_none());

    sqlx::query("INSERT INTO principal_bindings(principal_id,authority,subject_id) VALUES ($1,'vink-identity','queue-author')")
        .bind(author)
        .execute(&pool)
        .await
        .unwrap();
    vink_app::persistence::handle::backfill(&pool)
        .await
        .unwrap();
    let profile = page(&app, "/api/v1/me/profile", author).await;
    let catalogue = page(&app, "/api/v1/me/profile/avatar/catalogue", author).await;
    let chosen = catalogue[0]["id"].as_str().unwrap();
    let (status, _, body) = call(
        &app,
        "PUT",
        "/api/v1/me/profile/avatar",
        Some(author),
        Some(ORIGIN),
        Some(json!({
            "principal_id": author,
            "expected_version": profile["profile_version"],
            "command_id": Uuid::new_v4(),
            "avatar_id": chosen,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // A newer draft never reaches the reviewer: the excerpt stays with the submitted revision.
    sqlx::query("INSERT INTO revisions(id,work_id,title,document,content_hash,created_by) VALUES ($1,$2,'Bản mới', '{\"format\":\"default\",\"source\":\"Chữ của bản mới\"}',repeat('c',64),$3)")
        .bind(Uuid::now_v7())
        .bind(id(1))
        .bind(author)
        .execute(&pool)
        .await
        .unwrap();

    let card = page(&app, WORKS, actor).await["items"][0].clone();
    assert_eq!(card["avatar"]["id"], chosen);
    assert_eq!(card["excerpt"], "Hàng chờ mẫu");
    let detail = page(&app, &case, actor).await;
    assert_eq!(detail["avatar"], card["avatar"]);
    assert_eq!(detail["author_name"], card["author_name"]);
}

/// MOD-17. The v1 Product keyset remains a position even if its row becomes hidden.
/// Staff starts from its own first page, including Admin rows before that position.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_queue_filters_admin_before_limit_on_both_entrances(pool: PgPool) {
    let app = app(&pool).await;
    corpus(&pool, 80).await;
    let actor = dev_seed::OTHER_PRINCIPAL;
    appoint(&pool, actor).await;
    crate::work_moderation::seat_admin(&pool, actor).await;
    let old = page(&app, &format!("{WORKS}?limit=2"), actor).await;
    let prior = old["next_cursor"].as_str().unwrap();
    let visible = [id(9), id(26), id(39), id(60)];
    sqlx::query("UPDATE work_publications SET min_review_level='admin' WHERE work_id<>ALL($1) AND work_id<>$2")
        .bind(&visible[..]).bind(dev_seed::SAMPLE_WORK).execute(&pool).await.unwrap();

    let first = page(&app, &format!("{WORKS}?limit=2"), actor).await;
    assert_eq!(
        first,
        page(&app, &format!("{WORKS}?limit=2&cursor={prior}"), actor).await
    );
    assert!(first.get("total").is_none());
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    let next = first["next_cursor"].as_str().unwrap();
    let end = page(&app, &format!("{WORKS}?limit=2&cursor={next}"), actor).await;
    assert!(end["next_cursor"].is_null());
    let ids: Vec<_> = [&first, &end]
        .into_iter()
        .flat_map(|p| p["items"].as_array().unwrap())
        .map(|row| {
            assert_eq!(row["review_level"], "automatic");
            assert_eq!(row["author_kind"], "member");
            row["id"].as_str().unwrap()
        })
        .collect();
    assert_eq!(ids, visible.map(|id| id.to_string()));
    let (status, headers, legacy) = send_raw_request(
        &app,
        "GET",
        "/api/v1/moderation/works/queue?limit=2",
        Some(actor),
        &[],
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&legacy).unwrap(),
        first["items"]
    );
    assert_eq!(
        headers[header::LINK],
        format!("</api/v1/moderation/works/queue?limit=2&cursor={next}>; rel=\"next\"")
    );

    let staff = "/api/v1/staff/moderation/works/queue/page";
    let all = page(&app, &format!("{staff}?limit=2"), actor).await;
    assert_eq!(all["items"][0]["id"], id(1).to_string());
    assert_eq!(all["items"][0]["review_level"], "admin");
    assert_ne!(first["authority_key"], all["authority_key"]);
    let staff_cursor = all["next_cursor"].as_str().unwrap();
    for path in [
        format!("{staff}?limit=2&cursor={prior}"),
        format!("{WORKS}?limit=2&cursor={staff_cursor}"),
    ] {
        refused(&app, &path, actor, StatusCode::UNPROCESSABLE_ENTITY).await;
    }
}

/// D4 / CHOICE-01 A (#1292): Staff work queue filters by effective review level (with escalated
/// cases bucketed into `admin`) and author kind before pagination, binding both into the cursor.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_work_queue_filters_level_escalated_and_bot_across_pages(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::moderation_pb::WorkModerationPage;

    let app = app(&pool).await;
    dev_seed::apply(&pool).await.unwrap();
    let actor = dev_seed::OTHER_PRINCIPAL;
    appoint(&pool, actor).await;
    crate::work_moderation::seat_admin(&pool, actor).await;

    let bot = crate::work_moderation::review_level::create_bot(&pool, "Bot Hàng Chờ")
        .await
        .as_uuid();
    let member = dev_seed::SAMPLE_AUTHOR;
    let seed_case = |n: i32,
                     owner: Uuid,
                     min_level: &'static str,
                     rev_level: &'static str,
                     state: &'static str| {
        let pool = pool.clone();
        async move {
            let wid = id(n);
            let at = time::OffsetDateTime::from_unix_timestamp(1794787200 + i64::from(n)).unwrap();
            sqlx::query("INSERT INTO works(id, owner_id) VALUES ($1, $2)")
                .bind(wid)
                .bind(owner)
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO revisions(id, work_id, title, document, content_hash, created_by) \
                 VALUES ($1, $1, $2, '{\"format\":\"default\",\"source\":\"Nội dung lọc hàng chờ\"}', repeat('a', 64), $3)",
            )
            .bind(wid)
            .bind(format!("[Mẫu] Ca {n}"))
            .bind(owner)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO work_publications(work_id, audience, lifecycle, generation, intent_revision_id, intent_generation, ever_public, public_epoch, policy_version, min_review_level) \
                 VALUES ($1, 'public', 'active', 2, $1, 2, '{}', 0, 1, $2)",
            )
            .bind(wid)
            .bind(min_level)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO work_revision_moderation(work_id, revision_id, moderation, decision_version, policy_version, review_level) \
                 VALUES ($1, $1, 'pending', 1, 1, $2)",
            )
            .bind(wid)
            .bind(rev_level)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO moderation_cases(id, subject_kind, work_id, revision_id, content_digest, decision_version, target_content_owner, target_work_owner, origin, version, state, created_at) \
                 VALUES ($1, 'work_revision', $1, $1, repeat('a', 64), 1, $2, $2, 'human_policy', 1, $3, $4)",
            )
            .bind(wid)
            .bind(owner)
            .bind(state)
            .bind(at)
            .execute(&pool)
            .await
            .unwrap();
            wid.to_string()
        }
    };

    let m_auto_1 = seed_case(1, member, "automatic", "automatic", "queued").await;
    let b_mod_1 = seed_case(2, bot, "moderator", "moderator", "queued").await;
    let m_esc = seed_case(3, member, "automatic", "automatic", "escalated").await;
    let b_mod_esc = seed_case(4, bot, "moderator", "moderator", "escalated").await;
    let b_admin_rev = seed_case(5, bot, "moderator", "admin", "queued").await;
    let b_admin_floor = seed_case(6, bot, "admin", "moderator", "queued").await;
    let b_mod_2 = seed_case(7, bot, "moderator", "moderator", "queued").await;
    let m_auto_2 = seed_case(8, member, "automatic", "automatic", "queued").await;
    let b_mod_3 = seed_case(9, bot, "moderator", "moderator", "queued").await;

    let staff = "/api/v1/staff/moderation/works/queue/page";
    let collect = |query: &str| {
        let app = app.clone();
        let query = query.to_owned();
        async move {
            let mut ids = Vec::new();
            let mut cursor: Option<String> = None;
            let mut first_cursor: Option<String> = None;
            let mut pages = 0usize;
            let mut first = format!("{staff}?limit=2");
            if !query.is_empty() {
                first.push('&');
                first.push_str(&query);
            }
            loop {
                assert!(pages < 5, "unexpected continuation for {query}");
                let path = match cursor.as_deref() {
                    Some(c) => format!("{first}&cursor={c}"),
                    None => first.clone(),
                };
                let p = page(&app, &path, actor).await;
                pages += 1;
                if pages == 1 {
                    first_cursor = p["next_cursor"].as_str().map(str::to_owned);
                }
                for row in p["items"].as_array().unwrap() {
                    ids.push(row["id"].as_str().unwrap().to_owned());
                }
                match p["next_cursor"].as_str() {
                    Some(next) => cursor = Some(next.to_owned()),
                    None => break,
                }
            }
            (ids, pages, first_cursor)
        }
    };

    let (all_ids, pages, _) = collect("").await;
    assert_eq!(pages, 5);
    assert_eq!(
        all_ids,
        (1..=9).map(|n| id(n).to_string()).collect::<Vec<_>>()
    );
    let (members, pages, _) = collect("author_kind=member").await;
    assert_eq!(pages, 2);
    assert_eq!(members, [m_auto_1.clone(), m_esc.clone(), m_auto_2.clone()]);
    let (admin_ids, admin_pages, admin_cursor) = collect("review_level=admin").await;
    assert_eq!(admin_pages, 2);
    assert_eq!(
        admin_ids,
        vec![
            m_esc.clone(),
            b_mod_esc.clone(),
            b_admin_rev.clone(),
            b_admin_floor.clone()
        ]
    );

    let (mod_ids, mod_pages, _) = collect("review_level=moderator").await;
    assert_eq!(mod_pages, 3);
    assert_eq!(
        mod_ids,
        vec![
            m_auto_1.clone(),
            b_mod_1.clone(),
            b_mod_2.clone(),
            m_auto_2.clone(),
            b_mod_3.clone()
        ]
    );
    let mut union: Vec<_> = admin_ids.iter().chain(mod_ids.iter()).cloned().collect();
    union.sort();
    let mut all_sorted = all_ids.clone();
    all_sorted.sort();
    assert_eq!(union, all_sorted);

    let (bot_ids, bot_pages, _) = collect("author_kind=bot").await;
    assert_eq!(bot_pages, 3);
    assert_eq!(
        bot_ids,
        vec![
            b_mod_1.clone(),
            b_mod_esc.clone(),
            b_admin_rev.clone(),
            b_admin_floor.clone(),
            b_mod_2.clone(),
            b_mod_3.clone()
        ]
    );

    let (admin_bot_ids, admin_bot_pages, _) = collect("review_level=admin&author_kind=bot").await;
    assert_eq!(admin_bot_pages, 2);
    assert_eq!(admin_bot_ids, vec![b_mod_esc, b_admin_rev, b_admin_floor]);

    let (mod_bot_ids, mod_bot_pages, _) = collect("review_level=moderator&author_kind=bot").await;
    assert_eq!(mod_bot_pages, 2);
    assert_eq!(mod_bot_ids, vec![b_mod_1, b_mod_2, b_mod_3]);

    // Empty result returns an empty page and null cursor.
    sqlx::query("UPDATE moderation_cases SET state = 'closed', close_reason = 'superseded' WHERE id = ANY($1)")
        .bind(&[id(2), id(4), id(5), id(6), id(7), id(9)][..])
        .execute(&pool)
        .await
        .unwrap();
    let empty = page(&app, &format!("{staff}?limit=2&author_kind=bot"), actor).await;
    assert_eq!(empty["items"].as_array().unwrap().len(), 0);
    assert!(empty["next_cursor"].is_null());

    // Reusing a cursor under a different filter (or unfiltered) fails closed.
    let c = admin_cursor.unwrap();
    for path in [
        format!("{staff}?limit=2&cursor={c}"),
        format!("{staff}?limit=2&review_level=moderator&cursor={c}"),
        format!("{staff}?limit=2&author_kind=bot&cursor={c}"),
        format!("{staff}?limit=2&review_level=admin&author_kind=bot&cursor={c}"),
    ] {
        refused(&app, &path, actor, StatusCode::UNPROCESSABLE_ENTITY).await;
    }

    // Invalid values and Product filters fail closed.
    for path in [
        format!("{staff}?review_level=automatic"),
        format!("{staff}?author_kind=other"),
        format!("{WORKS}?review_level=admin"),
        format!("{WORKS}?author_kind=bot"),
        format!("{APPEALS}?review_level=moderator"),
        format!("{APPEALS}?author_kind=bot"),
    ] {
        refused(&app, &path, actor, StatusCode::UNPROCESSABLE_ENTITY).await;
    }

    // Protobuf response matches JSON for a filtered page.
    let json_filtered = page(&app, &format!("{staff}?limit=2&review_level=admin"), actor).await;
    let (status, _, pb_bytes) = send_raw_request(
        &app,
        "GET",
        &format!("{staff}?limit=2&review_level=admin"),
        Some(actor),
        &[("accept", "application/protobuf")],
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let pb_page = WorkModerationPage::decode(pb_bytes.as_slice()).unwrap();
    assert_eq!(
        pb_page.authority_key,
        json_filtered["authority_key"].as_str().unwrap()
    );
    assert_eq!(
        pb_page.items.len(),
        json_filtered["items"].as_array().unwrap().len()
    );
    assert_eq!(pb_page.items[0].id, m_esc);
    assert_eq!(pb_page.items[0].author_kind.as_deref(), Some("member"));
    assert!(pb_page.next_cursor.is_none());
}
