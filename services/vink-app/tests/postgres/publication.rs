//! Work publication persistence and API tests (PUB-RUNTIME-01, #158) on real PostgreSQL.
//! Covers snapshot capture with immutable metadata binding, request-public (submit) with durable
//! ticket creation, set-private with pointer deletion, idempotency receipts, stale generation /
//! version conflicts, privacy enforcement (old ETag returns 404 not 304), two-connection lock
//! ordering, and schema upgrade compatibility.

use axum::http::StatusCode;
use prost::Message as _;
use serde_json::json;
use sqlx::Acquire;
use std::sync::Arc;
use uuid::Uuid;

use vink_app::domain::ids::{PrincipalId, WorkId};
use vink_app::domain::principal::SuspensionReason;
use vink_app::http::proto::publication_pb;
use vink_app::http::wire::{MEDIA_TYPE_JSON, MEDIA_TYPE_PROTOBUF};
use vink_app::persistence::{reinstate_principal, suspend_principal};

use super::*;

fn publication_state_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/publication/state")
}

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

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_publication_state_and_snapshot_capture_lifecycle(pool: PgPool) {
    let app = app(&pool).await;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let other_id = dev_seed::OTHER_PRINCIPAL;
    let work_id = dev_seed::SAMPLE_WORK;

    // An authorized caller on an existing work still gets the API fallback at retired URLs.
    for (method, alias, request) in [
        ("GET", "me", None),
        (
            "POST",
            "private",
            Some(json!({"command_key": "retired-0001", "expected_generation": 2})),
        ),
    ] {
        let (status, _, body) = call(
            &app,
            method,
            &format!("/api/v1/works/{work_id}/publication/{alias}"),
            Some(author_id),
            Some(ORIGIN),
            request,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{alias}: {body}");
        assert_eq!(json(&body)["error"]["code"], "not_found", "{alias}");
    }

    // 1. Author publication state access control
    let (status, _, body) = call(
        &app,
        "GET",
        &publication_state_path(work_id),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json(&body)["error"]["code"], "unauthenticated");

    let (status, cache, body) = call(
        &app,
        "GET",
        &publication_state_path(work_id),
        Some(other_id),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&body)["error"]["code"], "not_found");

    let (status, cache, body) = call(
        &app,
        "GET",
        &publication_state_path(work_id),
        Some(author_id),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let state = json(&body);
    assert_eq!(state["work_id"], work_id.to_string());
    assert_eq!(state["audience"], "public");
    assert_eq!(state["generation"], 2);
    assert_eq!(
        state["pointer"]["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string()
    );

    // 2. Snapshot capture with invalid / stale versions
    let (status, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-00000001",
            "expected_draft_version": 99,
            "expected_metadata_version": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "version_conflict");

    let (status, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-00000001",
            "expected_draft_version": 1,
            "expected_metadata_version": 99
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "version_conflict");

    // 3. Successful snapshot capture
    let (status, cache, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-00000001",
            "expected_draft_version": 1,
            "expected_metadata_version": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let snap_res = json(&body);
    assert_eq!(snap_res["outcome"], "saved");
    assert_eq!(snap_res["replayed"], false);
    let r2_str = snap_res["revision_id"].as_str().unwrap().to_string();
    let r2_uuid = Uuid::parse_str(&r2_str).unwrap();

    // Verify revision was inserted with bound metadata snapshot
    let bound_snapshot: Option<Uuid> =
        sqlx::query_scalar("SELECT metadata_snapshot_id FROM revisions WHERE id = $1")
            .bind(r2_uuid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        bound_snapshot.is_some(),
        "revision must have bound metadata_snapshot_id"
    );

    // Verify snapshot in work_metadata_snapshots
    let snap_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM work_metadata_snapshots WHERE id = $1 AND work_id = $2)",
    )
    .bind(bound_snapshot.unwrap())
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(snap_exists, "work_metadata_snapshots row must exist");

    // 4. Snapshot replay with identical key and payload
    let (status, cache, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-00000001",
            "expected_draft_version": 1,
            "expected_metadata_version": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let replay_res = json(&body);
    assert_eq!(replay_res["outcome"], "saved");
    assert_eq!(replay_res["replayed"], true);
    assert_eq!(replay_res["revision_id"], r2_str);

    // 5. Command key reuse with different payload
    let (status, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-00000001",
            "expected_draft_version": 2,
            "expected_metadata_version": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json(&body)["error"]["code"], "idempotency_key_reused");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_request_public_and_ticket_creation(pool: PgPool) {
    let app = app(&pool).await;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;

    // First capture snapshot r2
    let (_, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-000000r2",
            "expected_draft_version": 1,
            "expected_metadata_version": 1
        })),
    )
    .await;
    let r2_str = json(&body)["revision_id"].as_str().unwrap().to_string();
    let r2_uuid = Uuid::parse_str(&r2_str).unwrap();

    let alias = format!("/api/v1/works/{work_id}/publication/submit");
    let submit = |path: &str| {
        Request::post(path)
            .header("x-test-principal", author_id.to_string())
            .header(header::ORIGIN, ORIGIN)
            .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
            .header(header::CONTENT_TYPE, MEDIA_TYPE_PROTOBUF)
            .body(Body::from(
                publication_pb::RequestPublicRequest {
                    review_level: None,
                    command_key: Some("pub-0000000r2".into()),
                    revision_id: Some(r2_str.clone()),
                    expected_generation: Some(2),
                }
                .encode_to_vec(),
            ))
            .unwrap()
    };
    let refused = exchange(&app, submit(&alias)).await;
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.headers()[header::CONTENT_TYPE], MEDIA_TYPE_JSON);

    // 1. Submit request-public for r2 over the negotiated route.
    let response = exchange(&app, submit(&request_public_path(work_id))).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        MEDIA_TYPE_PROTOBUF
    );
    assert_eq!(response.headers()[header::VARY], "Accept");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let submitted = publication_pb::RequestPublicReceipt::decode(bytes).unwrap();
    assert_eq!(submitted.outcome, "submitted");
    assert_eq!(submitted.generation, 3);
    assert!(!submitted.replayed);
    let ticket_uuid = Uuid::parse_str(submitted.ticket_id.as_deref().unwrap()).unwrap();

    // Verify ticket in work_evaluation_jobs
    let job_state: String = sqlx::query_scalar(
        "SELECT state FROM work_evaluation_jobs WHERE id = $1 AND work_id = $2 AND revision_id = $3"
    )
    .bind(ticket_uuid)
    .bind(work_id)
    .bind(r2_uuid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(job_state, "open");

    // Verify work_publications row updated
    let (gen_val, intent_rev, intent_gen): (i64, Option<Uuid>, Option<i64>) = sqlx::query_as(
        "SELECT generation, intent_revision_id, intent_generation FROM work_publications WHERE work_id = $1"
    )
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gen_val, 3);
    assert_eq!(intent_rev, Some(r2_uuid));
    assert_eq!(intent_gen, Some(3));

    // Verify receipt in work_publication_command_receipts
    let receipt_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM work_publication_command_receipts WHERE actor_id = $1 AND work_id = $2 AND command_key = 'pub-0000000r2'"
    )
    .bind(author_id)
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(receipt_count, 1);

    // 2. The old JSON alias replays the same receipt.
    let (status, cache, body) = call(
        &app,
        "POST",
        &alias,
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "pub-0000000r2",
            "revision_id": r2_str,
            "expected_generation": 2
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let replay_res = json(&body);
    assert_eq!(replay_res["outcome"], "submitted");
    assert_eq!(replay_res["generation"], 3);
    assert_eq!(replay_res["replayed"], true);
    assert!(replay_res["ticket_id"].is_null());

    // 3. Command key reuse with different revision
    let (status, _, body) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "pub-0000000r2",
            "revision_id": dev_seed::SAMPLE_REVISION.to_string(),
            "expected_generation": 2
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json(&body)["error"]["code"], "idempotency_key_reused");

    // 4. Stale generation conflict
    let (status, _, body) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "pub-new-key",
            "revision_id": r2_str,
            "expected_generation": 2 // current is 3!
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "version_conflict");

    // 5. Standing check: suspended author fails closed
    let reason = SuspensionReason::parse("Vi phạm điều khoản thử nghiệm").unwrap();
    suspend_principal(&pool, PrincipalId::from_uuid(author_id), &reason)
        .await
        .unwrap();

    let (status, _, body) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "pub-suspended",
            "revision_id": r2_str,
            "expected_generation": 3
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json(&body)["error"]["code"], "principal_suspended");

    // Reinstate
    reinstate_principal(&pool, PrincipalId::from_uuid(author_id))
        .await
        .unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_r1_remains_readable_while_r2_is_submitted(pool: PgPool) {
    let app = app(&pool).await;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;
    let r1 = dev_seed::SAMPLE_REVISION;

    // Verify initial public read of r1
    let (status, _, body) = call(&app, "GET", &public_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let r1_view = json(&body);
    assert_eq!(r1_view["work_id"], work_id.to_string());
    assert_eq!(r1_view["revision_id"], r1.to_string());

    // Capture and submit r2
    let (_, _, body) = call(
        &app,
        "POST",
        &snapshots_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "snap-000000r2",
            "expected_draft_version": 1,
            "expected_metadata_version": 1
        })),
    )
    .await;
    let r2_str = json(&body)["revision_id"].as_str().unwrap().to_string();

    let (status, _, _) = call(
        &app,
        "POST",
        &request_public_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "pub-0000000r2",
            "revision_id": r2_str,
            "expected_generation": 2
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Verify r1 remains readable on public read!
    let (status, _, body) = call(&app, "GET", &public_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let r1_still_readable = json(&body);
    assert_eq!(r1_still_readable["work_id"], work_id.to_string());
    assert_eq!(r1_still_readable["revision_id"], r1.to_string());

    // Public discovery also shows r1
    let (status, _, body) = call(&app, "GET", "/api/v1/works", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let list = json(&body);
    let works = list["works"].as_array().unwrap();
    assert!(
        works
            .iter()
            .any(|item| item["work_id"] == work_id.to_string())
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_set_private_clears_pointer_and_enforces_privacy(pool: PgPool) {
    let app = app(&pool).await;
    let author_id = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;

    // Get r1 and its ETag first
    let req = Request::builder()
        .method("GET")
        .uri(public_read_path(work_id))
        .body(Body::empty())
        .unwrap();
    let resp = exchange(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let r1_etag = resp
        .headers()
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    // Conditional GET before set_private returns 304
    let req = Request::builder()
        .method("GET")
        .uri(public_read_path(work_id))
        .header(header::IF_NONE_MATCH, &r1_etag)
        .body(Body::empty())
        .unwrap();
    let resp = exchange(&app, req).await;
    assert_eq!(resp.status(), StatusCode::NOT_MODIFIED);

    // Call set_private at generation 2
    let (status, cache, body) = call(
        &app,
        "POST",
        &set_private_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "priv-00000001",
            "expected_generation": 2
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let priv_res = json(&body);
    assert_eq!(priv_res["outcome"], "made_private");
    assert_eq!(priv_res["generation"], 3);
    assert_eq!(priv_res["replayed"], false);

    // Verify pointer in publications table is deleted
    let pointer_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM publications WHERE work_id = $1)")
            .bind(work_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !pointer_exists,
        "publications row must be deleted upon set_private"
    );

    // Verify work_publications audience is private
    let (aud, gen_val, ptr_rev): (String, i64, Option<Uuid>) = sqlx::query_as(
        "SELECT audience, generation, pointer_revision_id FROM work_publications WHERE work_id = $1"
    )
    .bind(work_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(aud, "private");
    assert_eq!(gen_val, 3);
    assert_eq!(ptr_rev, None);

    // Public read returns 404 NOT_FOUND!
    let (status, _, body) = call(&app, "GET", &public_read_path(work_id), None, None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    // Conditional GET with old ETag returns 404 NOT_FOUND, NOT 304!
    let req = Request::builder()
        .method("GET")
        .uri(public_read_path(work_id))
        .header(header::IF_NONE_MATCH, &r1_etag)
        .body(Body::empty())
        .unwrap();
    let resp = exchange(&app, req).await;
    assert_eq!(
        resp.status(),
        StatusCode::NOT_FOUND,
        "old ETag must return 404 on private work"
    );

    // Public discovery does not show the work
    let (status, _, body) = call(&app, "GET", "/api/v1/works", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let list = json(&body);
    let works = list["works"].as_array().unwrap();
    assert!(
        !works
            .iter()
            .any(|item| item["work_id"] == work_id.to_string()),
        "private work must not appear in discovery"
    );

    // Replay set_private
    let (status, cache, body) = call(
        &app,
        "POST",
        &set_private_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "priv-00000001",
            "expected_generation": 2
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let replay_res = json(&body);
    assert_eq!(replay_res["outcome"], "made_private");
    assert_eq!(replay_res["generation"], 3);
    assert_eq!(replay_res["replayed"], true);

    // Reaffirm set_private with new key at generation 3
    let (status, cache, body) = call(
        &app,
        "POST",
        &set_private_path(work_id),
        Some(author_id),
        Some(ORIGIN),
        Some(json!({
            "command_key": "priv-00000002",
            "expected_generation": 3
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let reaffirm_res = json(&body);
    assert_eq!(reaffirm_res["outcome"], "reaffirmed");
    assert_eq!(reaffirm_res["generation"], 4);
    assert_eq!(reaffirm_res["replayed"], false);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_lock_ordering_concurrency_set_private_and_publications_share(pool: PgPool) {
    let vink = seeded(&pool).await;
    let author = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;

    // Tx1 acquires publications FOR SHARE (as reader / discussion / endorsement do)
    let mut conn1 = pool.acquire().await.unwrap();
    let mut tx1 = conn1.begin().await.unwrap();
    let _: Option<Uuid> =
        sqlx::query_scalar("SELECT revision_id FROM publications WHERE work_id = $1 FOR SHARE")
            .bind(work_id)
            .fetch_optional(&mut *tx1)
            .await
            .unwrap();

    let blocker_pid = backend_pid(&mut tx1).await;

    // Spawn Tx2: set_private via vink. It will attempt publications FOR UPDATE
    let vink_arc = Arc::new(vink);
    let vink_clone = vink_arc.clone();
    let handle = tokio::spawn(async move {
        vink_clone
            .set_private(
                Some(PrincipalId::from_uuid(author)),
                WorkId::from_uuid(work_id),
                "lock-test-key",
                2,
            )
            .await
    });

    // Verify Tx2 is blocked waiting on conn1's lock
    wait_blocked_by(&pool, blocker_pid).await;

    // Tx1 now takes principals lock (as discussion/endorsement do in their lock graph)
    let _: Option<Uuid> = sqlx::query_scalar("SELECT id FROM principals WHERE id = $1 FOR UPDATE")
        .bind(author)
        .fetch_optional(&mut *tx1)
        .await
        .unwrap();

    // Commit Tx1
    tx1.commit().await.unwrap();

    // Tx2 unblocks and completes cleanly without deadlock
    let outcome = handle.await.unwrap().unwrap();
    assert_eq!(outcome.outcome.as_str(), "made_private");
    assert_eq!(outcome.generation.get(), 3);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn test_schema_upgrade_and_legacy_compatibility(pool: PgPool) {
    let vink = seeded(&pool).await;
    let author = dev_seed::SAMPLE_AUTHOR;
    let work_id = dev_seed::SAMPLE_WORK;
    let r1 = dev_seed::SAMPLE_REVISION;

    // Verify database has legacy_bootstrap row
    let (mod_status, prov_kind): (String, String) = sqlx::query_as(
        "SELECT moderation, provenance_kind FROM work_revision_moderation WHERE work_id = $1 AND revision_id = $2"
    )
    .bind(work_id)
    .bind(r1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(mod_status, "approved");
    assert_eq!(prov_kind, "legacy_bootstrap");

    // Verify work_publications exists with generation 2
    let (aud, gen_val): (String, i64) =
        sqlx::query_as("SELECT audience, generation FROM work_publications WHERE work_id = $1")
            .bind(work_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(aud, "public");
    assert_eq!(gen_val, 2);

    // Verify load_author_publication_state restores lawfully
    let facts = vink
        .load_author_publication_state(
            Some(PrincipalId::from_uuid(author)),
            WorkId::from_uuid(work_id),
        )
        .await
        .unwrap();

    assert_eq!(facts.publication.facts().generation.get(), 2);
    assert_eq!(facts.publication.facts().revisions.len(), 1);
    assert_eq!(
        facts.publication.facts().revisions[0].moderation,
        vink_app::domain::publication::Moderation::Approved
    );
    assert_eq!(facts.moderation.facts().revisions.len(), 1);
    assert_eq!(
        facts.moderation.facts().revisions[0].provenance,
        Some(vink_app::domain::moderation::DecisionProvenance::LegacyBootstrap)
    );
}

const PUBLICATION_MIGRATION: i64 = 20_261_116_000_000;
const MODERATION_MIGRATION: i64 = 20_261_117_000_000;
const APPEALS_MIGRATION: i64 = 20_261_118_000_000;
const COMMENT_GOVERNANCE_MIGRATION: i64 = 20_261_119_000_000;

fn down_script() -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        include_str!("../../migrations-rollback/20261121120100_rereview_history.down.sql"),
        include_str!("../../migrations-rollback/20261121120000_policy_rereview.down.sql"),
        include_str!("../../migrations-rollback/20261121000000_moderation_queue_order.down.sql"),
        include_str!("../../migrations-rollback/20261120000000_draft_search.down.sql"),
        include_str!(
            "../../migrations-rollback/20261119000000_comment_moderation_governance.down.sql"
        ),
        include_str!("../../migrations-rollback/20261118000000_work_appeals.down.sql"),
        include_str!("../../migrations-rollback/20261117000000_work_moderation_runtime.down.sql"),
        include_str!(
            "../../migrations-rollback/20261116000000_work_publication_persistence.down.sql"
        ),
    )
}

async fn run_down(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        // Compose standalone scripts in one transaction so any refusal preserves every slice.
        down_script()
            .replace("\nBEGIN;\n", "\n")
            .replace("\nCOMMIT;\n", "\n"),
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Upgrade through the real migration: a pointer written by the old code (generation 1, no paired
/// rows) is backfilled as a lawful public state with an honest `legacy_bootstrap` decision, the
/// author can read and withdraw it, and an unrelated work without a pointer becomes private.
#[sqlx::test(migrations = false)]
async fn upgrade_backfills_paired_state_for_old_pointers(pool: PgPool) {
    use sqlx::migrate::Migrator;
    use vink_app::persistence::MIGRATOR;

    Migrator::with_migrations(
        MIGRATOR
            .migrations
            .iter()
            .filter(|m| m.version < PUBLICATION_MIGRATION)
            .cloned()
            .collect(),
    )
    .run(&pool)
    .await
    .unwrap();
    // The old schema has no paired tables: the seed writes the pointer alone.
    let vink = seeded(&pool).await;
    sqlx::query("UPDATE publications SET generation = 1 WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    let unpublished = Uuid::now_v7();
    sqlx::query("INSERT INTO works (id, owner_id) VALUES ($1, $2)")
        .bind(unpublished)
        .bind(dev_seed::SAMPLE_AUTHOR)
        .execute(&pool)
        .await
        .unwrap();

    let report = upgrade_before_cutover(&pool).await;
    assert_eq!(
        report.applied,
        vec![
            PUBLICATION_MIGRATION,
            MODERATION_MIGRATION,
            APPEALS_MIGRATION,
            COMMENT_GOVERNANCE_MIGRATION,
            20261120000000,
            20261121000000,
            20261121120000,
            20261121120100,
        ]
    );

    let row: (String, i64, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT audience, generation, intent_revision_id, pointer_revision_id
           FROM work_publications WHERE work_id = $1",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "public".into(),
            2,
            Some(dev_seed::SAMPLE_REVISION),
            Some(dev_seed::SAMPLE_REVISION)
        )
    );
    let pointer_generation: i64 =
        sqlx::query_scalar("SELECT generation FROM publications WHERE work_id = $1")
            .bind(dev_seed::SAMPLE_WORK)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pointer_generation, 2);
    let private: (String, i64) =
        sqlx::query_as("SELECT audience, generation FROM work_publications WHERE work_id = $1")
            .bind(unpublished)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(private, ("private".into(), 1));

    legacy_standing_fixture(&pool).await;
    legacy_review_level_fixture(&pool).await;
    sqlx::raw_sql(include_str!(
        "../../migrations/20261207000000_work_evaluator_message.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let facts = vink
        .load_author_publication_state(
            Some(PrincipalId::from_uuid(dev_seed::SAMPLE_AUTHOR)),
            WorkId::from_uuid(dev_seed::SAMPLE_WORK),
        )
        .await
        .unwrap();
    assert_eq!(
        facts.moderation.facts().revisions[0].provenance,
        Some(vink_app::domain::moderation::DecisionProvenance::LegacyBootstrap)
    );
    // Seeding the upgraded database again changes nothing.
    seed(&pool).await;
    assert_eq!(
        row_count(&pool, "SELECT count(*) FROM publications").await,
        1
    );
    // Withdrawing needs the full content loader, which reads only canonical documents (#255):
    // commands on these pre-cutover rows wait for the authorized history migration.
}

async fn row_count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The down script backs out unused schema only: once an author command was accepted it refuses
/// and leaves every row in place.
/// Runs on the schema just before the canonical document cutover (#255), whose own backout
/// refuses once immutable revisions exist; the accepted command is the receipt the old binary wrote.
#[sqlx::test(migrations = false)]
async fn backout_refuses_after_an_author_command_and_drops_unused_schema(pool: PgPool) {
    upgrade_before_cutover(&pool).await;
    seed(&pool).await;
    sqlx::query(
        "INSERT INTO work_publication_command_receipts
                (actor_id, work_id, operation, command_key, payload_digest, outcome, generation)
         VALUES ($1, $2, 'set_private', 'backout-private-1', decode(repeat('ab', 32), 'hex'),
                 'made_private', 3)",
    )
    .bind(dev_seed::SAMPLE_AUTHOR)
    .bind(dev_seed::SAMPLE_WORK)
    .execute(&pool)
    .await
    .unwrap();
    let refusal = run_down(&pool).await.unwrap_err().to_string();
    assert!(refusal.contains("roll forward"), "{refusal}");
    let receipts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM work_publication_command_receipts")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(receipts, 1);

    sqlx::query("DELETE FROM work_publication_command_receipts")
        .execute(&pool)
        .await
        .unwrap();
    run_down(&pool).await.unwrap();
    let table: Option<String> = sqlx::query_scalar("SELECT to_regclass('work_publications')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(table, None);
    let latest: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(latest < PUBLICATION_MIGRATION);
}

/// A lost answer retried concurrently with the same key: exactly one command is applied and the
/// other attempt replays its receipt (never a stale refusal, a key error or a 5xx).
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_retries_with_one_key_apply_once_and_replay(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let author = Some(PrincipalId::from_uuid(dev_seed::SAMPLE_AUTHOR));
    let work = WorkId::from_uuid(dev_seed::SAMPLE_WORK);

    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let vink = vink.clone();
        tasks.spawn(async move {
            vink.capture_snapshot(author, work, "same-capture-key", 1, 1)
                .await
        });
    }
    let captures: Vec<_> = tasks
        .join_all()
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(captures.iter().filter(|c| !c.replayed).count(), 1);
    assert!(
        captures
            .iter()
            .all(|c| c.revision_id == captures[0].revision_id)
    );
    let revisions: i64 = sqlx::query_scalar("SELECT count(*) FROM revisions WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(revisions, 2, "the seeded revision and exactly one capture");

    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let vink = vink.clone();
        let revision = captures[0].revision_id;
        tasks.spawn(async move {
            vink.request_public(author, work, "same-request-key", revision, 2)
                .await
        });
    }
    let requests: Vec<_> = tasks
        .join_all()
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(requests.iter().filter(|r| !r.replayed).count(), 1);
    assert!(requests.iter().all(|r| r.generation.get() == 3));
    let jobs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1")
            .bind(dev_seed::SAMPLE_WORK)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(jobs, 1);
}

/// PUB-AUTHOR-WEB-01: what the Web desk relies on to recover from a lost answer, a second tab and
/// a draft that keeps changing. Every claim is read back from the database, not from the answer.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_web_recovery_contract_on_real_rows(pool: PgPool) {
    let app = app(&pool).await;
    let author = dev_seed::SAMPLE_AUTHOR;
    let work = dev_seed::SAMPLE_WORK;
    let post = |path: String, body: serde_json::Value| {
        let app = app.clone();
        async move { call(&app, "POST", &path, Some(author), Some(ORIGIN), Some(body)).await }
    };
    let state = || {
        let app = app.clone();
        async move {
            let (status, cache, body) = call(
                &app,
                "GET",
                &publication_state_path(work),
                Some(author),
                None,
                None,
            )
            .await;
            assert_eq!(
                (status, cache.as_deref()),
                (StatusCode::OK, Some("no-store"))
            );
            json(&body)
        }
    };
    let count = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sql)
                .bind(work)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };

    // 1. The author keeps writing: draft v1 → v2 with a title only this version has.
    let put = |version: i64, title: &str| {
        let app = app.clone();
        let body = json!({
            "expected_version": version,
            "document": { "format": "markdown", "source": format!("# {title}\n\nDòng của {title}") }
        });
        async move {
            call(
                &app,
                "PUT",
                &format!("/api/v1/drafts/{work}"),
                Some(author),
                Some(ORIGIN),
                Some(body),
            )
            .await
        }
    };
    let (status, _, body) = put(1, "Bản chữ thứ hai").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["version"], 2);

    // 2. A snapshot of exactly the acknowledged versions (draft 2, metadata 1).
    let capture = json!({"command_key": "web-capture-0001", "expected_draft_version": 2, "expected_metadata_version": 1});
    let (status, _, body) = post(snapshots_path(work), capture.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let first = json(&body);
    let revision = first["revision_id"].as_str().unwrap().to_string();
    let revision_uuid = Uuid::parse_str(&revision).unwrap();
    assert_eq!(
        (
            first["draft_version"].as_i64(),
            first["metadata_version"].as_i64()
        ),
        (Some(2), Some(1))
    );
    let revisions = count("SELECT count(*) FROM revisions WHERE work_id = $1").await;
    assert_eq!(revisions, 2, "the seeded revision and the capture");

    // 3. The author types on and saves again (draft v3): the captured revision does not move.
    let (status, _, _) = put(2, "Bản chữ thứ ba").await;
    assert_eq!(status, StatusCode::OK);
    let (title, hash): (String, String) =
        sqlx::query_as("SELECT title, content_hash FROM revisions WHERE id = $1")
            .bind(revision_uuid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(title, "Bản chữ thứ hai", "a snapshot is immutable");
    assert_eq!(hash, first["content_hash"].as_str().unwrap());

    // 4. The capture answer was lost: the same key and versions return the first revision even
    // though the draft has moved on, and write nothing.
    let (status, _, body) = post(snapshots_path(work), capture.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let replay = json(&body);
    assert_eq!(
        (replay["replayed"].as_bool(), replay["revision_id"].as_str()),
        (Some(true), Some(revision.as_str()))
    );
    assert_eq!(
        count("SELECT count(*) FROM revisions WHERE work_id = $1").await,
        revisions
    );

    // 5. A new press with the stale versions names the draft as what moved (never the tags),
    // and writes nothing.
    let (status, _, body) = post(
        snapshots_path(work),
        json!({"command_key": "web-capture-0002", "expected_draft_version": 2, "expected_metadata_version": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let error = json(&body)["error"].clone();
    assert_eq!(
        (error["field"].as_str(), error["current_version"].as_i64()),
        (Some("expected_draft_version"), Some(3))
    );
    assert_eq!(
        count("SELECT count(*) FROM revisions WHERE work_id = $1").await,
        revisions
    );

    // 6. With the right draft version and stale tags the refusal names the tags.
    let (status, _, body) = post(
        snapshots_path(work),
        json!({"command_key": "web-capture-0003", "expected_draft_version": 3, "expected_metadata_version": 7}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["field"], "expected_metadata_version");

    // 7. request-public pins the generation on screen (2) and the captured revision.
    let request = json!({"command_key": "web-public-0001", "revision_id": revision, "expected_generation": 2});
    let (status, _, body) = post(request_public_path(work), request.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let accepted = json(&body);
    assert_eq!(accepted["generation"], 3);
    assert!(accepted["ticket_id"].is_string());
    let jobs = count("SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1").await;
    assert_eq!(jobs, 1);
    // The state the page reads afterwards: r1 still the public pointer, r2 pending and first.
    let after = state().await;
    assert_eq!(after["generation"], 3);
    assert_eq!(
        after["pointer"]["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string()
    );
    assert_eq!(after["intent"]["revision_id"], revision);
    let ours = after["revisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["revision_id"] == revision)
        .expect("the captured revision is listed");
    assert_eq!(ours["moderation"], "pending");
    assert_eq!(
        after["revisions"][0]["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string(),
        "the server lists oldest first; the page never depends on it"
    );
    assert_eq!(after["open_ticket"]["revision_id"], revision);

    // 8. The answer was lost: the replay says so, carries no ticket and creates no second job.
    let (status, _, body) = post(request_public_path(work), request.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let replayed = json(&body);
    assert_eq!(replayed["replayed"], true);
    assert!(replayed.get("ticket_id").is_none(), "{replayed}");
    assert_eq!(
        count("SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1").await,
        jobs
    );

    // 9. Another tab withdraws (generation 3 → 4). The first tab then replays its old command:
    // the receipt is history, it does not revive the intent, and the work stays private.
    let (status, _, body) = post(
        set_private_path(work),
        json!({"command_key": "web-private-0001", "expected_generation": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["generation"], 4);
    let (status, _, body) = post(request_public_path(work), request.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["replayed"], true);
    let private = state().await;
    assert_eq!(
        (private["audience"].as_str(), private["generation"].as_i64()),
        (Some("private"), Some(4))
    );
    assert!(
        private.get("pointer").is_none() && private.get("intent").is_none(),
        "{private}"
    );
    let (status, _, _) = call(&app, "GET", &public_read_path(work), None, None, None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the replay did not republish"
    );
    assert_eq!(
        count("SELECT count(*) FROM work_evaluation_jobs WHERE work_id = $1").await,
        jobs
    );

    // 10. A stale press names the generation that moved and writes nothing.
    let (status, _, body) = post(
        request_public_path(work),
        json!({"command_key": "web-public-0002", "revision_id": revision, "expected_generation": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let error = json(&body)["error"].clone();
    assert_eq!(
        (error["field"].as_str(), error["current_version"].as_i64()),
        (Some("expected_generation"), Some(4))
    );

    // 11. The withdrawal is replayed too (its answer was lost) after a republish elsewhere
    // (generation 4 → 5): the replay does not withdraw again.
    let (status, _, _) = post(
        request_public_path(work),
        json!({"command_key": "web-public-0003", "revision_id": revision, "expected_generation": 4}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = post(
        set_private_path(work),
        json!({"command_key": "web-private-0001", "expected_generation": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["replayed"], true);
    let again = state().await;
    assert_eq!(
        (again["audience"].as_str(), again["generation"].as_i64()),
        (Some("public"), Some(5))
    );

    // 12. The same key with another payload is a defect the server refuses, never a replay.
    let (status, _, body) = post(
        set_private_path(work),
        json!({"command_key": "web-private-0001", "expected_generation": 5}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(json(&body)["error"]["code"], "idempotency_key_reused");
    assert_eq!(state().await["generation"], 5);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn publication_submission_validates_exact_revision_without_mutation(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let draft = format!("/api/v1/drafts/{work}");
    let original = call(&app, "GET", &public_read_path(work), None, None, None).await;
    let at_limit = "ơ".repeat(200_000);
    let mut version = 1;
    // Blank Markdown cannot replace the draft. Even its timestamp must be unchanged.
    let before = call(&app, "GET", &draft, owner, None, None).await;
    for source in ["", " \r\n\t\u{2800}", "# ", "<!-- ghi chú -->", "***"] {
        let request = json!({"expected_version": version,
                             "document": {"format": "markdown", "source": source}});
        let (status, _, error) =
            call(&app, "PUT", &draft, owner, Some(ORIGIN), Some(request)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json(&error)["error"]["code"], "validation_failed");
        assert_eq!(json(&error)["error"]["field"], "document");
        assert_eq!(call(&app, "GET", &draft, owner, None, None).await, before);
    }
    // Visible punctuation is valid draft text but supplies neither a title nor publishable prose.
    for source in [at_limit.as_str(), "…"] {
        let request = json!({"expected_version": version,
                             "document": {"format": "markdown", "source": source}});
        let (status, _, _) = call(&app, "PUT", &draft, owner, Some(ORIGIN), Some(request)).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, saved) = call(&app, "GET", &draft, owner, None, None).await;
        let saved = json(&saved);
        assert_eq!(saved["document"]["source"].as_str(), Some(source));
        assert_eq!(saved["title"], "");
        version = saved["version"].as_i64().unwrap();
    }

    let capture = |version| json!({"command_key": "phase-one-snapshot", "expected_draft_version": version, "expected_metadata_version": 1});
    let (status, _, error) = call(
        &app,
        "POST",
        &snapshots_path(work),
        owner,
        Some(ORIGIN),
        Some(capture(version)),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json(&error),
        serde_json::from_str::<Value>(include_str!(
            "../../contracts/http/v1/fixtures/error.submission_validation_failed.json"
        ))
        .unwrap()
    );

    // The public pointer already exists. Capture an independently valid title-only Markdown
    // revision, then make the working draft publishable. The new text cannot validate the old id.
    let save_markdown = |version, source| json!({"expected_version": version, "document": {"format":"markdown","source": source}});
    let (status, _, saved) = call(
        &app,
        "PUT",
        &draft,
        owner,
        Some(ORIGIN),
        Some(save_markdown(version, "# Mưa")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    version = json(&saved)["version"].as_i64().unwrap();
    let (status, _, captured) = call(
        &app,
        "POST",
        &snapshots_path(work),
        owner,
        Some(ORIGIN),
        Some(capture(version)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{captured}");
    let revision = json(&captured)["revision_id"].as_str().unwrap().to_owned();
    let (status, _, _) = call(
        &app,
        "PUT",
        &draft,
        owner,
        Some(ORIGIN),
        Some(save_markdown(version, "# Mưa\n\nƠ")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let state = call(
        &app,
        "GET",
        &publication_state_path(work),
        owner,
        None,
        None,
    )
    .await;
    let generation = json(&state.2)["generation"].as_i64().unwrap();
    let request = |generation| json!({"revision_id": revision, "expected_generation": generation, "command_key": "phase-one-submit"});

    let counts = "SELECT (SELECT count(*) FROM work_evaluation_jobs),
                         (SELECT count(*) FROM moderation_cases),
                         (SELECT count(*) FROM work_publication_command_receipts),
                         (SELECT count(*) FROM notification_events),
                         (SELECT count(*) FROM notification_deliveries)";
    let before: (i64, i64, i64, i64, i64) = sqlx::query_as(counts).fetch_one(&pool).await.unwrap();
    let (status, _, _) = call(
        &app,
        "POST",
        &request_public_path(work),
        Some(dev_seed::OTHER_PRINCIPAL),
        Some(ORIGIN),
        Some(request(generation)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(
        &app,
        "POST",
        &request_public_path(work),
        owner,
        Some(ORIGIN),
        Some(request(generation + 1)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    for endpoint in [
        request_public_path(work),
        format!("/api/v1/works/{work}/publication/submit"),
    ] {
        let (status, cache, body) = call(
            &app,
            "POST",
            &endpoint,
            owner,
            Some(ORIGIN),
            Some(request(generation)),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(cache.as_deref(), Some("no-store"));
        let error = &json(&body)["error"];
        assert_eq!(error["code"], "submission_validation_failed");
        assert_eq!(
            error["issues"],
            json!([{"field":"body","code":"missing_body_text"}])
        );
        assert!(!body.contains("Mưa"));
    }
    assert_eq!(
        call(
            &app,
            "GET",
            &publication_state_path(work),
            owner,
            None,
            None
        )
        .await,
        state
    );
    assert_eq!(
        call(&app, "GET", &public_read_path(work), None, None, None).await,
        original
    );
    assert_eq!(
        sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(counts)
            .fetch_one(&pool)
            .await
            .unwrap(),
        before
    );

    // A receipt from before the structural check wins even if both the revision and
    // its expected generation would now be refused. Replaying it creates no second job.
    let old_generation = generation - 1;
    let old_payload = format!("request_public:{revision}:{old_generation}");
    sqlx::query("INSERT INTO work_publication_command_receipts
        (actor_id, work_id, operation, command_key, payload_digest, outcome, revision_id, generation)
        VALUES ($1,$2,'request_public','historic-result',sha256(convert_to($3, 'UTF8')),'submitted',$4,$5)")
        .bind(dev_seed::SAMPLE_AUTHOR).bind(work).bind(old_payload)
        .bind(Uuid::parse_str(&revision).unwrap()).bind(generation)
        .execute(&pool).await.unwrap();
    let mut retry = request(old_generation);
    retry["command_key"] = json!("historic-result");
    let (status, _, body) = call(
        &app,
        "POST",
        &request_public_path(work),
        owner,
        Some(ORIGIN),
        Some(retry),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["replayed"], true);
    assert_eq!(json(&body)["generation"], generation);
    let after = sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(counts)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        after,
        (before.0, before.1, before.2 + 1, before.3, before.4)
    );
}
