//! Q2/Q4 through the Product router. The two credentials resolve to one bot in
//! automation::edge. The independent live identity-rpc lane uses actual Identity.
use super::*;
use automation::Edge;
use prost::Message;
use sha2::{Digest, Sha256};
use vink_app::http::proto::{common_pb, publication_pb};
use vink_app::http::wire::MEDIA_TYPE_PROTOBUF;
use vink_app::persistence::migrate;

const FIRST: &str = "vink_a1_first";
const SECOND: &str = "vink_a1_second";
const DOWN: &str = include_str!("../../migrations-rollback/20270115000000_bot_submission.down.sql");

fn path(work: Uuid, action: &str) -> String {
    format!("/api/v1/works/{work}/{action}")
}

async fn snapshot(edge: &Edge, work: Uuid, version: i64) -> Uuid {
    let (_, tags) = edge
        .call(FIRST, "GET", &format!("/api/v1/drafts/{work}/tags"), None)
        .await;
    let body = json!({
        "command_key": format!("snapshot-{version}"),
        "expected_draft_version": version,
        "expected_metadata_version": tags["version"],
    });
    let (status, captured) = edge
        .call(FIRST, "POST", &path(work, "snapshots"), Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{captured}");
    serde_json::from_value(captured["revision_id"].clone()).unwrap()
}

async fn draft(edge: &Edge) -> (Uuid, Uuid) {
    let work = Uuid::now_v7();
    assert_eq!(
        edge.create(FIRST, work, "# Nắng\n\nMột dòng.").await.0,
        StatusCode::CREATED
    );
    (work, snapshot(edge, work, 1).await)
}

fn submit(rev: Uuid, generation: i64, level: &str) -> Value {
    json!({"command_key":format!("submit-{generation}"), "expected_generation":generation,
           "revision_id":rev, "review_level":level})
}

async fn post(edge: &Edge, work: Uuid, command: Value, expected: u16) -> Value {
    let (status, body) = edge
        .call(
            FIRST,
            "POST",
            &path(work, "publication/request-public"),
            Some(command),
        )
        .await;
    assert_eq!(status.as_u16(), expected, "{body}");
    body
}

async fn proto(
    app: &Router,
    token: Option<&str>,
    work: Uuid,
    command: &Value,
    expected: u16,
) -> Value {
    let mut req = Request::post(path(work, "publication/request-public"))
        .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
        .header(header::CONTENT_TYPE, MEDIA_TYPE_PROTOBUF);
    req = match token {
        Some(token) => req.header(header::AUTHORIZATION, format!("Bearer {token}")),
        None => req
            .header("x-test-principal", dev_seed::SAMPLE_AUTHOR.to_string())
            .header(header::ORIGIN, ORIGIN),
    };
    let message = publication_pb::RequestPublicRequest {
        command_key: command["command_key"].as_str().map(str::to_owned),
        revision_id: command["revision_id"].as_str().map(str::to_owned),
        expected_generation: command["expected_generation"].as_i64(),
        review_level: command["review_level"].as_str().map(str::to_owned),
    };
    let res = exchange(app, req.body(Body::from(message.encode_to_vec())).unwrap()).await;
    assert_eq!(res.status().as_u16(), expected);
    assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(res.headers()[header::CONTENT_TYPE], MEDIA_TYPE_PROTOBUF);
    let retry = res
        .headers()
        .get(header::RETRY_AFTER)
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    if expected != 200 {
        let err = common_pb::ErrorEnvelope::decode(bytes)
            .unwrap()
            .error
            .unwrap();
        return json!({"code":err.code, "retry_at":err.retry_at_rfc3339, "retry_after":retry});
    }
    let ack = publication_pb::RequestPublicReceipt::decode(bytes).unwrap();
    assert!(ack.ticket_id.is_none());
    json!({"review_level":ack.review_level,"generation":ack.generation,"replayed":ack.replayed,
           "revision_id":ack.revision_id,"outcome":ack.outcome})
}

// Includes generation, initial timestamps, moderation state, receipts and pending cases.
// The automation rate counter is separate and must continue to count attempted writes.
async fn durable(pool: &PgPool) -> Value {
    sqlx::query_scalar("SELECT jsonb_build_array(
        (SELECT jsonb_agg(p ORDER BY work_id) FROM work_publications p),
        (SELECT jsonb_agg(c ORDER BY id) FROM moderation_cases c),
        (SELECT jsonb_agg(r ORDER BY work_id, operation, command_key) FROM work_publication_command_receipts r),
        (SELECT jsonb_agg(m ORDER BY revision_id) FROM work_revision_moderation m),
        (SELECT count(*) FROM revisions), (SELECT count(*) FROM work_metadata_snapshots),
        (SELECT count(*) FROM work_evaluation_jobs))").fetch_one(pool).await.unwrap()
}

async fn at_midnight(pool: &PgPool, before: bool) {
    // In UTC the two instants have the same date. Vietnam crosses midnight.
    sqlx::raw_sql(if before {
        "CREATE OR REPLACE FUNCTION bot_submission_now() RETURNS timestamptz
         LANGUAGE sql VOLATILE AS $$ SELECT '2027-01-01 16:59:00+00'::timestamptz $$"
    } else {
        "CREATE OR REPLACE FUNCTION bot_submission_now() RETURNS timestamptz
         LANGUAGE sql VOLATILE AS $$ SELECT '2027-01-01 17:00:00+00'::timestamptz $$"
    })
    .execute(pool)
    .await
    .unwrap();
}

async fn counts(pool: &PgPool, bot: PrincipalId) -> (i64, i64) {
    sqlx::query_as(
        "SELECT
        (SELECT count(*) FROM work_publications p JOIN works w ON w.id=p.work_id
          WHERE w.owner_id=$1 AND bot_first_submitted_at IS NOT NULL),
        (SELECT count(*) FROM moderation_cases c JOIN works w ON w.id=c.work_id
          WHERE w.owner_id=$1 AND c.state IN ('queued','claimed','escalated'))",
    )
    .bind(bot.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn missing_invalid_and_member_levels_leave_no_trace_in_either_codec(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    let (work, rev) = draft(&edge).await;
    let member = app_router(&pool);
    let before = durable(&pool).await;
    for level in [None, Some("automatic"), Some("other"), Some("")] {
        let mut command = submit(rev, 1, level.unwrap_or_default());
        if level.is_none() {
            command.as_object_mut().unwrap().remove("review_level");
        }
        let err = post(&edge, work, command.clone(), 422).await;
        let pb = proto(&edge.app, Some(SECOND), work, &command, 422).await;
        assert_eq!(pb["code"], err["error"]["code"]);
        if level.is_none() {
            assert_eq!(pb["code"], "review_level_required");
        }
    }
    for level in [json!("moderator"), json!("other"), Value::Null] {
        let mut command = submit(dev_seed::SAMPLE_REVISION, 2, "admin");
        command["review_level"] = level;
        let id = dev_seed::SAMPLE_WORK;
        let result = call(
            &member,
            "POST",
            &path(id, "publication/request-public"),
            Some(dev_seed::SAMPLE_AUTHOR),
            Some(ORIGIN),
            Some(command.clone()),
        )
        .await;
        assert_eq!(result.0, StatusCode::FORBIDDEN, "{}", result.2);
        if command["review_level"].is_string() {
            assert_eq!(
                proto(&member, None, id, &command, 403).await["code"],
                "forbidden"
            );
        }
    }
    assert_eq!(before, durable(&pool).await);
    assert_eq!(counts(&pool, edge.bot).await, (0, 0));
    let ok = proto(&edge.app, Some(SECOND), work, &submit(rev, 1, "admin"), 200).await;
    assert_eq!(ok["review_level"], "admin");
    assert_eq!(ok["generation"], 2);
}

// Block both independent HTTP transactions at the actual standing fence before
// letting either submit. No scheduler timing or sleep-based winner assumption.
async fn race(pool: &PgPool, edge: &Edge, a: (Uuid, Uuid, i64), b: (Uuid, Uuid, i64)) -> [u16; 2] {
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM principals WHERE id=$1 FOR UPDATE")
        .bind(edge.bot.as_uuid())
        .execute(&mut *gate)
        .await
        .unwrap();
    let send = async |token: &str, (work, rev, generation): (Uuid, Uuid, i64)| {
        edge.call(
            token,
            "POST",
            &path(work, "publication/request-public"),
            Some(submit(rev, generation, "moderator")),
        )
        .await
        .0
        .as_u16()
    };
    let (x, y, ()) = tokio::join!(send(FIRST, a), send(SECOND, b), async {
        wait_for_two_principal_locks(pool).await;
        gate.commit().await.unwrap();
    });
    let mut results = [x, y];
    results.sort();
    results
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn tokens_compete_for_one_daily_slot(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    at_midnight(&pool, true).await;
    let (a, ra) = draft(&edge).await;
    let (b, rb) = draft(&edge).await;
    assert_eq!(race(&pool, &edge, (a, ra, 1), (b, rb, 1)).await, [200, 429]);
    assert_eq!(counts(&pool, edge.bot).await, (1, 1));
}

async fn private(edge: &Edge, work: Uuid, generation: i64) {
    let (status, body) = edge
        .call(
            SECOND,
            "POST",
            &path(work, "publication/set-private"),
            Some(json!({
                "command_key":format!("private-{generation}"),"expected_generation":generation
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn old_works_racing_for_the_last_pending_slot_cannot_spend_the_daily_slot(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    let (a, ra) = draft(&edge).await;
    let (b, rb) = draft(&edge).await;
    let (c, rc) = draft(&edge).await;
    let (d, rd) = draft(&edge).await;
    for (work, rev) in [(a, ra), (b, rb)] {
        post(&edge, work, submit(rev, 1, "moderator"), 200).await;
        private(&edge, work, 2).await;
        advance_bot_day(&pool).await;
    }
    post(&edge, c, submit(rc, 1, "moderator"), 200).await;
    advance_bot_day(&pool).await;
    assert_eq!(race(&pool, &edge, (a, ra, 3), (b, rb, 3)).await, [200, 409]);
    assert_eq!(counts(&pool, edge.bot).await, (3, 2));
    let (e, re) = draft(&edge).await;
    let full = durable(&pool).await;
    assert_eq!(race(&pool, &edge, (d, rd, 1), (e, re, 1)).await, [409, 409]);
    assert_eq!(full, durable(&pool).await);
    private(&edge, c, 2).await;
    post(&edge, d, submit(rd, 1, "admin"), 200).await;
    assert_eq!(counts(&pool, edge.bot).await, (4, 2));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn vietnam_midnight_replacement_receipts_and_withdrawal(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    at_midnight(&pool, true).await;
    let (a, ra) = draft(&edge).await;
    let (b, rb) = draft(&edge).await;
    let (c, rc) = draft(&edge).await;
    assert_eq!(counts(&pool, edge.bot).await, (0, 0));
    edge.check_quota(1, 0).await;
    let first = submit(ra, 1, "moderator");
    let accepted = post(&edge, a, first.clone(), 200).await;
    assert_eq!(accepted["review_level"], "moderator");
    let second = submit(rb, 1, "admin");
    let before = durable(&pool).await;
    edge.check_quota(0, 1).await;
    let daily = post(&edge, b, second.clone(), 429).await;
    assert_eq!(daily["error"]["code"], "bot_daily_submission_limit");
    assert_eq!(daily["error"]["retry_at"], "2027-01-01T17:00:00Z");
    let pb = proto(&edge.app, Some(SECOND), b, &second, 429).await;
    assert_eq!(pb["code"], daily["error"]["code"]);
    assert_eq!(pb["retry_after"], "60");
    assert_eq!(pb["retry_at"], daily["error"]["retry_at"]);
    assert_eq!(before, durable(&pool).await);
    at_midnight(&pool, false).await;
    edge.check_quota(1, 1).await;
    assert_eq!(
        proto(&edge.app, Some(SECOND), a, &first, 200).await["replayed"],
        true
    );
    let upgrade = submit(ra, 2, "admin");
    assert_eq!(post(&edge, a, upgrade, 200).await["review_level"], "admin");
    assert_eq!(
        proto(&edge.app, Some(SECOND), b, &second, 200).await["review_level"],
        "admin"
    );
    let third = submit(rc, 1, "moderator");
    edge.check_quota(0, 2).await;
    let pending = post(&edge, c, third.clone(), 409).await;
    assert_eq!(pending["error"]["code"], "bot_pending_submission_limit");
    assert_eq!(pending["error"]["retry_at"], "2027-01-01T17:01:00Z");
    let pb = proto(&edge.app, Some(SECOND), c, &third, 409).await;
    assert_eq!(pb["code"], pending["error"]["code"]);
    assert_eq!(pb["retry_at"], pending["error"]["retry_at"]);

    assert_eq!(
        edge.save(SECOND, a, 1, "# Nắng\n\nDòng mới.").await.0,
        StatusCode::OK
    );
    let next = snapshot(&edge, a, 2).await;
    let replacement = submit(next, 3, "moderator");
    assert_eq!(
        proto(&edge.app, Some(SECOND), a, &replacement, 200).await["review_level"],
        "admin"
    );
    author_works::check_level(&edge, a, "admin").await;
    let stored: (String, String) = sqlx::query_as(
        "SELECT p.min_review_level, m.review_level FROM work_publications p
        JOIN work_revision_moderation m ON m.work_id=p.work_id AND m.revision_id=p.intent_revision_id
        WHERE p.work_id=$1 AND m.revision_id=$2",
    )
    .bind(a).bind(next).fetch_one(&pool).await.unwrap();
    assert_eq!(stored, ("admin".into(), "admin".into()));
    assert_eq!(counts(&pool, edge.bot).await, (2, 2));
    let before = durable(&pool).await;
    let replay = proto(&edge.app, Some(SECOND), a, &first, 200).await;
    let mut old = accepted;
    old["replayed"] = json!(true);
    assert_eq!(replay, old);
    for changed in [submit(next, 1, "moderator"), submit(ra, 1, "admin")] {
        let error = post(&edge, a, changed, 422).await;
        assert_eq!(error["error"]["code"], "idempotency_key_reused");
    }
    assert_eq!(before, durable(&pool).await);
    private(&edge, b, 2).await;
    edge.check_quota(0, 1).await;
    author_works::check_level(&edge, b, "admin").await;
    assert_eq!(counts(&pool, edge.bot).await, (2, 1));
    post(&edge, c, third.clone(), 429).await;
    // Delete the work whose first submission spent today's slot.
    Vink::new(PgStore::new(pool.clone()))
        .delete_work(Some(edge.bot), WorkId::from_uuid(b), "delete-private", 3)
        .await
        .unwrap();
    post(&edge, c, third.clone(), 429).await;
    advance_bot_day(&pool).await;
    edge.check_quota(1, 1).await;
    post(&edge, c, third, 200).await;
    assert_eq!(counts(&pool, edge.bot).await, (3, 2));
    Vink::new(PgStore::new(pool.clone()))
        .delete_work(Some(edge.bot), WorkId::from_uuid(c), "delete-waiting", 2)
        .await
        .unwrap();
    assert_eq!(counts(&pool, edge.bot).await, (3, 1));
    let (d, rd) = draft(&edge).await;
    post(&edge, d, submit(rd, 1, "admin"), 429).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn upgrade_keeps_the_first_legacy_receipt_and_omitted_level(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    let (work, rev) = draft(&edge).await;
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    // Old wire had no level, and accepted receipts were keyed by revision and generation.
    let digest = Sha256::digest(format!("request_public:{rev}:1").as_bytes());
    sqlx::query("INSERT INTO work_publication_command_receipts
        (actor_id,work_id,operation,command_key,payload_digest,outcome,revision_id,generation,created_at)
        VALUES ($1,$2,'request_public','submit-1',$3,'submitted',$4,2,'2027-01-01 16:59:00+00'),
               ($1,$2,'request_public','old-again',$3,'submitted',$4,3,'2027-01-01 17:00:00+00')")
        .bind(edge.bot.as_uuid()).bind(work).bind(digest.as_slice()).bind(rev)
        .execute(&pool).await.unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [BOT_SUBMISSION_MIGRATION]
    );
    let preserved: bool = sqlx::query_scalar(
        "SELECT bot_first_submitted_at='2027-01-01 16:59:00+00'
         FROM work_publications WHERE work_id=$1",
    )
    .bind(work)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(preserved);
    let mut legacy = submit(rev, 1, "moderator");
    legacy.as_object_mut().unwrap().remove("review_level");
    let before = durable(&pool).await;
    let reply = post(&edge, work, legacy, 200).await;
    assert_eq!(
        reply,
        json!({"outcome":"submitted","revision_id":rev,"generation":2,"replayed":true})
    );
    assert_eq!(
        post(&edge, work, submit(rev, 1, "moderator"), 422).await["error"]["code"],
        "idempotency_key_reused"
    );
    assert_eq!(durable(&pool).await, before);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn submitted_revision_and_draft_refuse_both_ready_and_malformed_bot_images(pool: PgPool) {
    let edge = automation::edge_with_images(&pool, true).await;
    for valid in [true, false] {
        let (work, _) = draft(&edge).await;
        let asset = Uuid::now_v7();
        let name = if valid {
            asset.to_string()
        } else {
            "broken".to_owned()
        };
        let source = format!("# Trăng\n\nMột dòng.\n\n![Trăng](vink-media:{name})");
        let document = Document::new(DocumentFormat::Markdown, source.as_str()).unwrap();
        let content =
            RevisionContent::new(TitledDocument::author(document, None).unwrap()).unwrap();
        // Import historical data that a current bot cannot create through the upload API.
        let rev = Uuid::now_v7();
        let doc = sqlx::types::Json(content.content().document().to_data());
        sqlx::query("UPDATE working_drafts SET title=$2,document=$3 WHERE work_id=$1")
            .bind(work)
            .bind(content.title().as_str())
            .bind(&doc)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO revisions(id,work_id,title,document,content_hash,created_by)
            VALUES($1,$2,$3,$4,$5,$6)",
        )
        .bind(rev)
        .bind(work)
        .bind(content.title().as_str())
        .bind(&doc)
        .bind(content.hash().as_str())
        .bind(edge.bot.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
        if valid {
            sqlx::query("INSERT INTO work_images (id,work_id,owner_id,command_key,declared_mime,declared_bytes,
                declared_sha256,state,object_key,mime,bytes,width,height,sha256,lease_expires_at,settled_at)
                VALUES ($1,$2,$3,'image-ready','image/png',10,$4,'ready',gen_random_uuid(),'image/webp',10,2,2,$4,now(),now())")
                .bind(asset).bind(work).bind(edge.bot.as_uuid()).bind(vec![1_u8;32]).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO working_draft_images(work_id,image_id) VALUES ($1,$2)")
                .bind(work)
                .bind(asset)
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query("INSERT INTO revision_images(work_id,revision_id,image_id,sha256) VALUES ($1,$2,$3,$4)")
                .bind(work).bind(rev).bind(asset).bind(vec![1_u8;32]).execute(&pool).await.unwrap();
        }
        let before = durable(&pool).await;
        let capture = json!({
            "command_key": "snapshot-image",
            "expected_draft_version": 1,
            "expected_metadata_version": 1,
        });
        let (status, body) = edge
            .call(FIRST, "POST", &path(work, "snapshots"), Some(capture))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "bot_images_forbidden");
        let cmd = submit(rev, 1, "admin");
        assert_eq!(
            post(&edge, work, cmd.clone(), 422).await["error"]["code"],
            "bot_images_forbidden"
        );
        assert_eq!(
            proto(&edge.app, Some(SECOND), work, &cmd, 422).await["code"],
            "bot_images_forbidden"
        );
        assert_eq!(before, durable(&pool).await);
    }
    assert_eq!(counts(&pool, edge.bot).await, (0, 0));
}

async fn wait_for_two_principal_locks(pool: &PgPool) {
    let deadline = Instant::now() + WAIT_DEADLINE;
    loop {
        let blocked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
                AND wait_event_type='Lock' AND query LIKE '%FROM principals WHERE id%FOR UPDATE%'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked == 2 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "both submits must wait on the bot"
        );
        tokio::time::sleep(POLL).await;
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn rejection_then_an_approval_releases_a_slot_before_the_next_submission(pool: PgPool) {
    use vink_app::domain::ids::RevisionId;
    use vink_app::domain::moderation::{DecisionReason, authority::ReviewActor, case::CaseVerdict};
    use vink_app::persistence::moderation::conclude_case;
    use work_moderation::review_level::{claim, open_case_id, setup_admin_and_moderator};
    let edge = automation::edge(&pool).await;
    let (_, moderator) = setup_admin_and_moderator(&pool).await;
    let actor = ReviewActor::Moderator(moderator);
    let (a, ra) = draft(&edge).await;
    let (b, rb) = draft(&edge).await;
    let (c, rc) = draft(&edge).await;
    let decide = async |w, r, verdict| {
        let case = open_case_id(&pool, WorkId::from_uuid(w), RevisionId::from_uuid(r)).await;
        let version = claim(&pool, actor, case).await;
        conclude_case(
            &pool,
            actor,
            case,
            version,
            verdict,
            Some(DecisionReason::parse("Đã đọc").unwrap()),
            time::OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    };
    post(&edge, a, submit(ra, 1, "moderator"), 200).await;
    decide(a, ra, CaseVerdict::Reject).await;
    assert_eq!(counts(&pool, edge.bot).await, (1, 0));
    assert_eq!(
        edge.save(FIRST, a, 1, "# Nắng\n\nBản đã sửa.").await.0,
        StatusCode::OK
    );
    let next = snapshot(&edge, a, 2).await;
    advance_bot_day(&pool).await;
    post(&edge, a, submit(next, 2, "moderator"), 200).await;
    post(&edge, b, submit(rb, 1, "moderator"), 200).await;
    private(&edge, a, 3).await;
    advance_bot_day(&pool).await;
    post(&edge, c, submit(rc, 1, "moderator"), 200).await;
    advance_bot_day(&pool).await;
    let again = submit(next, 4, "moderator");
    let full = durable(&pool).await;
    post(&edge, a, again.clone(), 409).await;
    assert_eq!(durable(&pool).await, full);

    let mut gate = pool.begin().await.unwrap();
    let pid = backend_pid(&mut gate).await;
    sqlx::query("SELECT id FROM principals WHERE id=$1 FOR UPDATE")
        .bind(edge.bot.as_uuid())
        .execute(&mut *gate)
        .await
        .unwrap();
    tokio::join!(
        decide(b, rb, CaseVerdict::Approve),
        async {
            wait_blocked_by(&pool, pid).await;
            post(&edge, a, again, 200).await;
        },
        async {
            wait_for_two_principal_locks(&pool).await;
            gate.commit().await.unwrap();
        }
    );
    assert_eq!(counts(&pool, edge.bot).await, (3, 2));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn members_keep_the_old_receipt_and_can_submit_three_works_in_one_day(pool: PgPool) {
    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let actor = Some(PrincipalId::from_uuid(dev_seed::SAMPLE_AUTHOR));
    for _ in 0..3 {
        let work = WorkId::from_uuid(Uuid::now_v7());
        vink.create_draft(
            actor,
            work,
            DocumentData {
                format: "markdown".into(),
                source: "# Tựa\n\nNội dung.".into(),
            },
        )
        .await
        .unwrap();
        let revision = vink
            .capture_snapshot(actor, work, "member-snapshot", 1, 1)
            .await
            .unwrap()
            .revision_id;
        let command = json!({
            "command_key": "member-submit",
            "revision_id": revision.to_string(),
            "expected_generation": 1,
        });
        let (status, _, answer) = call(
            &app,
            "POST",
            &path(work.as_uuid(), "publication/request-public"),
            Some(dev_seed::SAMPLE_AUTHOR),
            Some(ORIGIN),
            Some(command),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let mut result = json(&answer);
        assert!(
            result
                .as_object_mut()
                .unwrap()
                .remove("ticket_id")
                .is_some()
        );
        assert_eq!(
            result,
            json!({"generation":2,"revision_id":revision.to_string(),"outcome":"submitted","replayed":false})
        );
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn late_receipt_failure_rolls_back_quota_case_and_generation(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    let (work, rev) = draft(&edge).await;
    let cmd = submit(rev, 1, "admin");
    let before = durable(&pool).await;
    sqlx::query(
        "ALTER TABLE work_publication_command_receipts ADD CONSTRAINT fail_receipt
                 CHECK (effective_review_level IS NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    post(&edge, work, cmd.clone(), 500).await;
    assert_eq!(before, durable(&pool).await);
    sqlx::query("ALTER TABLE work_publication_command_receipts DROP CONSTRAINT fail_receipt")
        .execute(&pool)
        .await
        .unwrap();
    post(&edge, work, cmd, 200).await;
    assert_eq!(counts(&pool, edge.bot).await, (1, 1));
    let mut conn = pool.acquire().await.unwrap();
    let error = sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().message(),
        "rollback would drop effective bot submission levels"
    );
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_request_waiting_on_the_bot_observes_the_day_after_the_lock(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    let (a, ra) = draft(&edge).await;
    let (b, rb) = draft(&edge).await;
    at_midnight(&pool, true).await;
    post(&edge, a, submit(ra, 1, "moderator"), 200).await;
    let mut gate = pool.begin().await.unwrap();
    let pid = backend_pid(&mut gate).await;
    sqlx::query("SELECT id FROM principals WHERE id=$1 FOR UPDATE")
        .bind(edge.bot.as_uuid())
        .execute(&mut *gate)
        .await
        .unwrap();
    tokio::join!(post(&edge, b, submit(rb, 1, "admin"), 200), async {
        wait_blocked_by(&pool, pid).await;
        at_midnight(&pool, false).await;
        gate.commit().await.unwrap();
    });
    assert_eq!(counts(&pool, edge.bot).await, (2, 2));
}
