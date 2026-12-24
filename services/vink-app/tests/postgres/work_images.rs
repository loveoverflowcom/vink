//! WR-08 (#1215): private image upload over real loopback HTTP/1, a real private directory (or a
//! scripted store) and disposable PostgreSQL.
#[path = "draft_images.rs"]
mod draft_images;

use super::*;
use axum::body::Bytes;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hyper::body::Frame;
use hyper_util::rt::TokioIo;
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use tokio::sync::mpsc;
use vink_app::domain::work_image::UploadLimits;
use vink_app::media::{ImageFiles, MediaUploads, open_store};
use vink_app::persistence::{reinstate_principal, suspend_principal};
use vink_media::{
    DeleteOutcome, MediaStore, MemoryMediaStore, ObjectKey, ObjectReceipt, StoreError,
};

const PNG: &str = "image/png";

fn corpus(name: &str) -> Vec<u8> {
    let line = include_str!("../../../vink-media/fixtures/image-corpus.txt")
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no corpus entry {name}"));
    STANDARD.decode(line).unwrap()
}

fn command(key: &str, mime: &str, bytes: &[u8]) -> Value {
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    json!({"command_key": key, "mime": mime, "bytes": bytes.len(), "sha256": digest})
}

type ReadPause = (
    tokio::sync::oneshot::Sender<()>,
    std::sync::mpsc::Receiver<()>,
);

/// What the store does with the next calls, around a store that keeps the objects.
#[derive(Default)]
struct ScriptedStore<S = MemoryMediaStore> {
    objects: S,
    refuse: AtomicUsize,
    lose_answer: AtomicUsize,
    unreadable: AtomicUsize,
    pause_read: std::sync::Mutex<Option<ReadPause>>,
    refuse_delete: AtomicUsize,
    lose_delete: AtomicUsize,
}

fn take(counter: &AtomicUsize) -> bool {
    counter
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
            left.checked_sub(1)
        })
        .is_ok()
}

fn down() -> StoreError {
    StoreError::Unavailable {
        detail: "scripted".into(),
    }
}

impl<S: MediaStore> MediaStore for ScriptedStore<S> {
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError> {
        if take(&self.refuse) {
            return Err(down());
        }
        let receipt = self.objects.put_new(key, bytes)?;
        if take(&self.lose_answer) {
            return Err(down());
        }
        Ok(receipt)
    }
    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        if take(&self.unreadable) {
            return Err(down());
        }
        let pause = self.pause_read.lock().unwrap().take();
        if let Some((started, release)) = pause {
            started.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(15)).unwrap();
        }
        self.objects.read(key)
    }
    fn size(&self, key: &ObjectKey) -> Result<u64, StoreError> {
        if take(&self.unreadable) {
            return Err(down());
        }
        self.objects.size(key)
    }
    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError> {
        if take(&self.refuse_delete) {
            return Err(down());
        }
        let outcome = self.objects.delete(key)?;
        if take(&self.lose_delete) {
            return Err(down());
        }
        Ok(outcome)
    }
}

struct Host<S = MemoryMediaStore> {
    app: Router,
    address: SocketAddr,
    store: Arc<ScriptedStore<S>>,
    server: tokio::task::JoinHandle<()>,
}

impl<S> Drop for Host<S> {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn listen(app: Router) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, server)
}

fn app_with(pool: &PgPool, media: Option<MediaUploads>, files: Option<ImageFiles>) -> Router {
    router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone()).with_image_review(files.is_some())),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(staff_test_entrance()))
        .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
            pool.clone(),
        )))))
        .with_media_uploads(media)
        .with_image_files(files),
    )
}

async fn host_with(pool: &PgPool, limits: UploadLimits, deadline: Option<Duration>) -> Host {
    host_on(pool, ScriptedStore::default(), limits, deadline).await
}

async fn host_on<S: MediaStore + 'static>(
    pool: &PgPool,
    store: ScriptedStore<S>,
    limits: UploadLimits,
    deadline: Option<Duration>,
) -> Host<S> {
    seed(pool).await;
    let store = Arc::new(store);
    let mut media = MediaUploads::with_store(store.clone(), limits).unwrap();
    if let Some(deadline) = deadline {
        media.body_deadline = deadline;
    }
    let app = app_with(pool, Some(media), Some(ImageFiles::new(store.clone())));
    let (address, server) = listen(app.clone()).await;
    Host {
        app,
        address,
        store,
        server,
    }
}

async fn host(pool: &PgPool) -> Host {
    host_with(pool, UploadLimits::TRIAL, None).await
}

/// A body without `Content-Length`, fed frame by frame by the test.
struct Fed(mpsc::UnboundedReceiver<Bytes>);

impl hyper::body::Body for Fed {
    type Data = Bytes;
    type Error = Infallible;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0
            .poll_recv(context)
            .map(|chunk| chunk.map(|chunk| Ok(Frame::data(chunk))))
    }
}

fn fed(bytes: &[u8]) -> Body {
    let (sender, receiver) = mpsc::unbounded_channel();
    for chunk in bytes.chunks(16 * 1024) {
        sender.send(Bytes::copy_from_slice(chunk)).unwrap();
    }
    Body::new(Fed(receiver))
}

struct Call<'a> {
    method: &'a str,
    path: String,
    actor: Option<Uuid>,
    origin: &'a str,
    mime: &'a str,
    cookie: Option<String>,
}

impl Call<'_> {
    async fn send(self, address: SocketAddr, body: Body) -> (StatusCode, Value) {
        let socket = tokio::net::TcpStream::connect(address).await.unwrap();
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(socket))
            .await
            .unwrap();
        let connection = tokio::spawn(connection);
        let mut request = Request::builder()
            .method(self.method)
            .uri(self.path)
            .header(header::HOST, address.to_string())
            .header(header::ORIGIN, self.origin)
            .header(header::CONTENT_TYPE, self.mime);
        if let Some(actor) = self.actor {
            request = request.header("x-test-principal", actor.to_string());
        }
        if let Some(cookie) = self.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let response = tokio::time::timeout(
            HTTP_EXCHANGE_LIMIT,
            sender.send_request(request.body(body).unwrap()),
        )
        .await
        .expect("the exchange ends")
        .unwrap();
        let status = response.status();
        // The Origin guard answers before these routes, with its own `no-store`.
        let cache = &response.headers()[header::CACHE_CONTROL];
        assert!(
            cache == "private, no-store"
                || (status == StatusCode::FORBIDDEN && cache == "no-store")
        );
        let raw = response.into_body().collect().await.unwrap().to_bytes();
        connection.abort();
        (status, serde_json::from_slice(&raw).unwrap())
    }
}

fn images(work: Uuid) -> String {
    format!("/api/v1/drafts/{work}/images")
}

async fn reserve_as(
    address: SocketAddr,
    actor: Option<Uuid>,
    work: Uuid,
    command: &Value,
) -> (StatusCode, Value) {
    Call {
        method: "POST",
        path: images(work),
        actor,
        origin: ORIGIN,
        mime: "application/json",
        cookie: None,
    }
    .send(address, Body::from(command.to_string()))
    .await
}

async fn reserve<S>(host: &Host<S>, command: &Value) -> (StatusCode, Value) {
    reserve_as(
        host.address,
        Some(dev_seed::SAMPLE_AUTHOR),
        dev_seed::SAMPLE_WORK,
        command,
    )
    .await
}

/// Reserves a new place and returns its asset.
async fn place<S>(host: &Host<S>, command: &Value) -> String {
    let (status, body) = reserve(host, command).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["state"], "awaiting_bytes", "{body}");
    assert!(body.get("image").is_none());
    body["asset_id"].as_str().unwrap().to_owned()
}

fn content<'a>(asset: &str, actor: Option<Uuid>, mime: &'a str) -> Call<'a> {
    Call {
        method: "PUT",
        path: format!("{}/{asset}/content", images(dev_seed::SAMPLE_WORK)),
        actor,
        origin: ORIGIN,
        mime,
        cookie: None,
    }
}

async fn put<S>(host: &Host<S>, asset: &str, mime: &str, body: Body) -> (StatusCode, Value) {
    content(asset, Some(dev_seed::SAMPLE_AUTHOR), mime)
        .send(host.address, body)
        .await
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("none")
}

async fn new_draft(pool: &PgPool) -> Uuid {
    let vink = Vink::new(PgStore::new(pool.clone()));
    let draft = create_test_draft(&vink, author()).await.unwrap();
    draft.work_id.as_uuid()
}

async fn states(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT state FROM work_images ORDER BY reserved_at")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn object_of(pool: &PgPool, asset: &str) -> ObjectKey {
    let key: Uuid = sqlx::query_scalar("SELECT object_key FROM work_images WHERE id = $1")
        .bind(Uuid::parse_str(asset).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    ObjectKey::from_uuid(key)
}

// AC-03 and AC-04: one asset, one receipt, no location, and the draft is untouched.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_retry_after_a_lost_answer_gets_the_first_receipt(pool: PgPool) {
    let host = host(&pool).await;
    let image = corpus("upright.png");
    let command = command("anh-mat-ack-01", PNG, &image);
    let asset = place(&host, &command).await;
    // The answer to the reservation was lost: the same place, not a second one.
    let (status, again) = reserve(&host, &command).await;
    assert_eq!(
        (status, again["asset_id"].as_str()),
        (StatusCode::OK, Some(&*asset))
    );

    let (status, receipt) = put(&host, &asset, PNG, Body::from(image.clone())).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let stored = host.store.read(&object_of(&pool, &asset).await).unwrap();
    assert_eq!(
        receipt,
        json!({"asset_id": asset, "state": "ready", "image": {
            "mime": "image/webp", "width": 120, "height": 176, "bytes": stored.len()}})
    );
    // POST recovers the receipt without another image. A repeated PUT still binds its bytes.
    assert_eq!(
        reserve(&host, &command).await,
        (StatusCode::OK, receipt.clone())
    );
    let mut wrong = image.clone();
    wrong[0] ^= 1;
    let (status, error) = put(&host, &asset, PNG, fed(&wrong)).await;
    assert_eq!(
        (status.as_u16(), code(&error)),
        (422, "image_content_mismatch")
    );
    wrong.push(0);
    assert_eq!(put(&host, &asset, PNG, fed(&wrong)).await.0.as_u16(), 413);
    assert_eq!(
        put(&host, &asset, PNG, fed(&image)).await,
        (StatusCode::OK, receipt)
    );
    assert_eq!(states(&pool).await, ["ready"]);
    assert_eq!(host.store.objects.len(), 1);

    // The same key for other bytes or another work is refused and changes nothing.
    let mut other = command.clone();
    other["bytes"] = json!(image.len() + 1);
    let work = new_draft(&pool).await;
    for (work, body) in [(dev_seed::SAMPLE_WORK, &other), (work, &command)] {
        let (status, body) =
            reserve_as(host.address, Some(dev_seed::SAMPLE_AUTHOR), work, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(code(&body), "idempotency_key_reused");
    }

    // An older client keeps saving text: the upload moved neither version nor source.
    let path = format!("/api/v1/drafts/{}", dev_seed::SAMPLE_WORK);
    let save = json!({"expected_version": 1, "document": source("markdown", "# Mưa\n\nChữ")});
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let (status, _, saved) = call(&host.app, "PUT", &path, owner, Some(ORIGIN), Some(save)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (_, _, draft) = call(&host.app, "GET", &path, owner, None, None).await;
    assert!(draft.contains(r#""version":2"#), "{draft}");
}

// AC-01: nobody but the signed-in author of a saved, living draft gets a place, and no byte of a
// refused body is needed for the answer.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_the_author_of_a_saved_draft_gets_a_place(pool: PgPool) {
    let host = host(&pool).await;
    let image = corpus("upright.png");
    let command = command("anh-sai-quyen-01", PNG, &image);
    let deleted = new_draft(&pool).await;
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let state = format!("/api/v1/works/{deleted}/publication/state");
    let (_, _, body) = call(&host.app, "GET", &state, owner, None, None).await;
    let generation = serde_json::from_str::<Value>(&body).unwrap()["generation"].clone();
    let delete = json!({"command_key": "xoa-nhap-co-anh", "expected_generation": generation,
        "draft_version": 1});
    let path = format!("/api/v1/works/{deleted}/delete");
    let (status, _, body) = call(&host.app, "POST", &path, owner, Some(ORIGIN), Some(delete)).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    for (label, actor, work, expected) in [
        ("guest", None, dev_seed::SAMPLE_WORK, 401),
        (
            "another member",
            Some(dev_seed::OTHER_PRINCIPAL),
            dev_seed::SAMPLE_WORK,
            404,
        ),
        ("an unsaved local draft", owner, Uuid::now_v7(), 404),
        ("a deleted draft", owner, deleted, 404),
    ] {
        let (status, body) = reserve_as(host.address, actor, work, &command).await;
        assert_eq!(status.as_u16(), expected, "{label}: {body}");
    }
    // A Staff session authenticates nobody on Product, and the Staff origin may not write here.
    for (origin, expected) in [(ORIGIN, 401), (STAFF_ORIGIN, 403)] {
        let mut staff = content(&Uuid::now_v7().to_string(), None, "application/json");
        staff.method = "POST";
        staff.path = images(dev_seed::SAMPLE_WORK);
        staff.origin = origin;
        staff.cookie = Some(format!(
            "{STAFF_SESSION_COOKIE}=staff-{}",
            dev_seed::SAMPLE_AUTHOR
        ));
        let (status, body) = staff
            .send(host.address, Body::from(command.to_string()))
            .await;
        assert_eq!(status.as_u16(), expected, "{origin}: {body}");
    }
    assert!(states(&pool).await.is_empty());

    // The asset ID alone opens nothing. These bodies never end, so the answer cannot wait for them.
    let asset = place(&host, &command).await;
    for (actor, expected) in [(None, 401), (Some(dev_seed::OTHER_PRINCIPAL), 404)] {
        let (_open, never_ends) = mpsc::unbounded_channel();
        let (status, body) = content(&asset, actor, PNG)
            .send(host.address, Body::new(Fed(never_ends)))
            .await;
        assert_eq!(status.as_u16(), expected, "{body}");
    }
    assert_eq!(states(&pool).await, ["pending"]);
    assert!(host.store.objects.is_empty());

    // Off by default: the same author on an App without a media directory.
    let (address, server) = listen(app_with(&pool, None, None)).await;
    let (status, _) = reserve_as(address, owner, dev_seed::SAMPLE_WORK, &command).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.abort();
}

// AC-01: the ceiling holds with and without `Content-Length`, and stops an endless body.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_body_never_exceeds_its_reservation(pool: PgPool) {
    let deadline = Some(Duration::from_millis(400));
    let host = host_with(&pool, UploadLimits::TRIAL, deadline).await;
    let image = corpus("upright.png");
    let limit = UploadLimits::TRIAL.image_bytes;
    let mut large = command("anh-qua-lon-001", PNG, &image);
    large["bytes"] = json!(limit + 1);
    let (status, body) = reserve(&host, &large).await;
    assert_eq!((status.as_u16(), code(&body)), (413, "image_too_large"));
    assert!(states(&pool).await.is_empty());

    let asset = place(&host, &command("anh-dung-co-001", PNG, &image)).await;
    let mut longer = image.clone();
    longer.extend_from_slice(&[0; 40 * 1024]);
    let mut damaged = image.clone();
    *damaged.last_mut().unwrap() ^= 1;
    for (label, body, expected, name) in [
        (
            "sized, too long",
            Body::from(longer.clone()),
            413,
            "payload_too_large",
        ),
        ("chunked, too long", fed(&longer), 413, "payload_too_large"),
        (
            "sized, too short",
            Body::from(image[1..].to_vec()),
            422,
            "image_content_mismatch",
        ),
        (
            "chunked, too short",
            fed(&image[1..]),
            422,
            "image_content_mismatch",
        ),
        (
            "other bytes",
            Body::from(damaged),
            422,
            "image_content_mismatch",
        ),
    ] {
        let (status, body) = put(&host, &asset, PNG, body).await;
        assert_eq!((status.as_u16(), code(&body)), (expected, name), "{label}");
    }
    let (status, _) = put(&host, &asset, "image/webp", Body::from(image.clone())).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let (_open, stalled) = mpsc::unbounded_channel();
    let (status, body) = put(&host, &asset, PNG, Body::new(Fed(stalled))).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (408, "image_upload_timeout")
    );

    // None of these consumed the reservation or reached the store.
    assert_eq!(states(&pool).await, ["pending"]);
    assert!(host.store.objects.is_empty());
    assert_eq!(put(&host, &asset, PNG, fed(&image)).await.0, StatusCode::OK);
}

// AC-01 and AC-03: racing requests are serial at commit, so neither quota nor images multiply.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn racing_requests_share_one_quota_and_one_asset(pool: PgPool) {
    let image = corpus("upright.png");
    let limits = UploadLimits {
        owner_bytes: image.len() as u64 * 2 - 1,
        ..UploadLimits::TRIAL
    };
    let host = host_with(&pool, limits, None).await;
    // Two different commands, room for one.
    let (first, second) = (
        command("anh-dua-quota-1", PNG, &image),
        command("anh-dua-quota-2", PNG, &image),
    );
    let (a, b) = tokio::join!(reserve(&host, &first), reserve(&host, &second));
    let mut answers = [a.0.as_u16(), b.0.as_u16()];
    answers.sort_unstable();
    assert_eq!(answers, [201, 409], "{} {}", a.1, b.1);
    let (won, winner, lost) = if a.0 == StatusCode::CREATED {
        (a.1, &first, b.1)
    } else {
        (b.1, &second, a.1)
    };
    assert_eq!(code(&lost), "image_quota_exceeded");

    // The same command raced with itself, for the place and for the bytes.
    let (a, b) = tokio::join!(reserve(&host, winner), reserve(&host, winner));
    assert_eq!((&a.1, &b.1), (&won, &won));
    let asset = won["asset_id"].as_str().unwrap();
    let (a, b) = tokio::join!(
        put(&host, asset, PNG, Body::from(image.clone())),
        put(&host, asset, PNG, fed(&image)),
    );
    assert_eq!(
        (a.0, b.0),
        (StatusCode::OK, StatusCode::OK),
        "{} {}",
        a.1,
        b.1
    );
    assert_eq!(a.1, b.1);
    assert_eq!(states(&pool).await, ["ready"]);
    assert_eq!(host.store.objects.len(), 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn uploads_in_flight_are_bounded_and_an_expired_place_is_free(pool: PgPool) {
    let limits = UploadLimits {
        owner_pending: 1,
        ..UploadLimits::TRIAL
    };
    let host = host_with(&pool, limits, None).await;
    let image = corpus("upright.png");
    let (first, second) = (
        command("anh-dang-cho-01", PNG, &image),
        command("anh-dang-cho-02", PNG, &image),
    );
    let asset = place(&host, &first).await;
    let (status, body) = reserve(&host, &second).await;
    assert_eq!((status.as_u16(), code(&body)), (503, "image_upload_busy"));

    sqlx::query("UPDATE work_images SET lease_expires_at = clock_timestamp()")
        .execute(&pool)
        .await
        .unwrap();
    // Without its place the upload is closed, before and not after the body.
    let (_open, never_ends) = mpsc::unbounded_channel();
    let (status, body) = put(&host, &asset, PNG, Body::new(Fed(never_ends))).await;
    assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));
    let other = place(&host, &second).await;
    assert_ne!(other, asset);
    assert_eq!(
        put(&host, &other, PNG, Body::from(image.clone())).await.0,
        StatusCode::OK
    );
    // The first command takes a place again and keeps its asset.
    let (status, body) = reserve(&host, &first).await;
    assert_eq!(
        (status, body["asset_id"].as_str()),
        (StatusCode::OK, Some(&*asset))
    );
    assert_eq!(
        put(&host, &asset, PNG, Body::from(image)).await.0,
        StatusCode::OK
    );
    assert_eq!(states(&pool).await, ["ready", "ready"]);
}

// AC-02: authority is checked again at confirmation, after the bytes were stored.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn losing_authority_while_the_body_arrives_gives_no_receipt(pool: PgPool) {
    let host = Arc::new(host(&pool).await);
    let image = corpus("upright.png");
    let me = author().unwrap();
    let asset = place(&host, &command("anh-mat-quyen-1", PNG, &image)).await;
    let object = object_of(&pool, &asset).await;

    // Sends half, waits until the server took a place for this body, then changes the facts.
    let half = image.len() / 2;
    let begin = async || {
        let (sender, receiver) = mpsc::unbounded_channel();
        sender.send(Bytes::copy_from_slice(&image[..half])).unwrap();
        let (uploading, asset) = (Arc::clone(&host), asset.clone());
        let task =
            tokio::spawn(
                async move { put(&uploading, &asset, PNG, Body::new(Fed(receiver))).await },
            );
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(!task.is_finished(), "the upload waits for its second half");
        (sender, task)
    };
    let end = async |(sender, task): (
        mpsc::UnboundedSender<Bytes>,
        tokio::task::JoinHandle<(StatusCode, Value)>,
    )| {
        sender.send(Bytes::copy_from_slice(&image[half..])).unwrap();
        drop(sender);
        task.await.unwrap()
    };

    let upload = begin().await;
    let reason = vink_app::domain::principal::SuspensionReason::parse("Tạm khóa trong bộ test ảnh");
    suspend_principal(&pool, me, &reason.unwrap())
        .await
        .unwrap();
    let (status, body) = end(upload).await;
    assert_eq!((status.as_u16(), code(&body)), (403, "principal_suspended"));
    // The bytes are in the store; the row that names them is what reconciliation will find.
    assert!(host.store.read(&object).is_ok());
    assert_eq!(states(&pool).await, ["pending"]);
    // Still holding a place, a suspended author is refused before another byte is read.
    let (_open, never_ends) = mpsc::unbounded_channel();
    let (status, body) = put(&host, &asset, PNG, Body::new(Fed(never_ends))).await;
    assert_eq!((status.as_u16(), code(&body)), (403, "principal_suspended"));
    reinstate_principal(&pool, me).await.unwrap();

    let upload = begin().await;
    sqlx::query("UPDATE work_images SET lease_expires_at = clock_timestamp()")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = end(upload).await;
    assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));

    let retry = command("anh-mat-quyen-1", PNG, &image);
    assert_eq!(reserve(&host, &retry).await.0, StatusCode::OK);
    let upload = begin().await;
    sqlx::query("DELETE FROM working_drafts WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = end(upload).await;
    assert_eq!((status.as_u16(), code(&body)), (404, "not_found"));
    assert_eq!(states(&pool).await, ["pending"]);
}

// The SELECT FOR UPDATE may finish while the lease is still live. Block just the final
// UPDATE with a SHARE table lock, then let the lease expire before that statement runs.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_expired_lease_cannot_settle_while_waiting_to_write(pool: PgPool) {
    let host = host(&pool).await;
    let image = corpus("upright.png");
    let asset = place(&host, &command("anh-het-han-01", PNG, &image)).await;
    let object = object_of(&pool, &asset).await;
    sqlx::query(
        "UPDATE work_images SET lease_expires_at = clock_timestamp() + interval '2 seconds'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE work_images IN SHARE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let release = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT FROM pg_locks
                      WHERE relation = 'work_images'::regclass AND mode = 'RowExclusiveLock'
                        AND database = (SELECT oid FROM pg_database WHERE datname = current_database())
                        AND NOT granted)"
                ).fetch_one(&mut *gate).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.expect("confirmation must have reached the UPDATE");
        sqlx::query("SELECT pg_sleep(greatest(0, extract(epoch FROM lease_expires_at - clock_timestamp()))) FROM work_images")
            .execute(&mut *gate).await.unwrap();
        gate.commit().await.unwrap();
    };
    let ((status, body), ()) = tokio::join!(put(&host, &asset, PNG, fed(&image)), release);
    assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));
    assert_eq!(states(&pool).await, ["pending"]);
    assert!(host.store.read(&object).is_ok());
}

// AC-02 and AC-03: the store and the database share no transaction. Each gap leaves the
// reservation, never a receipt, and the same command finishes later with the same asset.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_store_failure_leaves_a_record_and_the_retry_finishes_it(pool: PgPool) {
    let host = host(&pool).await;
    let image = corpus("upright.png");
    let asset = place(&host, &command("anh-loi-kho-001", PNG, &image)).await;
    let object = object_of(&pool, &asset).await;
    let send = async || put(&host, &asset, PNG, Body::from(image.clone())).await;

    host.store.refuse.store(1, Ordering::SeqCst);
    let (status, body) = send().await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (503, "dependency_unavailable")
    );
    assert!(host.store.read(&object).is_err());

    // Written, but the store could not say so.
    host.store.lose_answer.store(1, Ordering::SeqCst);
    let (status, body) = send().await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (503, "dependency_unavailable")
    );
    assert!(host.store.read(&object).is_ok());
    assert_eq!(states(&pool).await, ["pending"]);

    let (status, receipt) = send().await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["asset_id"], asset.as_str());
    assert_eq!(states(&pool).await, ["ready"]);
    assert_eq!(host.store.objects.len(), 1);

    // A key that already holds something else is never overwritten or confirmed.
    let second = command("anh-loi-kho-002", PNG, &image);
    let asset = place(&host, &second).await;
    let object = object_of(&pool, &asset).await;
    host.store.put_new(&object, b"khac").unwrap();
    let (status, body) = put(&host, &asset, PNG, Body::from(image.clone())).await;
    assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));
    assert_eq!(host.store.read(&object).unwrap(), b"khac");
    assert_eq!(states(&pool).await, ["ready", "failed"]);
    let (status, body) = reserve(&host, &second).await;
    assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn refused_images_repeat_their_reason_and_hold_no_quota(pool: PgPool) {
    let limits = UploadLimits {
        work_images: 1,
        ..UploadLimits::TRIAL
    };
    let host = host_with(&pool, limits, None).await;
    let upright = corpus("upright.png");
    let cases = [
        (
            "anh-dong-000001",
            PNG,
            corpus("animated.png"),
            415,
            "image_type_unsupported",
        ),
        (
            "anh-sai-loai-01",
            PNG,
            corpus("still.gif"),
            415,
            "image_type_unsupported",
        ),
        (
            "anh-cut-0000001",
            PNG,
            upright[..upright.len() / 2].to_vec(),
            422,
            "image_unreadable",
        ),
    ];
    for (key, mime, bytes, expected, name) in &cases {
        let command = command(key, mime, bytes);
        // One image fits, so each refusal must have given its place back.
        let asset = place(&host, &command).await;
        let (status, body) = put(&host, &asset, mime, Body::from(bytes.clone())).await;
        assert_eq!((status.as_u16(), code(&body)), (*expected, *name), "{key}");
        let (status, body) = reserve(&host, &command).await;
        assert_eq!((status.as_u16(), code(&body)), (*expected, *name), "{key}");
    }
    let svg = command("anh-svg-0000001", "image/svg+xml", b"<svg/>");
    let (status, body) = reserve(&host, &svg).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (415, "image_type_unsupported")
    );
    assert_eq!(states(&pool).await, ["rejected"; 3]);
    assert!(host.store.objects.is_empty());
    let asset = place(&host, &command("anh-hop-le-0001", PNG, &upright)).await;
    assert_eq!(
        put(&host, &asset, PNG, Body::from(upright)).await.0,
        StatusCode::OK
    );
}

/// The production composition: a private directory on disk, read back by a second process.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_ready_image_survives_a_restart_and_stays_immutable(pool: PgPool) {
    seed(&pool).await;
    let base = std::fs::canonicalize(std::env::temp_dir())
        .unwrap()
        .join(format!("vink-1215-{}", Uuid::now_v7()));
    std::fs::create_dir(&base).unwrap();
    let (root, site) = (base.join("media"), base.join("site"));
    let image = corpus("alpha.png");
    let command = command("anh-khoi-dong-1", PNG, &image);
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let open = || {
        let store = open_store(&root, &site).unwrap();
        let media = MediaUploads::with_store(store, UploadLimits::TRIAL).unwrap();
        app_with(&pool, Some(media), None)
    };

    let (address, server) = listen(open()).await;
    let (_, body) = reserve_as(address, owner, dev_seed::SAMPLE_WORK, &command).await;
    let asset = body["asset_id"].as_str().unwrap().to_owned();
    let (status, receipt) = content(&asset, owner, PNG)
        .send(address, Body::from(image))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    server.abort();

    let (address, server) = listen(open()).await;
    let again = reserve_as(address, owner, dev_seed::SAMPLE_WORK, &command).await;
    assert_eq!(again, (StatusCode::OK, receipt.clone()));
    server.abort();
    let store =
        vink_media::LocalFsStore::open(vink_media::LocalFsConfig::new(root.clone())).unwrap();
    let bytes = store.read(&object_of(&pool, &asset).await).unwrap();
    let sha256: Vec<u8> = sqlx::query_scalar("SELECT sha256 FROM work_images")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sha256, Sha256::digest(&bytes).to_vec());
    assert_eq!(receipt["image"]["bytes"], bytes.len());

    // Not even direct SQL changes what an asset is.
    for change in [
        "SET object_key = gen_random_uuid()",
        "SET sha256 = decode(repeat('00', 32), 'hex')",
        "SET state = 'pending', settled_at = NULL, mime = NULL, bytes = NULL, width = NULL,
             height = NULL, sha256 = NULL",
        "SET declared_bytes = 1",
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE work_images {change}")))
            .execute(&pool)
            .await;
        assert!(refused.is_err(), "{change}");
    }
    std::fs::remove_dir_all(base).unwrap();
}
