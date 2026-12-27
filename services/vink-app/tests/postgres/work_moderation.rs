//! Work moderation and review-withdrawn reader integration tests (#159, O-17@r2).
//!
//! Covers:
//! 1. Full flow: request-public -> worker evaluation -> approved -> publication & reader endpoints.
//! 2. Rejection of active publication -> pointer removed, review_withdrawn notice, reader 200 with author name, publication 404.
//! 3. Discussion access on review-withdrawn work: guest & author reads allowed, own comment delete allowed, new submissions blocked.
//! 4. Set-private cleans up review-withdrawn notice and withdraws author name from URL.
//! 5. Review cases lifecycle: claims, notes, releases, version fencing, takeovers and conclusions.
//! 6. Moderator grants (Works capability) and admin provisioning.
//! 7. Automation mode transitions (enabled <-> paused), job rerouting and review case creation.
//! 8. Bug 1 & Bug 2 regressions: set-private withdraws jobs/cases, re-request-public handles conflicts idempotently.
//! 9. #536 bootstrap: production default mock approve, admin pause precedence, manual opt-out, approve-only
//!    production verdicts, withdrawal and human-decision fences.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use vink_app::domain::ids::{CaseId, PrincipalId, RevisionId};
use vink_app::persistence::moderation::add_admin_seat;
use vink_worker::evaluation_worker::EvaluationWorker;

use super::*;

#[path = "work_moderation/author_review_source.rs"]
mod author_review_source;
#[path = "work_moderation/review_level.rs"]
pub(super) mod review_level;

fn snapshots_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/snapshots")
}

fn request_public_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/publication/request-public")
}

fn set_private_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/publication/set-private")
}

fn public_read_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/publication")
}

fn reader_read_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/reader")
}

fn discussion_public_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/discussion/public")
}

fn discussion_comments_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/discussion/comments")
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_work_moderation_full_flow_and_review_withdrawn_page(pool: PgPool) {
    let app = app(&pool).await;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let other_id = dev_seed::OTHER_PRINCIPAL;
    let work_id = dev_seed::SAMPLE_WORK;

    // Step 1: Capture a snapshot of the draft
    let (status, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-snap-1",
            "expected_draft_version": 1,
            "expected_metadata_version": 1,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "capture snapshot failed: {body}"
    );
    let snap_body = json(&body);
    let rev_id_str = snap_body["revision_id"].as_str().unwrap().to_string();

    // Step 2: Request public
    let (status, _, body) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-pub-1",
            "revision_id": rev_id_str,
            "expected_generation": 2,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "request public failed: {body}");

    // Verify evaluation job is open in DB
    let job_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1 AND state = 'open'",
    )
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(job_count, 1);

    // Step 3: Run evaluation worker with default/approve scenario
    sqlx::query("UPDATE work_evaluation_jobs SET scenario = 'approve' WHERE work_id = $1")
        .bind(work_id)
        .execute(&pool)
        .await
        .unwrap();
    let ran = EvaluationWorker::run_once(&pool, "test-worker")
        .await
        .unwrap();
    assert!(ran, "evaluation worker should process the open job");

    // Verify job is applied and decision is approved
    let job_state: String =
        sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE work_id = $1")
            .bind(work_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(job_state, "applied");

    // Public pointer is published!
    let (status, cache, body) =
        call(&app, "GET", &public_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("private, no-cache"));
    assert_eq!(json(&body)["title"], dev_seed::SAMPLE_TITLE);

    // Reader endpoint returns published representation
    let (status, _, body) = call(&app, "GET", &reader_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let reader_body = json(&body);
    assert_eq!(reader_body["status"], "published");
    assert_eq!(reader_body["title"], dev_seed::SAMPLE_TITLE);

    // Step 4: Moderator / Admin rejects the currently published revision!
    // Provision admin seat for other_id
    {
        let mut conn = pool.acquire().await.unwrap();
        add_admin_seat(
            &mut conn,
            "operator-test",
            PrincipalId::from_uuid(other_id),
            Some("test provision"),
        )
        .await
        .unwrap();
    }

    // Admin creates review case or we conclude directly via conclude_case
    let _now = time::OffsetDateTime::now_utc();
    let rev_id = RevisionId::parse(&rev_id_str).unwrap();
    let case_id = CaseId::from_uuid(Uuid::now_v7());

    let (actual_digest, dec_ver): (String, i64) = sqlx::query_as(
        "SELECT r.content_hash, m.decision_version
           FROM revisions r
           JOIN work_revision_moderation m ON m.work_id = r.work_id AND m.revision_id = r.id
          WHERE r.id = $1",
    )
    .bind(rev_id.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();

    // Create a review case for this revision in DB
    sqlx::query(
        "INSERT INTO moderation_cases (
             id, subject_kind, work_id, revision_id, content_digest, decision_version,
             target_content_owner, target_work_owner, origin, version, state,
             created_at, updated_at
         )
         VALUES ($1, 'work_revision', $2, $3, $4, $5, $6, $6, 'evaluator_uncertain', 1, 'queued', now(), now())",
    )
    .bind(case_id.as_uuid())
    .bind(work_id)
    .bind(rev_id.as_uuid())
    .bind(actual_digest)
    .bind(dec_ver)
    .bind(author_id)
    .execute(&pool)
    .await
    .unwrap();

    // Admin claims the case
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/works/cases/{case_id}/claim"),
        Some(other_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "claim case failed: {body}");

    // Conclude case as rejected
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/works/cases/{case_id}/conclude"),
        Some(other_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 2,
            "verdict": "rejected",
            "reason": "safety_violation",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "conclude case failed: {body}");

    // Step 5: Verify review-withdrawn state!
    // 5a. GET /publication returns 404 (before checking ETag)
    let (status, cache, body) =
        call(&app, "GET", &public_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&body)["error"]["code"], "not_found");

    // 5b. GET /reader returns 200 with review_withdrawn, work_id, author_name ("Tác giả Mẫu")
    let (status, cache, body) =
        call(&app, "GET", &reader_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let reader_body = json(&body);
    assert_eq!(reader_body["status"], "review_withdrawn");
    assert_eq!(reader_body["work_id"], work_id.to_string());
    assert_eq!(
        reader_body["author_name"],
        "Tác giả mẫu (dữ liệu phát triển)"
    );

    // 5c. Discussion thread on review-withdrawn work:
    // Reading public discussion succeeds
    let (status, _, _) = call(
        &app,
        "GET",
        &discussion_public_path(work_id),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Submitting a new comment fails at server (404 Not Found)
    let (status, _, body) = call(
        &app,
        "POST",
        &discussion_comments_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-cmt-1",
            "body": "Bình luận mới sau khi gỡ",
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "new comment must fail: {body}"
    );
    assert_eq!(json(&body)["error"]["code"], "not_found");

    // Step 6: Author sets work to private
    let (status, _, body) = call(
        &app,
        "POST",
        &set_private_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-priv-1",
            "expected_generation": 3,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "set private failed: {body}");

    // Now GET /reader returns 404 (author name is withdrawn)
    let (status, _, _) = call(&app, "GET", &reader_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_review_cases_lifecycle_and_grants(pool: PgPool) {
    let app = app(&pool).await;
    let admin_id = dev_seed::OTHER_PRINCIPAL;
    let mod_id = Uuid::now_v7();
    let work_id = dev_seed::SAMPLE_WORK;

    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Moderator Test')")
        .bind(mod_id)
        .execute(&pool)
        .await
        .unwrap();

    // 1. Provision admin
    {
        let mut conn = pool.acquire().await.unwrap();
        add_admin_seat(
            &mut conn,
            "operator-test",
            PrincipalId::from_uuid(admin_id),
            Some("test admin"),
        )
        .await
        .unwrap();
    }

    let grant_id = appoint(&pool, mod_id).await;

    // 3. Open the case on the current publication through the staff endpoint.
    let (status, _, body) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/moderation/works/{work_id}/revisions/{}/cases",
            dev_seed::SAMPLE_REVISION
        ),
        Some(mod_id),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case_id = Uuid::parse_str(json(&body)["case_id"].as_str().unwrap()).unwrap();

    // 4. Moderator views queue
    let (status, _, body) = call(
        &app,
        "GET",
        "/api/v1/moderation/works/queue",
        Some(mod_id),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "view queue failed: {body}");
    let queue = json(&body);
    assert!(
        queue
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == case_id.to_string())
    );

    // 5. Moderator claims case
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/moderation/works/cases/{case_id}/claim"),
        Some(mod_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "claim failed: {body}");
    assert_eq!(json(&body)["version"], 2);

    // 6. Version conflict check: claiming with old version fails with 409
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/moderation/works/cases/{case_id}/claim"),
        Some(mod_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "case_version_stale");

    // 7. Add note
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/moderation/works/cases/{case_id}/note"),
        Some(mod_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 2,
            "note": "Ghi chú nội bộ kiểm duyệt",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "add note failed: {body}");
    assert_eq!(json(&body)["version"], 3);

    // 8. Release case
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/moderation/works/cases/{case_id}/release"),
        Some(mod_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 3,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "release failed: {body}");
    assert_eq!(json(&body)["version"], 4);

    // A dual-role principal cannot use Product to mutate a claim held through Staff.
    appoint(&pool, admin_id).await;
    let staff_case = format!("/api/v1/staff/moderation/works/cases/{case_id}");
    let product_case = format!("/api/v1/moderation/works/cases/{case_id}");
    let (status, body) = post(
        &app,
        &format!("{staff_case}/claim"),
        admin_id,
        json!({"expected_version":4}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = call(&app, "GET", &product_case, Some(admin_id), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["viewer_is_admin"], false);
    let (status, _) = post(
        &app,
        &format!("{product_case}/release"),
        admin_id,
        json!({"expected_version":5}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(case_state(&pool, case_id).await, ("claimed".into(), 5));
    // Losing a Staff seat releases the Staff claim despite the surviving Product appointment.
    vink_app::persistence::moderation::remove_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(admin_id),
        Some("dual role fixture"),
    )
    .await
    .unwrap();
    assert_eq!(case_state(&pool, case_id).await, ("queued".into(), 6));
    seat_admin(&pool, admin_id).await;
    assert_eq!(
        post(
            &app,
            &format!("{product_case}/claim"),
            admin_id,
            json!({"expected_version":6})
        )
        .await
        .0,
        StatusCode::OK
    );
    // The reverse transition also releases the claim. There is no automatic switch to Staff.
    vink_app::persistence::revoke_moderator(&pool, PrincipalId::from_uuid(admin_id))
        .await
        .unwrap();
    assert_eq!(case_state(&pool, case_id).await, ("queued".into(), 8));
    assert_eq!(
        post(
            &app,
            &format!("{product_case}/claim"),
            mod_id,
            json!({"expected_version":8})
        )
        .await
        .0,
        StatusCode::OK
    );

    // 9. Admin revokes grant
    let (status, _, _) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/grants/{grant_id}/revoke"),
        Some(admin_id),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_automation_pause_reroutes_open_jobs(pool: PgPool) {
    let app = app(&pool).await;
    let admin_id = dev_seed::OTHER_PRINCIPAL;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;

    // 1. Provision admin
    {
        let mut conn = pool.acquire().await.unwrap();
        add_admin_seat(
            &mut conn,
            "operator-test",
            PrincipalId::from_uuid(admin_id),
            Some("test admin"),
        )
        .await
        .unwrap();
    }

    // 2. Submit a work snapshot and request public while automation is live
    let (status, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-snap-pause",
            "expected_draft_version": 1,
            "expected_metadata_version": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let rev_id_str = json(&body)["revision_id"].as_str().unwrap().to_string();

    let (status, _, _body) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-pub-pause",
            "revision_id": rev_id_str,
            "expected_generation": 2,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Verify job is open
    let job_state: String =
        sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE work_id = $1")
            .bind(work_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(job_state, "open");

    // 3. Admin pauses automation
    let (status, _, body) = call(
        &app,
        "POST",
        "/api/v1/staff/moderation/automation/mode",
        Some(admin_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 1,
            "mode": "paused",
            "reason": "safety_maintenance",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pause automation failed: {body}");
    let auto_body = json(&body);
    assert_eq!(auto_body["mode"], "paused");
    assert_eq!(auto_body["version"], 2);

    // 4. Verify evaluation job was rerouted and a human review case was created
    let job_state: String =
        sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE work_id = $1")
            .bind(work_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(job_state, "rerouted");

    let case_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND origin = 'automation_paused'",
    )
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(case_count, 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_bug1_set_private_withdraws_jobs_and_bug2_request_public_on_conflict(pool: PgPool) {
    let app = app(&pool).await;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;

    // 1. Capture snapshot
    let (status, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-snap-bug",
            "expected_draft_version": 1,
            "expected_metadata_version": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let rev_id_str = json(&body)["revision_id"].as_str().unwrap().to_string();

    // 2. Request public -> creates ticket and job
    let (status, _, _) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-pub-bug-1",
            "revision_id": rev_id_str,
            "expected_generation": 2,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Bug 1: set-private withdraws the open evaluation job and closes open cases
    let (status, _, body) = call(
        &app,
        "POST",
        &set_private_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-priv-bug-1",
            "expected_generation": 3,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "set-private failed: {body}");

    let job_state: String =
        sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE work_id = $1")
            .bind(work_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        job_state, "withdrawn",
        "open job must be withdrawn on set-private"
    );

    // Bug 2: Re-request public for the SAME revision_id
    // This previously hit primary key violation on work_revision_moderation.
    // With ON CONFLICT DO UPDATE, it succeeds cleanly!
    let (status, _, body) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "cmd-pub-bug-2",
            "revision_id": rev_id_str,
            "expected_generation": 4,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "re-request-public must succeed without PK conflict: {body}"
    );

    // A new open job exists for the new evaluation ticket
    let open_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1 AND state = 'open'",
    )
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(open_count, 1);
}

// ---------------------------------------------------------------------------
// Regressions of the #159 review (claim fence, pause, retries, page, authority, transactions).
// ---------------------------------------------------------------------------

async fn new_principal(pool: &PgPool, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, $2)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    id
}

pub(super) async fn seat_admin(pool: &PgPool, id: Uuid) {
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        add_admin_seat(&mut conn, "operator-test", PrincipalId::from_uuid(id), None)
            .await
            .unwrap()
    );
}

async fn snapshot(app: &axum::Router, work: Uuid, key: &str, draft_version: i64) -> String {
    let (status, _, body) = call(
        app,
        "POST",
        &snapshots_path(work),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({
            "command_key": key,
            "expected_draft_version": draft_version,
            "expected_metadata_version": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "snapshot failed: {body}");
    json(&body)["revision_id"].as_str().unwrap().to_owned()
}

async fn request_public(
    app: &axum::Router,
    work: Uuid,
    rev: &str,
    generation: i64,
    key: &str,
) -> i64 {
    let (status, _, body) = call(
        app,
        "POST",
        &request_public_path(work),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({
            "command_key": key,
            "revision_id": rev,
            "expected_generation": generation,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "request public failed: {body}");
    json(&body)["generation"].as_i64().unwrap()
}

async fn set_scenario(pool: &PgPool, work: Uuid, scenario: &str) {
    sqlx::query(
        "UPDATE work_evaluation_jobs SET scenario = $2 WHERE work_id = $1 AND state = 'open'",
    )
    .bind(work)
    .bind(scenario)
    .execute(pool)
    .await
    .unwrap();
}

async fn scalar_i64(pool: &PgPool, sql: &'static str, work: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(work)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn open_case(pool: &PgPool, work: Uuid) -> (Uuid, i64) {
    sqlx::query_as(
        "SELECT id, version FROM moderation_cases
          WHERE work_id = $1 AND state IN ('queued', 'claimed', 'escalated')",
    )
    .bind(work)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn case_state(pool: &PgPool, case: Uuid) -> (String, i64) {
    sqlx::query_as("SELECT state, version FROM moderation_cases WHERE id = $1")
        .bind(case)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn post(
    app: &axum::Router,
    path: &str,
    actor: Uuid,
    body: serde_json::Value,
) -> (StatusCode, String) {
    let (status, _, body) = call(app, "POST", path, Some(actor), Some(ORIGIN), Some(body)).await;
    (status, body)
}

async fn reader_status(app: &axum::Router, work: Uuid) -> (StatusCode, serde_json::Value) {
    let (status, _, body) = call(app, "GET", &reader_read_path(work), None, None, None).await;
    let value = if status == StatusCode::OK {
        json(&body)
    } else {
        serde_json::Value::Null
    };
    (status, value)
}

/// O-17@r2: the page at the old URL keeps the discussion rules, survives a pending
/// resubmission (the store used to clear it on request-public) and yields to the next approval.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn review_withdrawn_page_survives_a_pending_resubmission(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let reader = dev_seed::OTHER_PRINCIPAL;
    let admin = new_principal(&pool, "Quản trị").await;
    seat_admin(&pool, admin).await;

    let r2 = snapshot(&app, work, "snapshot-r2", 1).await;
    let generation = request_public(&app, work, &r2, 2, "publish-r2").await;
    set_scenario(&pool, work, "approve").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    assert_eq!(reader_status(&app, work).await.1["status"], "published");

    // A reader's comment waits in premoderation when the revision is rejected.
    let (status, body) = post(
        &app,
        &discussion_comments_path(work),
        reader,
        json!({ "command_key": "comment-1", "body": "Bài thơ đẹp quá." }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let comment = json(&body)["comment_id"].as_str().unwrap().to_owned();

    // The evaluator approved r2; an admin opens an intervention case on it (MOD-13). The author
    // holds no seat and could never review their own work.
    let open_path = format!("/api/v1/staff/moderation/works/{work}/revisions/{r2}/cases");
    let (status, _) = post(&app, &open_path, dev_seed::SAMPLE_AUTHOR, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = post(&app, &open_path, admin, json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case = json(&body)["case_id"].as_str().unwrap().to_owned();
    let (status, body) = post(&app, &open_path, admin, json!({})).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "one open case per revision: {body}"
    );
    let cases = format!("/api/v1/staff/moderation/works/cases/{case}");
    assert_eq!(
        post(
            &app,
            &format!("{cases}/claim"),
            admin,
            json!({ "expected_version": 1 })
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, body) = post(
        &app,
        &format!("{cases}/conclude"),
        admin,
        json!({ "expected_version": 2, "verdict": "rejected", "reason": "Vi phạm chính sách" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        reader_status(&app, work).await.1["status"],
        "review_withdrawn"
    );

    // The comment writer still sees and may remove their own comment; nothing new is accepted.
    let (status, _, body) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{work}/discussion/me"),
        Some(reader),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains(&comment),
        "own pending comment stays visible to its writer"
    );
    let (status, _, body) = call(
        &app,
        "DELETE",
        &format!("/api/v1/works/{work}/discussion/comments/{comment}"),
        Some(reader),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "own removal stays allowed: {body}");
    let (status, _) = post(
        &app,
        &discussion_comments_path(work),
        reader,
        json!({ "command_key": "comment-2", "body": "Bình luận mới." }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A pending r3 keeps the page; its approval replaces it.
    let vink = vink_app::application::Vink::new(vink_app::persistence::PgStore::new(pool.clone()));
    vink.save_draft(
        author(),
        save(
            WorkId::from_uuid(work),
            1,
            "Bản sửa",
            doc(&[&["Một khổ mới,", "đã sửa."]]),
        ),
    )
    .await
    .unwrap();
    let r3 = snapshot(&app, work, "snapshot-r3", 2).await;
    let generation = request_public(&app, work, &r3, generation, "publish-r3").await;
    assert!(generation > 0);
    let (status, page) = reader_status(&app, work).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        page["status"], "review_withdrawn",
        "a pending resubmission keeps the page"
    );
    set_scenario(&pool, work, "approve").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    let (_, page) = reader_status(&app, work).await;
    assert_eq!(page["status"], "published");
    assert_eq!(page["revision_id"], r3);

    // r2's history: submitted (1), evaluator approval (2), admin rejection (3).
    let history: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT decision_version, moderation, provenance_kind FROM work_revision_decision_history
          WHERE revision_id = $1 ORDER BY decision_version",
    )
    .bind(Uuid::parse_str(&r2).unwrap())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        vec![
            (1, "pending".to_owned(), None),
            (2, "approved".to_owned(), Some("ai_approved".to_owned())),
            (3, "rejected".to_owned(), Some("admin".to_owned())),
        ]
    );
}

/// The finisher re-checks its claim at commit: a reclaim (new generation) or a pause committed
/// between claim and finish leaves decisions and pointers untouched.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn stale_claim_or_pause_before_finish_changes_nothing(pool: PgPool) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job};

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = new_principal(&pool, "Quản trị").await;
    seat_admin(&pool, admin).await;
    let r2 = snapshot(&app, work, "snapshot-r2", 1).await;
    request_public(&app, work, &r2, 2, "publish-r2").await;
    let published = "SELECT count(*) FROM publications WHERE work_id = $1 AND revision_id <> '44444444-4444-4444-8444-444444444444'";

    // Reclaimed by another worker after the lease: the first finisher is stale.
    let first = claim_job(&pool, "w1", 30, None).await.unwrap().unwrap();
    sqlx::query("UPDATE work_evaluation_jobs SET lease_expires_at = now() - interval '1 second' WHERE id = $1")
        .bind(first.id)
        .execute(&pool)
        .await
        .unwrap();
    let second = claim_job(&pool, "w2", 30, None).await.unwrap().unwrap();
    assert_eq!(second.id, first.id, "a reclaim keeps the evaluation id");
    assert_eq!(second.claim_generation, first.claim_generation + 1);
    let outcome = finish_job(&pool, "w1", &first, Some(evaluator_approval()), 0)
        .await
        .unwrap();
    assert_eq!(outcome, JobOutcome::Stale);
    assert_eq!(scalar_i64(&pool, published, work).await, 0);

    // A pause commits between the second claim and its finish: rerouted, case opened, no effect.
    let (status, body) = post(
        &app,
        "/api/v1/staff/moderation/automation/mode",
        admin,
        json!({ "expected_version": 1, "mode": "paused", "reason": "Bảo trì" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let outcome = finish_job(&pool, "w2", &second, Some(evaluator_approval()), 0)
        .await
        .unwrap();
    assert_eq!(outcome, JobOutcome::Stale);
    assert_eq!(scalar_i64(&pool, published, work).await, 0);
    let state: String = sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE id = $1")
        .bind(first.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "rerouted");
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND origin = 'automation_paused' AND decision_version = 1", work).await,
        1
    );
    assert!(
        claim_job(&pool, "w3", 30, None).await.unwrap().is_none(),
        "nothing is claimed while paused"
    );
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM work_revision_moderation WHERE work_id = $1 AND moderation = 'pending' AND provenance_kind IS NULL", work).await,
        1,
        "the revision stays pending for people"
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_review_policy_human_fences_a_leased_mock_and_keeps_cases_after_policy_change(
    pool: PgPool,
) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job, scripted_outcome};
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = new_principal(&pool, "Quản trị").await;
    seat_admin(&pool, admin).await;
    let revision = snapshot(&app, work, "human-policy-snapshot", 1).await;
    request_public(&app, work, &revision, 2, "human-policy-submit").await;
    let claim = claim_job(&pool, "mock", 30, Some("approve"))
        .await
        .unwrap()
        .unwrap();

    let (status, human) = post(
        &app,
        "/api/v1/staff/moderation/automation/mode",
        admin,
        json!({"expected_version":1,"work_review_policy":"human","reason":"Chuyển người duyệt"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{human}");
    assert_eq!(json(&human)["mode"], "enabled");
    assert_eq!(json(&human)["work_routing"], "human_queue");

    let outcome = scripted_outcome(&claim, &["approve"]);
    assert_eq!(
        finish_job(&pool, "mock", &claim, outcome, 0).await.unwrap(),
        JobOutcome::Stale
    );
    let row: (String, String) =
        sqlx::query_as("SELECT origin, state FROM moderation_cases WHERE revision_id = $1")
            .bind(Uuid::parse_str(&revision).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row, ("human_policy".to_owned(), "queued".to_owned()));
    let (status, hybrid) = post(&app, "/api/v1/staff/moderation/automation/mode", admin,
        json!({"expected_version":2,"work_review_policy":"hybrid","reason":"Khôi phục mock bootstrap"})).await;
    assert_eq!(status, StatusCode::OK, "{hybrid}");
    assert_eq!(json(&hybrid)["mode"], "enabled");
    assert!(!EvaluationWorker::run_once(&pool, "mock").await.unwrap());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_moderation_without_configured_evaluator_routes_ai_policy_to_people(pool: PgPool) {
    use vink_app::domain::moderation::automation::EvaluatorReadiness;

    seed(&pool).await;
    let store = PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::NotConfigured);
    let app = router(
        AppState::new(
            Vink::new(store),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(staff_test_entrance()))
        .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
            pool.clone(),
        ))))),
    );
    let work = dev_seed::SAMPLE_WORK;
    let admin = new_principal(&pool, "Quản trị").await;
    seat_admin(&pool, admin).await;
    let (status, state) = post(
        &app,
        "/api/v1/staff/moderation/automation/mode",
        admin,
        json!({"work_review_policy":"ai", "expected_version":1, "reason":"Kiểm cấu hình"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(json(&state)["mode"], "enabled");
    assert_eq!(json(&state)["evaluator_readiness"], "not_configured");
    assert_eq!(json(&state)["work_routing"], "human_queue");

    let revision = snapshot(&app, work, "no-evaluator-snapshot", 1).await;
    request_public(&app, work, &revision, 2, "no-evaluator-submit").await;
    let (origin, state): (String, String) =
        sqlx::query_as("SELECT origin, state FROM moderation_cases WHERE revision_id = $1")
            .bind(Uuid::parse_str(&revision).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (origin.as_str(), state.as_str()),
        ("evaluator_uncertain", "queued")
    );
    assert!(!EvaluationWorker::run_once(&pool, "mock").await.unwrap());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_moderation_exhausted_leases_never_apply_a_mock_approval(pool: PgPool) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job, scripted_outcome};

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let revision = snapshot(&app, work, "expired-lease-snapshot", 1).await;
    request_public(&app, work, &revision, 2, "expired-lease-submit").await;
    for _ in 0..3 {
        let claim = claim_job(&pool, "failed-worker", 30, Some("approve"))
            .await
            .unwrap()
            .unwrap();
        sqlx::query("UPDATE work_evaluation_jobs SET lease_expires_at = now() WHERE id = $1")
            .bind(claim.id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let claim = claim_job(&pool, "cleanup-worker", 30, Some("approve"))
        .await
        .unwrap()
        .unwrap();
    let answer = scripted_outcome(&claim, &["approve"]);
    assert_eq!(
        finish_job(&pool, "cleanup-worker", &claim, answer, 0)
            .await
            .unwrap(),
        JobOutcome::Exhausted
    );
    let (origin, state): (String, String) =
        sqlx::query_as("SELECT origin, state FROM moderation_cases WHERE revision_id = $1")
            .bind(Uuid::parse_str(&revision).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (origin.as_str(), state.as_str()),
        ("retries_exhausted", "queued")
    );
    assert!(!EvaluationWorker::run_once(&pool, "mock").await.unwrap());
}

/// MOD-14: a submission while automation is paused goes straight to the human queue.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn paused_submission_goes_to_the_human_queue(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = new_principal(&pool, "Quản trị").await;
    seat_admin(&pool, admin).await;
    let (status, body) = post(
        &app,
        "/api/v1/staff/moderation/automation/mode",
        admin,
        json!({ "expected_version": 1, "mode": "paused", "reason": "Bảo trì" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let r2 = snapshot(&app, work, "snapshot-r2", 1).await;
    request_public(&app, work, &r2, 2, "publish-r2").await;
    assert_eq!(
        scalar_i64(
            &pool,
            "SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1",
            work
        )
        .await,
        0
    );
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND origin = 'automation_paused' AND state = 'queued'", work).await,
        1
    );
    assert_eq!(
        scalar_i64(
            &pool,
            "SELECT count(*) FROM moderation_automation_audit WHERE mode = 'paused'",
            work
        )
        .await,
        1
    );
}

/// MOD-08: a retryable failure opens a fresh evaluation id for the same submission; after three
/// attempts the revision stays pending and goes to people.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn retryable_failures_use_fresh_evaluation_ids_then_go_to_people(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let r2 = snapshot(&app, work, "snapshot-r2", 1).await;
    request_public(&app, work, &r2, 2, "publish-r2").await;
    set_scenario(&pool, work, "timeout").await;
    for _ in 0..3 {
        assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    }
    assert!(
        !EvaluationWorker::run_once(&pool, "w").await.unwrap(),
        "no fourth attempt"
    );
    let jobs: Vec<(Uuid, String, i32)> = sqlx::query_as(
        "SELECT id, state, attempts FROM work_evaluation_jobs WHERE work_id = $1 ORDER BY attempts",
    )
    .bind(work)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        jobs.len(),
        3,
        "each business retry has its own evaluation id"
    );
    assert!(jobs.iter().all(|(_, state, _)| state == "failed"));
    assert_eq!(jobs.iter().map(|j| j.2).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND origin = 'retries_exhausted' AND decision_version = 1", work).await,
        1
    );
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM work_revision_moderation WHERE work_id = $1 AND moderation = 'pending'", work).await,
        1
    );
}

/// A stale note is not stored; a claimant whose grant expired is refused at conclude and the
/// case returns to the queue in that refusal; an admin then decides on the exact snapshot.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn stale_note_and_lost_authority_are_persisted_honestly(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = new_principal(&pool, "Quản trị").await;
    let moderator = new_principal(&pool, "Người duyệt").await;
    seat_admin(&pool, admin).await;
    let grant = appoint(&pool, moderator).await;
    let r2 = snapshot(&app, work, "snapshot-r2", 1).await;
    request_public(&app, work, &r2, 2, "publish-r2").await;
    set_scenario(&pool, work, "needs_admin").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    let (case, version) = open_case(&pool, work).await;
    assert_eq!(version, 1);
    let cases = format!("/api/v1/moderation/works/cases/{case}");

    // The reviewer reads the exact submitted snapshot.
    let (status, _, body) = call(&app, "GET", &cases, Some(moderator), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail = json(&body);
    assert_eq!(detail["revision_id"], r2);
    assert_eq!(detail["document"]["format"], "markdown");
    assert!(detail["document"]["source"].is_string());
    assert_eq!(detail["decision_version"], 2);

    assert_eq!(
        post(
            &app,
            &format!("{cases}/claim"),
            moderator,
            json!({ "expected_version": 1 })
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, _) = post(
        &app,
        &format!("{cases}/note"),
        moderator,
        json!({ "expected_version": 1, "note": "cũ" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM moderation_case_notes n JOIN moderation_cases c ON c.id = n.case_id WHERE c.work_id = $1", work).await,
        0,
        "a refused note leaves no row"
    );
    assert_eq!(
        post(
            &app,
            &format!("{cases}/note"),
            moderator,
            json!({ "expected_version": 2, "note": "Đã đọc" })
        )
        .await
        .0,
        StatusCode::OK
    );

    let peer = new_principal(&pool, "Moderator thứ hai").await;
    appoint(&pool, peer).await;
    let (status, _, other_view) = call(&app, "GET", &cases, Some(peer), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!other_view.contains(&moderator.to_string()));
    let (_, _, staff_view) = call(
        &app,
        "GET",
        &cases.replace("/api/v1/", "/api/v1/staff/"),
        Some(admin),
        None,
        None,
    )
    .await;
    assert!(staff_view.contains(&moderator.to_string()));
    sqlx::query(
        "UPDATE moderation_grants SET expires_at = now() - interval '1 second' WHERE id = $1::uuid",
    )
    .bind(grant)
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = post(
        &app,
        &format!("{cases}/conclude"),
        moderator,
        json!({ "expected_version": 3, "verdict": "approved", "reason": "Ổn" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(case_state(&pool, case).await, ("queued".to_owned(), 4));

    let cases = format!("/api/v1/staff/moderation/works/cases/{case}");
    assert_eq!(
        post(
            &app,
            &format!("{cases}/claim"),
            admin,
            json!({ "expected_version": 4 })
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, body) = post(
        &app,
        &format!("{cases}/conclude"),
        admin,
        json!({ "expected_version": 5, "verdict": "approved", "reason": "Phù hợp" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, page) = reader_status(&app, work).await;
    assert_eq!(page["revision_id"], r2);
}

/// Expiry can free an open claim even when the former reviewer never returns.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderation_peer_reclaims_an_expired_appointment_on_a_new_case_version(pool: PgPool) {
    let app = app(&pool).await;
    let first = new_principal(&pool, "Moderator hữu hạn").await;
    let second = new_principal(&pool, "Moderator vô hạn").await;
    let grant = appoint(&pool, first).await;
    appoint(&pool, second).await;
    let work = dev_seed::SAMPLE_WORK;
    let revision = snapshot(&app, work, "role-expiry", 1).await;
    request_public(&app, work, &revision, 2, "role-expiry-public").await;
    set_scenario(&pool, work, "needs_admin").await;
    assert!(EvaluationWorker::run_once(&pool, "fixture").await.unwrap());
    let (case, version) = open_case(&pool, work).await;
    let path = format!("/api/v1/moderation/works/cases/{case}/claim");
    assert_eq!(
        post(&app, &path, first, json!({"expected_version":version}))
            .await
            .0,
        StatusCode::OK
    );
    sqlx::query("UPDATE moderation_grants SET expires_at=clock_timestamp() WHERE id=$1")
        .bind(grant)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        post(&app, &path, second, json!({"expected_version":version+1}))
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        case_state(&pool, case).await,
        ("queued".to_owned(), version + 2)
    );
    assert_eq!(
        post(&app, &path, second, json!({"expected_version":version+2}))
            .await
            .0,
        StatusCode::OK
    );
}

/// A group grants no review authority. Individual appointees recuse and revocation requeues claims.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn group_grants_recusal_and_membership_removal(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let admin = new_principal(&pool, "Quản trị").await;
    let moderator = new_principal(&pool, "Người duyệt").await;
    seat_admin(&pool, admin).await;

    let (status, body) = post(
        &app,
        "/api/v1/staff/moderation/groups",
        admin,
        json!({ "name": "Ban biên tập" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let group = json(&body)["group_id"].as_str().unwrap().to_owned();
    for member in [moderator, author_id] {
        let (status, body) = post(
            &app,
            &format!("/api/v1/staff/moderation/groups/{group}/members"),
            admin,
            json!({ "principal_id": member }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let (status, body) = post(
        &app,
        "/api/v1/staff/moderation/grants",
        admin,
        json!({ "grantee_kind": "group", "grantee_id": group, "capability": "works", "scope_kind": "global" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    appoint(&pool, moderator).await;
    appoint(&pool, author_id).await;
    let r2 = snapshot(&app, work, "snapshot-r2", 1).await;
    request_public(&app, work, &r2, 2, "publish-r2").await;
    set_scenario(&pool, work, "needs_admin").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    let (case, _) = open_case(&pool, work).await;
    let cases = format!("/api/v1/moderation/works/cases/{case}");

    // The author holds the group grant but never sees or takes a case on their own work.
    let (status, _, body) = call(
        &app,
        "GET",
        "/api/v1/moderation/works/queue",
        Some(author_id),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.contains(&case.to_string()));
    let (status, _, body) = call(&app, "GET", &cases, Some(author_id), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json(&body)["error"]["code"], "recused");
    assert_eq!(
        post(
            &app,
            &format!("{cases}/claim"),
            author_id,
            json!({ "expected_version": 1 })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    assert_eq!(
        post(
            &app,
            &format!("{cases}/claim"),
            moderator,
            json!({ "expected_version": 1 })
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, _, body) = call(
        &app,
        "DELETE",
        &format!("/api/v1/staff/moderation/groups/{group}/members/{moderator}"),
        Some(admin),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(case_state(&pool, case).await, ("claimed".to_owned(), 2));
    vink_app::persistence::revoke_moderator(&pool, PrincipalId::from_uuid(moderator))
        .await
        .unwrap();
    assert_eq!(case_state(&pool, case).await, ("queued".to_owned(), 3));
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM moderation_directory_audit WHERE change IN ('group_created', 'joined', 'left', 'granted') AND $1::uuid IS NOT NULL", work).await,
        4
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn admin_cli_returns_connection_before_closing_pool(pool: PgPool) {
    use sqlx::ConnectOptions;
    use std::process::{Command, Stdio};
    seeded(&pool).await;
    for op in ["add", "list", "remove"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vink-app"));
        command.arg("admin").arg(op);
        if op != "list" {
            command.arg(dev_seed::OTHER_PRINCIPAL.to_string());
        }
        let mut child = command
            .env("VINK_PROFILE", "local")
            .env(
                "DATABASE_URL",
                pool.connect_options().to_url_lossy().as_str(),
            )
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(status) = child.try_wait().unwrap() {
                    break status;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await;
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert!(
            result
                .expect("admin CLI must exit after reporting its result")
                .success()
        );
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn hidden_reader_retains_only_discussion_and_republication_restores_body(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let writer = dev_seed::OTHER_PRINCIPAL;
    let (status, _, body) = call(
        &app,
        "POST",
        &discussion_comments_path(work),
        Some(writer),
        Some(ORIGIN),
        Some(json!({"body":"Lời riêng của độc giả", "command_key":"hidden-comment"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let comment = json(&body)["comment_id"].as_str().unwrap().to_owned();
    let (status, _, body) = call(
        &app,
        "POST",
        &set_private_path(work),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({"command_key":"hide-public", "expected_generation":2})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, cache, body) = call(&app, "GET", &reader_read_path(work), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&body), json!({"status":"hidden", "work_id":work}));
    assert_eq!(
        call(&app, "GET", &public_read_path(work), None, None, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "GET", &discussion_public_path(work), None, None, None)
            .await
            .0,
        StatusCode::OK
    );
    let (status, _, body) = call(
        &app,
        "POST",
        &discussion_comments_path(work),
        Some(writer),
        Some(ORIGIN),
        Some(json!({"body":"Không ghi mới", "command_key":"hidden-new"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(json(&body)["error"]["code"], "hidden_read_only");
    let (status, _, body) = call(
        &app,
        "DELETE",
        &format!("/api/v1/works/{work}/discussion/comments/{comment}"),
        Some(writer),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = call(&app, "POST", &request_public_path(work), Some(dev_seed::SAMPLE_AUTHOR), Some(ORIGIN), Some(json!({"command_key":"restore-hidden", "revision_id":dev_seed::SAMPLE_REVISION, "expected_generation":3}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = call(&app, "GET", &reader_read_path(work), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["status"], "published");
}

async fn reject_for_appeal(pool: &PgPool, app: &Router) -> String {
    let work = dev_seed::SAMPLE_WORK;
    let author = dev_seed::SAMPLE_AUTHOR;
    let (status, _, body) = call(app, "POST", &snapshots_path(work), Some(author), Some(ORIGIN), Some(json!({"command_key":"appeal-snapshot", "expected_draft_version":1,"expected_metadata_version":1}))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let revision = json(&body)["revision_id"].as_str().unwrap().to_owned();
    let (status, _, body) = call(
        app,
        "POST",
        &request_public_path(work),
        Some(author),
        Some(ORIGIN),
        Some(
            json!({"command_key":"appeal-publish", "expected_generation":2,"revision_id":revision}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    sqlx::query("UPDATE work_evaluation_jobs SET scenario = 'reject' WHERE work_id = $1")
        .bind(work)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        EvaluationWorker::run_once(pool, "appeal-worker")
            .await
            .unwrap()
    );
    revision
}
async fn file_appeal(app: &Router, revision: &str) -> Value {
    let (status, cache, body) = call(
        app,
        "POST",
        &format!(
            "/api/v1/works/{}/revisions/{revision}/appeals",
            dev_seed::SAMPLE_WORK
        ),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({"expected_decision_version":2})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    json(&body)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_appeal_deduplicates_and_only_admin_concludes_with_history(pool: PgPool) {
    let app = app(&pool).await;
    vink_app::persistence::notification::set_activation(&pool, true, "#732 reverse test")
        .await
        .unwrap();
    let first = first_publication::exact_time(&pool, dev_seed::SAMPLE_WORK).await;
    let revision = reject_for_appeal(&pool, &app).await;
    let (a, b) = tokio::join!(file_appeal(&app, &revision), file_appeal(&app, &revision));
    assert_eq!(a["appeal"]["id"], b["appeal"]["id"]);
    assert_ne!(a["replayed"], b["replayed"]);
    assert_eq!(a["appeal"]["notice"], "not_sent");
    let events = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT envelope FROM notification_events WHERE event_type = 'work.moderation.decided'
             AND envelope::jsonb->'target'->>'revision_id' = $1
             ORDER BY (envelope::jsonb->>'source_order')::bigint",
        )
        .bind(&revision)
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    assert_eq!(
        events().await.len(),
        1,
        "filing and duplicate receipt are silent"
    );
    let golden: Value = serde_json::from_str(include_str!(
        "../../contracts/http/v1/fixtures/appeal.open.json"
    ))
    .unwrap();
    let mut wire = a["appeal"].clone();
    // Only generated identifiers/time differ; all public fields must match the consumer fixture.
    for key in ["id", "work_id", "revision_id", "created_at"] {
        wire[key] = golden[key].clone();
    }
    assert_eq!(wire, golden);
    let id = a["appeal"]["id"].as_str().unwrap();
    // Exercise the exact forward DDL on a populated, old-shape table.
    sqlx::query("ALTER TABLE work_appeals DROP COLUMN author_reason")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations/20261218000000_work_appeal_author_reason.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let prior: (String, Option<String>) =
        sqlx::query_as("SELECT state, author_reason FROM work_appeals WHERE id = $1")
            .bind(Uuid::parse_str(id).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(prior, ("open".into(), None));
    // Real pre-activation backout must refuse as soon as an appeal is owed.
    let mut conn = pool.acquire().await.unwrap();
    let refused = sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261118000000_work_appeals.down.sql"
    ))
    .execute(&mut *conn)
    .await
    .unwrap_err();
    assert!(refused.to_string().contains("roll forward"));
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    drop(conn);
    let path = format!("/api/v1/staff/moderation/appeals/{id}/conclude");
    let request = json!({"expected_decision_version":2,"verdict":"reverse","reason":"Bản thảo phù hợp chính sách"});
    assert_eq!(
        call(
            &app,
            "POST",
            &path,
            Some(dev_seed::OTHER_PRINCIPAL),
            Some(ORIGIN),
            Some(request.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL),
        None,
    )
    .await
    .unwrap();
    let (status, _, body) = call(
        &app,
        "GET",
        &format!("/api/v1/staff/moderation/appeals/{id}"),
        Some(dev_seed::OTHER_PRINCIPAL),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail = json(&body);
    assert!(detail["document"].is_object());
    let (status, _, body) = call(
        &app,
        "POST",
        &path,
        Some(dev_seed::OTHER_PRINCIPAL),
        Some(ORIGIN),
        Some(request.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let concluded = json(&body);
    assert_eq!(concluded["state"], "reversed");
    assert_eq!(concluded["title"], detail["title"]);
    assert_eq!(concluded["appellant"], detail["appeal"]["appellant"]);
    assert_eq!(
        first_publication::exact_time(&pool, dev_seed::SAMPLE_WORK).await,
        first
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &path,
            Some(dev_seed::OTHER_PRINCIPAL),
            Some(ORIGIN),
            Some(request)
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        first_publication::dated_revision(&pool, dev_seed::SAMPLE_WORK).await,
        Some(Uuid::parse_str(&revision).unwrap())
    );
    let row:(i64,String,Option<Uuid>)=sqlx::query_as("SELECT decision_version,provenance_kind,appeal_id FROM work_revision_decision_history WHERE appeal_id=$1").bind(Uuid::parse_str(id).unwrap()).fetch_one(&pool).await.unwrap();
    let history = format!("/api/v1/works/{}/publication/review", dev_seed::SAMPLE_WORK);
    let (status, _, body) = call(
        &app,
        "GET",
        &history,
        Some(dev_seed::SAMPLE_AUTHOR),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let data = json(&body);
    let decisions = data["decisions"].as_array().unwrap();
    let old = decisions
        .iter()
        .find(|d| d["revision_id"] == revision && d["decision_version"] == 2)
        .unwrap();
    let latest = decisions
        .iter()
        .find(|d| d["revision_id"] == revision && d["decision_version"] == 3)
        .unwrap();
    assert!(
        old["reason_message"]
            .as_str()
            .unwrap()
            .contains("kịch bản thử nghiệm")
    );
    assert_eq!(old["reason_code"], "safety_policy");
    assert_eq!(latest["reason_message"], "Bản thảo phù hợp chính sách");
    assert!(latest["reason_code"].is_null());
    assert_eq!((row.0, row.1.as_str()), (3, "admin"));
    assert!(row.2.is_some());
    let decisions = events().await;
    assert_eq!(decisions.len(), 2);
    let reversed: Value = serde_json::from_str(&decisions[1]).unwrap();
    assert_eq!(reversed["event_type"], "work.moderation.decided");
    assert_eq!(reversed["semantic_kind"], "approved");
    assert_eq!(reversed["source_order"], 3);
    assert_eq!(reversed["target"]["decision_version"], 3);
    assert_eq!(reversed["recipients"], json!([dev_seed::SAMPLE_AUTHOR]));
    let (status, _, body) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/works/{}/revisions/{revision}/appeals",
            dev_seed::SAMPLE_WORK
        ),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({"expected_decision_version":3})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "final_decision");
}

async fn assert_first_optional_appeal_reason_is_absent(pool: PgPool, payload: Value) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let revision = reject_for_appeal(&pool, &app).await;
    let path = format!("/api/v1/works/{work}/revisions/{revision}/appeals");
    let send = |payload| {
        call(
            &app,
            "POST",
            &path,
            Some(dev_seed::SAMPLE_AUTHOR),
            Some(ORIGIN),
            Some(payload),
        )
    };
    let (status, cache, body) = send(payload).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let filed = json(&body);
    assert_eq!(filed["replayed"], false);
    assert!(filed["appeal"].get("author_reason").is_none());
    let id = Uuid::parse_str(filed["appeal"]["id"].as_str().unwrap()).unwrap();
    let reason: Option<String> =
        sqlx::query_scalar("SELECT author_reason FROM work_appeals WHERE id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reason, None);
    let (status, _, body) = send(json!({"expected_decision_version":2,"author_reason":"Lý do không thể bổ sung bằng replay"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let replay = json(&body);
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["appeal"], filed["appeal"]);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_appeal_first_reason_explicit_null_stays_absent(pool: PgPool) {
    assert_first_optional_appeal_reason_is_absent(
        pool,
        json!({"expected_decision_version":2,"author_reason":null}),
    )
    .await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_appeal_first_reason_whitespace_stays_absent(pool: PgPool) {
    assert_first_optional_appeal_reason_is_absent(
        pool,
        json!({"expected_decision_version":2,"author_reason":" \t\n "}),
    )
    .await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_appeal_uphold_keeps_first_private_reason_and_enqueues_one_conclusion(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let author = dev_seed::SAMPLE_AUTHOR;
    let admin = dev_seed::OTHER_PRINCIPAL;
    vink_app::persistence::notification::set_activation(&pool, true, "#732 test")
        .await
        .unwrap();
    let revision = reject_for_appeal(&pool, &app).await;
    let path = format!("/api/v1/works/{work}/revisions/{revision}/appeals");
    let send = |reason: Value| {
        call(
            &app,
            "POST",
            &path,
            Some(author),
            Some(ORIGIN),
            Some(json!({"expected_decision_version": 2, "author_reason": reason})),
        )
    };
    let (status, _, _) = send(json!("ế".repeat(2001))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (one, two) = tokio::join!(send(json!("Đề nghị xem lại <b>chữ</b>")), send(Value::Null));
    let results = [("Đề nghị xem lại <b>chữ</b>", one), ("", two)];
    let mut id = None;
    let mut reason = None;
    for (candidate, (status, cache, body)) in &results {
        assert_eq!(*status, StatusCode::OK, "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        let wire = json(body);
        if wire["replayed"] == false {
            reason = (!candidate.is_empty()).then_some(*candidate);
        }
        let found = wire["appeal"]["id"].as_str().unwrap().to_owned();
        assert!(id.as_ref().is_none_or(|prev| prev == &found));
        id = Some(found);
    }
    let id = id.unwrap();
    for (_, (_, _, body)) in &results {
        assert_eq!(json(body)["appeal"]["author_reason"].as_str(), reason);
    }
    let replay = send(json!("Chữ khác, không được thay bản đầu")).await;
    assert_eq!(json(&replay.2)["appeal"]["author_reason"].as_str(), reason);
    let replay_blank = send(json!(" \t\n ")).await;
    assert_eq!(
        json(&replay_blank.2)["appeal"]["author_reason"].as_str(),
        reason
    );

    let decision_events = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT envelope FROM notification_events WHERE event_type='work.moderation.decided'
             AND envelope::jsonb->'target'->>'revision_id' = $1
             ORDER BY envelope::jsonb->'target'->>'decision_version'",
        )
        .bind(&revision)
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    assert_eq!(
        decision_events().await.len(),
        1,
        "filing and replay are silent"
    );
    add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(admin),
        None,
    )
    .await
    .unwrap();
    let path = format!("/api/v1/staff/moderation/appeals/{id}");
    let details = call(&app, "GET", &path, Some(admin), None, None).await;
    assert_eq!(details.0, StatusCode::OK);
    assert_eq!(details.1.as_deref(), Some("no-store"));
    assert_eq!(json(&details.2)["appeal"]["author_reason"].as_str(), reason);
    let payload = json!({"expected_decision_version":2,"verdict":"uphold","reason":"Giữ nguyên theo chính sách"});
    let conclude_path = format!("{path}/conclude");
    sqlx::query(
        "ALTER TABLE notification_events ADD CONSTRAINT refuse_new_decision
                 CHECK (event_type <> 'work.moderation.decided') NOT VALID",
    )
    .execute(&pool)
    .await
    .unwrap();
    let failed = call(
        &app,
        "POST",
        &conclude_path,
        Some(admin),
        Some(ORIGIN),
        Some(payload.clone()),
    )
    .await;
    assert_eq!(failed.0, StatusCode::INTERNAL_SERVER_ERROR);
    let stored = call(&app, "GET", &path, Some(admin), None, None).await;
    assert_eq!(json(&stored.2)["appeal"]["state"], "open");
    assert_eq!(decision_events().await.len(), 1);
    sqlx::query("ALTER TABLE notification_events DROP CONSTRAINT refuse_new_decision")
        .execute(&pool)
        .await
        .unwrap();
    let (status, _, body) = call(
        &app,
        "POST",
        &conclude_path,
        Some(admin),
        Some(ORIGIN),
        Some(payload),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let conclusion = json(&body);
    assert_eq!(conclusion["state"], "upheld");
    assert_eq!(conclusion["resulting_decision_version"], 3);
    assert_eq!(conclusion["author_reason"].as_str(), reason);
    let envelopes = decision_events().await;
    assert_eq!(envelopes.len(), 2);
    let event = json(&envelopes[1]);
    assert_eq!(event["semantic_kind"], "rejected");
    assert_eq!(event["action_required"], false);
    assert_eq!(event["target"]["decision_version"], 3);
    assert!(!envelopes[1].contains("Giữ nguyên theo chính sách"));
    assert!(reason.is_none_or(|text| !envelopes[1].contains(text)));
    assert_eq!(
        conclusion["resolution_reason"],
        "Giữ nguyên theo chính sách"
    );
    let history = call(
        &app,
        "GET",
        &format!("/api/v1/works/{work}/publication/review"),
        Some(author),
        None,
        None,
    )
    .await;
    let history = json(&history.2);
    let latest = history["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["decision_version"] == 3)
        .unwrap();
    assert_eq!(latest["outcome"], "rejected");
    assert_eq!(latest["action_required"], false);
    let pointer: Option<Uuid> =
        sqlx::query_scalar("SELECT revision_id FROM publications WHERE work_id=$1")
            .bind(work)
            .fetch_optional(&pool)
            .await
            .unwrap();
    assert_ne!(pointer, Some(Uuid::parse_str(&revision).unwrap()));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn appeal_waits_for_seat_removal_before_taking_the_principal(pool: PgPool) {
    let app = app(&pool).await;
    let revision = reject_for_appeal(&pool, &app).await;
    let appeal = file_appeal(&app, &revision).await;
    let path = format!(
        "/api/v1/staff/moderation/appeals/{}/conclude",
        appeal["appeal"]["id"].as_str().unwrap()
    );
    let admin = dev_seed::OTHER_PRINCIPAL;
    add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(admin),
        None,
    )
    .await
    .unwrap();

    let mut removal = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut removal).await;
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id = $1")
        .bind(admin)
        .execute(&mut *removal)
        .await
        .unwrap();
    let concluding = tokio::spawn(async move {
        call(
            &app,
            "POST",
            &path,
            Some(admin),
            Some(ORIGIN),
            Some(
                json!({"expected_decision_version": 2, "verdict": "reverse", "reason": "Xem lại"}),
            ),
        )
        .await
    });
    wait_blocked_by(&pool, blocker).await;
    sqlx::query("SET LOCAL lock_timeout = '2s'")
        .execute(&mut *removal)
        .await
        .unwrap();
    // The removal audit takes this FK lock after deleting the seat.
    sqlx::query("SELECT id FROM principals WHERE id = $1 FOR KEY SHARE")
        .bind(admin)
        .execute(&mut *removal)
        .await
        .unwrap();
    removal.commit().await.unwrap();
    let (status, _, body) = concluding.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(json(&body)["error"]["code"], "not_admin");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn private_closes_appeal_and_refuses_late_conclusion_and_snapshot_reads(pool: PgPool) {
    let app = app(&pool).await;
    let revision = reject_for_appeal(&pool, &app).await;
    let a = file_appeal(&app, &revision).await;
    let id = a["appeal"]["id"].as_str().unwrap();
    add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL),
        None,
    )
    .await
    .unwrap();
    let (status, _, body) = call(
        &app,
        "POST",
        &set_private_path(dev_seed::SAMPLE_WORK),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({"command_key":"withdraw-appeal","expected_generation":3})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let path = format!("/api/v1/staff/moderation/appeals/{id}");
    assert_eq!(
        call(
            &app,
            "GET",
            &path,
            Some(dev_seed::OTHER_PRINCIPAL),
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &(path + "/conclude"),
            Some(dev_seed::OTHER_PRINCIPAL),
            Some(ORIGIN),
            Some(json!({"expected_decision_version":2,"verdict":"reverse","reason":"Quá muộn"}))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let row: (String, String) =
        sqlx::query_as("SELECT state,close_reason FROM work_appeals WHERE id=$1")
            .bind(Uuid::parse_str(id).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row, ("closed".into(), "withdrawn".into()));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn appeal_reserves_decision_and_concurrent_conclusions_apply_once(pool: PgPool) {
    let app = app(&pool).await;
    let revision = reject_for_appeal(&pool, &app).await;
    let path = format!(
        "/api/v1/works/{}/revisions/{revision}/appeals",
        dev_seed::SAMPLE_WORK
    );
    let (status, _, body) = call(
        &app,
        "POST",
        &path,
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(json!({"expected_decision_version":1})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "stale_decision");
    assert_eq!(
        call(
            &app,
            "POST",
            &path,
            Some(dev_seed::OTHER_PRINCIPAL),
            Some(ORIGIN),
            Some(json!({"expected_decision_version":2}))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let filed = file_appeal(&app, &revision).await;
    let id = filed["appeal"]["id"].as_str().unwrap();
    add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL),
        None,
    )
    .await
    .unwrap();
    let open = format!(
        "/api/v1/staff/moderation/works/{}/revisions/{revision}/cases",
        dev_seed::SAMPLE_WORK
    );
    let (status, _, body) = call(
        &app,
        "POST",
        &open,
        Some(dev_seed::OTHER_PRINCIPAL),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _, body) = call(
        &app,
        "GET",
        &format!("/api/v1/staff/moderation/appeals/{id}"),
        Some(dev_seed::OTHER_PRINCIPAL),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let conclude = format!("/api/v1/staff/moderation/appeals/{id}/conclude");
    let request = json!({"expected_decision_version":2,"verdict":"uphold","reason":"Giữ quyết định có căn cứ"});
    let (a, b) = tokio::join!(
        call(
            &app,
            "POST",
            &conclude,
            Some(dev_seed::OTHER_PRINCIPAL),
            Some(ORIGIN),
            Some(request.clone())
        ),
        call(
            &app,
            "POST",
            &conclude,
            Some(dev_seed::OTHER_PRINCIPAL),
            Some(ORIGIN),
            Some(request)
        )
    );
    assert!(
        matches!(
            (a.0, b.0),
            (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
        ),
        "{} {}",
        a.2,
        b.2
    );
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM work_revision_decision_history WHERE appeal_id=$1",
    )
    .bind(Uuid::parse_str(id).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn appeal_on_old_revision_never_overwrites_new_public_intent(pool: PgPool) {
    let app = app(&pool).await;
    let old = reject_for_appeal(&pool, &app).await;
    let filed = file_appeal(&app, &old).await;
    let id = filed["appeal"]["id"].as_str().unwrap();
    let work = dev_seed::SAMPLE_WORK;
    let (status,_,body)=call(&app,"PUT",&format!("/api/v1/drafts/{work}"),Some(dev_seed::SAMPLE_AUTHOR),Some(ORIGIN),Some(json!({"expected_version":1,"document": {"format":"markdown","source":"# Bản mới đang chờ\n\nNội dung mới"}}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status,_,body)=call(&app,"POST",&snapshots_path(work),Some(dev_seed::SAMPLE_AUTHOR),Some(ORIGIN),Some(json!({"command_key":"appeal-new-snapshot","expected_draft_version":2,"expected_metadata_version":1}))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let new_revision = json(&body)["revision_id"].as_str().unwrap().to_owned();
    let (status,_,body)=call(&app,"POST",&request_public_path(work),Some(dev_seed::SAMPLE_AUTHOR),Some(ORIGIN),Some(json!({"command_key":"appeal-new-intent","expected_generation":3,"revision_id":new_revision}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL),
        None,
    )
    .await
    .unwrap();
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/appeals/{id}/conclude"),
        Some(dev_seed::OTHER_PRINCIPAL),
        Some(ORIGIN),
        Some(json!({"expected_decision_version":2,"verdict":"reverse","reason":"Bản cũ phù hợp"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (intent, pointer): (Uuid, Option<Uuid>) = sqlx::query_as(
        "SELECT intent_revision_id,pointer_revision_id FROM work_publications WHERE work_id=$1",
    )
    .bind(work)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(intent.to_string(), new_revision);
    assert_ne!(
        pointer.map(|id| id.to_string()).as_deref(),
        Some(old.as_str())
    );
}

/// ADM-06: the worker has already claimed this snapshot when a human approves it.
/// After withdrawal and a policy change, only a person can decide the same revision.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn human_policy_rereview_keeps_authority_and_queues_exact_snapshot(pool: PgPool) {
    conclude_human_policy_rereview(pool, false).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn human_policy_rereview_accepts_scoped_moderator_conclusion(pool: PgPool) {
    conclude_human_policy_rereview(pool, true).await;
}

async fn conclude_human_policy_rereview(pool: PgPool, use_work_grant: bool) {
    use vink_app::domain::moderation::{EvaluationRefusal, WorkEvaluatorAnswer};
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job};

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let first = first_publication::exact_time(&pool, work).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    seat_admin(&pool, admin).await;
    let revision = snapshot(&app, work, "human-snapshot", 1).await;
    let generation = request_public(&app, work, &revision, 2, "human-submit").await;
    let late = claim_job(&pool, "in-flight", 60, None)
        .await
        .unwrap()
        .unwrap();
    let (status, body) = post(
        &app,
        &format!("/api/v1/staff/moderation/works/{work}/revisions/{revision}/cases"),
        admin,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case = json(&body)["case_id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/staff/moderation/works/cases/{case}");
    let (status, body) = post(
        &app,
        &format!("{path}/claim"),
        admin,
        json!({"expected_version":1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post(
        &app,
        &format!("{path}/conclude"),
        admin,
        json!({"expected_version":2,"verdict":"approved","reason":"Đã đọc bản gửi"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        finish_job(
            &pool,
            "in-flight",
            &late,
            Some(WorkEvaluatorAnswer::from_json(
                r#"{"verdict":"reject","reason_code":"harassment","message":"Lý do thử nghiệm."}"#
            )),
            0
        )
        .await
        .unwrap(),
        JobOutcome::Refused(EvaluationRefusal::Overridden)
    );
    let (status, body) = post(
        &app,
        &set_private_path(work),
        dev_seed::SAMPLE_AUTHOR,
        json!({"expected_generation":generation,"command_key":"human-private"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    sqlx::query("UPDATE work_publications SET policy_version=2 WHERE work_id=$1")
        .bind(work)
        .execute(&pool)
        .await
        .unwrap();
    let expected = json(&body)["generation"].as_i64().unwrap();
    request_public(&app, work, &revision, expected, "human-rereview").await;
    request_public(&app, work, &revision, expected, "human-rereview").await;
    let queue: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT revision_id,content_digest,decision_version FROM moderation_cases WHERE work_id=$1
           AND state='queued' AND origin='policy_rereview'",
    )
    .bind(work)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(queue, vec![(late.revision_id, late.content_digest, 3)]);
    assert!(
        claim_job(&pool, "another-worker", 60, None)
            .await
            .unwrap()
            .is_none()
    );
    type AuditRow = (i64, i64, String, Option<Uuid>, Option<Uuid>);
    let audit: Vec<AuditRow> = sqlx::query_as(
        "SELECT decision_version,policy_version,provenance_kind,actor_id,case_id FROM work_revision_decision_history
         WHERE revision_id=$1 AND decision_version >= 2 ORDER BY decision_version").bind(late.revision_id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        audit,
        vec![
            (
                2,
                1,
                "admin".into(),
                Some(admin),
                Some(Uuid::parse_str(&case).unwrap())
            ),
            (3, 2, "policy_rereview".into(), None, None)
        ]
    );
    let (status, cache, _) = call(&app, "GET", &public_read_path(work), None, None, None).await;
    assert_eq!(
        (status, cache.as_deref()),
        (StatusCode::NOT_FOUND, Some("no-store"))
    );
    let (review_case, case_version) = open_case(&pool, work).await;
    assert_eq!(case_version, 1);
    let (reviewer, basis, expected_grant) = if use_work_grant {
        let moderator = new_principal(&pool, "Người duyệt theo tác phẩm").await;
        let grant = appoint(&pool, moderator).await;
        (moderator, "moderator", Some(grant))
    } else {
        (admin, "admin", None)
    };
    let surface = if use_work_grant {
        "/api/v1"
    } else {
        "/api/v1/staff"
    };
    let path = format!("{surface}/moderation/works/cases/{review_case}");
    let claim = format!("{path}/claim");
    let (status, body) = post(
        &app,
        &claim,
        dev_seed::SAMPLE_AUTHOR,
        json!({"expected_version":1}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = post(&app, &claim, reviewer, json!({"expected_version":1})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // A claimed human case cannot be closed by a provider, by skipping a decision
    // version, or under a stale policy. All probes run on the reviewed snapshot.
    for (kind, version, policy) in [
        ("ai_approved", 4_i64, 2_i64),
        ("admin", 5, 2),
        ("admin", 4, 1),
    ] {
        let human = kind == "admin";
        let error = sqlx::query(
            "UPDATE work_revision_moderation SET moderation='approved',provenance_kind=$2,
                    decision_version=$3, policy_version=$4, admin_actor=$5, admin_verdict=$6, admin_reason=$7
             WHERE revision_id=$1",
        )
        .bind(late.revision_id).bind(kind).bind(version).bind(policy)
        .bind(human.then_some(admin)).bind(human.then_some("approve")).bind(human.then_some("Đã đọc"))
        .execute(&pool).await.unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some("work_human_rereview_transition")
        );
    }

    // Simulate a faulty audit writer dropping the link to the actual concluded
    // case. The case update, verdict, audit and public pointer must roll back.
    sqlx::raw_sql(
        "CREATE FUNCTION test_omit_case_id() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN NEW.case_id := NULL; RETURN NEW; END $$;
        CREATE TRIGGER omit_case BEFORE INSERT ON work_revision_decision_history FOR EACH ROW
        WHEN (NEW.decision_version=4) EXECUTE FUNCTION test_omit_case_id()",
    )
    .execute(&pool)
    .await
    .unwrap();
    let conclude = format!("{path}/conclude");
    let verdict =
        json!({"expected_version":2,"verdict":"approved","reason":"Đã duyệt theo policy mới"});
    let (status, body) = post(&app, &conclude, reviewer, verdict.clone()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    let untouched: (String, i64, i64, bool) = sqlx::query_as(
        "SELECT c.state,c.version,m.decision_version, p.pointer_revision_id IS NULL
         FROM moderation_cases c JOIN work_revision_moderation m USING (work_id,revision_id)
         JOIN work_publications p USING (work_id) WHERE c.id=$1",
    )
    .bind(review_case)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(untouched, ("claimed".into(), 2, 3, true));
    sqlx::query("DROP TRIGGER omit_case ON work_revision_decision_history")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = post(&app, &conclude, reviewer, verdict).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let final_audit: (i64, String, Uuid, Uuid, Uuid, Option<Uuid>) = sqlx::query_as(
        "SELECT h.policy_version,h.provenance_kind,h.actor_id,h.case_id,p.pointer_revision_id,h.moderator_grant_id
           FROM work_revision_decision_history h JOIN work_publications p USING (work_id)
          WHERE h.revision_id=$1 AND h.decision_version=4",
    ).bind(late.revision_id).fetch_one(&pool).await.unwrap();
    assert_eq!(
        final_audit,
        (
            2,
            basis.into(),
            reviewer,
            review_case,
            late.revision_id,
            expected_grant
        )
    );
    assert_eq!(first_publication::exact_time(&pool, work).await, first);
}

// ---------------------------------------------------------------------------
// #536: the owner's bootstrap of 25/11/2026 runs the scripted mock approve by default in every
// profile, production included. These tests use the production settings the worker builds from
// an empty environment (or the explicit opt-out) and the real claim/finish path.
// ---------------------------------------------------------------------------

fn production_settings(
    pairs: &'static [(&'static str, &'static str)],
) -> vink_worker::evaluation_worker::EvaluationSettings {
    let mut settings = vink_worker::evaluation_worker::EvaluationSettings::from_lookup(
        vink_app::config::Profile::Production,
        |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        },
    )
    .unwrap();
    settings.retry_backoff = std::time::Duration::ZERO;
    settings
}

async fn automation_state(pool: &PgPool) -> (String, i64) {
    sqlx::query_as("SELECT mode, version FROM moderation_automation_state WHERE id = 1")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn public_pointer(pool: &PgPool, work: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT revision_id FROM publications WHERE work_id = $1")
        .bind(work)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn set_automation(app: &Router, admin: Uuid, expected: i64, mode: &str) {
    let (status, body) = post(
        app,
        "/api/v1/staff/moderation/automation/mode",
        admin,
        json!({ "expected_version": expected, "mode": mode, "reason": "Bảo trì" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// AC-01, AC-02, AC-04: with no variable, the production worker approves a valid request-public
/// and exactly that revision becomes public through the real reader. Saving a draft and taking
/// a snapshot create no job. The decision traces to the job whose bound scenario names the mock.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn production_default_mock_approves_exactly_the_submitted_revision(pool: PgPool) {
    use vink_app::domain::moderation::AppliedEvaluation;
    use vink_app::persistence::evaluation::JobOutcome;

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let settings = production_settings(&[]);
    let jobs = "SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1";

    let vink = vink_app::application::Vink::new(vink_app::persistence::PgStore::new(pool.clone()));
    vink.save_draft(
        author(),
        save(
            WorkId::from_uuid(work),
            1,
            "Bản gửi thử",
            doc(&[&["Một khổ thơ mới,", "chưa ai đọc."]]),
        ),
    )
    .await
    .unwrap();
    let r2 = snapshot(&app, work, "mock-snapshot", 2).await;
    let r2_id = Uuid::parse_str(&r2).unwrap();
    assert_eq!(
        scalar_i64(&pool, jobs, work).await,
        0,
        "no job before request-public"
    );
    assert!(
        EvaluationWorker::pass(&pool, "mock", &settings)
            .await
            .unwrap()
            .is_none()
    );
    assert_ne!(public_pointer(&pool, work).await, Some(r2_id));

    request_public(&app, work, &r2, 2, "mock-submit").await;
    assert_ne!(
        public_pointer(&pool, work).await,
        Some(r2_id),
        "nothing is public before the verdict"
    );
    let outcome = EvaluationWorker::pass(&pool, "mock", &settings)
        .await
        .unwrap();
    assert_eq!(
        outcome,
        Some(JobOutcome::Applied(AppliedEvaluation::Published))
    );
    assert_eq!(public_pointer(&pool, work).await, Some(r2_id));
    let (status, page) = reader_status(&app, work).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["status"], "published");
    assert_eq!(page["revision_id"], r2);
    let (status, _, body) = call(&app, "GET", &public_read_path(work), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["title"], "Bản gửi thử");

    let stored: String = sqlx::query_scalar("SELECT evaluator_message FROM work_revision_decision_history WHERE revision_id=$1 AND moderation='approved'")
        .bind(r2_id).fetch_one(&pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let guarded = sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261207000000_work_evaluator_message.down.sql"
    ))
    .execute(&mut *conn)
    .await
    .unwrap_err();
    assert!(guarded.to_string().contains("preserve history"));
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    drop(conn);
    assert!(stored.contains("thử nghiệm"));
    assert!(!body.contains(&stored));
    for route in ["state", "review"] {
        let path = format!("/api/v1/works/{work}/publication/{route}");
        let (status, _, body) = call(
            &app,
            "GET",
            &path,
            Some(dev_seed::SAMPLE_AUTHOR),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(&stored));
        let (status, _, body) = call(
            &app,
            "GET",
            &path,
            Some(dev_seed::OTHER_PRINCIPAL),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(!body.contains(&stored));
    }

    // Provenance: history row → evaluation id → job bound to the scripted `approve` on claim.
    type Trace = (i64, String, Option<String>, String, String);
    let trace: Vec<Trace> = sqlx::query_as(
        "SELECT h.decision_version, h.moderation, h.provenance_kind, j.state, j.scenario
           FROM work_revision_decision_history h
           JOIN work_evaluation_jobs j ON j.id = h.evaluation_id
          WHERE h.revision_id = $1
          ORDER BY h.decision_version",
    )
    .bind(r2_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        trace,
        vec![
            (
                1,
                "pending".into(),
                None,
                "applied".into(),
                "approve".into()
            ),
            (
                2,
                "approved".into(),
                Some("ai_approved".into()),
                "applied".into(),
                "approve".into()
            ),
        ]
    );
    assert_eq!(
        automation_state(&pool).await,
        ("enabled".into(), 1),
        "the worker never writes the automation mode"
    );
}

/// AC-03 (MOD-14): an admin pause wins over the default mock and survives a restart; re-enabling
/// does not hand a rerouted job back to the evaluator.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn admin_pause_wins_over_the_default_mock_across_restarts(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = new_principal(&pool, "Quản trị").await;
    seat_admin(&pool, admin).await;
    let r2 = snapshot(&app, work, "pause-snapshot", 1).await;
    let r2_id = Uuid::parse_str(&r2).unwrap();
    request_public(&app, work, &r2, 2, "pause-submit").await;
    set_automation(&app, admin, 1, "paused").await;

    // Two worker starts with the bootstrap defaults: nothing is claimed or decided.
    for worker in ["first-start", "after-restart"] {
        let settings = production_settings(&[]);
        assert!(
            EvaluationWorker::pass(&pool, worker, &settings)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(automation_state(&pool).await, ("paused".into(), 2));
    }
    assert_ne!(public_pointer(&pool, work).await, Some(r2_id));
    assert_eq!(
        scalar_i64(
            &pool,
            "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND origin = 'automation_paused' AND state = 'queued'",
            work
        )
        .await,
        1
    );

    set_automation(&app, admin, 2, "enabled").await;
    assert!(
        EvaluationWorker::pass(&pool, "re-enabled", &production_settings(&[]))
            .await
            .unwrap()
            .is_none(),
        "the rerouted job stays with people"
    );
    assert_ne!(public_pointer(&pool, work).await, Some(r2_id));
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM work_revision_moderation WHERE work_id = $1 AND moderation = 'pending' AND provenance_kind IS NULL", work).await,
        1
    );
}

/// AC-01, AC-03, AC-04: `VINK_EVALUATOR=manual` keeps the consumer running and sends the job to
/// people instead of leaving it open, and it never reuses a scenario bound while the mock ran.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn manual_mode_routes_to_people_and_ignores_a_bound_mock_verdict(pool: PgPool) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job};

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let mock = production_settings(&[]);
    let manual = production_settings(&[("VINK_EVALUATOR", "manual")]);
    let r2 = snapshot(&app, work, "manual-snapshot", 1).await;
    let r2_id = Uuid::parse_str(&r2).unwrap();
    request_public(&app, work, &r2, 2, "manual-submit").await;

    // The mock claims (binding `approve`) and dies before finishing; the operator switches to
    // manual and the lease expires.
    let lost = claim_job(&pool, "mock-crashed", 30, mock.default_scenario())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lost.scenario.as_deref(), Some("approve"));
    sqlx::query(
        "UPDATE work_evaluation_jobs SET lease_expires_at = now() - interval '1 second' WHERE id = $1",
    )
    .bind(lost.id)
    .execute(&pool)
    .await
    .unwrap();
    let outcome = EvaluationWorker::pass(&pool, "manual", &manual)
        .await
        .unwrap();
    assert_eq!(outcome, Some(JobOutcome::Rerouted));
    assert_ne!(public_pointer(&pool, work).await, Some(r2_id));
    let state: String = sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE id = $1")
        .bind(lost.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "rerouted");
    assert_eq!(
        scalar_i64(
            &pool,
            "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND origin = 'evaluator_uncertain' AND state = 'queued'",
            work
        )
        .await,
        1
    );
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM work_revision_decision_history WHERE work_id = $1 AND provenance_kind LIKE 'ai_%'", work).await,
        0,
        "no evaluator decision is recorded"
    );
}

/// AC-03: production honours only `approve`; another verdict bound to a job goes to people
/// rather than rejecting anything.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn production_mock_never_applies_a_non_approve_verdict(pool: PgPool) {
    use vink_app::persistence::evaluation::JobOutcome;

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let r2 = snapshot(&app, work, "reject-snapshot", 1).await;
    request_public(&app, work, &r2, 2, "reject-submit").await;
    set_scenario(&pool, work, "reject").await;
    let outcome = EvaluationWorker::pass(&pool, "mock", &production_settings(&[]))
        .await
        .unwrap();
    assert_eq!(outcome, Some(JobOutcome::Rerouted));
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM work_revision_moderation WHERE work_id = $1 AND moderation = 'rejected'", work).await,
        0
    );
    assert_eq!(
        scalar_i64(
            &pool,
            "SELECT count(*) FROM moderation_cases WHERE work_id = $1 AND state = 'queued'",
            work
        )
        .await,
        1
    );
}

/// An in-flight evaluator and review snapshot lose authority when the author sets private.
/// A human conclusion also keeps a leased worker from superseding that decision.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn default_mock_never_publishes_after_withdrawal_or_human_decision(pool: PgPool) {
    use vink_app::domain::moderation::EvaluationRefusal;
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job, scripted_outcome};

    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = dev_seed::OTHER_PRINCIPAL;
    seat_admin(&pool, admin).await;
    let settings = production_settings(&[]);
    let r2 = snapshot(&app, work, "fence-snapshot", 1).await;
    let r2_id = Uuid::parse_str(&r2).unwrap();

    // The worker has already read the exact submitted snapshot and holds its lease.
    let generation = request_public(&app, work, &r2, 2, "fence-submit").await;
    let in_flight = claim_job(&pool, "mock", 60, settings.default_scenario())
        .await
        .unwrap()
        .unwrap();
    let open_path = format!("/api/v1/staff/moderation/works/{work}/revisions/{r2}/cases");
    let (status, body) = post(&app, &open_path, admin, json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case = json(&body)["case_id"].as_str().unwrap().to_owned();
    let detail = format!("/api/v1/staff/moderation/works/cases/{case}");
    let (status, _, body) = call(&app, "GET", &detail, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post(
        &app,
        &set_private_path(work),
        dev_seed::SAMPLE_AUTHOR,
        json!({ "expected_generation": generation, "command_key": "fence-private" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let generation = json(&body)["generation"].as_i64().unwrap();
    let late_approval = scripted_outcome(&in_flight, settings.honoured_scenarios());
    assert!(late_approval.is_some());
    assert_eq!(
        finish_job(&pool, "mock", &in_flight, late_approval, 0)
            .await
            .unwrap(),
        JobOutcome::Stale
    );
    let (status, _, body) = call(&app, "GET", &detail, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(
        EvaluationWorker::pass(&pool, "mock", &settings)
            .await
            .unwrap()
            .is_none()
    );
    assert_ne!(public_pointer(&pool, work).await, Some(r2_id));

    // Submitted again; the mock claims as `pass` does, then an admin rejects first.
    request_public(&app, work, &r2, generation, "fence-resubmit").await;
    let claim = claim_job(&pool, "mock", 60, settings.default_scenario())
        .await
        .unwrap()
        .unwrap();
    let (status, body) = post(
        &app,
        &format!("/api/v1/staff/moderation/works/{work}/revisions/{r2}/cases"),
        admin,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case = json(&body)["case_id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/staff/moderation/works/cases/{case}");
    let (status, body) = post(
        &app,
        &format!("{path}/claim"),
        admin,
        json!({ "expected_version": 1 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post(
        &app,
        &format!("{path}/conclude"),
        admin,
        json!({ "expected_version": 2, "verdict": "rejected", "reason": "Vi phạm chính sách" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let verdict = scripted_outcome(&claim, settings.honoured_scenarios());
    assert!(verdict.is_some(), "the mock would approve");
    assert_eq!(
        finish_job(&pool, "mock", &claim, verdict, 0).await.unwrap(),
        JobOutcome::Refused(EvaluationRefusal::Overridden)
    );
    assert_ne!(public_pointer(&pool, work).await, Some(r2_id));
    let last: (String, String) = sqlx::query_as(
        "SELECT moderation, provenance_kind FROM work_revision_moderation WHERE revision_id = $1",
    )
    .bind(r2_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(last, ("rejected".into(), "admin".into()));
}

#[sqlx::test(migrations = false)]
async fn evaluator_message_upgrades_legacy_decisions_without_backfill(pool: PgPool) {
    use vink_app::persistence::MIGRATOR;
    let previous = sqlx::migrate::Migrator::with_migrations(
        MIGRATOR
            .iter()
            .filter(|m| m.version < EVALUATOR_MESSAGE_MIGRATION)
            .cloned()
            .collect(),
    );
    previous.run(&pool).await.unwrap();
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let rev = dev_seed::SAMPLE_REVISION;
    // The actual previous schema accepts evaluator decisions with just a verdict and policy code.
    for (version, outcome, provenance, code) in [
        (12_i64, "approved", "ai_approved", None),
        (13, "rejected", "ai_rejected", Some("safety_policy")),
    ] {
        sqlx::query("INSERT INTO work_revision_decision_history
           (id,work_id,revision_id,decision_version,moderation,policy_version,provenance_kind,policy_reason_code,evaluation_id)
           VALUES ($1,$2,$3,$4,$5,1,$6,$7,$8)").bind(Uuid::now_v7()).bind(work).bind(rev).bind(version)
           .bind(outcome).bind(provenance).bind(code).bind(Uuid::now_v7()).execute(&pool).await.unwrap();
    }
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM work_revision_decision_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(evaluator_message) FROM work_revision_decision_history",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (before, 0));
    let (status, _, body) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{work}/publication/review"),
        Some(dev_seed::SAMPLE_AUTHOR),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let data = json(&body);
    for (version, code) in [(12, None), (13, Some("safety_policy"))] {
        let d = data["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["decision_version"] == version)
            .unwrap();
        assert!(d["reason_message"].is_null());
        assert_eq!(d["reason_code"].as_str(), code);
    }
    let bad = sqlx::query("UPDATE work_revision_decision_history SET evaluator_message='<invalid>' WHERE work_id=$1 AND decision_version=12")
        .bind(work).execute(&pool).await.unwrap_err();
    assert_eq!(
        bad.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261207000000_work_evaluator_message.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn inconclusive_evaluations_emit_neither_message_nor_decision_notice(pool: PgPool) {
    let app = app(&pool).await;
    vink_app::persistence::notification::set_activation(&pool, true, "#638 controls")
        .await
        .unwrap();
    let work = dev_seed::SAMPLE_WORK;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let mut draft_version = 1;
    let mut generation = 2;
    for scenario in ["invalid_output", "needs_admin", "provider_error", "timeout"] {
        vink.save_draft(
            author(),
            save(
                WorkId::from_uuid(work),
                draft_version,
                scenario,
                doc(&[&[scenario]]),
            ),
        )
        .await
        .unwrap();
        draft_version += 1;
        let revision = snapshot(&app, work, &format!("snapshot-{scenario}"), draft_version).await;
        generation = request_public(
            &app,
            work,
            &revision,
            generation,
            &format!("submit-{scenario}"),
        )
        .await;
        set_scenario(&pool, work, scenario).await;
        let attempts = if matches!(scenario, "timeout" | "provider_error") {
            3
        } else {
            1
        };
        for _ in 0..attempts {
            assert!(
                EvaluationWorker::run_once(&pool, "worker-control")
                    .await
                    .unwrap()
            );
        }
        assert!(
            !EvaluationWorker::run_once(&pool, "worker-control")
                .await
                .unwrap()
        );
        let (status, _, body) = call(
            &app,
            "GET",
            &format!("/api/v1/works/{work}/publication/state"),
            Some(dev_seed::SAMPLE_AUTHOR),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let data = json(&body);
        let row = data["revisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["revision_id"] == revision)
            .unwrap();
        assert!(
            matches!(row["moderation"].as_str(), Some("pending" | "needs_admin")),
            "{scenario}: {row}"
        );
        assert!(row["reason_message"].is_null());
        assert_ne!(data["pointer"]["revision_id"], revision);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM notification_events WHERE event_type='work.moderation.decided'").fetch_one(&pool).await.unwrap(),0);
        let (status, body) = post(
            &app,
            &set_private_path(work),
            dev_seed::SAMPLE_AUTHOR,
            json!({"expected_generation":generation,"command_key":format!("private-{scenario}")}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        generation = json(&body)["generation"].as_i64().unwrap();
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_moderation_history_and_proactive_correction_preserve_newer_pointer(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let author = dev_seed::SAMPLE_AUTHOR;
    let admin = dev_seed::OTHER_PRINCIPAL;
    seat_admin(&pool, admin).await;
    vink_app::persistence::notification::set_activation(&pool, true, "#798 test")
        .await
        .unwrap();
    let history_path = format!("/api/v1/staff/moderation/history/works/{work}");
    let r1 = dev_seed::SAMPLE_REVISION;
    let r2 = reject_for_appeal(&pool, &app).await;
    let filed = file_appeal(&app, &r2).await;
    let appeal_id = filed["appeal"]["id"].as_str().unwrap();
    let (status, _, body) = call(
        &app, "PUT", &format!("/api/v1/drafts/{work}"), Some(author), Some(ORIGIN),
        Some(json!({"expected_version":1,"document": {"format":"markdown","source":"# Bản công khai ba\n\nThân bài ba cần bảo vệ."}})),
    ).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let r3 = snapshot(&app, work, "history-snapshot-three", 2).await;
    let generation = request_public(&app, work, &r3, 3, "history-submit-three").await;
    set_scenario(&pool, work, "approve").await;
    assert!(
        EvaluationWorker::run_once(&pool, "history-worker")
            .await
            .unwrap()
    );

    let (status, _, body) = call(
        &app, "PUT", &format!("/api/v1/drafts/{work}"), Some(author), Some(ORIGIN),
        Some(json!({"expected_version":2,"document": {"format":"markdown","source":"# Đang viết riêng\n\nNháp riêng không được xuất ra."}})),
    ).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let private = snapshot(&app, work, "history-private-snapshot", 3).await;
    for (actor, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(author), StatusCode::FORBIDDEN),
    ] {
        let (status, cache, _) = call(&app, "GET", &history_path, actor, None, None).await;
        assert_eq!((status, cache.as_deref()), (expected, Some("no-store")));
    }
    let (status, _, _) = call(
        &app,
        "GET",
        &history_path.replace("/staff", ""),
        Some(admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let correction = |revision: &str| {
        format!("/api/v1/staff/moderation/works/{work}/revisions/{revision}/corrections")
    };
    let payload = json!({"expected_decision_version":2,"verdict":"rejected","reason":"Quyết định cũ cần sửa."});
    let stale_auth = exchange(
        &app,
        Request::builder()
            .method("POST")
            .uri(correction(&r1.to_string()))
            .header(
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=stale-staff-{admin}"),
            )
            .header(header::ORIGIN, STAFF_ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(stale_auth.status(), StatusCode::FORBIDDEN);
    let bytes = stale_auth.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["code"],
        "reauthentication_required"
    );
    let (status, body) = post(
        &app,
        &correction(&r2),
        admin,
        json!({"expected_decision_version":2,"verdict":"approved","reason":"Đã đọc lại."}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "appeal_open");
    let (status, _) = post(&app, &correction(&private), admin, payload.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        &app,
        &correction(&r1.to_string()),
        admin,
        json!({"expected_decision_version":2,"verdict":"rejected","reason":" "}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let r1_path = correction(&r1.to_string());
    let (left, right) = tokio::join!(
        post(&app, &r1_path, admin, payload.clone()),
        post(&app, &r1_path, admin, payload)
    );
    let (accepted, conflict) = if left.0 == StatusCode::OK {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(accepted.0, StatusCode::OK, "{}", accepted.1);
    assert_eq!(conflict.0, StatusCode::CONFLICT, "{}", conflict.1);
    assert_eq!(json(&conflict.1)["error"]["code"], "stale_decision");
    let notices: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification_events WHERE event_type='work.moderation.decided'
         AND envelope::jsonb->'target'->>'revision_id' = $1",
    )
    .bind(r1.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        notices, 0,
        "correction of the old revision is recorded without a notice"
    );
    let result = json(&accepted.1);
    assert_eq!(
        result,
        json!({"work_id":work,"revision_id":r1,"decision_version":3,"outcome":"rejected"})
    );
    let (status, _, body) = call(&app, "GET", &public_read_path(work), None, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["revision_id"], r3);

    let (status, cache, body) = call(&app, "GET", &history_path, Some(admin), None, None).await;
    assert_eq!(
        (status, cache.as_deref()),
        (StatusCode::OK, Some("no-store")),
        "{body}"
    );
    let wire = json(&body);
    let events = wire["events"].as_array().unwrap();
    let r1_events: Vec<_> = events
        .iter()
        .filter(|e| e["revision_id"] == r1.to_string())
        .collect();
    assert_eq!(r1_events.len(), 2);
    assert_eq!(r1_events[0]["action"], "approve");
    assert_eq!(r1_events[0]["missing_legacy_evidence"], true);
    assert_eq!(r1_events[0]["actor_id"], Value::Null);
    assert_eq!(r1_events[1]["action"], "correction");
    assert_eq!(r1_events[1]["source_kind"], "human");
    assert_eq!(r1_events[1]["actor_id"], admin.to_string());
    assert_eq!(r1_events[1]["publicly_withdrawn"], false);
    let (status, _, audit) = call(
        &app,
        "GET",
        "/api/v1/staff/system/audit?action_kind=correction",
        Some(admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    let event = &json(&audit)["items"][0];
    assert_eq!(event["target_type"], "work_revision");
    assert_eq!(event["target_id"], r1.to_string());
    assert_eq!(event["actor_id"], admin.to_string());
    assert!(event.get("reason").is_none());
    assert_eq!(event["actor"]["principal_id"], admin.to_string());
    assert_eq!(event["actor_role"], "admin");
    let (status, _, audit) = call(
        &app,
        "GET",
        "/api/v1/staff/system/audit?action_kind=appeal_filed&target_type=appeal",
        Some(admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert_eq!(json(&audit)["items"][0]["target_id"], appeal_id);
    assert_eq!(json(&audit)["items"][0]["actor_role"], "author");
    assert_eq!(wire["work_title"], "Bản công khai ba");
    assert_eq!(wire["work_author"]["principal_id"], author.to_string());
    assert_eq!(r1_events[1]["actor"]["principal_id"], admin.to_string());
    assert_eq!(r1_events[1]["actor_role"], "admin");
    assert!(r1_events[0].get("actor").is_none() && r1_events[0].get("actor_role").is_none());
    // The appeal keeps the title it was filed against although a newer revision is public.
    let detail = format!("/api/v1/staff/moderation/appeals/{appeal_id}");
    let (status, _, detail) = call(&app, "GET", &detail, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let detail = json(&detail);
    assert_eq!(detail["appeal"]["title"], detail["title"]);
    assert_ne!(detail["appeal"]["title"], wire["work_title"]);
    assert_eq!(
        detail["appeal"]["appellant"]["principal_id"],
        author.to_string()
    );
    let queue = "/api/v1/staff/moderation/appeals/page";
    let (status, _, queue) = call(&app, "GET", queue, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{queue}");
    assert_eq!(json(&queue)["items"], json!([detail["appeal"]]));
    // MOD-04: the author's own read of the same appeal names nobody.
    let own = format!("/api/v1/works/{work}/appeals");
    let (status, _, own) = call(&app, "GET", &own, Some(author), None, None).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert!(own.contains(appeal_id) && !own.contains("appellant") && !own.contains("actor"));
    assert!(events.iter().any(|e| e["revision_id"] == r3
        && e["source_kind"] == "ai_mock"
        && e["author_message"].is_string()));
    assert!(
        events
            .iter()
            .any(|e| e["action"] == "appeal_filed" && e["appeal_id"] == appeal_id)
    );
    assert!(
        !body.contains(&private) && !body.contains("Nháp riêng") && !body.contains("Thân bài ba")
    );

    // "Only me" hides the title and the author from history before any deletion does.
    let (status, body) = post(
        &app,
        &set_private_path(work),
        author,
        json!({"command_key":"private-after-history","expected_generation":generation}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let generation = json(&body)["generation"].as_i64().unwrap();
    let (status, _, body) = call(&app, "GET", &history_path, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let wire = json(&body);
    assert!(wire.get("work_title").is_none() && wire.get("work_author").is_none());
    assert!(!body.contains("Bản công khai ba"));

    let (status, body) = post(
        &app,
        &format!("/api/v1/works/{work}/delete"),
        author,
        json!({"command_key":"delete-after-history","expected_generation":generation}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = call(&app, "GET", &history_path, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let wire = json(&body);
    assert!(
        wire["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["reason"].is_null() && e["author_message"].is_null())
    );
    assert!(!body.contains("Thân bài ba") && !body.contains("Đang viết riêng"));
    assert!(wire.get("work_title").is_none() && wire.get("work_author").is_none());
    let (status, _) = post(&app, &r1_path, admin, json!({"expected_decision_version":3,"verdict":"approved","reason":"Không khôi phục nội dung đã xóa."})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// `VINK_EVALUATOR=openai-moderation`: the production settings and the real claim/finish path
// against a fake provider on loopback. No test reaches OpenAI.
// ---------------------------------------------------------------------------

async fn openai_app(pool: &PgPool) -> Router {
    use vink_app::domain::moderation::automation::EvaluatorReadiness;
    seed(pool).await;
    router_with_store(
        pool,
        PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::OpenAiUnqualified),
    )
}

struct FakeOpenAi {
    client: vink_worker::openai_moderation::OpenAiModeration,
    /// Request bodies, in order.
    sent: std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>>,
    key: std::path::PathBuf,
}

impl Drop for FakeOpenAi {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.key);
    }
}

impl FakeOpenAi {
    async fn start(status: StatusCode, flagged: bool) -> Self {
        use std::os::unix::fs::PermissionsExt as _;
        let key = std::env::temp_dir().join(format!("vink-openai-pg-{}", Uuid::now_v7()));
        std::fs::write(&key, "sk-fixture_key").unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = sent.clone();
        let router = Router::new().fallback(move |body: String| {
            log.lock().unwrap().push(json(&body));
            let answer = json!({"id":"modr-fixture","model":"omni-moderation-latest","results": [
                {"flagged": flagged, "categories": {
                    "sexual": false, "sexual/minors": false,
                    "harassment": false, "harassment/threatening": false,
                    "hate": false, "hate/threatening": false,
                    "illicit": false, "illicit/violent": false,
                    "self-harm": false, "self-harm/intent": false, "self-harm/instructions": false,
                    "violence": flagged, "violence/graphic": false
                }}
            ]});
            async move { (status, answer.to_string()) }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = vink_worker::openai_moderation::OpenAiModeration::loopback(
            key.clone(),
            listener.local_addr().unwrap(),
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { client, sent, key }
    }

    async fn pass(&self, pool: &PgPool) -> Option<vink_app::persistence::evaluation::JobOutcome> {
        let settings = production_settings(&[("VINK_EVALUATOR", "openai-moderation")]);
        EvaluationWorker::pass_with(pool, "openai", &settings, Some(&self.client))
            .await
            .unwrap()
    }

    fn calls(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

/// Decision rows of a revision after submission: moderation, reason code, evaluator kind, model.
async fn evaluator_trace(
    pool: &PgPool,
    revision: Uuid,
) -> Vec<(String, Option<String>, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT moderation, policy_reason_code, evaluator_kind, evaluator_model
           FROM work_revision_decision_history
          WHERE revision_id = $1 AND moderation <> 'pending'
          ORDER BY decision_version",
    )
    .bind(revision)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn case_origins(pool: &PgPool, revision: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT origin FROM moderation_cases WHERE revision_id = $1 AND state = 'queued'",
    )
    .bind(revision)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// A clean answer publishes exactly the submitted revision, and only its text leaves Vink: a draft
/// saved later is never sent. History names the model.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_moderation_publishes_a_clean_submission_and_sends_only_its_text(pool: PgPool) {
    use vink_app::domain::moderation::AppliedEvaluation;
    use vink_app::persistence::evaluation::JobOutcome;

    let app = openai_app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let openai = FakeOpenAi::start(StatusCode::OK, false).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let draft =
        |version, title, line| save(WorkId::from_uuid(work), version, title, doc(&[&[line]]));
    vink.save_draft(author(), draft(1, "Bản gửi", "Câu thơ đã gửi."))
        .await
        .unwrap();
    let revision = snapshot(&app, work, "openai-snapshot", 2).await;
    let id = Uuid::parse_str(&revision).unwrap();
    assert_eq!(
        openai.pass(&pool).await,
        None,
        "a snapshot is not a submission"
    );
    request_public(&app, work, &revision, 2, "openai-submit").await;

    vink.save_draft(author(), draft(2, "Nháp riêng", "Câu chưa gửi ai."))
        .await
        .unwrap();

    assert_eq!(
        openai.pass(&pool).await,
        Some(JobOutcome::Applied(AppliedEvaluation::Published))
    );
    assert_eq!(public_pointer(&pool, work).await, Some(id));
    assert_eq!(
        evaluator_trace(&pool, id).await,
        vec![(
            "approved".into(),
            None,
            Some("ai_real".into()),
            Some("omni-moderation-latest".into())
        )]
    );
    assert_eq!(openai.calls(), 1);
    let sent = openai.sent.lock().unwrap()[0].to_string();
    assert!(sent.contains("Câu thơ đã gửi."), "{sent}");
    assert!(!sent.contains("Câu chưa gửi ai."), "{sent}");
    for private in [work, id, dev_seed::SAMPLE_AUTHOR] {
        assert!(!sent.contains(&private.to_string()), "{sent}");
    }
}

/// A flagged submission is neither published nor rejected: people decide.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_moderation_hands_a_flagged_submission_to_people(pool: PgPool) {
    let app = openai_app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let openai = FakeOpenAi::start(StatusCode::OK, true).await;
    let revision = snapshot(&app, work, "flagged-snapshot", 1).await;
    let id = Uuid::parse_str(&revision).unwrap();
    request_public(&app, work, &revision, 2, "flagged-submit").await;
    assert!(openai.pass(&pool).await.is_some());
    assert_ne!(public_pointer(&pool, work).await, Some(id));
    let trace = evaluator_trace(&pool, id).await;
    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0].0, "needs_admin");
    assert_eq!(trace[0].2.as_deref(), Some("ai_real"));
    assert_eq!(case_origins(&pool, id).await, ["evaluator_uncertain"]);
}

/// A rate limit or outage retries three times and then waits for people; it never approves.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_moderation_failures_end_in_the_human_queue(pool: PgPool) {
    use vink_app::persistence::evaluation::JobOutcome;

    let app = openai_app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let openai = FakeOpenAi::start(StatusCode::TOO_MANY_REQUESTS, false).await;
    let revision = snapshot(&app, work, "limited-snapshot", 1).await;
    let id = Uuid::parse_str(&revision).unwrap();
    request_public(&app, work, &revision, 2, "limited-submit").await;
    for expected in [
        Some(JobOutcome::Retried),
        Some(JobOutcome::Retried),
        Some(JobOutcome::Exhausted),
        None,
    ] {
        assert_eq!(openai.pass(&pool).await, expected);
    }
    assert_eq!(openai.calls(), 3);
    assert_ne!(public_pointer(&pool, work).await, Some(id));
    assert!(evaluator_trace(&pool, id).await.is_empty());
    assert_eq!(case_origins(&pool, id).await, ["retries_exhausted"]);
}

/// A pause or a withdrawal that commits after the claim stops the text from leaving, and a
/// worker without a provider sends the job to people instead of approving.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_moderation_reads_no_text_after_a_pause_or_withdrawal(pool: PgPool) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, submitted_text};

    let app = openai_app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let admin = dev_seed::OTHER_PRINCIPAL;
    seat_admin(&pool, admin).await;
    let revision = snapshot(&app, work, "stop-snapshot", 1).await;
    let generation = request_public(&app, work, &revision, 2, "stop-submit").await;
    let claim = claim_job(&pool, "openai", 60, None).await.unwrap().unwrap();
    assert!(
        submitted_text(&pool, "openai", &claim)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        submitted_text(&pool, "other", &claim)
            .await
            .unwrap()
            .is_none()
    );
    let (status, body) = post(
        &app,
        &set_private_path(work),
        dev_seed::SAMPLE_AUTHOR,
        json!({"expected_generation": generation, "command_key": "stop-private"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        submitted_text(&pool, "openai", &claim)
            .await
            .unwrap()
            .is_none()
    );

    let generation = json(&body)["generation"].as_i64().unwrap();
    request_public(&app, work, &revision, generation, "stop-again").await;
    let claim = claim_job(&pool, "openai", 60, None).await.unwrap().unwrap();
    set_automation(&app, admin, 1, "paused").await;
    assert!(
        submitted_text(&pool, "openai", &claim)
            .await
            .unwrap()
            .is_none()
    );
    set_automation(&app, admin, 2, "enabled").await;

    let next = snapshot(&app, work, "no-provider", 1).await;
    let generation: i64 =
        sqlx::query_scalar("SELECT generation FROM work_publications WHERE work_id = $1")
            .bind(work)
            .fetch_one(&pool)
            .await
            .unwrap();
    request_public(&app, work, &next, generation, "no-provider-submit").await;
    let settings = production_settings(&[("VINK_EVALUATOR", "openai-moderation")]);
    assert_eq!(
        EvaluationWorker::pass(&pool, "openai", &settings)
            .await
            .unwrap(),
        Some(JobOutcome::Rerouted)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_does_not_collect_old_mock_submissions(pool: PgPool) {
    use vink_app::persistence::evaluation::JobOutcome;
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let fake = FakeOpenAi::start(StatusCode::OK, false).await;
    let revision = snapshot(&app, work, "legacy-snapshot", 1).await;
    request_public(&app, work, &revision, 2, "legacy-submit").await;
    assert_eq!(fake.pass(&pool).await, Some(JobOutcome::Rerouted));
    assert_eq!(fake.calls(), 0);
    assert_eq!(
        case_origins(&pool, Uuid::parse_str(&revision).unwrap()).await,
        ["evaluator_uncertain"]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_retry_never_inherits_mock_approval_after_rollback(pool: PgPool) {
    use vink_app::persistence::evaluation::JobOutcome;
    let app = openai_app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let fake = FakeOpenAi::start(StatusCode::BAD_GATEWAY, false).await;
    let revision = snapshot(&app, work, "retry-snapshot", 1).await;
    request_public(&app, work, &revision, 2, "retry-submit").await;
    assert_eq!(fake.pass(&pool).await, Some(JobOutcome::Retried));
    assert_eq!(
        EvaluationWorker::pass(&pool, "rollback", &production_settings(&[]))
            .await
            .unwrap(),
        Some(JobOutcome::Rerouted)
    );
    let id = Uuid::parse_str(&revision).unwrap();
    assert_ne!(public_pointer(&pool, work).await, Some(id));
    assert_eq!(case_origins(&pool, id).await, ["evaluator_uncertain"]);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn openai_lost_ack_never_replays_an_uncertain_result(pool: PgPool) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job};
    let app = openai_app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let fake = FakeOpenAi::start(StatusCode::OK, false).await;
    let revision = snapshot(&app, work, "lost-snapshot", 1).await;
    request_public(&app, work, &revision, 2, "lost-submit").await;
    let claim = claim_job(&pool, "lost", 30, None).await.unwrap().unwrap();
    sqlx::query("UPDATE work_evaluation_jobs SET lease_expires_at = now() WHERE id = $1")
        .bind(claim.id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(fake.pass(&pool).await, Some(JobOutcome::Rerouted));
    assert_eq!(fake.calls(), 0);
    assert_eq!(
        case_origins(&pool, Uuid::parse_str(&revision).unwrap()).await,
        ["evaluator_uncertain"]
    );
}
