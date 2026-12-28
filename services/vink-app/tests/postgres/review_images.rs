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
