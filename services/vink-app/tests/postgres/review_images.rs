//! WR-08 #1221. Use the same real HTTP router, storage adapter and PostgreSQL as draft links.
use super::*;

fn capture() -> Value {
    json!({"command_key": "chup-anh-1221", "expected_draft_version": 2, "expected_metadata_version": 1})
}

async fn prepare(host: &Host) -> String {
    let asset = ready(host, OWNER, WORK, "gui-anh-1221").await;
    let reference = image("Bờ tre", &asset);
    let text = format!("# Mưa\n\n{reference}\n\nSau vườn\n\n{reference}");
    assert_eq!(save_text(&host.app, 1, &text).await.0, StatusCode::OK);
    asset
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn capture_rolls_back_and_serializes_retries(pool: PgPool) {
    let host = host(&pool).await;
    let app = &host.app;
    let asset = prepare(&host).await;
    let before = submitted(&pool).await;
    for field in ["expected_draft_version", "expected_metadata_version"] {
        let mut stale = capture();
        stale[field] = json!(99);
        assert_eq!(
            command_on(app, "snapshots", stale).await.0,
            StatusCode::CONFLICT
        );
        assert_eq!(submitted(&pool).await, before);
    }
    sqlx::query("ALTER TABLE revision_images ADD CONSTRAINT fail_capture CHECK (false)")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        command_on(app, "snapshots", capture()).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(submitted(&pool).await, before);
    sqlx::query("ALTER TABLE revision_images DROP CONSTRAINT fail_capture")
        .execute(&pool)
        .await
        .unwrap();

    let mut blocker = pool.begin().await.unwrap();
    let pid = backend_pid(&mut blocker).await;
    sqlx::query("SELECT id FROM work_images WHERE work_id = $1 FOR UPDATE")
        .bind(WORK)
        .execute(&mut *blocker)
        .await
        .unwrap();
    let (a, b, ()) = tokio::join!(
        command_on(app, "snapshots", capture()),
        command_on(app, "snapshots", capture()),
        async {
            wait_blocked_by(&pool, pid).await;
            blocker.commit().await.unwrap();
        }
    );
    assert!(
        matches!((a.0.as_u16(), b.0.as_u16()), (200, 201) | (201, 200)),
        "{a:?} {b:?}"
    );
    assert_eq!(a.1["revision_id"], b.1["revision_id"]);
    assert_eq!(a.1["content_hash"], b.1["content_hash"]);
    assert_eq!(a.1["metadata_snapshot_id"], b.1["metadata_snapshot_id"]);
    let links: Vec<(Uuid, bool)> = sqlx::query_as("SELECT r.image_id, i.sha256 = r.sha256 FROM revision_images r JOIN work_images i ON r.image_id = i.id")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(links, [(Uuid::parse_str(&asset).unwrap(), true)]);
    for statement in [
        "DELETE FROM revision_images",
        "UPDATE revision_images SET sha256 = sha256",
    ] {
        assert!(sqlx::query(statement).execute(&pool).await.is_err());
    }
    let snapshot = submitted(&pool).await;
    assert_eq!(
        save_text(app, 2, "# Khác\n\nChữ mới").await.0,
        StatusCode::OK
    );
    assert_eq!(
        command_on(app, "snapshots", capture()).await.1["revision_id"],
        a.1["revision_id"]
    );
    assert_eq!(submitted(&pool).await, snapshot);
}

async fn bytes(app: &Router, path: &str, actor: Option<Uuid>, expected: u16) -> Vec<u8> {
    let (status, headers, body) = send_raw_request(
        app,
        "GET",
        path,
        actor,
        &[("accept", "image/webp"), ("if-none-match", "*")],
        vec![],
    )
    .await;
    assert_eq!(
        status.as_u16(),
        expected,
        "{path} {}",
        String::from_utf8_lossy(&body)
    );
    assert!(
        headers["cache-control"]
            .to_str()
            .unwrap()
            .contains("no-store")
    );
    if expected == 200 {
        assert_eq!(headers["content-type"], "image/webp");
        assert_eq!(&body[8..12], b"WEBP");
    }
    body
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_the_current_case_and_author_can_read_and_missing_bytes_block_approval(pool: PgPool) {
    let host = host(&pool).await;
    let app = &host.app;
    let asset = prepare(&host).await;
    let (status, snap) = command_on(app, "snapshots", capture()).await;
    assert_eq!(status.as_u16(), 201, "{snap}");
    let revision = snap["revision_id"].as_str().unwrap();
    let author_path = format!("/api/v1/works/{WORK}/revisions/{revision}/images/{asset}/content");
    bytes(app, &author_path, OWNER, 404).await;
    let submit =
        json!({"command_key":"gui-anh-moi-1221","expected_generation":2,"revision_id":revision});
    let (status, answer) = command_on(app, "publication/request-public", submit.clone()).await;
    assert_eq!(status.as_u16(), 200, "{answer}");
    assert!(answer["ticket_id"].is_null());
    let frozen = submitted(&pool).await;
    assert_eq!(
        command_on(app, "publication/request-public", submit.clone())
            .await
            .1["replayed"],
        true
    );
    assert_eq!(submitted(&pool).await, frozen);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM work_evaluation_jobs WHERE revision_id=$1"
        )
        .bind(Uuid::parse_str(revision).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    let case: Uuid = sqlx::query_scalar("SELECT id FROM moderation_cases WHERE revision_id=$1")
        .bind(Uuid::parse_str(revision).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    let path = format!("/api/v1/moderation/works/cases/{case}");
    let product = format!("{path}/images/{asset}/content");
    let staff = product.replace("/api/v1/", "/api/v1/staff/");
    let admin = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Người quản trị')")
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    crate::work_moderation::seat_admin(&pool, admin).await;
    let original = bytes(app, &author_path, OWNER, 200).await;
    assert_eq!(
        save_text(app, 2, "# Khác\n\nChữ mới").await.0,
        StatusCode::OK
    );
    assert_eq!(bytes(app, &author_path, OWNER, 200).await, original);
    bytes(app, &author_path, OTHER, 404).await;
    bytes(app, &author_path, None, 401).await;
    bytes(app, &staff, None, 401).await;
    bytes(app, &product, OTHER, 403).await;
    // Remove each authority while this very same case is still open.
    crate::appoint(&pool, OTHER.unwrap()).await;
    assert_eq!(bytes(app, &product, OTHER, 200).await, original);
    vink_app::persistence::revoke_moderator(&pool, PrincipalId::from_uuid(OTHER.unwrap()))
        .await
        .unwrap();
    bytes(app, &product, OTHER, 403).await;
    assert_eq!(bytes(app, &staff, Some(admin), 200).await, original);
    vink_app::persistence::moderation::remove_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(admin),
        Some("ảnh trong ca mở"),
    )
    .await
    .unwrap();
    bytes(app, &staff, Some(admin), 403).await;
    crate::work_moderation::seat_admin(&pool, admin).await;
    let grant = appoint(&pool, OTHER.unwrap()).await;
    assert_eq!(bytes(app, &product, OTHER, 200).await, original);
    assert_eq!(bytes(app, &staff, Some(admin), 200).await, original);
    bytes(
        app,
        &staff.replace(&case.to_string(), &Uuid::now_v7().to_string()),
        Some(admin),
        404,
    )
    .await;
    bytes(
        app,
        &staff.replace(&asset, &Uuid::now_v7().to_string()),
        Some(admin),
        404,
    )
    .await;
    for (url, header, value) in [
        (&staff, "x-test-principal", admin.to_string()),
        (
            &product,
            "cookie",
            format!("{STAFF_SESSION_COOKIE}=staff-{admin}"),
        ),
        (
            &author_path,
            "cookie",
            format!("{STAFF_SESSION_COOKIE}=staff-{admin}"),
        ),
    ] {
        let (status, _, _) =
            send_raw_request(app, "GET", url, None, &[(header, &value)], vec![]).await;
        assert_eq!(status.as_u16(), 401);
    }
    let post = async |suffix: &str, body: Value| {
        call(
            app,
            "POST",
            &format!("{path}/{suffix}"),
            OTHER,
            Some(ORIGIN),
            Some(body),
        )
        .await
    };
    assert_eq!(
        post("claim", json!({"expected_version":1}))
            .await
            .0
            .as_u16(),
        200
    );
    let verdict = |version, verdict| json!({"expected_version":version,"verdict":verdict,"reason":"Đã kiểm tra"});
    assert_eq!(
        post("conclude", verdict(1, "rejected")).await.0.as_u16(),
        409
    );
    assert_eq!(
        post("conclude", verdict(1, "approved")).await.0.as_u16(),
        409
    );
    let object = object_of(&pool, &asset).await;
    host.store.delete(&object).unwrap();
    bytes(app, &staff, Some(admin), 500).await;
    assert_eq!(
        post("conclude", verdict(2, "approved")).await.0.as_u16(),
        409
    );
    host.store.put_new(&object, b"khac").unwrap();
    bytes(app, &author_path, OWNER, 500).await;
    assert_eq!(
        post("conclude", verdict(2, "approved")).await.0.as_u16(),
        409
    );
    host.store.delete(&object).unwrap();
    host.store.put_new(&object, &original).unwrap();
    assert_eq!(
        post("conclude", verdict(2, "rejected")).await.0.as_u16(),
        200
    );
    assert_eq!(
        post("conclude", verdict(2, "rejected")).await.0.as_u16(),
        409
    );
    bytes(app, &staff, Some(admin), 404).await;
    sqlx::query("UPDATE moderation_grants SET expires_at=now()-interval '1 second' WHERE id=$1")
        .bind(grant)
        .execute(&pool)
        .await
        .unwrap();
    bytes(app, &product, OTHER, 403).await;
    let file = json!({"expected_decision_version":2});
    let appeal_url = format!("revisions/{revision}/appeals");
    let (status, appeal) = command_on(app, &appeal_url, file.clone()).await;
    assert_eq!(status.as_u16(), 200, "{appeal}");
    let id = appeal["appeal"]["id"].as_str().unwrap();
    assert_eq!(
        command_on(app, &appeal_url, file).await.1["appeal"]["id"],
        id
    );
    let appeal = format!("/api/v1/staff/moderation/appeals/{id}");
    let image = format!("{appeal}/images/{asset}/content");
    assert_eq!(bytes(app, &image, Some(admin), 200).await, original);
    let reverse = json!({"expected_decision_version":2,"verdict":"reverse","reason":"Kiểm lại"});
    let result = call(
        app,
        "POST",
        &format!("{appeal}/conclude"),
        Some(admin),
        Some(ORIGIN),
        Some(reverse),
    )
    .await;
    assert_eq!(result.0.as_u16(), 409, "{}", result.2);
    assert_eq!(
        command_on(
            app,
            "publication/set-private",
            json!({"command_key":"rut-anh-moi-1221","expected_generation":answer["generation"]})
        )
        .await
        .0
        .as_u16(),
        200
    );
    bytes(app, &image, Some(admin), 404).await;
    assert_eq!(
        command_on(app, "publication/request-public", submit)
            .await
            .1["replayed"],
        true
    );
    assert_eq!(bytes(app, &author_path, OWNER, 200).await, original);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM publications WHERE work_id=$1")
            .bind(WORK)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn evaluator_cannot_read_or_promote_illustrated_work_even_with_a_legacy_job(pool: PgPool) {
    use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job, submitted_text};
    let host = host(&pool).await;
    prepare(&host).await;
    // The sample starts with a published text revision. Its exact pointer must survive.
    let public = || {
        sqlx::query_scalar::<_, Uuid>("SELECT revision_id FROM publications WHERE work_id=$1")
            .bind(WORK)
            .fetch_one(&pool)
    };
    let previous = public().await.unwrap();
    let (_, snap) = command_on(&host.app, "snapshots", capture()).await;
    let revision = Uuid::parse_str(snap["revision_id"].as_str().unwrap()).unwrap();
    let submit =
        json!({"command_key":"gui-anh-cu-1221","expected_generation":2,"revision_id":revision});
    let (status, answer) = command_on(&host.app, "publication/request-public", submit).await;
    assert_eq!(status.as_u16(), 200, "{answer}");
    assert!(answer["ticket_id"].is_null());
    // Reconstruct a stale queued job from its original target, without granting it extra rights.
    sqlx::query(
        "INSERT INTO work_evaluation_jobs
        (id, work_id, revision_id, content_digest, policy_version, state, scenario)
        SELECT $1, work_id, revision_id, content_hash, policy_version, 'open', 'openai_moderation'
        FROM work_review_targets WHERE revision_id = $2",
    )
    .bind(Uuid::now_v7())
    .bind(revision)
    .execute(&pool)
    .await
    .unwrap();
    let worker = "stale-worker-1221";
    let job = claim_job(&pool, worker, 60, None).await.unwrap().unwrap();
    assert_eq!(job.revision_id, revision);
    assert!(submitted_text(&pool, worker, &job).await.unwrap().is_none());
    assert!(matches!(
        finish_job(&pool, worker, &job, Some(evaluator_approval()), 0)
            .await
            .unwrap(),
        JobOutcome::Rerouted
    ));
    assert!(matches!(
        finish_job(&pool, worker, &job, None, 0).await.unwrap(),
        JobOutcome::Stale
    ));
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM moderation_cases WHERE revision_id=$1")
            .bind(revision)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    assert_ne!(previous, revision);
    assert_eq!(public().await.unwrap(), previous);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn review_images_hide_existing_bytes_at_admin_level_on_product(pool: PgPool) {
    let host = host(&pool).await;
    let app = &host.app;
    let asset = prepare(&host).await;
    let (_, snap) = command_on(app, "snapshots", capture()).await;
    let revision = snap["revision_id"].as_str().unwrap();
    let (status, _) = command_on(
        app,
        "publication/request-public",
        json!({"command_key":"gui-anh-admin-1283","expected_generation":2,"revision_id":revision}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let case: Uuid = sqlx::query_scalar("SELECT id FROM moderation_cases WHERE revision_id=$1")
        .bind(Uuid::parse_str(revision).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    appoint(&pool, OTHER.unwrap()).await;
    crate::work_moderation::seat_admin(&pool, OTHER.unwrap()).await;
    let path = format!("/api/v1/moderation/works/cases/{case}/images/{asset}/content");
    let original = bytes(app, &path, OTHER, 200).await;
    // Isolate the work floor from the submitted revision's own level.
    sqlx::query("UPDATE work_publications SET min_review_level='admin' WHERE work_id=$1")
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    let missing = path.replace(&case.to_string(), &Uuid::now_v7().to_string());
    let get = async |url: &str| {
        send_raw_request(
            app,
            "GET",
            url,
            OTHER,
            &[("accept", "image/webp"), ("if-none-match", "*")],
            vec![],
        )
        .await
    };
    let denied = get(&path).await;
    assert_eq!(denied.0, StatusCode::NOT_FOUND);
    assert_eq!(denied, get(&missing).await);
    let staff = path.replace("/api/v1/", "/api/v1/staff/");
    assert_eq!(bytes(app, &staff, OTHER, 200).await, original);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn expired_appointment_requeues_and_suspended_reviewer_keeps_code_with_image_files(
    pool: PgPool,
) {
    use vink_app::domain::principal::SuspensionReason;

    let host = host(&pool).await;
    let app = &host.app;
    let _asset = prepare(&host).await;
    let (_, snap) = command_on(app, "snapshots", capture()).await;
    let revision = snap["revision_id"].as_str().unwrap();
    let (status, _) = command_on(
        app,
        "publication/request-public",
        json!({"command_key":"gui-anh-het-han-1489","expected_generation":2,"revision_id":revision}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let case: Uuid = sqlx::query_scalar("SELECT id FROM moderation_cases WHERE revision_id=$1")
        .bind(Uuid::parse_str(revision).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    let grant = appoint(&pool, OTHER.unwrap()).await;
    let path = format!("/api/v1/moderation/works/cases/{case}");
    assert_eq!(
        call(
            app,
            "POST",
            &format!("{path}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Suspended reviewer gets `principal_suspended` even when image storage is enabled.
    suspend_principal(
        &pool,
        PrincipalId::from_uuid(OTHER.unwrap()),
        &SuspensionReason::parse("Đình chỉ kiểm thử #1489").unwrap(),
    )
    .await
    .unwrap();
    let (status, _, raw) = call(
        app,
        "POST",
        &format!("{path}/conclude"),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Ổn"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{raw}");
    assert_eq!(
        serde_json::from_str::<Value>(&raw).unwrap()["error"]["code"],
        "principal_suspended",
        "{raw}"
    );
    reinstate_principal(&pool, PrincipalId::from_uuid(OTHER.unwrap()))
        .await
        .unwrap();

    // MOD-12: an expired appointment must return the claimed case to `queued` on approve too.
    sqlx::query(
        "UPDATE moderation_grants SET expires_at = now() - interval '1 second' WHERE id=$1",
    )
    .bind(grant)
    .execute(&pool)
    .await
    .unwrap();
    let (status, _, raw) = call(
        app,
        "POST",
        &format!("{path}/conclude"),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Ổn"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{raw}");
    let state: (String, i64, Option<Uuid>) =
        sqlx::query_as("SELECT state, version, claimed_by FROM moderation_cases WHERE id=$1")
            .bind(case)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, ("queued".into(), 3, None));
}

async fn submit_illustrated_case(
    host: &Host,
    pool: &PgPool,
    draft_version: i64,
    generation: i64,
    suffix: &str,
) -> (String, Uuid, Uuid, i64) {
    let asset = ready(host, OWNER, WORK, &format!("gui-anh-{suffix}")).await;
    let source = format!("# Bài {suffix}\n\n{}\n\nĐoạn kết.", image("Ảnh", &asset));
    assert_eq!(
        save_text(&host.app, draft_version, &source).await.0,
        StatusCode::OK
    );
    let (status, snap) = command_on(
        &host.app,
        "snapshots",
        json!({
            "command_key": format!("chup-{suffix}"),
            "expected_draft_version": draft_version + 1,
            "expected_metadata_version": 1,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{snap}");
    let revision = Uuid::parse_str(snap["revision_id"].as_str().unwrap()).unwrap();
    let (status, answer) = command_on(
        &host.app,
        "publication/request-public",
        json!({
            "command_key": format!("gui-{suffix}"),
            "expected_generation": generation,
            "revision_id": revision,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let case: Uuid = sqlx::query_scalar("SELECT id FROM moderation_cases WHERE revision_id=$1")
        .bind(revision)
        .fetch_one(pool)
        .await
        .unwrap();
    (
        asset,
        revision,
        case,
        answer["generation"].as_i64().unwrap(),
    )
}

async fn decision_history(pool: &PgPool, revision: Uuid) -> Vec<(i64, String)> {
    sqlx::query_as(
        "SELECT decision_version, moderation FROM work_revision_decision_history
          WHERE revision_id = $1 ORDER BY decision_version",
    )
    .bind(revision)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn current_public_revision(pool: &PgPool, work: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT revision_id FROM publications WHERE work_id = $1")
        .bind(work)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn claimed_with_image(host: &Host, pool: &PgPool) -> (Uuid, Uuid, Uuid, String) {
    let (asset, revision, case, _) = submit_illustrated_case(host, pool, 1, 2, "claim-1489").await;
    let grant = appoint(pool, OTHER.unwrap()).await;
    let (status, _, body) = call(
        &host.app,
        "POST",
        &format!("/api/v1/moderation/works/cases/{case}/claim"),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_version": 1})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (case, revision, grant, asset)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn stale_or_corrupt_case_never_checks_object_storage(pool: PgPool) {
    use vink_app::application::moderation::{ModerationActionError, WorkCaseConclusionStore};
    use vink_app::domain::ids::CaseId;
    use vink_app::domain::moderation::authority::ReviewActor;
    use vink_app::domain::moderation::case::CaseVersion;

    let host = host(&pool).await;
    let (case, revision, _, _) = claimed_with_image(&host, &pool).await;
    let path = format!("/api/v1/moderation/works/cases/{case}/conclude");
    let approve = async |app: &Router, version: i64| {
        call(
            app,
            "POST",
            &path,
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version":version, "verdict":"approved"})),
        )
        .await
    };
    host.store.unreadable.store(1, Ordering::SeqCst);
    let (status, _, body) = approve(&host.app, 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(json(&body)["error"]["code"], "case_version_stale", "{body}");

    sqlx::query("UPDATE moderation_cases SET content_digest = repeat('0', 64) WHERE id = $1")
        .bind(case)
        .execute(&pool)
        .await
        .unwrap();
    let store = PgStore::new(pool.clone()).with_image_review(true);
    let snapshot = store
        .case_images_for_approval(
            ReviewActor::Moderator(PrincipalId::from_uuid(OTHER.unwrap())),
            CaseId::from_uuid(case),
            CaseVersion::new(2).unwrap(),
            time::OffsetDateTime::now_utc(),
        )
        .await;
    assert_eq!(snapshot, Err(ModerationActionError::Internal));
    for app in [&host.app, &app_with(&pool, None, None)] {
        let (status, _, body) = approve(app, 2).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    }
    assert_eq!(host.store.unreadable.load(Ordering::SeqCst), 1);
    assert_eq!(
        decision_history(&pool, revision).await,
        [(1, "pending".into())]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn admin_seat_cannot_verify_a_claim_taken_with_a_product_grant(pool: PgPool) {
    let host = host(&pool).await;
    let (case, revision, _, _) = claimed_with_image(&host, &pool).await;
    crate::work_moderation::seat_admin(&pool, OTHER.unwrap()).await;
    host.store.unreadable.store(1, Ordering::SeqCst);
    let (status, _, body) = call(
        &host.app,
        "POST",
        &format!("/api/v1/staff/moderation/works/cases/{case}/conclude"),
        OTHER,
        Some(STAFF_ORIGIN),
        Some(json!({"expected_version":2, "verdict":"approved"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(json(&body)["error"]["code"], "not_authorized", "{body}");
    assert_eq!(host.store.unreadable.load(Ordering::SeqCst), 1);
    assert_eq!(
        decision_history(&pool, revision).await,
        [(1, "pending".into())]
    );
}

async fn approve_during_change(
    host: &Host,
    case: Uuid,
    change: impl Future<Output = ()>,
) -> (StatusCode, String) {
    let path = format!("/api/v1/moderation/works/cases/{case}/conclude");
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let ((status, _, body), ()) = tokio::join!(
        call(
            &host.app,
            "POST",
            &path,
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version":2, "verdict":"approved"}))
        ),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            change.await;
            resume.send(()).unwrap();
        }
    );
    (status, body)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn changed_image_links_refuse_an_otherwise_verified_approval(pool: PgPool) {
    let host = host(&pool).await;
    let before = current_public_revision(&pool, WORK).await;
    let (case, revision, _, _) = claimed_with_image(&host, &pool).await;
    let extra = ready(&host, OWNER, WORK, "extra-1489").await;
    let (status, body) = approve_during_change(&host, case, async {
        // Simulate a changed set of links without mutating any immutable row.
        sqlx::query(
            "INSERT INTO revision_images (work_id, revision_id, image_id, sha256)
                     SELECT work_id, $1, id, sha256 FROM work_images WHERE id = $2",
        )
        .bind(revision)
        .bind(Uuid::parse_str(&extra).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    })
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        json(&body)["error"]["code"],
        "images_not_reviewable",
        "{body}"
    );
    assert_eq!(current_public_revision(&pool, WORK).await, before);
    assert_eq!(
        decision_history(&pool, revision).await,
        [(1, "pending".into())]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn expiry_during_a_failed_image_read_still_requeues_the_claim(pool: PgPool) {
    let host = host(&pool).await;
    let before = current_public_revision(&pool, WORK).await;
    let (case, revision, grant, asset) = claimed_with_image(&host, &pool).await;
    let (status, body) = approve_during_change(&host, case, async {
        sqlx::query(
            "UPDATE moderation_grants SET expires_at = now() - interval '1 second' WHERE id=$1",
        )
        .bind(grant)
        .execute(&pool)
        .await
        .unwrap();
        host.store.delete(&object_of(&pool, &asset).await).unwrap();
    })
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(json(&body)["error"]["code"], "not_authorized", "{body}");
    let state: (String, i64, Option<Uuid>) =
        sqlx::query_as("SELECT state, version, claimed_by FROM moderation_cases WHERE id=$1")
            .bind(case)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, ("queued".into(), 3, None));
    assert_eq!(current_public_revision(&pool, WORK).await, before);
    assert_eq!(
        decision_history(&pool, revision).await,
        [(1, "pending".into())]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn direct_use_case_concludes_illustrated_and_rejects_without_storage_or_bytes(pool: PgPool) {
    use time::OffsetDateTime;
    use vink_app::application::moderation::{ConcludeWorkCase, ModerationActionError};
    use vink_app::domain::ids::CaseId;
    use vink_app::domain::moderation::DecisionReason;
    use vink_app::domain::moderation::authority::ReviewActor;
    use vink_app::domain::moderation::case::{CaseVerdict, CaseVersion};

    let host = host(&pool).await;
    let initial_public = current_public_revision(&pool, WORK).await;
    let (asset, rev1, case1, gen1) = submit_illustrated_case(&host, &pool, 1, 2, "uc-1").await;
    appoint(&pool, OTHER.unwrap()).await;
    let reviewer = ReviewActor::Moderator(PrincipalId::from_uuid(OTHER.unwrap()));
    assert_eq!(
        call(
            &host.app,
            "POST",
            &format!("/api/v1/moderation/works/cases/{case1}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );

    let vink = Vink::new(PgStore::new(pool.clone()).with_image_review(true));
    let files = ImageFiles::new(host.store.clone());
    let approve = || ConcludeWorkCase {
        case_id: CaseId::from_uuid(case1),
        expected_version: CaseVersion::new(2).unwrap(),
        verdict: CaseVerdict::Approve,
        reason: Some(DecisionReason::parse("Đã kiểm tra qua use case").unwrap()),
        now: OffsetDateTime::now_utc(),
    };

    // Without storage, illustrated approval fails closed and writes no decision.
    assert_eq!(
        vink.conclude_work_case::<ImageFiles>(reviewer, approve(), None)
            .await
            .unwrap_err(),
        ModerationActionError::Conflict("images_not_reviewable")
    );
    assert_eq!(decision_history(&pool, rev1).await, [(1, "pending".into())]);
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);

    // Missing, tampered and temporarily unavailable storage bytes all refuse without writing.
    let object = object_of(&pool, &asset).await;
    let original = host.store.read(&object).unwrap();
    host.store.delete(&object).unwrap();
    assert_eq!(
        vink.conclude_work_case(reviewer, approve(), Some(&files))
            .await
            .unwrap_err(),
        ModerationActionError::Conflict("images_not_reviewable")
    );
    host.store.put_new(&object, b"sai-byte").unwrap();
    assert_eq!(
        vink.conclude_work_case(reviewer, approve(), Some(&files))
            .await
            .unwrap_err(),
        ModerationActionError::Conflict("images_not_reviewable")
    );
    host.store.delete(&object).unwrap();
    host.store.put_new(&object, &original).unwrap();
    host.store.unreadable.store(1, Ordering::SeqCst);
    assert_eq!(
        vink.conclude_work_case(reviewer, approve(), Some(&files))
            .await
            .unwrap_err(),
        ModerationActionError::Conflict("images_not_reviewable")
    );
    assert_eq!(decision_history(&pool, rev1).await, [(1, "pending".into())]);
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);

    // Once valid bytes are readable, the direct use case commits exactly one approval.
    vink.conclude_work_case(reviewer, approve(), Some(&files))
        .await
        .unwrap();
    assert_eq!(
        decision_history(&pool, rev1).await,
        [(1, "pending".into()), (2, "approved".into())]
    );
    assert_eq!(current_public_revision(&pool, WORK).await, Some(rev1));

    // Rejection works without storage and even when the object bytes are gone.
    let (asset2, rev2, case2, _) = submit_illustrated_case(&host, &pool, 2, gen1, "uc-2").await;
    assert_eq!(
        call(
            &host.app,
            "POST",
            &format!("/api/v1/moderation/works/cases/{case2}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );
    host.store.delete(&object_of(&pool, &asset2).await).unwrap();
    vink.conclude_work_case::<ImageFiles>(
        reviewer,
        ConcludeWorkCase {
            case_id: CaseId::from_uuid(case2),
            expected_version: CaseVersion::new(2).unwrap(),
            verdict: CaseVerdict::Reject,
            reason: Some(DecisionReason::parse("Từ chối khi thiếu kho").unwrap()),
            now: OffsetDateTime::now_utc(),
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        decision_history(&pool, rev2).await,
        [(1, "pending".into()), (2, "rejected".into())]
    );
    assert_eq!(current_public_revision(&pool, WORK).await, Some(rev1));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_changes_during_storage_read_prevent_wrong_approval(pool: PgPool) {
    let host = host(&pool).await;
    let app = &host.app;
    let admin = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Quản trị #1489')")
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    crate::work_moderation::seat_admin(&pool, admin).await;
    appoint(&pool, OTHER.unwrap()).await;

    let initial_public = current_public_revision(&pool, WORK).await;

    // 1. Product Moderator loses appointment while bytes are being read outside DB locks.
    let (_asset1, rev1, case1, gen1) =
        submit_illustrated_case(&host, &pool, 1, 2, "race-revoke").await;
    let case1_path = format!("/api/v1/moderation/works/cases/{case1}");
    assert_eq!(
        call(
            app,
            "POST",
            &format!("{case1_path}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let case1_conclude = format!("{case1_path}/conclude");
    let ((status, _, body), ()) = tokio::join!(
        call(
            app,
            "POST",
            &case1_conclude,
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Ổn"})),
        ),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            vink_app::persistence::revoke_moderator(&pool, PrincipalId::from_uuid(OTHER.unwrap()))
                .await
                .unwrap();
            resume.send(()).unwrap();
        }
    );
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(decision_history(&pool, rev1).await, [(1, "pending".into())]);
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);

    // 2. Staff Admin loses seat while reading bytes on Staff route.
    let staff_case1 = format!("/api/v1/staff/moderation/works/cases/{case1}");
    assert_eq!(
        call(
            app,
            "POST",
            &format!("{staff_case1}/claim"),
            Some(admin),
            Some(STAFF_ORIGIN),
            Some(json!({"expected_version": 3})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let staff_case1_conclude = format!("{staff_case1}/conclude");
    let ((status, _, body), ()) = tokio::join!(
        call(
            app,
            "POST",
            &staff_case1_conclude,
            Some(admin),
            Some(STAFF_ORIGIN),
            Some(json!({"expected_version": 4, "verdict": "approved", "reason": "Ổn"})),
        ),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            vink_app::persistence::moderation::remove_admin_seat(
                &mut pool.acquire().await.unwrap(),
                "test",
                PrincipalId::from_uuid(admin),
                Some("gỡ ghế giữa chừng"),
            )
            .await
            .unwrap();
            resume.send(()).unwrap();
        }
    );
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(decision_history(&pool, rev1).await, [(1, "pending".into())]);
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);
    crate::work_moderation::seat_admin(&pool, admin).await;
    appoint(&pool, OTHER.unwrap()).await;

    // 3. Competing Staff takeover + rejection lands while Product Moderator is reading bytes.
    assert_eq!(
        call(
            app,
            "POST",
            &format!("{case1_path}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 5})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let ((status, _, body), ()) = tokio::join!(
        call(
            app,
            "POST",
            &case1_conclude,
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 6, "verdict": "approved", "reason": "Ổn"})),
        ),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                call(
                    app,
                    "POST",
                    &format!("{staff_case1}/takeover"),
                    Some(admin),
                    Some(STAFF_ORIGIN),
                    Some(json!({"expected_version": 6, "reason": "Admin tiếp quản"})),
                )
                .await
                .0,
                StatusCode::OK
            );
            assert_eq!(
                call(
                    app,
                    "POST",
                    &format!("{staff_case1}/conclude"),
                    Some(admin),
                    Some(STAFF_ORIGIN),
                    Some(
                        json!({"expected_version": 7, "verdict": "rejected", "reason": "Chưa đạt"})
                    ),
                )
                .await
                .0,
                StatusCode::OK
            );
            resume.send(()).unwrap();
        }
    );
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(json(&body)["error"]["code"], "case_closed", "{body}");
    assert_eq!(
        decision_history(&pool, rev1).await,
        [(1, "pending".into()), (2, "rejected".into())]
    );
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);

    // 4. Author submits a newer revision while bytes of the older case are being verified.
    let (_asset2, rev2, case2, gen2) =
        submit_illustrated_case(&host, &pool, 2, gen1, "race-supersede").await;
    let case2_path = format!("/api/v1/moderation/works/cases/{case2}");
    assert_eq!(
        call(
            app,
            "POST",
            &format!("{case2_path}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let case2_conclude = format!("{case2_path}/conclude");
    let ((status, _, body), (asset3, rev3, case3, _gen3)) = tokio::join!(
        call(
            app,
            "POST",
            &case2_conclude,
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Ổn"})),
        ),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            let newer = submit_illustrated_case(&host, &pool, 3, gen2, "race-newer").await;
            resume.send(()).unwrap();
            newer
        }
    );
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(json(&body)["error"]["code"], "case_closed", "{body}");
    assert_eq!(decision_history(&pool, rev2).await, [(1, "pending".into())]);
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);

    // 5. Work review floor rises to `admin` between byte check and commit lock -> Product commit
    //    hides the case with 404 (MOD-15) and writes no decision.
    let _ = asset3;
    let case3_path = format!("/api/v1/moderation/works/cases/{case3}");
    assert_eq!(
        call(
            app,
            "POST",
            &format!("{case3_path}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let case3_conclude = format!("{case3_path}/conclude");
    let ((status, _, body), ()) = tokio::join!(
        call(
            app,
            "POST",
            &case3_conclude,
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Ổn"})),
        ),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            sqlx::query(
                "UPDATE work_publications SET min_review_level = 'admin' WHERE work_id = $1",
            )
            .bind(WORK)
            .execute(&pool)
            .await
            .unwrap();
            resume.send(()).unwrap();
        }
    );
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(decision_history(&pool, rev3).await, [(1, "pending".into())]);
    assert_eq!(current_public_revision(&pool, WORK).await, initial_public);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn product_staff_and_suspended_bot_conclude_policy_with_and_without_image_files(
    pool: PgPool,
) {
    use vink_app::domain::moderation::ReviewLevel;
    use vink_app::domain::principal::SuspensionReason;

    let host = host(&pool).await;
    let app_with_files = &host.app;
    let app_without_files = app_with(&pool, None, None);
    let admin = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Quản trị Staff')")
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    crate::work_moderation::seat_admin(&pool, admin).await;
    appoint(&pool, OTHER.unwrap()).await;

    // 1. Illustrated work: fails closed without image_files, succeeds via Staff with image_files.
    let (_asset, rev_img, case_img, _gen) =
        submit_illustrated_case(&host, &pool, 1, 2, "staff-img").await;
    let staff_img = format!("/api/v1/staff/moderation/works/cases/{case_img}");
    assert_eq!(
        call(
            app_with_files,
            "POST",
            &format!("{staff_img}/claim"),
            Some(admin),
            Some(STAFF_ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, _, body) = call(
        &app_without_files,
        "POST",
        &format!("{staff_img}/conclude"),
        Some(admin),
        Some(STAFF_ORIGIN),
        Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Thiếu kho"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        json(&body)["error"]["code"],
        "images_not_reviewable",
        "{body}"
    );
    assert_eq!(
        decision_history(&pool, rev_img).await,
        [(1, "pending".into())]
    );

    let (status, _, body) = call(
        app_with_files,
        "POST",
        &format!("{staff_img}/conclude"),
        Some(admin),
        Some(STAFF_ORIGIN),
        Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Staff đã kiểm ảnh"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(current_public_revision(&pool, WORK).await, Some(rev_img));

    // 2. Bot submissions on Product and Staff with image_files enabled: hidden admin level and
    //    suspended bot hold apply identically through the shared use case.
    let bot = PrincipalId::from_uuid(Uuid::now_v7());
    let mut create_bot = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO principals (id, display_name, kind) VALUES ($1, 'Bot kiểm thử', 'bot')",
    )
    .bind(bot.as_uuid())
    .execute(&mut *create_bot)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id)
         VALUES ($1, 'vink-automation', $2)",
    )
    .bind(bot.as_uuid())
    .bind(Uuid::now_v7().to_string())
    .execute(&mut *create_bot)
    .await
    .unwrap();
    create_bot.commit().await.unwrap();
    let vink = Vink::new(PgStore::new(pool.clone()).with_image_review(true));
    let submit_bot = async |level: ReviewLevel, key: &str| {
        let work = WorkId::from_uuid(Uuid::now_v7());
        vink.create_draft(
            Some(bot),
            work,
            DocumentData {
                format: "markdown".into(),
                source: format!("# Bài bot {key}\n\nNội dung chữ."),
            },
        )
        .await
        .unwrap();
        let snap = vink
            .capture_snapshot(Some(bot), work, &format!("snap-bot-1489-{key}"), 1, 1)
            .await
            .unwrap();
        vink.request_public_with_level(
            Some(bot),
            work,
            &format!("pub-bot-1489-{key}"),
            snap.revision_id,
            1,
            level,
        )
        .await
        .unwrap();
        let case: Uuid = sqlx::query_scalar("SELECT id FROM moderation_cases WHERE revision_id=$1")
            .bind(snap.revision_id.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
        (work, snap.revision_id, case)
    };
    let (low_work, low_rev, low_case) = submit_bot(ReviewLevel::Moderator, "low").await;
    sqlx::query(
        "UPDATE work_publications SET bot_first_submitted_at = bot_first_submitted_at - interval '2 days' WHERE work_id = $1",
    )
    .bind(low_work.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    let (high_work, high_rev, high_case) = submit_bot(ReviewLevel::Admin, "high").await;

    let low_product = format!("/api/v1/moderation/works/cases/{low_case}");
    let high_product = format!("/api/v1/moderation/works/cases/{high_case}");
    let high_staff = format!("/api/v1/staff/moderation/works/cases/{high_case}");

    assert_eq!(
        call(
            app_with_files,
            "POST",
            &format!("{low_product}/claim"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            app_with_files,
            "POST",
            &format!("{high_staff}/claim"),
            Some(admin),
            Some(STAFF_ORIGIN),
            Some(json!({"expected_version": 1})),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Product Moderator cannot discover or conclude an Admin-level bot case even with storage on.
    assert_eq!(
        call(
            app_with_files,
            "POST",
            &format!("{high_product}/conclude"),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Thử"})),
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    // Suspending the bot blocks approval on both Product and Staff without writing, while keeping
    // rejection available.
    suspend_principal(
        &pool,
        bot,
        &SuspensionReason::parse("Đình chỉ bot #1489").unwrap(),
    )
    .await
    .unwrap();
    // Bot snapshots are text-only. Neither route should consult even a failing image store.
    host.store.unreadable.store(1, Ordering::SeqCst);
    for app in [app_with_files, &app_without_files] {
        for (url, actor, origin) in [
            (format!("{low_product}/conclude"), OTHER, ORIGIN),
            (format!("{high_staff}/conclude"), Some(admin), STAFF_ORIGIN),
        ] {
            let (status, _, body) = call(
                app,
                "POST",
                &url,
                actor,
                Some(origin),
                Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Ổn"})),
            )
            .await;
            assert_eq!(status, StatusCode::CONFLICT, "{url}: {body}");
            assert_eq!(json(&body)["error"]["code"], "author_suspended", "{body}");
        }
    }
    assert_eq!(host.store.unreadable.load(Ordering::SeqCst), 1);
    assert_eq!(
        decision_history(&pool, low_rev.as_uuid()).await,
        [(1, "pending".into())]
    );
    assert_eq!(
        decision_history(&pool, high_rev.as_uuid()).await,
        [(1, "pending".into())]
    );
    assert_eq!(
        current_public_revision(&pool, low_work.as_uuid()).await,
        None
    );
    assert_eq!(
        current_public_revision(&pool, high_work.as_uuid()).await,
        None
    );

    // Rejection of a suspended bot's case still succeeds, and text-only approval works without
    // image_files once reinstated.
    let (status, _, body) = call(
        app_with_files,
        "POST",
        &format!("{low_product}/conclude"),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_version": 2, "verdict": "rejected", "reason": "Từ chối bot"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    reinstate_principal(&pool, bot).await.unwrap();
    let (status, _, body) = call(
        &app_without_files,
        "POST",
        &format!("{high_staff}/conclude"),
        Some(admin),
        Some(STAFF_ORIGIN),
        Some(json!({"expected_version": 2, "verdict": "approved", "reason": "Duyệt chữ không cần kho"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        current_public_revision(&pool, high_work.as_uuid()).await,
        Some(high_rev.as_uuid())
    );
}
