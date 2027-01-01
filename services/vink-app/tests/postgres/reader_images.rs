//! WR-08 #1222. The Reader and every byte must follow the readable pointer together.
use super::*;

struct Illustrated {
    revision: String,
    asset: String,
    case: String,
    generation: i64,
}

impl Illustrated {
    fn url(&self) -> String {
        format!(
            "/api/v1/works/{WORK}/reader/{}/images/{}/content",
            self.revision, self.asset
        )
    }

    async fn verdict(&self, app: &Router, verdict: &str) -> u16 {
        let (status, _, _) = call(
            app,
            "POST",
            &format!("{}/conclude", self.case),
            OTHER,
            Some(ORIGIN),
            Some(json!({"expected_version":2,"verdict":verdict,"reason":"Đã đối chiếu ảnh"})),
        )
        .await;
        status.as_u16()
    }

    async fn current(&self, app: &Router) -> String {
        for suffix in ["reader", "publication"] {
            let (status, _, raw) = call(
                app,
                "GET",
                &format!("/api/v1/works/{WORK}/{suffix}"),
                None,
                None,
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{raw}");
            let dto: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(dto["revision_id"], self.revision);
            assert_eq!(dto["images"].as_array().unwrap().len(), 1);
            assert_eq!(dto["images"][0]["asset_id"], self.asset);
            assert_eq!(dto["images"][0]["image"]["width"], 120);
            assert!(!raw.contains("sha256") && !raw.contains("object_key"));
        }
        let path = self.url();
        let (s, h, b) =
            send_raw_request(app, "GET", &path, None, &[("accept", "image/webp")], vec![]).await;
        assert_eq!(s, 200);
        assert_eq!(&b[8..12], b"WEBP");
        assert_eq!(h["cache-control"], "private, no-store");
        assert_eq!(h["cross-origin-resource-policy"], "same-origin");
        let tag = h["etag"].to_str().unwrap();
        for (method, condition, expected) in [
            ("HEAD", "", 200),
            ("HEAD", tag, 304),
            ("GET", tag, 304),
            ("GET", "*", 304),
        ] {
            let (status, headers, bytes) = send_raw_request(
                app,
                method,
                &path,
                None,
                &[("if-none-match", condition)],
                vec![],
            )
            .await;
            assert_eq!(status, expected);
            assert_eq!(headers["etag"], tag);
            assert_eq!(headers["cache-control"], "private, no-store");
            assert!(bytes.is_empty());
        }
        tag.to_string()
    }
}

async fn deny(app: &Router, path: &str, etag: &str) {
    for method in ["GET", "HEAD"] {
        for condition in ["", etag, "*"] {
            let (status, headers, bytes) = send_raw_request(
                app,
                method,
                path,
                None,
                &[("if-none-match", condition)],
                vec![],
            )
            .await;
            assert_eq!(status, 404, "{method} {path}");
            assert_eq!(headers["cache-control"], "private, no-store");
            assert!(!headers.contains_key("etag"));
            assert!(!bytes.windows(4).any(|s| s == b"WEBP"));
            if method == "HEAD" {
                assert!(bytes.is_empty());
            }
        }
    }
}

async fn submit(host: &Host, pool: &PgPool, draft: i64, generation: i64) -> Illustrated {
    let asset = ready(host, OWNER, WORK, &format!("gui-anh-1222-{draft}")).await;
    submit_showing(host, pool, draft, generation, asset).await
}

async fn submit_showing(
    host: &Host,
    pool: &PgPool,
    draft: i64,
    generation: i64,
    asset: String,
) -> Illustrated {
    let app = &host.app;
    let source = format!(
        "# Mưa {draft}\n\n{}\n\nSau vườn\n\n{}",
        image("Bờ tre", &asset),
        image("Tre", &asset)
    );
    assert_eq!(save_text(app, draft, &source).await.0, 200);
    let (status,snap)=command_on(app,"snapshots",json!({"command_key": format!("chup-anh-1222-{draft}"), "expected_draft_version":draft+1, "expected_metadata_version":1})).await;
    assert_eq!(status, 201, "{snap}");
    let revision = snap["revision_id"].as_str().unwrap().to_owned();
    let (status,answer)=command_on(app,"publication/request-public",json!({"command_key":format!("xin-dang-1222-{draft}"),"expected_generation":generation,"revision_id":revision})).await;
    assert_eq!(status, 200, "{answer}");
    let id: Uuid = sqlx::query_scalar("SELECT id FROM moderation_cases WHERE revision_id=$1")
        .bind(Uuid::parse_str(&revision).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    let case = format!("/api/v1/moderation/works/cases/{id}");
    let (s, _, b) = call(
        app,
        "POST",
        &format!("{case}/claim"),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_version":1})),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    Illustrated {
        revision,
        asset,
        case,
        generation: answer["generation"].as_i64().unwrap(),
    }
}

async fn published(pool: &PgPool) -> (Host, Illustrated) {
    let host = host(pool).await;
    appoint(pool, OTHER.unwrap()).await;
    let a = submit(&host, pool, 1, 2).await;
    deny(&host.app, &a.url(), "*").await;
    assert_eq!(a.verdict(&host.app, "approved").await, 200);
    (host, a)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reader_images_follow_only_the_pointer(pool: PgPool) {
    let (host, a) = published(&pool).await;
    let app = &host.app;
    let tag = a.current(app).await;
    let b = submit(&host, &pool, 2, a.generation).await;
    assert_eq!(a.current(app).await, tag);
    deny(app, &b.url(), &tag).await;
    deny(app, &a.url().replace(&a.asset, &b.asset), &tag).await;
    deny(
        app,
        &a.url()
            .replace(&WORK.to_string(), &Uuid::now_v7().to_string()),
        &tag,
    )
    .await;
    assert_eq!(b.verdict(app, "rejected").await, 200);
    assert_eq!(a.current(app).await, tag);
    deny(app, &b.url(), &tag).await;
    let c = submit(&host, &pool, 3, b.generation).await;
    let d = submit(&host, &pool, 4, c.generation).await;
    // A superseded intent closes review. A late approval cannot change the pointer and now
    // reports the same `409 case_closed` conflict as rejections and text-only conclusions (#1489).
    let (status, _, raw) = call(
        app,
        "POST",
        &format!("{}/conclude", c.case),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_version":2,"verdict":"approved","reason":"Đã đối chiếu ảnh"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{raw}");
    assert_eq!(json(&raw)["error"]["code"], "case_closed", "{raw}");
    deny(app, &c.url(), &tag).await;
    assert_eq!(a.current(app).await, tag);
    assert_eq!(d.verdict(app, "approved").await, 200);
    let next = d.current(app).await;
    assert_ne!(tag, next);
    deny(app, &a.url(), &tag).await;
    let (status,_,body)=call(app,"POST",&format!("/api/v1/moderation/works/{WORK}/unpublish"),OTHER,Some(ORIGIN),
        Some(json!({"expected_revision_id":d.revision,"expected_decision_version":2,"reason":"Rút bản đăng"}))).await;
    assert_eq!(status, 200, "{body}");
    deny(app, &d.url(), &next).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reader_images_hidden_during_storage_read(pool: PgPool) {
    let (host, a) = published(&pool).await;
    let app = &host.app;
    let tag = a.current(app).await;
    let (started, wait) = tokio::sync::oneshot::channel();
    let (resume, release) = std::sync::mpsc::channel();
    *host.store.pause_read.lock().unwrap() = Some((started, release));
    let path = a.url();
    let ((status, headers, bytes), ()) = tokio::join!(
        send_raw_request(app, "GET", &path, None, &[], vec![]),
        async {
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .unwrap()
                .unwrap();
            let (s, b) = command_on(
                app,
                "publication/set-private",
                json!({"command_key":"rut-bai-1222","expected_generation":a.generation}),
            )
            .await;
            resume.send(()).unwrap();
            assert_eq!(s, 200, "{b}");
        }
    );
    assert_eq!(status, 404);
    assert!(!headers.contains_key("etag") && !bytes.windows(4).any(|s| s == b"WEBP"));
    deny(app, &path, &tag).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reader_images_deleted_and_upload_switch(pool: PgPool) {
    let (host, a) = published(&pool).await;
    let tag = a.current(&host.app).await;
    let readonly = app_with(&pool, None, Some(ImageFiles::new(host.store.clone())));
    assert_eq!(a.current(&readonly).await, tag);
    let disabled = app_with(&pool, None, None);
    deny(&disabled, &a.url(), &tag).await;
    let (status, _, raw) = call(
        &disabled,
        "GET",
        &format!("/api/v1/works/{WORK}/reader"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, 200);
    let text: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(text["revision_id"], a.revision);
    assert!(text.get("images").is_none());
    let (s, b) = command_on(
        &host.app,
        "delete",
        json!({"command_key":"xoa-bai-1222","expected_generation":a.generation}),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    deny(&readonly, &a.url(), &tag).await;
}

/// #1281: r1 is public, r2 waits and shows the same image. Withdrawing r1 closes the public bytes;
/// the reviewer of r2 still reads them and no reclaim pass may remove them.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn withdrawing_beside_a_waiting_revision_keeps_the_shared_image(pool: PgPool) {
    use vink_app::domain::image_reclaim::{Kept, Verdict, decide};
    let (host, a) = published(&pool).await;
    let app = &host.app;
    let tag = a.current(app).await;
    let b = submit_showing(&host, &pool, 2, a.generation, a.asset.clone()).await;
    // The draft moves on, so only the two revisions still hold the image.
    assert_eq!(save_text(app, 3, "# Không còn ảnh").await.0, 200);
    let (status, _, body) = call(
        app,
        "POST",
        &format!("/api/v1/moderation/works/{WORK}/unpublish"),
        OTHER,
        Some(ORIGIN),
        Some(json!({"expected_revision_id":a.revision,"expected_decision_version":2,"reason":"Rút bản đăng"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    deny(app, &a.url(), &tag).await;
    deny(app, &b.url(), &tag).await;
    let (status, _, bytes) = send_raw_request(
        app,
        "GET",
        &format!("{}/images/{}/content", b.case, b.asset),
        OTHER,
        &[("accept", "image/webp")],
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&bytes[8..12], b"WEBP");
    let held = vink_app::persistence::image_reclaim::page(&pool, None, 10)
        .await
        .unwrap();
    let later = time::OffsetDateTime::now_utc() + time::Duration::days(365);
    let verdicts: Vec<_> = held
        .iter()
        .map(|row| decide(row, later, Some(time::Duration::hours(24))))
        .collect();
    assert_eq!(verdicts, [Verdict::Keep(Kept::Linked)]);
    assert_eq!(b.verdict(app, "approved").await, 200);
    b.current(app).await;
    deny(app, &a.url(), &tag).await;
}
