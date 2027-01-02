//! MOD-17, #1285. The same case through Product, Staff and the author's private read.
//! The automation edge uses the existing test credential resolver, never a real token.
use super::admin_cases::{PRODUCT, STAFF, post, read, read_protobuf, submit};
use super::suspended_bot::durable;
use super::*;
use prost::Message;
use vink_app::http::proto::{
    common_pb::WorkRejectionKind as Kind, moderation_pb, publication_pb,
    vink::staff::moderation::v1::History,
};

const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const DOWN_KIND: &str =
    include_str!("../../../migrations-rollback/20270114000000_work_rejection_kind.down.sql");

async fn protobuf_post(
    app: &Router,
    actor: PrincipalId,
    path: &str,
    body: impl Message,
    expected: StatusCode,
) {
    let origin = if path.starts_with("/api/v1/staff/") {
        STAFF_ORIGIN
    } else {
        ORIGIN
    };
    let (status, headers, _) = send_raw_request(
        app,
        "POST",
        path,
        Some(actor.as_uuid()),
        &[
            ("origin", origin),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        body.encode_to_vec(),
    )
    .await;
    assert_eq!(status, expected, "{path}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn editorial_rejection_is_private_versioned_and_revisable(pool: PgPool) {
    let edge = automation::edge(&pool).await;
    let bot = edge.bot;
    let app = app_router(&pool);
    let (admin, _) = setup_admin_and_moderator(&pool).await;
    let name = "Người đọc riêng";
    let reviewer = handle::create(&pool, "editorial-reviewer", name).await;
    appoint(&pool, reviewer.as_uuid()).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (work, rev, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let path = format!("{PRODUCT}/cases/{case}");
    post(
        &app,
        reviewer,
        &format!("{path}/claim"),
        json!({"expected_version":1}),
        StatusCode::OK,
    )
    .await;
    let note = "Chỉ dành cho người duyệt";
    let version = post(
        &app,
        reviewer,
        &format!("{path}/note"),
        json!({"expected_version":2,"note":note}),
        StatusCode::OK,
    )
    .await["version"]
        .as_i64()
        .unwrap();
    let message = "ế".repeat(240);
    let conclude = format!("{path}/conclude");
    let request = json!({"expected_version":version,"verdict":"rejected","reason_kind":"editorial","reason":message});
    let before = durable(&pool).await;
    for (field, value) in [
        ("reason_kind", json!("fake")),
        ("verdict", json!("approved")),
        ("reason", json!(format!("{message}ư"))),
        ("reason", json!(" ")),
    ] {
        let mut invalid = request.clone();
        invalid[field] = value;
        post(&app, reviewer, &conclude, invalid, INVALID).await;
    }
    assert_eq!(durable(&pool).await, before);
    // Duplicate submission while the first commit is blocked, then a lost-response retry.
    ordered_race(
        &pool,
        work,
        post(&app, reviewer, &conclude, request.clone(), StatusCode::OK),
        post(
            &app,
            reviewer,
            &conclude,
            request.clone(),
            StatusCode::CONFLICT,
        ),
    )
    .await;
    let settled = durable(&pool).await;
    post(&app, reviewer, &conclude, request, StatusCode::CONFLICT).await;
    assert_eq!(durable(&pool).await, settled);
    let history = format!("/api/v1/staff/moderation/history/works/{work}");
    let staff = read(&app, admin, &history).await;
    let last = staff["events"].as_array().unwrap().last().unwrap();
    assert_eq!(last["reason_kind"], "editorial");
    assert_eq!(last["reason"], message);
    assert_eq!(last["decision_version"], 2);
    assert!(last["reason_code"].is_null());
    assert_eq!(last["actor_id"], reviewer.to_string());
    let pb = History::decode(read_protobuf(&app, admin, &history).await.as_slice()).unwrap();
    assert_eq!(
        pb.events.last().unwrap().reason_kind,
        Some(Kind::Editorial as i32)
    );
    assert_eq!(pb.events.iter().filter(|e| e.action == "reject").count(), 1);
    let token = "vink_a1_first";
    let publication = format!("/api/v1/works/{work}/publication");
    let review = format!("{publication}/review");
    let (status, result) = edge.call(token, "GET", &review, None).await;
    assert_eq!(status, StatusCode::OK, "{result}");
    let (status, state) = edge
        .call(token, "GET", &format!("{publication}/state"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state, result["state"]);
    for item in [&result["decisions"][0], &state["revisions"][0]] {
        assert_eq!(item["reason_kind"], "editorial");
        assert_eq!(item["reason_message"], message);
        assert!(item["reason_code"].is_null());
        assert_eq!(item["can_appeal"], false);
        assert!(item.get("reviewer").is_none());
    }
    assert_eq!(result["decisions"][0]["decided_by"], "moderator");
    let wire = read_protobuf(&app, bot, &review).await;
    for secret in [
        note,
        name,
        &reviewer.to_string(),
        &vink.store().own_handle(reviewer).await.unwrap().handle,
    ] {
        assert!(!result.to_string().contains(secret));
        assert!(!String::from_utf8_lossy(&wire).contains(secret));
    }
    let pb = publication_pb::AuthorWorkReview::decode(wire.as_slice()).unwrap();
    let decision = &pb.decisions[0];
    assert!(decision.reviewer.is_none() && decision.reason_code.is_none() && !decision.can_appeal);
    assert_eq!(decision.reason_kind, Some(Kind::Editorial as i32));
    assert_eq!(decision.reason_message.as_deref(), Some(message.as_str()));
    let revision = &pb.state.unwrap().revisions[0];
    assert_eq!(revision.reason_kind, decision.reason_kind);
    assert!(!revision.can_appeal);
    let appeal = format!("/api/v1/works/{work}/revisions/{rev}/appeals");
    let body = json!({"expected_decision_version":2});
    // Even an already authenticated principal cannot bypass the filing guard.
    let error = post(&app, bot, &appeal, body.clone(), StatusCode::FORBIDDEN).await;
    assert_eq!(error["error"]["code"], "bot_cannot_appeal");
    assert!(
        edge.call(token, "POST", &appeal, Some(body))
            .await
            .0
            .is_client_error()
    );
    assert_eq!(durable(&pool).await, settled);
    let (status, saved) = edge
        .save(
            token,
            work.as_uuid(),
            1,
            "# Bản chỉnh sửa\n\nĐã đổi đề tài.",
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let snapshot = json!({
        "command_key": "second-snapshot",
        "expected_draft_version": 2,
        "expected_metadata_version": 1,
    });
    let (status, captured) = edge
        .call(
            token,
            "POST",
            &format!("/api/v1/works/{work}/snapshots"),
            Some(snapshot),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{captured}");
    let new_rev =
        RevisionId::from_uuid(serde_json::from_value(captured["revision_id"].clone()).unwrap());
    assert_ne!(rev, new_rev);
    let submit = json!({
        "expected_generation": 2, "revision_id": new_rev.to_string(), "command_key": "second-submission", "review_level":"moderator"
    });
    let (status, response) = edge
        .call(
            token,
            "POST",
            &format!("{publication}/request-public"),
            Some(submit),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    assert_eq!(
        call(&app, "GET", &publication, None, None, None).await.0,
        StatusCode::NOT_FOUND
    );
    let after = read(&app, bot, &review).await;
    assert_eq!(after["state"]["intent"]["revision_id"], new_rev.to_string());
    assert_eq!(after["decisions"], result["decisions"]);
    let second = open_case_id(&pool, work, new_rev).await;
    let actor = ReviewActor::Admin(admin);
    conclude_case(
        &pool,
        actor,
        second,
        claim(&pool, actor, second).await,
        CaseVerdict::Approve,
        None,
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(new_rev.as_uuid())
    );
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        sqlx::raw_sql(DOWN_KIND)
            .execute(&mut *conn)
            .await
            .unwrap_err()
            .to_string()
            .contains("rollback would drop")
    );
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn member_rejects_editorial_and_keeps_legacy_reason_attribution_and_appeal(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, _) = setup_admin_and_moderator(&pool).await;
    let reviewer = handle::create(&pool, "legacy-moderator", "Người phản hồi").await;
    appoint(&pool, reviewer.as_uuid()).await;
    let author = create_member(&pool, "Tác giả").await;
    let vink =
        Vink::new(PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::NotConfigured));
    let (work, rev) = draft_and_snapshot(
        &vink,
        author,
        None,
        0,
        "Tác phẩm",
        "Bản thành viên.",
        "member-capture",
    )
    .await;
    vink.request_public(Some(author), work, "member-submit", rev, 1)
        .await
        .unwrap();
    let case = open_case_id(&pool, work, rev).await;
    claim(&pool, ReviewActor::Moderator(reviewer), case).await;
    let path = format!("{PRODUCT}/cases/{case}/conclude");
    let before = durable(&pool).await;
    let mut invalid = json!({
        "expected_version": 2, "verdict": "rejected", "reason": "Sai đề tài", "reason_kind": "editorial"
    });
    post(&app, reviewer, &path, invalid.clone(), INVALID).await;
    invalid["author_kind"] = json!("bot");
    post(&app, reviewer, &path, invalid, INVALID).await;
    let mut pb = moderation_pb::ConcludeCaseRequest {
        expected_version: Some(2),
        verdict: Some("rejected".into()),
        reason: Some("biên tập".into()),
        reason_kind: None,
    };
    for kind in [Kind::Editorial as i32, 0, 93] {
        pb.reason_kind = Some(kind);
        protobuf_post(&app, reviewer, &path, pb.clone(), INVALID).await;
    }
    assert_eq!(durable(&pool).await, before);
    pb.reason_kind = None;
    protobuf_post(&app, reviewer, &path, pb, StatusCode::OK).await;
    let result = read(
        &app,
        author,
        &format!("/api/v1/works/{work}/publication/review"),
    )
    .await;
    for item in [&result["state"]["revisions"][0], &result["decisions"][0]] {
        assert_eq!(item["can_appeal"], true);
        assert_eq!(item["reason_message"], "biên tập");
        assert!(item.get("reason_kind").is_none());
    }
    assert_eq!(
        result["decisions"][0]["reviewer"]["pen_name"],
        "Người phản hồi"
    );
    let staff = read(
        &app,
        admin,
        &format!("/api/v1/staff/moderation/history/works/{work}"),
    )
    .await;
    assert!(!staff.to_string().contains("reason_kind"));
    post(
        &app,
        author,
        &format!("/api/v1/works/{work}/revisions/{rev}/appeals"),
        json!({"expected_decision_version":2}),
        StatusCode::OK,
    )
    .await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn bot_withdrawal_refuses_editorial_on_both_surfaces_and_accepts_policy(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot đã duyệt").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (work, rev, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let staff = ReviewActor::Admin(admin);
    conclude_case(
        &pool,
        staff,
        case,
        claim(&pool, staff, case).await,
        CaseVerdict::Approve,
        None,
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let before = durable(&pool).await;
    for (actor, base) in [(admin, STAFF), (moderator, PRODUCT)] {
        let path = format!("{base}/{work}/unpublish");
        let withdrawal = json!({
            "expected_revision_id": rev.to_string(), "expected_decision_version": 2,
            "reason": "Lạc đề", "reason_kind": "editorial"
        });
        post(&app, actor, &path, withdrawal, INVALID).await;
        protobuf_post(
            &app,
            actor,
            &path,
            moderation_pb::UnpublishWorkRequest {
                expected_revision_id: Some(rev.to_string()),
                expected_decision_version: Some(2),
                reason: Some("Lạc đề".into()),
                reason_kind: Some(Kind::Editorial as i32),
            },
            INVALID,
        )
        .await;
    }
    assert_eq!(durable(&pool).await, before);
    let intervention = open_intervention_case(&pool, staff, work, rev, OffsetDateTime::now_utc())
        .await
        .unwrap();
    claim(&pool, staff, intervention).await;
    let path = format!("{STAFF}/cases/{intervention}/conclude");
    let before = durable(&pool).await;
    let mut request = moderation_pb::ConcludeCaseRequest {
        expected_version: Some(2),
        verdict: Some("rejected".into()),
        reason: Some("Vi phạm".into()),
        reason_kind: Some(Kind::Editorial as i32),
    };
    protobuf_post(&app, admin, &path, request.clone(), INVALID).await;
    assert_eq!(durable(&pool).await, before);
    request.reason_kind = Some(Kind::Policy as i32);
    protobuf_post(&app, admin, &path, request, StatusCode::OK).await;
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    let result = read(
        &app,
        bot,
        &format!("/api/v1/works/{work}/publication/review"),
    )
    .await;
    assert_eq!(result["decisions"][0]["reason_kind"], "policy");
    assert_eq!(result["decisions"][0]["can_appeal"], false);
    assert!(result["decisions"][1].get("reason_kind").is_none());
}

// A private, formerly approved revision may return to the human queue at a higher
// level. This is a pending submission, not withdrawal of a readable pointer.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn editorial_rejection_of_a_bot_revision_awaiting_admin_rereview(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot chờ duyệt lại").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (work, rev, first) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let actor = ReviewActor::Moderator(moderator);
    conclude_case(
        &pool,
        actor,
        first,
        claim(&pool, actor, first).await,
        CaseVerdict::Approve,
        Some(DecisionReason::parse("Đã đọc").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(rev.as_uuid())
    );
    vink.set_private(Some(bot), work, "editorial-hide", 2)
        .await
        .unwrap();
    vink.request_public_with_level(
        Some(bot),
        work,
        "editorial-resubmit",
        rev,
        3,
        ReviewLevel::Admin,
    )
    .await
    .unwrap();
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    let case = open_case_id(&pool, work, rev).await;
    let state: String = sqlx::query_scalar(
        "SELECT moderation FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2",
    )
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, "needs_admin");
    claim(&pool, ReviewActor::Admin(admin), case).await;
    post(
        &app,
        admin,
        &format!("{STAFF}/cases/{case}/conclude"),
        json!({"expected_version":2,"verdict":"rejected","reason_kind":"editorial","reason":"Lạc đề"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    let result = read(
        &app,
        bot,
        &format!("/api/v1/works/{work}/publication/review"),
    )
    .await;
    let latest = &result["decisions"][0];
    assert_eq!(latest["reason_kind"], "editorial");
    assert_eq!(latest["reason_message"], "Lạc đề");
    assert!(latest["reason_code"].is_null());
    assert_eq!(latest["can_appeal"], false);
}

#[sqlx::test(migrations = false)]
async fn upgrade_leaves_old_decisions_untyped_and_checks_new_kinds(pool: PgPool) {
    let prior = sqlx::migrate::Migrator::with_migrations(
        MIGRATOR
            .iter()
            .filter(|m| m.version < WORK_REJECTION_KIND_MIGRATION)
            .cloned()
            .collect(),
    );
    vink_store_postgres::migrate(&pool, &prior).await.unwrap();
    seed(&pool).await;
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            WORK_REJECTION_KIND_MIGRATION,
            BOT_SUBMISSION_MIGRATION,
            ANALYTICS_MEMBERS_MIGRATION,
            REPORT_CONTENT_CHANGED_MIGRATION,
            ESCALATED_REPORT_STATUS_MIGRATION,
            SKETCHES_MIGRATION,
        ]
    );
    let current: Option<String> =
        sqlx::query_scalar("SELECT reason_kind FROM work_revision_moderation WHERE revision_id=$1")
            .bind(dev_seed::SAMPLE_REVISION)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(current, None);
    // Neither an invalid kind nor an editorial approval is a legal direct write.
    for value in ["unknown", "editorial", "policy"] {
        let err =
            sqlx::query("UPDATE work_revision_moderation SET reason_kind=$1 WHERE revision_id=$2")
                .bind(value)
                .bind(dev_seed::SAMPLE_REVISION)
                .execute(&pool)
                .await
                .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("23514")
        );
    }
    sqlx::raw_sql(DOWN_KIND).execute(&pool).await.unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [WORK_REJECTION_KIND_MIGRATION]
    );
}
