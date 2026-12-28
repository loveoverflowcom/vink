//! MOD-17 (#1283). Real bot submissions, both HTTP entrances and persisted case fences.
use super::*;
use prost::Message;
use vink_app::http::proto::moderation_pb;
use vink_app::persistence::moderation::remove_admin_seat;

pub(super) const PRODUCT: &str = "/api/v1/moderation/works";
pub(super) const STAFF: &str = "/api/v1/staff/moderation/works";

pub(crate) async fn submit(
    vink: &Vink<PgStore>,
    bot: PrincipalId,
    level: ReviewLevel,
) -> (WorkId, RevisionId, CaseId) {
    let (work, rev) = draft_and_snapshot(
        vink,
        bot,
        None,
        0,
        "Bài kiểm thử",
        "Bản nộp.",
        "case-snapshot",
    )
    .await;
    vink.request_public_with_level(Some(bot), work, "case-submit", rev, 1, level)
        .await
        .unwrap();
    (
        work,
        rev,
        open_case_id(vink.store().pool(), work, rev).await,
    )
}

pub(super) async fn read(app: &Router, actor: PrincipalId, path: &str) -> Value {
    let (status, cache, body) = call(app, "GET", path, Some(actor.as_uuid()), None, None).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    json(&body)
}

pub(super) async fn post(
    app: &Router,
    actor: PrincipalId,
    path: &str,
    payload: Value,
    expected: StatusCode,
) -> Value {
    let (status, cache, body) = call(
        app,
        "POST",
        path,
        Some(actor.as_uuid()),
        Some(ORIGIN),
        Some(payload),
    )
    .await;
    assert_eq!(status, expected, "{path}: {body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    json(&body)
}

pub(super) async fn assert_hidden(
    app: &Router,
    actor: PrincipalId,
    work: WorkId,
    rev: RevisionId,
    case: CaseId,
) {
    let other = Uuid::now_v7();
    let version = json!({"expected_version":2});
    let path = format!("{PRODUCT}/cases/{case}");
    for (url, body) in [
        (path.clone(), None),
        (format!("{path}/claim"), Some(version.clone())),
        (format!("{path}/release"), Some(version.clone())),
        (format!("{path}/escalate"), Some(version.clone())),
        (
            format!("{path}/note"),
            Some(json!({"expected_version":2,"note":"Đã xem"})),
        ),
        (
            format!("{path}/conclude"),
            Some(json!({"expected_version":2,"verdict":"approved","reason":"Đồng ý"})),
        ),
        (
            format!("{path}/conclude"),
            Some(json!({"expected_version":2,"verdict":"rejected","reason":"Từ chối"})),
        ),
        (
            format!("{PRODUCT}/{work}/revisions/{rev}/cases"),
            Some(json!({})),
        ),
    ] {
        let missing = url
            .replace(&case.to_string(), &other.to_string())
            .replace(&rev.to_string(), &other.to_string());
        assert_ne!(url, missing);
        for accept in ["application/json", "application/protobuf"] {
            let request = async |uri: &str| {
                send_raw_request(
                    app,
                    if body.is_some() { "POST" } else { "GET" },
                    uri,
                    Some(actor.as_uuid()),
                    &[
                        ("origin", ORIGIN),
                        ("content-type", "application/json"),
                        ("accept", accept),
                    ],
                    body.as_ref()
                        .map(|b| b.to_string().into_bytes())
                        .unwrap_or_default(),
                )
                .await
            };
            let denied = request(&url).await;
            assert_eq!(denied.0, StatusCode::NOT_FOUND, "{url}");
            assert_eq!(denied.1[header::CACHE_CONTROL], "no-store");
            assert_eq!(denied.1[header::CONTENT_TYPE], accept);
            assert_eq!(denied, request(&missing).await, "{url}");
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn product_cannot_observe_or_change_a_case_after_upgrade(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    appoint(&pool, admin.as_uuid()).await;
    let bot = create_bot(&pool, "Bot nâng mức").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (work, rev, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let path = format!("{PRODUCT}/cases/{case}");
    post(
        &app,
        moderator,
        &format!("{path}/claim"),
        json!({"expected_version":1}),
        StatusCode::OK,
    )
    .await;
    let before = read(&app, moderator, &path).await;
    assert_eq!(before["version"], 2);
    assert_eq!(before["review_level"], "moderator");
    assert_eq!(before["author_kind"], "bot");
    vink.request_public_with_level(Some(bot), work, "case-upgrade", rev, 2, ReviewLevel::Admin)
        .await
        .unwrap();

    // Unknown and hidden IDs must both finish without waiting for the work lock.
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT work_id FROM work_publications WHERE work_id=$1 FOR UPDATE")
        .bind(work.as_uuid())
        .fetch_one(&mut *gate)
        .await
        .unwrap();
    for actor in [moderator, admin] {
        tokio::time::timeout(
            Duration::from_secs(5),
            assert_hidden(&app, actor, work, rev, case),
        )
        .await
        .expect("hidden ID waited on a writer");
        assert_eq!(
            read(&app, actor, &format!("{PRODUCT}/queue")).await,
            json!([])
        );
        let page = read(&app, actor, &format!("{PRODUCT}/queue/page")).await;
        assert_eq!(page["items"], json!([]));
        assert!(page["next_cursor"].is_null() && page.get("total").is_none());
    }
    gate.rollback().await.unwrap();
    let after = read(&app, admin, &format!("{STAFF}/cases/{case}")).await;
    assert_eq!(after["version"], 3);
    assert_eq!(after["state"], "queued");
    assert_eq!(after["decision_version"], before["decision_version"]);
    assert!(after["claimed_by"].is_null());
    assert_eq!(after["notes"], json!([]));
    assert_eq!(after["review_level"], "admin");
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
}

pub(super) async fn read_protobuf(app: &Router, actor: PrincipalId, url: &str) -> Vec<u8> {
    let (status, headers, bytes) = send_raw_request(
        app,
        "GET",
        url,
        Some(actor.as_uuid()),
        &[("accept", "application/protobuf")],
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
    bytes
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_sees_both_levels_release_and_escalation_keep_the_floor(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot hai mức").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (_, _, low) = submit(&vink, bot, ReviewLevel::Moderator).await;
    advance_bot_day(&pool).await;
    let (work, _, high) = submit(&vink, bot, ReviewLevel::Admin).await;
    for (actor, base, count) in [(admin, STAFF, 2), (moderator, PRODUCT, 1)] {
        let pb = async |url: &str| read_protobuf(&app, actor, url).await;
        let url = format!("{base}/queue/page");
        let page = read(&app, actor, &url).await;
        let wire = moderation_pb::WorkModerationPage::decode(pb(&url).await.as_slice()).unwrap();
        assert_eq!(wire.items.len(), count);
        assert_eq!(page["items"].as_array().unwrap().len(), count);
        for (i, item) in wire.items.into_iter().enumerate() {
            let expected = if item.id == low.to_string() {
                "moderator"
            } else {
                assert_eq!(item.id, high.to_string());
                assert_eq!(base, STAFF);
                "admin"
            };
            let path = format!("{base}/cases/{}", item.id);
            let detail = read(&app, actor, &path).await;
            let full = moderation_pb::CaseDetail::decode(pb(&path).await.as_slice()).unwrap();
            assert_eq!(page["items"][i]["id"], item.id);
            assert_eq!(full.id, item.id);
            for row in [&page["items"][i], &detail] {
                assert_eq!(row["author_kind"], "bot");
                assert_eq!(row["review_level"], expected);
            }
            assert_eq!(item.author_kind.as_deref(), Some("bot"));
            let standing = (base == STAFF).then_some("active");
            assert_eq!(item.author_standing.as_deref(), standing);
            assert_eq!(full.author_standing.as_deref(), standing);
            assert_eq!(item.review_level.as_deref(), Some(expected));
            assert_eq!(
                (full.review_level, full.author_kind),
                (item.review_level, item.author_kind)
            );
        }
    }
    for case in [low, high] {
        let path = format!("{STAFF}/cases/{case}");
        for (index, action) in ["claim", "release", "claim", "escalate"]
            .into_iter()
            .enumerate()
        {
            post(
                &app,
                admin,
                &format!("{path}/{action}"),
                json!({"expected_version":index+1}),
                StatusCode::OK,
            )
            .await;
            if case == high {
                assert_eq!(work_min_level(&pool, work).await, "admin");
                let visible = read(&app, moderator, &format!("{PRODUCT}/queue")).await;
                assert_eq!(visible.as_array().unwrap().len(), 1);
                assert_eq!(visible[0]["id"], low.to_string());
            } else {
                assert_eq!(
                    read(&app, moderator, &format!("{PRODUCT}/cases/{low}")).await["review_level"],
                    "moderator"
                );
            }
        }
    }
    let path = format!("{STAFF}/cases/{high}");
    post(
        &app,
        admin,
        &format!("{path}/takeover"),
        json!({"expected_version":5,"reason":"Kiểm tra"}),
        StatusCode::OK,
    )
    .await;
    remove_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        admin,
        Some("Gỡ ghế thử"),
    )
    .await
    .unwrap();
    post(
        &app,
        admin,
        &format!("{path}/conclude"),
        json!({"expected_version":6,"verdict":"approved","reason":"Đồng ý"}),
        StatusCode::FORBIDDEN,
    )
    .await;
    assert!(matches!(
        case_command(
            &pool,
            ReviewActor::Admin(admin),
            high,
            CaseVersion::new(6).unwrap(),
            CaseCommand::Claim,
            OffsetDateTime::now_utc()
        )
        .await,
        Err(ModerationActionError::Forbidden("not_admin"))
    ));
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderator_can_only_withdraw_the_exact_admin_approved_pointer(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot đã đăng").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (work, r1, first) = submit(&vink, bot, ReviewLevel::Admin).await;
    let path = format!("{STAFF}/cases/{first}");
    post(
        &app,
        admin,
        &format!("{path}/claim"),
        json!({"expected_version":1}),
        StatusCode::OK,
    )
    .await;
    post(
        &app,
        admin,
        &format!("{path}/conclude"),
        json!({"expected_version":2,"verdict":"approved","reason":"Đã đọc"}),
        StatusCode::OK,
    )
    .await;
    let (_, r2) = draft_and_snapshot(
        &vink,
        bot,
        Some(work),
        1,
        "Bản hai",
        "Chờ duyệt riêng.",
        "case-second-snapshot",
    )
    .await;
    vink.request_public_with_level(
        Some(bot),
        work,
        "case-second-submit",
        r2,
        2,
        ReviewLevel::Moderator,
    )
    .await
    .unwrap();
    let second = open_case_id(&pool, work, r2).await;
    assert_hidden(&app, moderator, work, r2, second).await;
    let pending = format!("{STAFF}/cases/{second}");
    let before = read(&app, admin, &pending).await;
    assert_eq!(before["review_level"], "admin");
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("{PRODUCT}/cases/{first}"),
            Some(moderator.as_uuid()),
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let pin = read(&app, moderator, &format!("{PRODUCT}/{work}/post-review")).await;
    assert_eq!(
        pin,
        json!({"expected_revision_id":r1.to_string(),"expected_decision_version":2})
    );
    let opened = post(
        &app,
        moderator,
        &format!("{PRODUCT}/{work}/revisions/{r1}/cases"),
        json!({}),
        StatusCode::CREATED,
    )
    .await;
    let path = format!("{PRODUCT}/cases/{}", opened["case_id"].as_str().unwrap());
    let queue = read(&app, moderator, &format!("{PRODUCT}/queue")).await;
    assert_eq!(queue.as_array().unwrap().len(), 1);
    assert_eq!(queue[0]["id"], opened["case_id"]);
    let detail = read(&app, moderator, &path).await;
    assert_eq!(detail["revision_id"], r1.to_string());
    assert!(!detail.to_string().contains(&r2.to_string()));
    post(
        &app,
        moderator,
        &format!("{path}/claim"),
        json!({"expected_version":1}),
        StatusCode::OK,
    )
    .await;
    let conclusion = format!("{path}/conclude");
    post(
        &app,
        moderator,
        &conclusion,
        json!({"expected_version":2,"verdict":"approved","reason":"Duyệt lại"}),
        StatusCode::FORBIDDEN,
    )
    .await;
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(r1.as_uuid())
    );
    let provenance: String = sqlx::query_scalar(
        "SELECT provenance_kind FROM work_revision_moderation WHERE revision_id=$1",
    )
    .bind(r1.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(provenance, "admin");
    post(
        &app,
        moderator,
        &conclusion,
        json!({"expected_version":2,"verdict":"rejected","reason":"Vi phạm chính sách"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    assert_eq!(read(&app, admin, &pending).await, before);
    let intent: Uuid =
        sqlx::query_scalar("SELECT intent_revision_id FROM work_publications WHERE work_id=$1")
            .bind(work.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(intent, r2.as_uuid());
}

/// AC-06: a later Admin-level submission raises the work's level, and a Moderator reads the same
/// queue, concluded case and open intervention on the public revision as before it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_later_admin_submission_leaves_no_trace_on_the_public_revision(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot nâng mức").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (work, r1, first) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let concluded = format!("{PRODUCT}/cases/{first}");
    for (action, payload) in [
        ("claim", json!({"expected_version":1})),
        (
            "conclude",
            json!({"expected_version":2,"verdict":"approved","reason":"Đã đọc"}),
        ),
    ] {
        post(
            &app,
            moderator,
            &format!("{concluded}/{action}"),
            payload,
            StatusCode::OK,
        )
        .await;
    }
    let opened = post(
        &app,
        moderator,
        &format!("{PRODUCT}/{work}/revisions/{r1}/cases"),
        json!({}),
        StatusCode::CREATED,
    )
    .await;
    let intervention = format!("cases/{}", opened["case_id"].as_str().unwrap());
    let paths = [
        format!("{PRODUCT}/queue"),
        concluded,
        format!("{PRODUCT}/{intervention}"),
    ];
    let mut before = Vec::new();
    for path in &paths {
        before.push(read(&app, moderator, path).await);
    }
    assert_eq!(before[0].as_array().unwrap().len(), 1);
    assert_eq!(before[2]["review_level"], "moderator");

    let (_, r2) = draft_and_snapshot(
        &vink,
        bot,
        Some(work),
        1,
        "Bản hai",
        "Chờ Admin.",
        "case-raise-snapshot",
    )
    .await;
    vink.request_public_with_level(
        Some(bot),
        work,
        "case-raise-submit",
        r2,
        2,
        ReviewLevel::Admin,
    )
    .await
    .unwrap();
    assert_eq!(work_min_level(&pool, work).await, "admin");
    let second = open_case_id(&pool, work, r2).await;
    assert_hidden(&app, moderator, work, r2, second).await;

    for (path, before) in paths.iter().zip(&before) {
        assert_eq!(read(&app, moderator, path).await, *before, "{path}");
    }
    // Staff still sees the level a decision on this work now needs.
    assert_eq!(
        read(&app, admin, &format!("{STAFF}/{intervention}")).await["review_level"],
        "admin"
    );
}
