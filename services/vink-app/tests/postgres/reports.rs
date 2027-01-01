//! Report V1 comes through the mounted router with scripted Identity and real App PostgreSQL.
use axum::extract::ConnectInfo;
use vink_app::application::discussion::SubmitComment;
use vink_app::domain::abuse::Network;
use vink_app::domain::discussion::moderation::GrantNote;
use vink_app::domain::ids::CommentId;
use vink_app::persistence::{GrantOutcome, appoint_moderator, moderation};
use vink_worker::evaluation_worker::EvaluationWorker;

use super::*;

const SUBMIT: &str = "/api/v1/reports";
const PRODUCT: &str = "/api/v1/moderation/reports";
const ESCALATED: &str = "/api/v1/staff/moderation/reports";
const FEEDBACK: &str = "/api/v1/staff/feedback";
const OWNER: Uuid = dev_seed::SAMPLE_AUTHOR;
const REPORTER: Uuid = dev_seed::OTHER_PRINCIPAL;
const SECRET: &str = "PRIVATE_FEEDBACK_CANARY_800";

async fn member(pool: &PgPool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO principals(id, display_name) VALUES ($1, 'Thành viên thử')")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn seat(pool: &PgPool, actor: Uuid) {
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "fixture",
        PrincipalId::from_uuid(actor),
        None,
    )
    .await
    .unwrap();
}

fn content(command_key: &str, kind: &str, target: Uuid) -> Value {
    json!({ "kind": kind, "target_id": target, "reason": "spam", "details": SECRET, "command_key": command_key })
}

fn feedback(command_key: &str, reason: &str) -> Value {
    json!({ "kind": "account_privacy_tech", "reason": reason, "details": SECRET, "command_key": command_key })
}

fn outcome(version: i64, disposition: &str, related: Option<i64>) -> Value {
    json!({ "expected_version":version, "disposition":disposition,
            "reason":"Lý do xử lý thử", "related_decision_version":related })
}

async fn submit(
    app: &Router,
    actor: Option<Uuid>,
    ip: u8,
    payload: Value,
) -> (StatusCode, Value, Option<String>) {
    let mut builder = Request::post(SUBMIT)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/json")
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, ip], 30000))))
        .header("x-forwarded-for", "203.0.113.91");
    if let Some(id) = actor {
        builder = builder.header("x-test-principal", id.to_string());
    }
    let request = builder.body(Body::from(payload.to_string())).unwrap();
    let response = exchange(app, request).await;
    let status = response.status();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let retry = response
        .headers()
        .get(header::RETRY_AFTER)
        .map(|value| value.to_str().unwrap().to_string());
    let data = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&data).unwrap(), retry)
}

async fn report_call(
    app: &Router,
    method: &str,
    path: &str,
    actor: Uuid,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let (status, cache, body) = call(app, method, path, Some(actor), Some(ORIGIN), payload).await;
    assert_eq!(cache.as_deref(), Some("no-store"), "{path}: {body}");
    (status, json(&body))
}

async fn report(app: &Router, actor: Uuid, payload: Value) -> Uuid {
    let (status, body, _) = submit(app, Some(actor), 1, payload).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.as_object().unwrap().len(), 1);
    Uuid::parse_str(body["report_id"].as_str().unwrap()).unwrap()
}

async fn post_action(app: &Router, path: &str, actor: Uuid, payload: Value) -> Value {
    let (status, body) = report_call(app, "POST", path, actor, Some(payload)).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    body
}

async fn approved_comment(
    app: &Router,
    pool: &PgPool,
    work: WorkId,
    author: Uuid,
    moderator: Uuid,
) -> CommentId {
    let submitted = Vink::new(PgStore::new(pool.clone()))
        .submit_comment(
            Some(PrincipalId::from_uuid(author)),
            SubmitComment {
                work_id: work,
                target: None,
                body_format: Default::default(),
                body: "Nhận xét kiểm chứng".into(),
                command_key: Uuid::now_v7().simple().to_string(),
            },
        )
        .await
        .unwrap();
    let id = submitted.comment_id;
    post_action(
        app,
        &format!("/api/v1/moderation/comments/{id}/decisions"),
        moderator,
        json!({"expected_version":1, "action":"approve"}),
    )
    .await;
    id
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_intake_is_private_idempotent_and_rate_limited(pool: PgPool) {
    let app = app(&pool).await;
    let private = Uuid::now_v7();
    sqlx::query("INSERT INTO works(id, owner_id) VALUES ($1,$2)")
        .bind(private)
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    let payload = content("report-work-1", "content_work", dev_seed::SAMPLE_WORK);
    assert_eq!(
        submit(&app, None, 1, payload.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    let owner = Some(REPORTER);
    let (left, right) = tokio::join!(
        submit(&app, owner, 1, payload.clone()),
        submit(&app, owner, 1, payload.clone()),
    );
    assert_eq!(left, right);
    assert_eq!(left.0, StatusCode::OK);
    let report_id = left.1["report_id"].as_str().unwrap();
    let mut other = payload.clone();
    other["reason"] = json!("other");
    assert_eq!(
        submit(&app, owner, 1, other.clone()).await.1["error"]["code"],
        "idempotency_key_reused"
    );
    other["command_key"] = json!("report-work-2");
    let mut third = other.clone();
    third["command_key"] = json!("report-work-3");
    let (second, third) =
        tokio::join!(submit(&app, owner, 1, other), submit(&app, owner, 1, third),);
    assert_eq!(second.1, left.1);
    assert_eq!(third.1, left.1);
    assert_eq!(submit(&app, owner, 1, payload.clone()).await.1, left.1);

    let private = submit(
        &app,
        owner,
        1,
        content("report-look-1", "content_work", private),
    )
    .await;
    let absent = submit(
        &app,
        owner,
        1,
        content("report-look-2", "content_work", Uuid::now_v7()),
    )
    .await;
    assert_eq!(private, absent);
    assert_eq!(private.0, StatusCode::NOT_FOUND);
    assert!(!private.1.to_string().contains(SECRET));
    let limited = submit(&app, owner, 1, feedback("report-tech-2", "technical")).await;
    assert_eq!(limited.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.1["error"]["code"], "rate_limited");
    assert!(limited.2.unwrap().parse::<u32>().unwrap() > 0);
    assert_eq!(submit(&app, owner, 1, payload).await.1, left.1);
    let (read, _, _) = call(
        &app,
        "GET",
        &format!("{SUBMIT}/{report_id}"),
        Some(OWNER),
        None,
        None,
    )
    .await;
    assert_eq!(read, StatusCode::NOT_FOUND);

    let (count, visible): (i64, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_reports WHERE kind = 'content_work'),
                EXISTS (SELECT FROM readable_work_publications WHERE work_id = $1)",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((count, visible), (1, true));

    // Complete the current (or next) fixed-window network budget with a fixture, then use
    // another account. The TCP peer stays the same even with a client forwarding header.
    let shared = Network::of("192.0.2.1".parse().unwrap());
    sqlx::query(
        "INSERT INTO auth_rate_limits(bucket, network_key, window_start, window_seconds, hits)
         SELECT 'reports.submit.network', $1,
            to_timestamp(floor(extract(epoch FROM clock_timestamp())/600)*600+offset_s), 600, 30
         FROM (VALUES (0), (600)) AS v(offset_s)
         ON CONFLICT (bucket, network_key, window_start) DO UPDATE SET hits=30",
    )
    .bind(shared.key("reports.submit.network").as_slice())
    .execute(&pool)
    .await
    .unwrap();
    let second_actor = member(&pool).await;
    let same_network = submit(
        &app,
        Some(second_actor),
        1,
        feedback("another-001", "account"),
    )
    .await;
    assert_eq!(same_network.0, StatusCode::TOO_MANY_REQUESTS);
    let other_network = submit(
        &app,
        Some(second_actor),
        2,
        feedback("another-001", "account"),
    )
    .await;
    assert_eq!(other_network.0, StatusCode::OK, "{other_network:?}");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_queues_isolate_staff_and_enforce_recusal(pool: PgPool) {
    let app = app(&pool).await;
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let writer = member(&pool).await;
    let legacy = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    appoint(&pool, REPORTER).await;
    appoint(&pool, OWNER).await;
    appoint(&pool, writer).await;
    sqlx::query(
        "INSERT INTO moderation_grants (id,grantee_kind,grantee_id,capability,scope_kind,origin)
                 VALUES ($1,'principal',$2,'comments','global','admin')",
    )
    .bind(Uuid::now_v7())
    .bind(legacy)
    .execute(&pool)
    .await
    .unwrap();
    seat(&pool, admin).await;
    let comment = approved_comment(&app, &pool, sample_work(), writer, moderator).await;
    let work = report(
        &app,
        REPORTER,
        content("private-note-1", "content_work", dev_seed::SAMPLE_WORK),
    )
    .await;
    let ab = report(
        &app,
        REPORTER,
        content("private-note-2", "content_comment", comment.as_uuid()),
    )
    .await;
    let account = report(&app, REPORTER, feedback("feedback-01", "account")).await;
    let privacy = report(&app, REPORTER, feedback("feedback-02", "privacy")).await;
    let _technical = report(&app, REPORTER, feedback("feedback-03", "technical")).await;

    let (status, page) =
        report_call(&app, "GET", &format!("{PRODUCT}?limit=1"), moderator, None).await;
    assert_eq!(status, StatusCode::OK);
    let first = page["items"][0]["report_id"].as_str().unwrap();
    assert!(first == work.to_string() || first == ab.to_string());
    let cursor = page["next_cursor"].as_str().unwrap();
    let (_, page2) = report_call(
        &app,
        "GET",
        &format!("{PRODUCT}?cursor={cursor}"),
        moderator,
        None,
    )
    .await;
    assert_eq!(page2["items"].as_array().unwrap().len(), 1);
    assert_ne!(page2["items"][0]["report_id"], first);
    for actor in [REPORTER, OWNER] {
        let (_, entries) = report_call(&app, "GET", PRODUCT, actor, None).await;
        assert_eq!(entries["items"], json!([]));
        let refused = report_call(
            &app,
            "POST",
            &format!("{PRODUCT}/{ab}/resolve"),
            actor,
            Some(outcome(1, "dismissed", None)),
        )
        .await;
        assert_eq!(refused.0, StatusCode::NOT_FOUND);
    }
    let (_, entries) = report_call(&app, "GET", PRODUCT, writer, None).await;
    assert_eq!(entries["items"].as_array().unwrap().len(), 1);
    assert_eq!(entries["items"][0]["report_id"], work.to_string());
    assert_eq!(
        report_call(&app, "GET", &format!("{PRODUCT}/{ab}"), writer, None)
            .await
            .0,
        StatusCode::NOT_FOUND,
    );
    assert_eq!(
        report_call(&app, "GET", PRODUCT, legacy, None).await.0,
        StatusCode::FORBIDDEN
    );
    let detail = report_call(&app, "GET", &format!("{PRODUCT}/{work}"), moderator, None).await;
    assert_eq!(detail.0, StatusCode::OK);
    assert!(detail.1.get("staff").is_none());
    assert!(!detail.1.to_string().contains(SECRET));
    assert!(!detail.1.to_string().contains(&REPORTER.to_string()));
    for (path, who, expected) in [
        (
            format!("{PRODUCT}/{privacy}"),
            moderator,
            StatusCode::NOT_FOUND,
        ),
        (PRODUCT.to_string(), admin, StatusCode::FORBIDDEN),
        (
            format!("{FEEDBACK}/{privacy}"),
            moderator,
            StatusCode::FORBIDDEN,
        ),
        (format!("{ESCALATED}/{work}"), admin, StatusCode::NOT_FOUND),
        (format!("{FEEDBACK}/{work}"), admin, StatusCode::NOT_FOUND),
        (
            format!("{ESCALATED}/{privacy}"),
            admin,
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, body) = report_call(&app, "GET", &path, who, None).await;
        assert_eq!(status, expected, "{path}: {body}");
        assert!(!body.to_string().contains(SECRET));
    }

    let product_credential_only = Request::get(format!("{FEEDBACK}/{privacy}"))
        .header("x-test-principal", admin.to_string())
        .body(Body::empty())
        .unwrap();
    let res = exchange(&app, product_credential_only).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let staff_credential_only = Request::get(format!("{PRODUCT}/{work}"))
        .header(
            header::COOKIE,
            format!("{STAFF_SESSION_COOKIE}=staff-{admin}"),
        )
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        exchange(&app, staff_credential_only).await.status(),
        StatusCode::UNAUTHORIZED
    );

    let (status, queue) = report_call(&app, "GET", FEEDBACK, admin, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(queue["items"].as_array().unwrap().len(), 3);
    assert!(!queue.to_string().contains(SECRET));
    let (_, detail) = report_call(&app, "GET", &format!("{FEEDBACK}/{privacy}"), admin, None).await;
    assert_eq!(detail["staff"]["details"], SECRET);
    assert_eq!(detail["staff"]["reporter_id"], REPORTER.to_string());
    assert_eq!(
        detail["staff"]["reporter"]["principal_id"],
        REPORTER.to_string()
    );

    let route = format!("{PRODUCT}/{work}/resolve");
    let (bad_origin, _, _) = call(
        &app,
        "POST",
        &route,
        Some(moderator),
        Some(STAFF_ORIGIN),
        Some(outcome(1, "escalated", None)),
    )
    .await;
    assert_eq!(bad_origin, StatusCode::FORBIDDEN);
    let escalated = post_action(&app, &route, moderator, outcome(1, "escalated", None)).await;
    assert_eq!(escalated["version"], 2);
    assert_eq!(
        report_call(&app, "GET", &format!("{PRODUCT}/{work}"), moderator, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (_, escrow) = report_call(&app, "GET", &format!("{ESCALATED}/{work}"), admin, None).await;
    assert_eq!(
        escrow["staff"]["history"][0]["moderator_grant_id"],
        grant.to_string()
    );
    assert_eq!(
        escrow["staff"]["history"][0]["actor"]["principal_id"],
        moderator.to_string()
    );
    let resolution = post_action(
        &app,
        &format!("{ESCALATED}/{work}/resolve"),
        admin,
        outcome(2, "dismissed", None),
    )
    .await;
    assert_eq!(resolution["version"], 3);
    assert_eq!(
        post_action(
            &app,
            &format!("{FEEDBACK}/{account}/resolve"),
            admin,
            outcome(1, "actioned", None)
        )
        .await["version"],
        2
    );
    let stale = report_call(
        &app,
        "POST",
        &format!("{FEEDBACK}/{account}/resolve"),
        admin,
        Some(outcome(1, "dismissed", None)),
    )
    .await;
    assert_eq!(stale.0, StatusCode::CONFLICT);
    assert_eq!(stale.1["error"]["code"], "report_version_stale");
    let (_, audit) = report_call(
        &app,
        "GET",
        "/api/v1/staff/system/audit?target_type=report",
        admin,
        None,
    )
    .await;
    let items = audit["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    for item in items {
        // Only the moderator's event carries a grant; the Admin events record no role.
        let by_moderator = item["actor_id"] == moderator.to_string();
        assert_eq!(item["actor_role"] == "moderator", by_moderator);
        assert_eq!(item.get("actor_role").is_some(), by_moderator);
        assert_eq!(item["actor"]["principal_id"], item["actor_id"]);
    }
    assert!(!audit.to_string().contains(SECRET));
    assert!(!audit.to_string().contains("Lý do xử lý thử"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_resolution_checks_revocation_expiry_and_exact_moderation_action(pool: PgPool) {
    use time::{Duration as TimeDuration, OffsetDateTime};
    let app = app(&pool).await;
    let moderator = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    let later = member(&pool).await;
    appoint(&pool, later).await;
    let comment = approved_comment(&app, &pool, sample_work(), OWNER, moderator).await;
    let other = approved_comment(&app, &pool, sample_work(), OWNER, moderator).await;
    let id = report(
        &app,
        REPORTER,
        content("comment-report-1", "content_comment", comment.as_uuid()),
    )
    .await;
    let route = format!("{PRODUCT}/{id}/resolve");
    let hide_other = format!("/api/v1/moderation/comments/{other}/hide");
    let hide = format!("/api/v1/moderation/comments/{comment}/hide");
    post_action(
        &app,
        &hide_other,
        moderator,
        json!({"expected_version":2,"reason":"Hậu kiểm thử"}),
    )
    .await;
    let mismatched = report_call(
        &app,
        "POST",
        &route,
        moderator,
        Some(outcome(1, "actioned", Some(3))),
    )
    .await;
    assert_eq!(mismatched.0, StatusCode::CONFLICT);
    assert_eq!(mismatched.1["error"]["code"], "report_decision_mismatch");
    post_action(
        &app,
        &hide,
        moderator,
        json!({"expected_version":2,"reason":"Hậu kiểm thử"}),
    )
    .await;

    let mut revo = pool.begin().await.unwrap();
    let pid = backend_pid(&mut revo).await;
    sqlx::query("UPDATE moderation_grants SET revoked=true WHERE id=$1")
        .bind(grant)
        .execute(&mut *revo)
        .await
        .unwrap();
    let inflight = {
        let app = app.clone();
        let route = route.clone();
        tokio::spawn(async move {
            report_call(
                &app,
                "POST",
                &route,
                moderator,
                Some(outcome(1, "actioned", Some(3))),
            )
            .await
        })
    };
    wait_blocked_by(&pool, pid).await;
    revo.commit().await.unwrap();
    assert_eq!(inflight.await.unwrap().0, StatusCode::FORBIDDEN);
    assert_eq!(
        report_call(&app, "GET", PRODUCT, moderator, None).await.0,
        StatusCode::FORBIDDEN
    );

    let expiring = member(&pool).await;
    let expires = OffsetDateTime::now_utc() + TimeDuration::seconds(3);
    let grant_expiring = appoint_moderator(
        &pool,
        PrincipalId::from_uuid(expiring),
        &GrantNote::parse("Bổ nhiệm có hạn thử").unwrap(),
        Some(expires),
    )
    .await
    .unwrap();
    assert!(matches!(grant_expiring, GrantOutcome::Granted(_)));
    let mut row = pool.begin().await.unwrap();
    let row_pid = backend_pid(&mut row).await;
    sqlx::query("SELECT 1 FROM user_reports WHERE id=$1 FOR UPDATE")
        .bind(id)
        .execute(&mut *row)
        .await
        .unwrap();
    let inflight = {
        let app = app.clone();
        let route = route.clone();
        tokio::spawn(async move {
            report_call(
                &app,
                "POST",
                &route,
                expiring,
                Some(outcome(1, "actioned", Some(3))),
            )
            .await
        })
    };
    wait_blocked_by(&pool, row_pid).await;
    sqlx::query("SELECT pg_sleep(greatest(0, extract(epoch FROM $1::timestamptz - clock_timestamp())) + 0.05)")
        .bind(expires).execute(&mut *row).await.unwrap();
    row.commit().await.unwrap();
    assert_eq!(inflight.await.unwrap().0, StatusCode::FORBIDDEN);

    let audit_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM user_report_events WHERE report_id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(audit_count, 0);
    let actioned = post_action(&app, &route, later, outcome(1, "actioned", Some(3))).await;
    assert_eq!(actioned["status"], "actioned");
    let persisted: (i64, String) = sqlx::query_as(
        "SELECT related_decision_version, disposition FROM user_report_events WHERE report_id=$1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(persisted, (3, "actioned".into()));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_work_actioned_links_the_exact_public_revision(pool: PgPool) {
    let app = app(&pool).await;
    let moderator = member(&pool).await;
    appoint(&pool, moderator).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let owner = Some(PrincipalId::from_uuid(OWNER));
    let draft = crate::create_test_draft(&vink, owner).await.unwrap();
    vink.save_draft(
        owner,
        save(
            draft.work_id,
            1,
            "Bản để báo cáo",
            doc(&[&["Tác phẩm kiểm chứng"]]),
        ),
    )
    .await
    .unwrap();
    let revision = vink
        .capture_snapshot(owner, draft.work_id, "work-capture-800", 2, 1)
        .await
        .unwrap()
        .revision_id;
    vink.request_public(owner, draft.work_id, "work-publish-800", revision, 1)
        .await
        .unwrap();
    sqlx::query("UPDATE work_evaluation_jobs SET scenario='approve' WHERE work_id=$1")
        .bind(draft.work_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        EvaluationWorker::run_once(&pool, "reports-test")
            .await
            .unwrap()
    );
    let id = report(
        &app,
        REPORTER,
        content("work-target-001", "content_work", draft.work_id.as_uuid()),
    )
    .await;
    let comment = approved_comment(&app, &pool, draft.work_id, OWNER, moderator).await;
    let visible: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM readable_work_publications WHERE work_id=$1)",
    )
    .bind(draft.work_id.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(visible);
    let (_, bound) = report_call(&app, "GET", &format!("{PRODUCT}/{id}"), moderator, None).await;
    assert_eq!(bound["revision_id"], revision.to_string());
    let before = bound["observed_version"].as_i64().unwrap();
    let result = post_action(&app, &format!("/api/v1/moderation/works/{}/unpublish",draft.work_id), moderator,
        json!({"expected_revision_id":revision.to_string(),"expected_decision_version":before,"reason":"Hậu kiểm bản công khai"})).await;
    let version = result["decision_version"].as_i64().unwrap();
    let done = post_action(
        &app,
        &format!("{PRODUCT}/{id}/resolve"),
        moderator,
        outcome(1, "actioned", Some(version)),
    )
    .await;
    assert_eq!(done["status"], "actioned");
    let reported_comment = report(
        &app,
        REPORTER,
        content("public-thread-01", "content_comment", comment.as_uuid()),
    )
    .await;
    let (_, reported) = report_call(
        &app,
        "GET",
        &format!("{PRODUCT}/{reported_comment}"),
        moderator,
        None,
    )
    .await;
    assert_eq!(reported["comment_id"], comment.as_uuid().to_string());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_staff_seat_and_submitter_standing_are_fenced(pool: PgPool) {
    let app = app(&pool).await;
    let admin = member(&pool).await;
    seat(&pool, admin).await;
    let id = report(&app, REPORTER, feedback("account-fence-01", "account")).await;

    let mut standing = pool.begin().await.unwrap();
    let pid = backend_pid(&mut standing).await;
    sqlx::query(
        "INSERT INTO principal_suspensions(id, principal_id, reason) VALUES($1,$2,'Fixture')",
    )
    .bind(Uuid::now_v7())
    .bind(REPORTER)
    .execute(&mut *standing)
    .await
    .unwrap();
    let pending = {
        let app = app.clone();
        tokio::spawn(async move {
            submit(
                &app,
                Some(REPORTER),
                1,
                feedback("account-fence-02", "technical"),
            )
            .await
        })
    };
    wait_blocked_by(&pool, pid).await;
    standing.commit().await.unwrap();
    let refused = pending.await.unwrap();
    assert_eq!(refused.0, StatusCode::FORBIDDEN);
    assert_eq!(refused.1["error"]["code"], "principal_suspended");

    let mut seat_change = pool.begin().await.unwrap();
    let pid = backend_pid(&mut seat_change).await;
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id = $1")
        .bind(admin)
        .execute(&mut *seat_change)
        .await
        .unwrap();
    let pending = {
        let app = app.clone();
        tokio::spawn(async move {
            report_call(
                &app,
                "POST",
                &format!("{FEEDBACK}/{id}/resolve"),
                admin,
                Some(outcome(1, "actioned", None)),
            )
            .await
        })
    };
    wait_blocked_by(&pool, pid).await;
    seat_change.commit().await.unwrap();
    assert_eq!(pending.await.unwrap().0, StatusCode::FORBIDDEN);

    let count: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_reports), (SELECT count(*) FROM user_report_events)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, (1, 0));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn protobuf_product_reports_submit_queue_resolve_recusal_and_conflict(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::{
        common_pb, reports_pb,
        vink::staff::{common::v1 as staff_common, reports::v1 as staff_reports},
    };

    let app = app(&pool).await;
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    appoint(&pool, moderator).await;
    appoint(&pool, OWNER).await;
    seat(&pool, admin).await;

    // 1. Submit report over Protobuf + identical replay returns same report_id (1 DB row).
    let submit_pb = reports_pb::SubmitReportRequest {
        kind: reports_pb::ReportKind::ContentWork as i32,
        target_id: Some(dev_seed::SAMPLE_WORK.to_string()),
        reason: Some("spam".into()),
        details: Some("Chi tiết báo cáo qua Protobuf".into()),
        command_key: Some("pb-report-work-1".into()),
    }
    .encode_to_vec();
    let send_submit = |payload: Vec<u8>| {
        let app = app.clone();
        async move {
            let req = Request::post(SUBMIT)
                .header(header::ORIGIN, ORIGIN)
                .header(header::CONTENT_TYPE, "application/protobuf")
                .header(header::ACCEPT, "application/protobuf")
                .header("x-test-principal", REPORTER.to_string())
                .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 11], 30000))))
                .header("x-forwarded-for", "203.0.113.91")
                .body(Body::from(payload))
                .unwrap();
            let resp = exchange(&app, req).await;
            let status = resp.status();
            let headers = resp.headers().clone();
            let bytes = resp
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec();
            (status, headers, bytes)
        }
    };
    let (s1, h1, b1) = send_submit(submit_pb.clone()).await;
    assert_eq!(s1, StatusCode::OK);
    assert_eq!(h1[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h1[header::CACHE_CONTROL], "no-store");
    let receipt1 = reports_pb::ReportReceipt::decode(b1.as_slice()).unwrap();

    let (s2, _, b2) = send_submit(submit_pb).await;
    assert_eq!(s2, StatusCode::OK);
    let receipt2 = reports_pb::ReportReceipt::decode(b2.as_slice()).unwrap();
    assert_eq!(receipt1.report_id, receipt2.report_id);
    let report_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM user_reports")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(report_rows, 1);

    // 2. Unknown target returns 404 Protobuf ErrorEnvelope.
    let missing_pb = reports_pb::SubmitReportRequest {
        kind: reports_pb::ReportKind::ContentWork as i32,
        target_id: Some(Uuid::now_v7().to_string()),
        reason: Some("spam".into()),
        details: Some("Không tồn tại".into()),
        command_key: Some("pb-report-missing-1".into()),
    }
    .encode_to_vec();
    let (s_miss, h_miss, b_miss) = send_submit(missing_pb).await;
    assert_eq!(s_miss, StatusCode::NOT_FOUND);
    assert_eq!(h_miss[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(b_miss.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "not_found"
    );

    // 3. Product moderator lists queue and reads detail over Protobuf.
    let (s_q, h_q, b_q) = send_raw_request(
        &app,
        "GET",
        PRODUCT,
        Some(moderator),
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_q, StatusCode::OK);
    assert_eq!(h_q[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_q[header::CACHE_CONTROL], "no-store");
    let queue = reports_pb::ReportQueue::decode(b_q.as_slice()).unwrap();
    assert_eq!(queue.items.len(), 1);
    assert_eq!(queue.items[0].report_id, receipt1.report_id);

    let detail_url = format!("{PRODUCT}/{}", receipt1.report_id);
    let (s_d, h_d, b_d) = send_raw_request(
        &app,
        "GET",
        &detail_url,
        Some(moderator),
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_d, StatusCode::OK);
    assert_eq!(h_d[header::CONTENT_TYPE], "application/protobuf");
    let detail = reports_pb::ReportSummary::decode(b_d.as_slice()).unwrap();
    assert_eq!(detail.report_id, receipt1.report_id);
    assert_eq!(detail.version, 1);

    // 4. Recusal: work owner with moderator appointment sees an empty queue and gets 404 on resolve.
    let (s_owner_q, h_owner_q, b_owner_q) = send_raw_request(
        &app,
        "GET",
        PRODUCT,
        Some(OWNER),
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_owner_q, StatusCode::OK);
    assert_eq!(h_owner_q[header::CONTENT_TYPE], "application/protobuf");
    assert!(
        reports_pb::ReportQueue::decode(b_owner_q.as_slice())
            .unwrap()
            .items
            .is_empty()
    );

    let resolve_url = format!("{detail_url}/resolve");
    let resolve_v1 = reports_pb::ResolveReportRequest {
        expected_version: Some(1),
        disposition: reports_pb::ReportDisposition::Dismissed as i32,
        reason: Some("Lý do xử lý qua Protobuf".into()),
        related_decision_version: None,
    }
    .encode_to_vec();
    let (s_recuse, h_recuse, b_recuse) = send_raw_request(
        &app,
        "POST",
        &resolve_url,
        Some(OWNER),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        resolve_v1.clone(),
    )
    .await;
    assert_eq!(s_recuse, StatusCode::NOT_FOUND);
    assert_eq!(h_recuse[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(b_recuse.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "not_found"
    );

    // 5. Stale expected_version returns 409 version_conflict; valid version resolves to 200.
    let stale_pb = reports_pb::ResolveReportRequest {
        expected_version: Some(9),
        disposition: reports_pb::ReportDisposition::Dismissed as i32,
        reason: Some("Phiên bản cũ".into()),
        related_decision_version: None,
    }
    .encode_to_vec();
    let (s_stale, h_stale, b_stale) = send_raw_request(
        &app,
        "POST",
        &resolve_url,
        Some(moderator),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        stale_pb,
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
        "report_version_stale"
    );

    let (s_ok, h_ok, b_ok) = send_raw_request(
        &app,
        "POST",
        &resolve_url,
        Some(moderator),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        resolve_v1,
    )
    .await;
    assert_eq!(s_ok, StatusCode::OK);
    assert_eq!(h_ok[header::CONTENT_TYPE], "application/protobuf");
    let resolved = reports_pb::ReportResolution::decode(b_ok.as_slice()).unwrap();
    assert_eq!(resolved.report_id, receipt1.report_id);
    assert_eq!(resolved.status, "dismissed");
    assert_eq!(resolved.version, 2);

    // Staff uses a separate binary detail projection, with JSON compatibility for old Admin.
    let feedback_id = report(&app, REPORTER, feedback("staff-feedback-key", "privacy")).await;
    let staff_headers = [("accept", "application/protobuf")];
    let (status, headers, bytes) = send_raw_request(
        &app,
        "GET",
        FEEDBACK,
        Some(admin),
        &staff_headers,
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::VARY], "Accept");
    let queue = staff_reports::ReportQueue::decode(bytes.as_slice()).unwrap();
    assert_eq!(queue.items[0].report_id, feedback_id.to_string());

    let detail_url = format!("{FEEDBACK}/{feedback_id}");
    let (status, _, bytes) = send_raw_request(
        &app,
        "GET",
        &detail_url,
        Some(admin),
        &staff_headers,
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail = staff_reports::ReportDetail::decode(bytes.as_slice()).unwrap();
    assert_eq!(detail.report.unwrap().report_id, feedback_id.to_string());
    let data = detail.staff.unwrap();
    assert_eq!(data.reporter_id, REPORTER.to_string());
    assert_eq!(data.details.as_deref(), Some(SECRET));
    let (status, json) = report_call(&app, "GET", &detail_url, admin, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["staff"]["details"], SECRET);

    // Ignore the successful reply and reconcile from the stored report and its history.
    let resolution_url = format!("{detail_url}/resolve");
    let write_headers = [
        ("origin", STAFF_ORIGIN),
        ("content-type", "application/protobuf"),
        ("accept", "application/protobuf"),
    ];
    let command = staff_reports::ResolveReportRequest {
        expected_version: Some(1),
        disposition: staff_reports::ReportDisposition::Dismissed as i32,
        reason: Some("Phản hồi đã được xử lý".into()),
        related_decision_version: None,
    }
    .encode_to_vec();
    let (status, _, bytes) = send_raw_request(
        &app,
        "POST",
        &resolution_url,
        Some(admin),
        &write_headers,
        command.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let committed = staff_reports::ReportResolution::decode(bytes.as_slice()).unwrap();
    assert_eq!(
        (committed.report_id, committed.version),
        (feedback_id.to_string(), 2)
    );
    let (status, body) = report_call(&app, "GET", &detail_url, admin, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "dismissed");
    assert_eq!(body["version"], 2);
    assert_eq!(body["staff"]["history"].as_array().unwrap().len(), 1);

    let (status, headers, bytes) = send_raw_request(
        &app,
        "POST",
        &resolution_url,
        Some(admin),
        &write_headers,
        command,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let error = staff_common::ErrorEnvelope::decode(bytes.as_slice())
        .unwrap()
        .error
        .unwrap();
    assert_eq!(error.code, "report_version_stale");
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM user_report_events WHERE report_id=$1")
            .bind(feedback_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(events, 1);
}

/// Real App router, seat, grants, subject bindings, reports and audit. A scripted Unix peer
/// controls only the second RPC, after successful Staff admission.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_member_emails_are_private_and_fail_soft_only_for_dependency_errors(pool: PgPool) {
    use axum::{Json, routing::post};
    use std::os::unix::fs::MetadataExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tracing::instrument::WithSubscriber;
    use vink_app::identity::client::RpcCodec;
    const MEMBERS: &str = "/api/v1/staff/members";
    const EMAIL: &str = "staff-canary@example.test";
    const AUTHOR: &str = "work-author-1463@example.test";
    const WRITER: &str = "commenter-1463@example.test";
    let author_subject = Uuid::now_v7();
    let writer_subject = Uuid::now_v7();
    let initial = app(&pool).await;
    let admin = member(&pool).await;
    let moderator = member(&pool).await;
    seat(&pool, admin).await;
    appoint(&pool, moderator).await;
    let subject = Uuid::now_v7();
    sqlx::query("INSERT INTO principal_bindings (principal_id,authority,subject_id) VALUES ($1,'vink-identity',$2)")
        .bind(REPORTER).bind(subject.to_string()).execute(&pool).await.unwrap();
    let note = report(&initial, REPORTER, feedback("email-feedback-1", "privacy")).await;
    let work = report(
        &initial,
        REPORTER,
        content("email-content-1", "content_work", dev_seed::SAMPLE_WORK),
    )
    .await;
    let socket = PathBuf::from(format!("/tmp/vink-{}.sock", Uuid::new_v4().simple()));
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let owner = std::fs::metadata(&socket).unwrap().uid();
    let (mode, reply) = tokio::sync::watch::channel("verified");
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let peer_pool = pool.clone();
    let peer = Router::new().route(
        "/identity/v1/staff/members/emails",
        post(move |Json(body): Json<Value>| {
            let mode = *reply.borrow();
            let pool = peer_pool.clone();
            seen.fetch_add(1, Ordering::Relaxed);
            async move {
                assert_eq!(body["credential"], format!("staff-{admin}"));
                if mode.starts_with("authors-") {
                    let ids = &body["subject_ids"];
                    assert!(ids == &json!([subject, author_subject]) || ids == &json!([subject, author_subject, writer_subject]));
                    if mode == "authors-outage" {
                        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"error":{"code":"dependency_unavailable","message":WRITER}})));
                    }
                    let mut items = vec![
                        json!({"subject_id":subject,"status":"verified","verified_email":EMAIL}),
                        json!({"subject_id":author_subject,"status":"verified","verified_email":AUTHOR}),
                    ];
                    if ids.as_array().unwrap().len() == 3 {
                        items.push(if mode == "authors-absent" {
                            json!({"subject_id":writer_subject,"status":"absent"})
                        } else {
                            json!({"subject_id":writer_subject,"status":"verified","verified_email":WRITER})
                        });
                    }
                    items.reverse();
                    return (StatusCode::OK, Json(json!({"items":items})));
                }
                assert_eq!(body["subject_ids"], json!([subject]));
                let mut item = json!({"subject_id":subject,"status":mode});
                match mode {
                    "verified" => item["verified_email"] = json!(EMAIL),
                    "credential_rejected" | "account_disabled" => {
                        return (StatusCode::FORBIDDEN, Json(json!({"error":{"code":mode}})));
                    }
                    "outage" => {
                        return (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(
                                json!({"error":{"code":"dependency_unavailable","message":EMAIL}}),
                            ),
                        );
                    }
                    "timeout" => tokio::time::sleep(Duration::from_secs(5)).await,
                    "missing" => return (StatusCode::OK, Json(json!({"items":[]}))),
                    "revoke" => {
                        moderation::remove_admin_seat(
                            &mut pool.acquire().await.unwrap(),
                            "test",
                            PrincipalId::from_uuid(admin),
                            None,
                        )
                        .await
                        .unwrap();
                        item["status"] = json!("verified");
                        item["verified_email"] = json!(EMAIL);
                    }
                    _ => {}
                }
                (StatusCode::OK, Json(json!({"items":[item]})))
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, peer).await });
    let client = IdentityClient::with_timeout(socket.clone(), owner, Duration::from_millis(500))
        .with_codec(RpcCodec::Json);
    let store = Vink::new(PgStore::new(pool.clone()));
    let app = router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(StaffEntrance::new(STAFF_ORIGIN, client, false)))
        .with_directory(Arc::new(StaffTestDirectory(store))),
    );
    let product = format!("{PRODUCT}/{work}");
    let (status, detail) = report_call(&app, "GET", &product, moderator, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(detail.get("staff").is_none());
    assert!(!detail.to_string().contains("email"));
    post_action(
        &app,
        &format!("{product}/resolve"),
        moderator,
        outcome(1, "escalated", None),
    )
    .await;
    let paths = [
        MEMBERS.to_owned(),
        format!("{MEMBERS}/{REPORTER}"),
        format!("{FEEDBACK}/{note}"),
        format!("{ESCALATED}/{work}"),
    ];
    for path in &paths {
        for actor in [None, Some(moderator), Some(OWNER)] {
            let (status, _, body) = call(&app, "GET", path, actor, None, None).await;
            assert_eq!(
                status,
                if actor.is_none() {
                    StatusCode::UNAUTHORIZED
                } else {
                    StatusCode::FORBIDDEN
                }
            );
            assert!(!body.contains("email") && !body.contains(EMAIL));
        }
    }
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    for (condition, expected) in [
        ("verified", "verified"),
        ("absent", "absent"),
        ("deleted", "deleted"),
        ("missing", "unavailable"),
        ("outage", "unavailable"),
        ("timeout", "unavailable"),
    ] {
        mode.send_replace(condition);
        for (index, path) in paths.iter().enumerate() {
            let before = calls.load(Ordering::Relaxed);
            let (log, subscriber) = test_trace();
            let (status, cache, body) = call(&app, "GET", path, Some(admin), None, None)
                .with_subscriber(subscriber)
                .await;
            assert_eq!(status, StatusCode::OK, "{path} {condition}");
            assert_eq!(cache.as_deref(), Some("no-store"));
            assert_eq!(calls.load(Ordering::Relaxed), before + 1);
            let logs = String::from_utf8(log.lock().unwrap().clone()).unwrap();
            assert!(!logs.contains(EMAIL) && !logs.contains(&format!("staff-{admin}")));
            if condition == "outage" {
                assert!(logs.contains("staff member email batch unavailable"));
            }
            let payload = json(&body);
            let row = match index {
                0 => payload["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|m| m["principal_id"] == REPORTER.to_string())
                    .unwrap(),
                1 => &payload,
                _ => &payload["staff"],
            };
            let (state, email) = if index < 2 {
                ("email_status", "verified_email")
            } else {
                ("reporter_email_status", "reporter_email")
            };
            assert_eq!(row[state], expected, "{path} {condition}");
            assert_eq!(
                row[email].as_str(),
                (expected == "verified").then_some(EMAIL)
            );
            if index >= 2 {
                assert!(!row["reporter"].to_string().contains("email"));
            }
        }
    }
    let (_, audit) = report_call(
        &app,
        "GET",
        "/api/v1/staff/system/audit?target_type=report",
        admin,
        None,
    )
    .await;
    assert!(!audit["items"].as_array().unwrap().is_empty());
    assert!(!audit.to_string().contains(EMAIL));

    let writer = member(&pool).await;
    let comment = approved_comment(&app, &pool, sample_work(), writer, moderator).await;
    let comment_report = report(
        &app,
        REPORTER,
        content("email-comment-1463", "content_comment", comment.as_uuid()),
    )
    .await;
    for (id, key) in [(OWNER, author_subject), (writer, writer_subject)] {
        sqlx::query("INSERT INTO principal_bindings (principal_id,authority,subject_id) VALUES ($1,'vink-identity',$2)")
            .bind(id).bind(key.to_string()).execute(&pool).await.unwrap();
    }
    let before = calls.load(Ordering::Relaxed);
    for path in [PRODUCT.to_owned(), format!("{PRODUCT}/{comment_report}")] {
        let (status, data) = report_call(&app, "GET", &path, moderator, None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!data.to_string().contains("email") && !data.to_string().contains("example.test"));
        assert!(data.get("supports_status_filter").is_none() && data.get("staff").is_none());
    }
    post_action(
        &app,
        &format!("{PRODUCT}/{comment_report}/resolve"),
        moderator,
        outcome(1, "escalated", None),
    )
    .await;
    for path in [ESCALATED.to_owned(), format!("{ESCALATED}?status=open")] {
        let (status, data) = report_call(&app, "GET", &path, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(data["items"].as_array().unwrap().len(), 2);
        assert!(!data.to_string().contains("email") && !data.to_string().contains("example.test"));
    }
    assert_eq!(calls.load(Ordering::Relaxed), before);
    for (id, condition) in [
        (work, "authors-verified"),
        (comment_report, "authors-verified"),
        (comment_report, "authors-absent"),
        (comment_report, "authors-outage"),
    ] {
        mode.send_replace(condition);
        let before = calls.load(Ordering::Relaxed);
        let (log, subscriber) = test_trace();
        let (status, data) = report_call(&app, "GET", &format!("{ESCALATED}/{id}"), admin, None)
            .with_subscriber(subscriber)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(calls.load(Ordering::Relaxed), before + 1);
        let logs = String::from_utf8(log.lock().unwrap().clone()).unwrap();
        assert!(
            ![EMAIL, AUTHOR, WRITER]
                .iter()
                .any(|address| logs.contains(address))
        );
        let staff = &data["staff"];
        let outage = condition == "authors-outage";
        assert!(data["target"]["work_author"]["display_name"].is_string());
        assert_eq!(
            staff["work_author_email"]["address"].as_str(),
            (!outage).then_some(AUTHOR)
        );
        assert_eq!(
            staff["work_author_email"]["status"],
            if outage { "unavailable" } else { "verified" }
        );
        if id == work {
            assert!(staff.get("comment_author_email").is_none());
        } else {
            assert!(data["target"]["comment_author"]["display_name"].is_string());
            let email = &staff["comment_author_email"];
            assert_eq!(email["is_bot"], false);
            assert_eq!(
                email["address"].as_str(),
                (condition == "authors-verified").then_some(WRITER)
            );
            assert_eq!(
                email["status"],
                match condition {
                    "authors-verified" => "verified",
                    "authors-absent" => "absent",
                    _ => "unavailable",
                }
            );
        }
    }
    for (condition, expected) in [
        ("credential_rejected", StatusCode::UNAUTHORIZED),
        ("account_disabled", StatusCode::FORBIDDEN),
        ("revoke", StatusCode::FORBIDDEN),
    ] {
        mode.send_replace(condition);
        let (status, _, body) = call(&app, "GET", &paths[1], Some(admin), None, None).await;
        assert_eq!(status, expected, "{condition}");
        assert!(!body.contains(EMAIL));
    }
    server.abort();
    std::fs::remove_file(socket).unwrap();
}

async fn publish_titled_work(
    vink: &Vink<PgStore>,
    pool: &PgPool,
    owner: Uuid,
    title: &str,
    suffix: &str,
) -> (WorkId, vink_app::domain::ids::RevisionId) {
    let actor = Some(PrincipalId::from_uuid(owner));
    let draft = crate::create_test_draft(vink, actor).await.unwrap();
    let work = draft.work_id;
    let rev = publish_next_revision(vink, pool, actor, work, 1, title, suffix).await;
    (work, rev)
}

async fn publish_next_revision(
    vink: &Vink<PgStore>,
    pool: &PgPool,
    owner: Option<PrincipalId>,
    work: WorkId,
    expected_draft_version: i64,
    title: &str,
    suffix: &str,
) -> vink_app::domain::ids::RevisionId {
    let saved = vink
        .save_draft(
            owner,
            save(
                work,
                expected_draft_version,
                title,
                doc(&[&["Nội dung kiểm chứng"]]),
            ),
        )
        .await
        .unwrap();
    let rev = vink
        .capture_snapshot(
            owner,
            work,
            &format!("cap-1460-{suffix}"),
            saved.version.get(),
            1,
        )
        .await
        .unwrap()
        .revision_id;
    let expected_pub_gen: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT generation FROM work_publications WHERE work_id = $1), 1)",
    )
    .bind(work.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap();
    vink.request_public(
        owner,
        work,
        &format!("pub-1460-{suffix}"),
        rev,
        expected_pub_gen,
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE work_evaluation_jobs SET scenario='approve' WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .execute(pool)
    .await
    .unwrap();
    assert!(
        EvaluationWorker::run_once(pool, "reports-1460-test")
            .await
            .unwrap()
    );
    rev
}

#[allow(clippy::too_many_arguments)]
async fn insert_escalated_report(
    pool: &PgPool,
    reporter: Uuid,
    moderator: Uuid,
    grant: Uuid,
    kind: &str,
    work_id: Uuid,
    revision_id: Option<Uuid>,
    comment_id: Option<Uuid>,
    observed_version: i64,
    reason: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO user_reports
            (id, reporter_id, kind, work_id, revision_id, comment_id, observed_version,
             reason, details, status, version, escalated_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'Chi tiết báo cáo 1460','escalated',2,clock_timestamp())",
    )
    .bind(id)
    .bind(reporter)
    .bind(kind)
    .bind(work_id)
    .bind(revision_id)
    .bind(comment_id)
    .bind(observed_version)
    .bind(reason)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_report_events
            (report_id, version, disposition, actor_id, moderator_grant_id, reason)
         VALUES ($1,2,'escalated',$2,$3,'Chuyển lên Admin')",
    )
    .bind(id)
    .bind(moderator)
    .bind(grant)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn approved_comment_with_body(
    app: &Router,
    pool: &PgPool,
    work: WorkId,
    author: Uuid,
    moderator: Uuid,
    body: &str,
) -> CommentId {
    let submitted = Vink::new(PgStore::new(pool.clone()))
        .submit_comment(
            Some(PrincipalId::from_uuid(author)),
            SubmitComment {
                work_id: work,
                target: None,
                body_format: Default::default(),
                body: body.into(),
                command_key: Uuid::now_v7().simple().to_string(),
            },
        )
        .await
        .unwrap();
    let id = submitted.comment_id;
    post_action(
        app,
        &format!("/api/v1/moderation/comments/{id}/decisions"),
        moderator,
        json!({"expected_version":1, "action":"approve"}),
    )
    .await;
    id
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_staff_work_target_states_titles_and_mod15_suppression(pool: PgPool) {
    use prost::Message;
    use vink_app::application::moderation::WorkCorrection;
    use vink_app::domain::moderation::{AdminVerdict, DecisionReason, DecisionVersion};
    use vink_app::http::proto::vink::staff::reports::v1 as staff_reports;
    use vink_app::persistence::moderation::history;

    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let owner_a = member(&pool).await;
    let owner_b = member(&pool).await;
    let owner_c = member(&pool).await;
    let owner_priv = member(&pool).await;
    let owner_del = member(&pool).await;
    let owner_retired = member(&pool).await;
    let owner_untitled = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;

    // 1. Product lane stays clean (AC-09); Staff shows reported_revision_public (AC-04 #1).
    let (work_a, _) = publish_titled_work(&vink, &pool, owner_a, "Mùa mưa trên phố cũ", "a1").await;
    let prod_rep = report(
        &app,
        REPORTER,
        content("prod-clean-1460", "content_work", work_a.as_uuid()),
    )
    .await;
    let (status, prod_detail) = report_call(
        &app,
        "GET",
        &format!("{PRODUCT}/{prod_rep}"),
        moderator,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prod_detail}");
    assert_eq!(prod_detail["report_id"], prod_rep.to_string());
    assert!(prod_detail.get("target").is_none());
    let (status, prod_page) = report_call(&app, "GET", PRODUCT, moderator, None).await;
    assert_eq!(status, StatusCode::OK, "{prod_page}");
    assert_eq!(prod_page["items"][0]["report_id"], prod_rep.to_string());
    assert!(prod_page["items"][0].get("target").is_none());
    post_action(
        &app,
        &format!("{PRODUCT}/{prod_rep}/resolve"),
        moderator,
        outcome(1, "escalated", None),
    )
    .await;

    let (_, queue) = report_call(&app, "GET", ESCALATED, admin, None).await;
    let row = queue["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["report_id"] == prod_rep.to_string())
        .unwrap();
    assert_eq!(row["target"]["work_title"], "Mùa mưa trên phố cũ");
    assert_eq!(row["target"]["work_title_matches_reported_revision"], true);
    assert_eq!(
        row["target"]["work_author"]["principal_id"],
        owner_a.to_string()
    );
    assert_eq!(row["target"]["work_state"], "reported_revision_public");
    assert_eq!(
        row["target"]["work_public_path"],
        format!("/w/{}/mua-mua-tren-pho-cu", work_a.as_uuid())
    );
    // Protobuf carries the exact same target projection.
    let (st, _, pb_bytes) = send_raw_request(
        &app,
        "GET",
        &format!("{ESCALATED}/{prod_rep}"),
        Some(admin),
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let pb_detail = staff_reports::ReportDetail::decode(pb_bytes.as_slice()).unwrap();
    assert!(pb_detail.staff.unwrap().new_revision_published_at.is_none());
    let pb_target = pb_detail.report.unwrap().target.unwrap();
    assert_eq!(
        pb_target.work_state(),
        staff_reports::WorkTargetState::ReportedRevisionPublic
    );
    assert_eq!(pb_target.work_title.as_deref(), Some("Mùa mưa trên phố cũ"));

    // Publishing rev A2 changes state to newer_revision_public and flips title match flag.
    let rev_a2 = publish_next_revision(
        &vink,
        &pool,
        Some(PrincipalId::from_uuid(owner_a)),
        work_a,
        2,
        "Mùa nắng trên phố mới",
        "a2",
    )
    .await;
    let (_, detail) =
        report_call(&app, "GET", &format!("{ESCALATED}/{prod_rep}"), admin, None).await;
    assert_eq!(detail["target"]["work_state"], "newer_revision_public");
    assert_eq!(detail["target"]["work_title"], "Mùa nắng trên phố mới");
    let published: time::OffsetDateTime = sqlx::query_scalar(
        "SELECT published_at FROM publications WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_a.as_uuid())
    .bind(rev_a2.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        detail["staff"]["new_revision_published_at"],
        published
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    );
    assert_eq!(
        detail["target"]["work_title_matches_reported_revision"],
        false
    );
    assert_eq!(
        detail["target"]["work_public_path"],
        format!("/w/{}/mua-nang-tren-pho-moi", work_a.as_uuid())
    );

    // Unpublishing A2 (while A1 was never withdrawn) yields not_public with no public path.
    let a2_ver: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_a.as_uuid())
    .bind(rev_a2.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    post_action(
        &app,
        &format!("/api/v1/moderation/works/{}/unpublish", work_a.as_uuid()),
        moderator,
        json!({"expected_revision_id": rev_a2.to_string(), "expected_decision_version": a2_ver, "reason": "Hậu kiểm bản mới"}),
    )
    .await;
    let (_, detail) =
        report_call(&app, "GET", &format!("{ESCALATED}/{prod_rep}"), admin, None).await;
    assert_eq!(detail["target"]["work_state"], "not_public");
    assert!(detail["staff"].get("new_revision_published_at").is_none());
    assert!(detail["target"].get("work_public_path").is_none());

    // 2. Withdrawing reported revision then publishing a newer revision STILL reports
    // `reported_revision_withdrawn` (AC-04 #2).
    let (work_b, rev_b1) = publish_titled_work(&vink, &pool, owner_b, "Bản B một", "b1").await;
    let b1_ver: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_b.as_uuid())
    .bind(rev_b1.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    let rep_b = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_b.as_uuid(),
        Some(rev_b1.as_uuid()),
        None,
        b1_ver,
        "spam",
    )
    .await;
    post_action(
        &app,
        &format!("/api/v1/moderation/works/{}/unpublish", work_b.as_uuid()),
        moderator,
        json!({"expected_revision_id": rev_b1.to_string(), "expected_decision_version": b1_ver, "reason": "Thu hồi bản B1"}),
    )
    .await;
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{rep_b}"), admin, None).await;
    assert_eq!(
        detail["target"]["work_state"],
        "reported_revision_withdrawn"
    );
    assert!(detail["target"].get("work_public_path").is_none());
    publish_next_revision(
        &vink,
        &pool,
        Some(PrincipalId::from_uuid(owner_b)),
        work_b,
        2,
        "Bản B hai",
        "b2",
    )
    .await;
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{rep_b}"), admin, None).await;
    assert_eq!(
        detail["target"]["work_state"],
        "reported_revision_withdrawn"
    );
    assert_eq!(detail["target"]["work_title"], "Bản B hai");
    assert_eq!(
        detail["target"]["work_title_matches_reported_revision"],
        false
    );
    assert_eq!(
        detail["target"]["work_public_path"],
        format!("/w/{}/ban-b-hai", work_b.as_uuid())
    );

    // A successful appeal undoes B1's withdrawal without replacing the newer public B2.
    let filed = post_action(
        &app,
        &format!("/api/v1/works/{work_b}/revisions/{rev_b1}/appeals"),
        owner_b,
        json!({"expected_decision_version": b1_ver + 1}),
    )
    .await;
    let appeal = filed["appeal"]["id"].as_str().unwrap();
    let reversed = post_action(
        &app,
        &format!("/api/v1/staff/moderation/appeals/{appeal}/conclude"),
        admin,
        json!({"expected_decision_version": b1_ver + 1, "verdict":"reverse", "reason":"Đã kiểm tra lại bản B một"}),
    )
    .await;
    assert_eq!(reversed["state"], "reversed");
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{rep_b}"), admin, None).await;
    assert_eq!(detail["target"]["work_state"], "newer_revision_public");
    assert_eq!(detail["target"]["work_title"], "Bản B hai");
    assert_eq!(
        detail["target"]["work_title_matches_reported_revision"],
        false
    );

    // A correction on the now historical B1 is not a new withdrawal of a public pointer.
    post_action(
        &app,
        &format!("/api/v1/staff/moderation/works/{work_b}/revisions/{rev_b1}/corrections"),
        admin,
        json!({"expected_decision_version": b1_ver + 2, "verdict":"rejected", "reason":"Sửa quyết định của bản cũ"}),
    )
    .await;
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{rep_b}"), admin, None).await;
    assert_eq!(detail["target"]["work_state"], "newer_revision_public");
    assert_eq!(detail["target"]["work_title"], "Bản B hai");

    // 3. Proactive correction withdrawing the reported revision yields `reported_revision_withdrawn`.
    let (work_c, rev_c1) = publish_titled_work(&vink, &pool, owner_c, "Bản C sửa sai", "c1").await;
    let c1_ver: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_c.as_uuid())
    .bind(rev_c1.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    let rep_c = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_c.as_uuid(),
        Some(rev_c1.as_uuid()),
        None,
        c1_ver,
        "policy_violation",
    )
    .await;
    history::correct_work(
        &pool,
        PrincipalId::from_uuid(admin),
        WorkCorrection {
            work: work_c,
            revision: rev_c1,
            expected: DecisionVersion::new(c1_ver).unwrap(),
            verdict: AdminVerdict::Reject,
            reason: DecisionReason::parse("Sửa sai rút bản C1").unwrap(),
        },
        time::OffsetDateTime::now_utc() + time::Duration::minutes(5),
    )
    .await
    .unwrap();
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{rep_c}"), admin, None).await;
    assert_eq!(
        detail["target"]["work_state"],
        "reported_revision_withdrawn"
    );
    assert!(detail["target"].get("work_public_path").is_none());

    assert_eq!(detail["target"]["work_title"], "Bản C sửa sai");
    assert_eq!(
        detail["target"]["work_title_matches_reported_revision"],
        true
    );

    // 4. Legacy untitled (whitespace-only) revision omits work_title and uses bare /w/{id} (AC-03).
    let work_untitled = Uuid::now_v7();
    let rev_untitled = Uuid::now_v7();
    let doc_json = json!({"format": "markdown", "source": "Nội dung"});
    sqlx::query("INSERT INTO works (id, owner_id) VALUES ($1, $2)")
        .bind(work_untitled)
        .bind(owner_untitled)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ($1, $2, '   ', $3, repeat('a', 64), $4)",
    )
    .bind(rev_untitled)
    .bind(work_untitled)
    .bind(&doc_json)
    .bind(owner_untitled)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO work_publications (work_id, audience, lifecycle, generation, intent_revision_id,
                                        intent_generation, pointer_revision_id, pointer_intent_generation,
                                        ever_public, public_epoch, policy_version, updated_at)
         VALUES ($1,'public','active',2,$2,2,$2,2,ARRAY[$2],1,1,now())",
    )
    .bind(work_untitled)
    .bind(rev_untitled)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO work_revision_moderation (work_id, revision_id, decision_version, moderation, provenance_kind)
         VALUES ($1,$2,2,'approved','legacy_bootstrap')",
    )
    .bind(work_untitled)
    .bind(rev_untitled)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at)
         VALUES ($1,$2,2,now())",
    )
    .bind(work_untitled)
    .bind(rev_untitled)
    .execute(&pool)
    .await
    .unwrap();
    let rep_untitled = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_untitled,
        Some(rev_untitled),
        None,
        2,
        "other",
    )
    .await;
    let (_, detail) = report_call(
        &app,
        "GET",
        &format!("{ESCALATED}/{rep_untitled}"),
        admin,
        None,
    )
    .await;
    assert!(detail["target"].get("work_title").is_none());
    assert!(
        detail["target"]
            .get("work_title_matches_reported_revision")
            .is_none()
    );
    assert_eq!(
        detail["target"]["work_author"]["principal_id"],
        owner_untitled.to_string()
    );
    assert_eq!(
        detail["target"]["work_public_path"],
        format!("/w/{work_untitled}")
    );

    // 5. MOD-15 suppression: set_private, author delete, account delete (AC-06).
    let (work_priv, rev_priv) =
        publish_titled_work(&vink, &pool, owner_priv, "Bài sắp riêng tư", "priv").await;
    let rep_priv = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_priv.as_uuid(),
        Some(rev_priv.as_uuid()),
        None,
        2,
        "spam",
    )
    .await;
    vink.set_private(
        Some(PrincipalId::from_uuid(owner_priv)),
        work_priv,
        "priv-1460",
        2,
    )
    .await
    .unwrap();

    let (work_del, rev_del) =
        publish_titled_work(&vink, &pool, owner_del, "Bài sắp xóa", "del").await;
    let rep_del = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_del.as_uuid(),
        Some(rev_del.as_uuid()),
        None,
        2,
        "spam",
    )
    .await;
    vink.delete_work(
        Some(PrincipalId::from_uuid(owner_del)),
        work_del,
        "del-1460",
        2,
    )
    .await
    .unwrap();

    let (work_ret, rev_ret) = publish_titled_work(
        &vink,
        &pool,
        owner_retired,
        "Bài chủ đã xóa tài khoản",
        "ret",
    )
    .await;
    let rep_ret = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_ret.as_uuid(),
        Some(rev_ret.as_uuid()),
        None,
        2,
        "spam",
    )
    .await;
    sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('fixture', $1::uuid::text, $1)",
    )
    .bind(owner_retired)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES (gen_random_uuid(), gen_random_uuid(), now(), $1)",
    )
    .bind(owner_retired)
    .execute(&pool)
    .await
    .unwrap();

    let (status, masked_page) = report_call(&app, "GET", ESCALATED, admin, None).await;
    assert_eq!(status, StatusCode::OK);
    for rep in [rep_priv, rep_del, rep_ret] {
        let (_, detail) =
            report_call(&app, "GET", &format!("{ESCALATED}/{rep}"), admin, None).await;
        let target = &detail["target"];
        let row = masked_page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["report_id"] == rep.to_string())
            .unwrap();
        assert_eq!(row["target"], *target, "{rep}");
        assert_eq!(*target, json!({"work_state":"not_public"}), "{rep}");
        for field in [
            "work_author_email",
            "comment_author_email",
            "new_revision_published_at",
        ] {
            assert!(detail["staff"].get(field).is_none(), "{rep}: {field}");
        }
    }

    // A stale public projection must not override an explicit private decision.
    sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at)
         VALUES ($1,$2,2,now())",
    )
    .bind(work_priv.as_uuid())
    .bind(rev_priv.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    let (status, page) = report_call(&app, "GET", ESCALATED, admin, None).await;
    assert_eq!(status, StatusCode::OK);
    let row = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["report_id"] == rep_priv.to_string())
        .unwrap();
    assert_eq!(row["target"], json!({"work_state":"not_public"}));
    let (status, detail) =
        report_call(&app, "GET", &format!("{ESCALATED}/{rep_priv}"), admin, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["target"], row["target"]);
    assert!(detail["staff"].get("work_author_email").is_none());
    assert!(detail["staff"].get("new_revision_published_at").is_none());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_staff_comment_target_states_and_body_never_leaks(pool: PgPool) {
    const CANARY: &str = "COMMENT_BODY_CANARY_1460";

    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let work_owner = member(&pool).await;
    let commenter = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;

    let (work, _) = publish_titled_work(&vink, &pool, work_owner, "Một ngày tháng Ba", "cm").await;

    let c_pub = approved_comment_with_body(&app, &pool, work, commenter, moderator, CANARY).await;
    let c_hide = approved_comment_with_body(&app, &pool, work, commenter, moderator, CANARY).await;
    let c_mod = approved_comment_with_body(&app, &pool, work, commenter, moderator, CANARY).await;
    let c_auth = approved_comment_with_body(&app, &pool, work, commenter, moderator, CANARY).await;
    let c_pend = approved_comment_with_body(&app, &pool, work, commenter, moderator, CANARY).await;

    let report_comment = |comment: CommentId| {
        insert_escalated_report(
            &pool,
            REPORTER,
            moderator,
            grant,
            "content_comment",
            work.as_uuid(),
            None,
            Some(comment.as_uuid()),
            2,
            "harassment",
        )
    };
    let r_pub = report_comment(c_pub).await;
    let r_hide = report_comment(c_hide).await;
    let r_mod = report_comment(c_mod).await;
    let r_auth = report_comment(c_auth).await;
    let r_pend = report_comment(c_pend).await;

    post_action(
        &app,
        &format!("/api/v1/moderation/comments/{c_hide}/hide"),
        moderator,
        json!({"expected_version": 2, "reason": "Ẩn hậu kiểm thử"}),
    )
    .await;
    post_action(
        &app,
        &format!("/api/v1/moderation/comments/{c_mod}/decisions"),
        moderator,
        json!({"expected_version": 2, "action": "remove", "reason": "Gỡ kiểm duyệt thử"}),
    )
    .await;
    vink.remove_own_comment(Some(PrincipalId::from_uuid(commenter)), work, c_auth)
        .await
        .unwrap();
    sqlx::query("UPDATE comments SET review = 'pending', moderation_version = 3 WHERE id = $1")
        .bind(c_pend.as_uuid())
        .execute(&pool)
        .await
        .unwrap();

    let (_, queue) = report_call(&app, "GET", ESCALATED, admin, None).await;
    assert_eq!(queue["items"].as_array().unwrap().len(), 5);
    assert!(!queue.to_string().contains(CANARY));

    for (rep, expected_state) in [
        (r_pub, "public"),
        (r_hide, "hidden"),
        (r_mod, "removed_by_moderation"),
        (r_auth, "removed_by_author"),
        (r_pend, "pending_review"),
    ] {
        let (_, detail) =
            report_call(&app, "GET", &format!("{ESCALATED}/{rep}"), admin, None).await;
        let row = queue["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["report_id"] == rep.to_string())
            .unwrap();
        assert_eq!(row["target"], detail["target"], "{expected_state}");
        assert!(!detail.to_string().contains(CANARY), "{expected_state}");
        assert_eq!(detail["target"]["comment_state"], expected_state);
        assert_eq!(detail["target"]["work_title"], "Một ngày tháng Ba");
        assert_eq!(
            detail["target"]["work_author"]["principal_id"],
            work_owner.to_string()
        );
        assert_eq!(
            detail["target"]["comment_author"]["principal_id"],
            commenter.to_string()
        );
    }

    // Setting the parent work private hides work_title, both authors and work_public_path (AC-06).
    vink.set_private(
        Some(PrincipalId::from_uuid(work_owner)),
        work,
        "cm-priv-1460",
        2,
    )
    .await
    .unwrap();
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{r_pub}"), admin, None).await;
    assert_eq!(detail["target"], json!({"comment_state":"public"}));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_staff_queue_query_count_is_constant_for_1_and_25_rows(pool: PgPool) {
    use tracing::instrument::WithSubscriber;

    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;

    for i in 0..25 {
        let author = member(&pool).await;
        let reporter = member(&pool).await;
        let (work, rev) = publish_titled_work(
            &vink,
            &pool,
            author,
            &format!("Tác phẩm số {i}"),
            &format!("q-{i}"),
        )
        .await;
        insert_escalated_report(
            &pool,
            reporter,
            moderator,
            grant,
            "content_work",
            work.as_uuid(),
            Some(rev.as_uuid()),
            None,
            2,
            "spam",
        )
        .await;
    }

    // Warm up caches/connections before counting.
    let (st, _) = report_call(
        &app,
        "GET",
        &format!("{ESCALATED}?status=open&limit=1"),
        admin,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (log_1, sub_1) = test_trace();
    let (st_1, page_1) = report_call(
        &app,
        "GET",
        &format!("{ESCALATED}?status=open&limit=1"),
        admin,
        None,
    )
    .with_subscriber(sub_1)
    .await;
    assert_eq!(st_1, StatusCode::OK);
    assert_eq!(page_1["items"].as_array().unwrap().len(), 1);
    let count_1 = String::from_utf8(log_1.lock().unwrap().clone())
        .unwrap()
        .matches("sqlx::query:")
        .count();

    let (log_25, sub_25) = test_trace();
    let (st_25, page_25) = report_call(
        &app,
        "GET",
        &format!("{ESCALATED}?status=open&limit=25"),
        admin,
        None,
    )
    .with_subscriber(sub_25)
    .await;
    assert_eq!(st_25, StatusCode::OK);
    assert_eq!(page_25["items"].as_array().unwrap().len(), 25);
    let count_25 = String::from_utf8(log_25.lock().unwrap().clone())
        .unwrap()
        .matches("sqlx::query:")
        .count();

    eprintln!("Staff reports SQL queries: limit=1 {count_1}, limit=25 {count_25}");
    assert!(count_1 > 0, "expected sqlx::query tracing events");
    assert_eq!(
        count_25, count_1,
        "query count grew with page size: limit=1 ran {count_1}, limit=25 ran {count_25}"
    );
}

async fn report_snapshot(pool: &PgPool, report: Uuid) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object('report', to_jsonb(r), 'events',
                 (SELECT jsonb_agg(e ORDER BY e.version) FROM user_report_events e WHERE e.report_id=r.id))
         FROM user_reports r WHERE r.id=$1",
    ).bind(report).fetch_one(pool).await.unwrap()
}

async fn assert_resolution_refused(
    pool: &PgPool,
    app: &Router,
    lane: &str,
    id: Uuid,
    actor: Uuid,
    payload: Value,
    expected: (StatusCode, Option<&str>),
) {
    let before = report_snapshot(pool, id).await;
    let (status, body) = report_call(
        app,
        "POST",
        &format!("{lane}/{id}/resolve"),
        actor,
        Some(payload),
    )
    .await;
    assert_eq!(status, expected.0, "{body}");
    if let Some(code) = expected.1 {
        assert_eq!(body["error"]["code"], code);
    }
    assert_eq!(report_snapshot(pool, id).await, before);
}

const INELIGIBLE: (StatusCode, Option<&str>) = (
    StatusCode::CONFLICT,
    Some("report_content_changed_ineligible"),
);
const MISMATCH: (StatusCode, Option<&str>) =
    (StatusCode::CONFLICT, Some("report_decision_mismatch"));

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_correction_withdrawal_counts_for_actioned_and_rejects_other_decisions(
    pool: PgPool,
) {
    use vink_app::application::moderation::WorkCorrection;
    use vink_app::domain::moderation::{AdminVerdict, DecisionReason, DecisionVersion};
    use vink_app::persistence::moderation::history;

    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let owner_a = member(&pool).await;
    let owner_b = member(&pool).await;
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;

    // AC-02: Admin proactive correction rejecting & withdrawing the reported public revision counts as `actioned`.
    let (work_a, rev_a1) =
        publish_titled_work(&vink, &pool, owner_a, "Bài sửa sai A", "corr-a1").await;
    let ver_a1: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_a.as_uuid())
    .bind(rev_a1.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    let rep_a = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_a.as_uuid(),
        Some(rev_a1.as_uuid()),
        None,
        ver_a1,
        "policy_violation",
    )
    .await;

    // Before withdrawal, Staff resolution_options only permits `dismissed`.
    let (_, detail_before) =
        report_call(&app, "GET", &format!("{ESCALATED}/{rep_a}"), admin, None).await;
    assert_eq!(
        detail_before["staff"]["resolution_options"]["allowed_dispositions"],
        json!(["dismissed"])
    );
    assert_eq!(
        detail_before["staff"]["resolution_options"]["eligible_decisions"],
        json!([])
    );

    let (corr_ver, _) = history::correct_work(
        &pool,
        PrincipalId::from_uuid(admin),
        WorkCorrection {
            work: work_a,
            revision: rev_a1,
            expected: DecisionVersion::new(ver_a1).unwrap(),
            verdict: AdminVerdict::Reject,
            reason: DecisionReason::parse("Sửa sai rút bản công khai bị báo cáo").unwrap(),
        },
        time::OffsetDateTime::now_utc() + time::Duration::minutes(5),
    )
    .await
    .unwrap();

    // Staff detail advertises `actioned` with the correction decision (CHOICE-01a).
    let (_, detail_after) =
        report_call(&app, "GET", &format!("{ESCALATED}/{rep_a}"), admin, None).await;
    assert_eq!(
        detail_after["staff"]["resolution_options"]["allowed_dispositions"],
        json!(["actioned", "dismissed"])
    );
    let candidates = detail_after["staff"]["resolution_options"]["eligible_decisions"]
        .as_array()
        .unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["decision_version"], corr_ver.get());
    assert_eq!(candidates[0]["action"], "correction");
    assert_eq!(candidates[0]["actor_role"], "admin");

    // AC-03: decision older than or equal to observed_version is rejected without mutating report.
    for old in [ver_a1 - 1, ver_a1] {
        assert_resolution_refused(
            &pool,
            &app,
            ESCALATED,
            rep_a,
            admin,
            outcome(2, "actioned", Some(old)),
            MISMATCH,
        )
        .await;
    }
    assert_resolution_refused(
        &pool,
        &app,
        ESCALATED,
        rep_a,
        admin,
        outcome(2, "content_changed", None),
        INELIGIBLE,
    )
    .await;

    // AC-02: closing with the withdrawing correction decision succeeds.
    let resolved = post_action(
        &app,
        &format!("{ESCALATED}/{rep_a}/resolve"),
        admin,
        outcome(2, "actioned", Some(corr_ver.get())),
    )
    .await;
    assert_eq!(resolved["status"], "actioned");
    assert_eq!(resolved["version"], 3);

    // AC-03: correction on a non-public historical revision or withdrawal of a different revision
    // does NOT qualify for `actioned` on the old reported revision.
    let (work_b, rev_b1) =
        publish_titled_work(&vink, &pool, owner_b, "Bài B bản một", "corr-b1").await;
    let ver_b1: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_b.as_uuid())
    .bind(rev_b1.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    let rep_b = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work_b.as_uuid(),
        Some(rev_b1.as_uuid()),
        None,
        ver_b1,
        "spam",
    )
    .await;
    let rev_b2 = publish_next_revision(
        &vink,
        &pool,
        Some(PrincipalId::from_uuid(owner_b)),
        work_b,
        2,
        "Bài B bản hai",
        "corr-b2",
    )
    .await;
    // Historical correction on rev_b1 (not currently public -> publicly_withdrawn = false).
    let (hist_ver, _) = history::correct_work(
        &pool,
        PrincipalId::from_uuid(admin),
        WorkCorrection {
            work: work_b,
            revision: rev_b1,
            expected: DecisionVersion::new(ver_b1).unwrap(),
            verdict: AdminVerdict::Reject,
            reason: DecisionReason::parse("Sửa quyết định bản lịch sử").unwrap(),
        },
        time::OffsetDateTime::now_utc() + time::Duration::minutes(5),
    )
    .await
    .unwrap();
    assert_resolution_refused(
        &pool,
        &app,
        ESCALATED,
        rep_b,
        admin,
        outcome(2, "actioned", Some(hist_ver.get())),
        MISMATCH,
    )
    .await;
    // An actual approving correction to a settled rejection does not withdraw anything.
    let (approval, _) = history::correct_work(
        &pool,
        PrincipalId::from_uuid(admin),
        WorkCorrection {
            work: work_b,
            revision: rev_b1,
            expected: hist_ver,
            verdict: AdminVerdict::Approve,
            reason: DecisionReason::parse("Duyệt lại bản lịch sử").unwrap(),
        },
        time::OffsetDateTime::now_utc() + time::Duration::minutes(5),
    )
    .await
    .unwrap();
    assert_resolution_refused(
        &pool,
        &app,
        ESCALATED,
        rep_b,
        admin,
        outcome(2, "actioned", Some(approval.get())),
        MISMATCH,
    )
    .await;

    // Withdrawal on rev_b2 (a different revision) does not qualify for report on rev_b1.
    let ver_b2: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work_b.as_uuid())
    .bind(rev_b2.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    let (b2_withdraw_ver, _) = history::correct_work(
        &pool,
        PrincipalId::from_uuid(admin),
        WorkCorrection {
            work: work_b,
            revision: rev_b2,
            expected: DecisionVersion::new(ver_b2).unwrap(),
            verdict: AdminVerdict::Reject,
            reason: DecisionReason::parse("Rút bản hai").unwrap(),
        },
        time::OffsetDateTime::now_utc() + time::Duration::minutes(5),
    )
    .await
    .unwrap();
    assert_resolution_refused(
        &pool,
        &app,
        ESCALATED,
        rep_b,
        admin,
        outcome(2, "actioned", Some(b2_withdraw_ver.get())),
        MISMATCH,
    )
    .await;

    // Even a withdrawal flag cannot turn evaluator/system provenance into a human decision.
    for (offset, source) in [(1, "ai_rejected"), (2, "policy_rereview")] {
        let version = approval.get() + offset;
        sqlx::query("INSERT INTO work_revision_decision_history
            (id, work_id, revision_id, decision_version, moderation, policy_version, provenance_kind, publicly_withdrawn)
            VALUES ($1,$2,$3,$4,'rejected',1,$5,true)")
            .bind(Uuid::now_v7()).bind(work_b.as_uuid()).bind(rev_b1.as_uuid())
            .bind(version).bind(source).execute(&pool).await.unwrap();
        assert_resolution_refused(
            &pool,
            &app,
            ESCALATED,
            rep_b,
            admin,
            outcome(2, "actioned", Some(version)),
            MISMATCH,
        )
        .await;
    }
    let (_, detail) = report_call(&app, "GET", &format!("{ESCALATED}/{rep_b}"), admin, None).await;
    assert_eq!(
        detail["staff"]["resolution_options"],
        json!({"allowed_dispositions":["content_changed","dismissed"],"eligible_decisions":[]})
    );
    assert!(!detail.to_string().contains("Nội dung kiểm chứng"));

    // Confirm report B remained untouched at version 2, status escalated.
    let (st, ver): (String, i64) =
        sqlx::query_as("SELECT status, version FROM user_reports WHERE id = $1")
            .bind(rep_b)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((st.as_str(), ver), ("escalated", 2));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_content_changed_admits_author_changes_and_refuses_still_actionable_targets(
    pool: PgPool,
) {
    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let owner_new = member(&pool).await;
    let owner_priv = member(&pool).await;
    let owner_del = member(&pool).await;
    let owner_pub = member(&pool).await;
    let commenter = member(&pool).await;
    let moderator = member(&pool).await;
    let outsider = member(&pool).await;
    let admin = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;

    const SECRET_BODY: &str = "CANARY_BODY_1461_MUST_NEVER_APPEAR";

    // 1. Author publishes newer revision -> Staff Admin closes with `content_changed` (AC-04).
    let (w_new, r_new1) =
        publish_titled_work(&vink, &pool, owner_new, "Bài đổi bản", "cc-new1").await;
    let rep_new = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        w_new.as_uuid(),
        Some(r_new1.as_uuid()),
        None,
        2,
        "spam",
    )
    .await;
    // AC-05: while reported revision is still public, `content_changed` is refused.
    assert_resolution_refused(
        &pool,
        &app,
        ESCALATED,
        rep_new,
        admin,
        outcome(2, "content_changed", None),
        INELIGIBLE,
    )
    .await;

    publish_next_revision(
        &vink,
        &pool,
        Some(PrincipalId::from_uuid(owner_new)),
        w_new,
        2,
        "Bài đổi bản v2",
        "cc-new2",
    )
    .await;
    let (_, detail_new) =
        report_call(&app, "GET", &format!("{ESCALATED}/{rep_new}"), admin, None).await;
    assert_eq!(
        detail_new["staff"]["resolution_options"]["allowed_dispositions"],
        json!(["content_changed", "dismissed"])
    );
    // AC-04: supplying related_decision_version with content_changed is rejected (422).
    assert!(!detail_new.to_string().contains("Nội dung kiểm chứng"));
    let mut too_long = outcome(2, "content_changed", None);
    too_long["reason"] = json!("ế".repeat(241));
    let mut blank = outcome(2, "content_changed", None);
    blank["reason"] = json!("   ");
    for invalid in [outcome(2, "content_changed", Some(3)), too_long, blank] {
        assert_resolution_refused(
            &pool,
            &app,
            ESCALATED,
            rep_new,
            admin,
            invalid,
            (StatusCode::UNPROCESSABLE_ENTITY, None),
        )
        .await;
    }
    let mut max_reason = outcome(2, "content_changed", None);
    max_reason["reason"] = json!("ế".repeat(240));
    let done_new = post_action(
        &app,
        &format!("{ESCALATED}/{rep_new}/resolve"),
        admin,
        max_reason,
    )
    .await;
    assert_eq!(done_new["status"], "content_changed");
    assert_eq!(done_new["version"], 3);
    let stored = report_snapshot(&pool, rep_new).await;
    assert_eq!(stored["events"][1]["reason"], "ế".repeat(240));
    assert_eq!(stored["events"][1]["related_decision_version"], Value::Null);

    // AC-08: Nhật ký filters by `report_content_changed`.
    let (_, audit) = report_call(
        &app,
        "GET",
        "/api/v1/staff/system/audit?action_kind=report_content_changed",
        admin,
        None,
    )
    .await;
    let audit_items = audit["items"].as_array().unwrap();
    assert_eq!(audit_items.len(), 1);
    assert_eq!(audit_items[0]["action_kind"], "report_content_changed");
    assert_eq!(audit_items[0]["result"], "content_changed");

    // 2. Author sets work private -> Product Moderator closes open report with `content_changed` (AC-04, AC-12).
    let (w_priv, _) =
        publish_titled_work(&vink, &pool, owner_priv, "Bài chuyển riêng tư", "cc-priv").await;
    let rep_priv = report(
        &app,
        REPORTER,
        content("cc-priv-rep", "content_work", w_priv.as_uuid()),
    )
    .await;
    assert_resolution_refused(
        &pool,
        &app,
        PRODUCT,
        rep_priv,
        moderator,
        outcome(1, "content_changed", None),
        INELIGIBLE,
    )
    .await;
    vink.set_private(
        Some(PrincipalId::from_uuid(owner_priv)),
        w_priv,
        "cc-set-priv",
        2,
    )
    .await
    .unwrap();
    // Outsider without Moderator appointment is refused (AC-12).
    assert_resolution_refused(
        &pool,
        &app,
        PRODUCT,
        rep_priv,
        outsider,
        outcome(1, "content_changed", None),
        (StatusCode::FORBIDDEN, None),
    )
    .await;
    // An appointed Moderator who reported the work must still recuse.
    appoint(&pool, REPORTER).await;
    assert_resolution_refused(
        &pool,
        &app,
        PRODUCT,
        rep_priv,
        REPORTER,
        outcome(1, "content_changed", None),
        (StatusCode::NOT_FOUND, None),
    )
    .await;
    let (status, private) = report_call(
        &app,
        "GET",
        &format!("{PRODUCT}/{rep_priv}"),
        moderator,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!private.to_string().contains("Nội dung kiểm chứng"));
    assert!(private.get("staff").is_none());
    use prost::Message;
    use vink_app::http::proto::reports_pb;
    let one = reports_pb::ResolveReportRequest {
        expected_version: Some(1),
        disposition: reports_pb::ReportDisposition::ContentChanged as i32,
        reason: Some("Ừ".into()),
        related_decision_version: None,
    };
    let (status, _, bytes) = send_raw_request(
        &app,
        "POST",
        &format!("{PRODUCT}/{rep_priv}/resolve"),
        Some(moderator),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        one.encode_to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let done_priv = reports_pb::ReportResolution::decode(bytes.as_slice()).unwrap();
    assert_eq!(done_priv.status, "content_changed");
    assert_eq!(done_priv.version, 2);
    assert_eq!(
        report_snapshot(&pool, rep_priv).await["events"][0]["moderator_grant_id"],
        grant.to_string()
    );

    // 3. The Moderator may still escalate an eligible report after deletion.
    let (w_del, _) = publish_titled_work(&vink, &pool, owner_del, "Bài đã xóa", "cc-del").await;
    let rep_del = report(
        &app,
        REPORTER,
        content("cc-deleted", "content_work", w_del.as_uuid()),
    )
    .await;
    vink.delete_work(
        Some(PrincipalId::from_uuid(owner_del)),
        w_del,
        "cc-del-work",
        2,
    )
    .await
    .unwrap();
    let escalated = post_action(
        &app,
        &format!("{PRODUCT}/{rep_del}/resolve"),
        moderator,
        outcome(1, "escalated", None),
    )
    .await;
    assert_eq!(escalated["status"], "escalated");
    // Product Moderator cannot close an already escalated report (AC-12).
    assert_resolution_refused(
        &pool,
        &app,
        PRODUCT,
        rep_del,
        moderator,
        outcome(2, "content_changed", None),
        (StatusCode::NOT_FOUND, None),
    )
    .await;
    let done_del = post_action(
        &app,
        &format!("{ESCALATED}/{rep_del}/resolve"),
        admin,
        outcome(2, "content_changed", None),
    )
    .await;
    assert_eq!(done_del["status"], "content_changed");

    // 4. Comments: author self-remove admits `content_changed` (AC-04, AC-11);
    // pending review or moderation hide refuses `content_changed` (AC-05).
    let (w_cm, _) = publish_titled_work(&vink, &pool, owner_pub, "Bài có nhận xét", "cc-cm").await;
    let c_auth =
        approved_comment_with_body(&app, &pool, w_cm, commenter, moderator, SECRET_BODY).await;
    let c_pend =
        approved_comment_with_body(&app, &pool, w_cm, commenter, moderator, SECRET_BODY).await;
    let c_hide =
        approved_comment_with_body(&app, &pool, w_cm, commenter, moderator, SECRET_BODY).await;
    let r_c_auth = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_comment",
        w_cm.as_uuid(),
        None,
        Some(c_auth.as_uuid()),
        2,
        "harassment",
    )
    .await;
    let r_c_pend = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_comment",
        w_cm.as_uuid(),
        None,
        Some(c_pend.as_uuid()),
        2,
        "harassment",
    )
    .await;
    let r_c_hide = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_comment",
        w_cm.as_uuid(),
        None,
        Some(c_hide.as_uuid()),
        2,
        "harassment",
    )
    .await;

    vink.remove_own_comment(Some(PrincipalId::from_uuid(commenter)), w_cm, c_auth)
        .await
        .unwrap();
    sqlx::query("UPDATE comments SET review = 'pending', moderation_version = 3 WHERE id = $1")
        .bind(c_pend.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    post_action(
        &app,
        &format!("/api/v1/moderation/comments/{c_hide}/hide"),
        moderator,
        json!({"expected_version": 2, "reason": "Ẩn nhận xét vi phạm"}),
    )
    .await;

    // Pending review refuses `content_changed` (AC-05).
    for id in [r_c_pend, r_c_hide] {
        assert_resolution_refused(
            &pool,
            &app,
            ESCALATED,
            id,
            admin,
            outcome(2, "content_changed", None),
            INELIGIBLE,
        )
        .await;
    }

    // Author-removed comment succeeds and leaks no comment body (AC-04, AC-11).
    let (_, c_detail) =
        report_call(&app, "GET", &format!("{ESCALATED}/{r_c_auth}"), admin, None).await;
    assert!(!c_detail.to_string().contains(SECRET_BODY));
    assert_eq!(
        c_detail["staff"]["resolution_options"]["allowed_dispositions"],
        json!(["content_changed", "dismissed"])
    );
    let c_done = post_action(
        &app,
        &format!("{ESCALATED}/{r_c_auth}/resolve"),
        admin,
        outcome(2, "content_changed", None),
    )
    .await;
    assert_eq!(c_done["status"], "content_changed");

    // 5. AC-07: Feedback lane refuses `content_changed`.
    for reason in ["privacy", "technical", "account"] {
        let fb_id = report(&app, REPORTER, feedback(&format!("cc-fb-{reason}"), reason)).await;
        assert_resolution_refused(
            &pool,
            &app,
            FEEDBACK,
            fb_id,
            admin,
            outcome(1, "content_changed", None),
            (StatusCode::UNPROCESSABLE_ENTITY, None),
        )
        .await;
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_content_changed_race_in_both_lock_orders(pool: PgPool) {
    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let owner = member(&pool).await;
    let writer = member(&pool).await;
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;
    for admin_first in [true, false] {
        for change in ["private", "republish", "remove", "hide"] {
            let (work, rev) = publish_titled_work(
                &vink,
                &pool,
                owner,
                "Tranh chấp",
                &format!("{change}-{admin_first}"),
            )
            .await;
            let comment = if matches!(change, "private" | "republish") {
                None
            } else {
                Some(approved_comment(&app, &pool, work, writer, moderator).await)
            };
            let id = insert_escalated_report(
                &pool,
                REPORTER,
                moderator,
                grant,
                if comment.is_some() {
                    "content_comment"
                } else {
                    "content_work"
                },
                work.as_uuid(),
                comment.is_none().then_some(rev.as_uuid()),
                comment.map(|c| c.as_uuid()),
                2,
                "spam",
            )
            .await;
            let before = report_snapshot(&pool, id).await;
            if change == "republish" {
                vink.set_private(
                    Some(PrincipalId::from_uuid(owner)),
                    work,
                    &format!("prepare-{id}"),
                    2,
                )
                .await
                .unwrap();
            }
            // Park the first real operation *after* its target fence. The second
            // must now wait for the first. No sleeps and no simulated pointer writes.
            let mut gate = pool.begin().await.unwrap();
            let pid = backend_pid(&mut gate).await;
            if admin_first {
                sqlx::query("SELECT 1 FROM user_reports WHERE id=$1 FOR UPDATE")
                    .bind(id)
                    .execute(&mut *gate)
                    .await
                    .unwrap();
            } else {
                let actor = match change {
                    "private" | "republish" => owner,
                    "hide" => moderator,
                    _ => writer,
                };
                sqlx::query("SELECT 1 FROM principals WHERE id=$1 FOR UPDATE")
                    .bind(actor)
                    .execute(&mut *gate)
                    .await
                    .unwrap();
            }
            let closing = || {
                let app = app.clone();
                tokio::spawn(async move {
                    report_call(
                        &app,
                        "POST",
                        &format!("{ESCALATED}/{id}/resolve"),
                        admin,
                        Some(outcome(2, "content_changed", None)),
                    )
                    .await
                })
            };
            let changing = || {
                let app = app.clone();
                let store = Vink::new(PgStore::new(pool.clone()));
                tokio::spawn(async move {
                    match comment {
                        None if change == "republish" => {
                            store
                                .request_public(
                                    Some(PrincipalId::from_uuid(owner)),
                                    work,
                                    &format!("reopen-{id}"),
                                    rev,
                                    3,
                                )
                                .await
                                .unwrap();
                        }
                        None => {
                            store
                                .set_private(
                                    Some(PrincipalId::from_uuid(owner)),
                                    work,
                                    &format!("race-private-{id}"),
                                    2,
                                )
                                .await
                                .unwrap();
                        }
                        Some(c) if change == "remove" => {
                            store
                                .remove_own_comment(Some(PrincipalId::from_uuid(writer)), work, c)
                                .await
                                .unwrap();
                        }
                        Some(c) => {
                            post_action(
                                &app,
                                &format!("/api/v1/moderation/comments/{c}/hide"),
                                moderator,
                                json!({"expected_version":2,"reason":"Ẩn nhận xét vi phạm"}),
                            )
                            .await;
                        }
                    }
                })
            };
            let (close, update) = if admin_first {
                let task = closing();
                wait_blocked_by(&pool, pid).await;
                (task, changing())
            } else {
                let task = changing();
                wait_blocked_by(&pool, pid).await;
                (closing(), task)
            };
            wait_blocked(&pool, 2).await;
            gate.commit().await.unwrap();
            let (status, body) = close.await.unwrap();
            update.await.unwrap();
            let accepted = match change {
                "republish" => admin_first,
                "hide" => false,
                _ => !admin_first,
            };
            if accepted {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(body["status"], "content_changed");
            } else {
                assert_eq!(status, StatusCode::CONFLICT, "{body}");
                assert_eq!(body["error"]["code"], "report_content_changed_ineligible");
                assert_eq!(report_snapshot(&pool, id).await, before);
            }
            let (_, detail) =
                report_call(&app, "GET", &format!("{ESCALATED}/{id}"), admin, None).await;
            let expected = match change {
                _ if accepted => json!([]),
                "hide" => json!(["actioned", "dismissed"]),
                "republish" => json!(["dismissed"]),
                _ => json!(["content_changed", "dismissed"]),
            };
            assert_eq!(
                detail["staff"]["resolution_options"]["allowed_dispositions"],
                expected
            );
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_content_changed_migration_rollback_refuses_once_used(pool: PgPool) {
    const DOWN: &str =
        include_str!("../../migrations-rollback/20270117000000_report_content_changed.down.sql");

    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let owner = member(&pool).await;
    let moderator = member(&pool).await;
    let admin = member(&pool).await;
    let grant = appoint(&pool, moderator).await;
    seat(&pool, admin).await;

    // Existing open report survives rollback + re-upgrade when no `content_changed` row exists (AC-10).
    let (work, rev) = publish_titled_work(&vink, &pool, owner, "Bài nâng cấp", "mig-1461").await;
    let existing = insert_escalated_report(
        &pool,
        REPORTER,
        moderator,
        grant,
        "content_work",
        work.as_uuid(),
        Some(rev.as_uuid()),
        None,
        2,
        "spam",
    )
    .await;

    let before = report_snapshot(&pool, existing).await;
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    assert_eq!(report_snapshot(&pool, existing).await, before);
    vink_app::persistence::MIGRATOR.run(&pool).await.unwrap();
    assert_eq!(report_snapshot(&pool, existing).await, before);

    // Once a report closes with `content_changed`, rollback MUST fail loudly (AC-10).
    vink.set_private(Some(PrincipalId::from_uuid(owner)), work, "mig-priv", 2)
        .await
        .unwrap();
    let done = post_action(
        &app,
        &format!("{ESCALATED}/{existing}/resolve"),
        admin,
        outcome(2, "content_changed", None),
    )
    .await;
    assert_eq!(done["status"], "content_changed");

    let closed = report_snapshot(&pool, existing).await;
    let mut conn = pool.acquire().await.unwrap();
    let err = sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap_err();
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    assert_eq!(report_snapshot(&pool, existing).await, closed);
    assert!(
        err.to_string()
            .contains("rollback would drop recorded content_changed report resolutions"),
        "unexpected rollback error: {err}"
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reports_staff_filter_precedes_limit_and_cursor(pool: PgPool) {
    let app = app(&pool).await;
    let admin = member(&pool).await;
    seat(&pool, admin).await;
    let mut ids = vec![];
    for n in 0..55 {
        let id = Uuid::now_v7();
        let status = if n < 5 {
            "escalated"
        } else {
            ["dismissed", "actioned", "content_changed"][n % 3]
        };
        sqlx::query("INSERT INTO user_reports
            (id, reporter_id, kind, work_id, revision_id, observed_version, reason, status, version, escalated_at)
            SELECT $1, $2, 'content_work', work_id, revision_id, 1, 'spam', $3, $4, clock_timestamp()
            FROM publications WHERE work_id = $5")
            .bind(id).bind(member(&pool).await).bind(status)
            .bind(if n < 5 { 2_i64 } else { 3 }).bind(dev_seed::SAMPLE_WORK)
            .execute(&pool).await.unwrap();
        ids.push((id, status));
    }
    let page = |query: String| {
        let app = &app;
        async move {
            let (status, body) =
                report_call(app, "GET", &format!("{ESCALATED}?{query}"), admin, None).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            body
        }
    };
    let unfiltered = page("limit=50".into()).await;
    let newest = unfiltered["items"].as_array().unwrap();
    assert_eq!(newest.len(), 50);
    assert!(newest.iter().all(|row| row["status"] != "escalated"));
    assert!(unfiltered["next_cursor"].is_string());
    let first = page("limit=2&status=open".into()).await;
    assert_eq!(first["items"][0]["report_id"], ids[4].0.to_string());
    assert_eq!(first["items"][1]["report_id"], ids[3].0.to_string());
    assert_eq!(first["next_cursor"], ids[3].0.to_string());
    // Closing the cursor row cannot shift the next page or invalidate its key.
    post_action(
        &app,
        &format!("{ESCALATED}/{}/resolve", ids[3].0),
        admin,
        outcome(2, "dismissed", None),
    )
    .await;
    ids[3].1 = "dismissed";
    let next = page(format!("limit=3&status=open&cursor={}", ids[3].0)).await;
    assert_eq!(next["items"].as_array().unwrap().len(), 3);
    assert_eq!(next["items"][0]["report_id"], ids[2].0.to_string());
    assert!(next["next_cursor"].is_null());
    for filter in ["open", "dismissed", "actioned", "content_changed", "all"] {
        let mut actual = vec![];
        let mut suffix = String::new();
        loop {
            let data = page(format!("limit=4&status={filter}{suffix}")).await;
            actual.extend(
                data["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["report_id"].as_str().unwrap().to_owned()),
            );
            assert!(actual.len() <= ids.len());
            let Some(cursor) = data["next_cursor"].as_str() else {
                break;
            };
            suffix = format!("&cursor={cursor}");
        }
        let expected: Vec<_> = ids
            .iter()
            .rev()
            .filter(|(_, s)| {
                filter == "all"
                    || *s
                        == if filter == "open" {
                            "escalated"
                        } else {
                            filter
                        }
            })
            .map(|(id, _)| id.to_string())
            .collect();
        assert_eq!(actual, expected, "{filter}");
    }
    for path in [
        format!("{ESCALATED}?status=other"),
        format!("{ESCALATED}?status=open&status=all"),
        format!("{PRODUCT}?status=open"),
    ] {
        assert_eq!(
            report_call(&app, "GET", &path, admin, None).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}
