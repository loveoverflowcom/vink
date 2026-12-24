//! WR-08 (#1216): images linked to exactly one version of a draft, and the private read path.
//! Uploads and image reads cross real loopback HTTP/1; saves and publication commands go through
//! the same router. PostgreSQL is real and disposable.
#[path = "media_reconcile.rs"]
mod media_reconcile;
#[path = "reader_images.rs"]
mod reader_images;
#[path = "review_images.rs"]
mod review_images;

use super::*;
use vink_app::http::proto::writing_pb;
use vink_app::http::wire::MEDIA_TYPE_PROTOBUF;

const OWNER: Option<Uuid> = Some(dev_seed::SAMPLE_AUTHOR);
const OTHER: Option<Uuid> = Some(dev_seed::OTHER_PRINCIPAL);
const WORK: Uuid = dev_seed::SAMPLE_WORK;

fn draft_path(work: Uuid) -> String {
    format!("/api/v1/drafts/{work}")
}

fn image(description: &str, asset: &str) -> String {
    format!("![{description}](vink-media:{asset})")
}

/// Uploads one image into a draft of `actor` and returns its asset.
async fn ready<S>(host: &Host<S>, actor: Option<Uuid>, work: Uuid, key: &str) -> String {
    let bytes = corpus("upright.png");
    let (status, body) = reserve_as(host.address, actor, work, &command(key, PNG, &bytes)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let asset = body["asset_id"].as_str().unwrap().to_owned();
    let mut upload = content(&asset, actor, PNG);
    upload.path = format!("{}/{asset}/content", images(work));
    let (status, body) = upload.send(host.address, Body::from(bytes)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    asset
}

async fn save_as(
    app: &Router,
    actor: Option<Uuid>,
    work: Uuid,
    version: i64,
    text: &str,
) -> (StatusCode, Value) {
    let body = json!({"expected_version": version, "document": source("markdown", text)});
    let (status, _, body) = call(
        app,
        "PUT",
        &draft_path(work),
        actor,
        Some(ORIGIN),
        Some(body),
    )
    .await;
    (status, serde_json::from_str(&body).unwrap())
}

async fn save_text(app: &Router, version: i64, text: &str) -> (StatusCode, Value) {
    save_as(app, OWNER, WORK, version, text).await
}

async fn load(app: &Router) -> Value {
    let (status, cache, body) = call(app, "GET", &draft_path(WORK), OWNER, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    serde_json::from_str(&body).unwrap()
}

/// The whole draft row and its links, to prove that a refusal wrote nothing.
async fn written(pool: &PgPool) -> (Value, Vec<Uuid>) {
    let draft = sqlx::query_scalar("SELECT to_jsonb(d) FROM working_drafts d WHERE work_id = $1")
        .bind(WORK)
        .fetch_one(pool)
        .await
        .unwrap();
    (draft, links(pool).await)
}

async fn links(pool: &PgPool) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT image_id FROM working_draft_images ORDER BY image_id")
        .fetch_all(pool)
        .await
        .unwrap()
}

fn ids(assets: &[&str]) -> Vec<Uuid> {
    let mut ids: Vec<_> = assets
        .iter()
        .map(|asset| Uuid::parse_str(asset).unwrap())
        .collect();
    ids.sort_unstable();
    ids
}

struct Answer {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Bytes,
}

impl Answer {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }

    /// A refusal is private JSON that never confirms a validator.
    fn refused(&self, status: u16, name: &str) {
        let body: Value = serde_json::from_slice(&self.body).unwrap();
        assert_eq!(
            (self.status.as_u16(), code(&body)),
            (status, name),
            "{body}"
        );
        assert_eq!(self.header("cache-control"), "private, no-store");
        assert!(!self.headers.contains_key(header::ETAG));
    }
}

struct Read<'a> {
    actor: Option<Uuid>,
    work: Uuid,
    asset: &'a str,
    held: Option<&'a str>,
    cookie: Option<String>,
}

fn read<'a>(actor: Option<Uuid>, asset: &'a str) -> Read<'a> {
    Read {
        actor,
        work: WORK,
        asset,
        held: None,
        cookie: None,
    }
}

impl<'a> Read<'a> {
    fn holding(mut self, etag: &'a str) -> Self {
        self.held = Some(etag);
        self
    }

    /// Sends what a browser sends for an `<img>`: a raw GET that accepts images, not JSON.
    async fn send(self, address: SocketAddr) -> Answer {
        let socket = tokio::net::TcpStream::connect(address).await.unwrap();
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(socket))
            .await
            .unwrap();
        let connection = tokio::spawn(connection);
        let mut request = Request::get(format!("{}/{}/content", images(self.work), self.asset))
            .header(header::HOST, address.to_string())
            .header(header::ACCEPT, "image/avif,image/webp,image/*;q=0.8");
        if let Some(actor) = self.actor {
            request = request.header("x-test-principal", actor.to_string());
        }
        if let Some(etag) = self.held {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(cookie) = self.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let response = tokio::time::timeout(
            HTTP_EXCHANGE_LIMIT,
            sender.send_request(request.body(Body::empty()).unwrap()),
        )
        .await
        .expect("the exchange ends")
        .unwrap();
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        connection.abort();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }
}

// AC-02 and AC-03: positions share one link, the link follows each version, and the read follows
// the link: nobody gets a byte or a `304` without it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_image_is_readable_exactly_while_its_draft_links_it(pool: PgPool) {
    let host = host(&pool).await;
    let used = ready(&host, OWNER, WORK, "anh-trong-bai-1").await;
    let spare = ready(&host, OWNER, WORK, "anh-chua-dung-1").await;
    let (_, before) = written(&pool).await;
    assert!(before.is_empty(), "an upload links nothing");
    read(OWNER, &used)
        .send(host.address)
        .await
        .refused(404, "not_found");

    let twice = format!(
        "# Bến cũ\n\nKhổ một\n\n{}\n\nKhổ hai\n\n{}\n\n\\{}\n\n`{}`",
        image("Bến sông lúc sớm", &used),
        image("Lúc muộn", &used),
        image("chữ thường", &spare),
        image("mã", &spare),
    );
    let (status, saved) = save_text(&host.app, 1, &twice).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["version"], 2);
    assert_eq!(saved["image_ids"], json!([used]));
    assert_eq!(links(&pool).await, ids(&[&used]));

    let object = object_of(&pool, &used).await;
    let stored = host.store.read(&object).unwrap();
    let draft = load(&host.app).await;
    assert_eq!(draft["document"]["source"], twice.as_str());
    assert_eq!(
        draft["images"],
        json!([{"asset_id": used, "state": "ready", "image": {
            "mime": "image/webp", "width": 120, "height": 176, "bytes": stored.len()}}])
    );
    let response = exchange(
        &host.app,
        Request::get(draft_path(WORK))
            .header("x-test-principal", dev_seed::SAMPLE_AUTHOR.to_string())
            .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let draft = <writing_pb::Draft as prost::Message>::decode(bytes).unwrap();
    assert_eq!((draft.images.len(), &draft.images[0].asset_id), (1, &used));

    let first = read(OWNER, &used).send(host.address).await;
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(first.body, stored);
    let etag = first.header("etag").to_owned();
    let held = read(OWNER, &used).holding(&etag).send(host.address).await;
    assert_eq!(held.status, StatusCode::NOT_MODIFIED);
    assert!(held.body.is_empty());
    for answer in [&first, &held] {
        assert_eq!(answer.header("cache-control"), "private, no-store");
        assert_eq!(answer.header("x-content-type-options"), "nosniff");
        assert_eq!(answer.header("cross-origin-resource-policy"), "same-origin");
        assert_eq!(answer.header("etag"), etag);
    }
    assert_eq!(first.header("content-type"), "image/webp");
    // Neither a location nor a digest leaves the App, in headers or in the draft.
    let sha256: String = Sha256::digest(&stored)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let (_, _, draft) = call(&host.app, "GET", &draft_path(WORK), OWNER, None, None).await;
    let told = format!("{:?}{draft}", first.headers);
    for secret in [object_uuid(&pool, &used).await.to_string(), sha256] {
        assert!(!told.contains(&secret));
    }

    // Everybody else, each already holding the right validator.
    read(None, &used)
        .holding(&etag)
        .send(host.address)
        .await
        .refused(401, "unauthenticated");
    let mut staff = read(None, &used).holding(&etag);
    staff.cookie = Some(format!(
        "{STAFF_SESSION_COOKIE}=staff-{}",
        dev_seed::SAMPLE_AUTHOR
    ));
    staff
        .send(host.address)
        .await
        .refused(401, "unauthenticated");
    for actor in [OTHER, OWNER] {
        let mut elsewhere = read(actor, &used).holding("*");
        if actor == OWNER {
            elsewhere.work = new_draft(&pool).await;
        }
        elsewhere.send(host.address).await.refused(404, "not_found");
    }
    // Ready and the author's own, but this version does not hold it.
    read(OWNER, &spare)
        .holding("*")
        .send(host.address)
        .await
        .refused(404, "not_found");

    // One position left keeps the link. None left removes it, and undo brings it back.
    let once = format!("# Bến cũ\n\nKhổ một\n\n{}", image("Lúc muộn", &used));
    let (_, saved) = save_text(&host.app, 2, &once).await;
    assert_eq!(saved["image_ids"], json!([used]));
    let (status, saved) = save_text(&host.app, 3, "# Bến cũ\n\nKhổ một").await;
    assert_eq!(status, StatusCode::OK);
    assert!(saved.get("image_ids").is_none(), "{saved}");
    assert!(load(&host.app).await.get("images").is_none());
    read(OWNER, &used)
        .holding(&etag)
        .send(host.address)
        .await
        .refused(404, "not_found");
    let both = format!("{once}\n\n{}", image("Thêm", &spare));
    let (_, saved) = save_text(&host.app, 4, &both).await;
    assert_eq!(saved["image_ids"].as_array().unwrap().len(), 2);
    assert_eq!(links(&pool).await, ids(&[&used, &spare]));
    for asset in [&used, &spare] {
        let answer = read(OWNER, asset).send(host.address).await;
        assert_eq!(answer.status, StatusCode::OK);
    }
}

async fn object_uuid(pool: &PgPool, asset: &str) -> Uuid {
    sqlx::query_scalar("SELECT object_key FROM work_images WHERE id = $1")
        .bind(Uuid::parse_str(asset).unwrap())
        .fetch_one(pool)
        .await
        .unwrap()
}

// AC-02: an image the draft may not have refuses the whole save, without saying why.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_save_naming_an_unusable_image_writes_nothing(pool: PgPool) {
    let host = host(&pool).await;
    let bytes = corpus("upright.png");
    let mine = ready(&host, OWNER, WORK, "anh-cua-bai-001").await;
    let text = format!("# Bến cũ\n\nKhổ một\n\n{}", image("Bến", &mine));
    assert_eq!(save_text(&host.app, 1, &text).await.0, StatusCode::OK);

    let pending = place(&host, &command("anh-dang-tai-01", PNG, &bytes)).await;
    let broken = corpus("still.gif");
    let rejected = place(&host, &command("anh-bi-tu-choi1", PNG, &broken)).await;
    let (status, _) = put(&host, &rejected, PNG, Body::from(broken)).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let my_other_work = ready(&host, OWNER, new_draft(&pool).await, "anh-bai-khac-01").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let theirs = create_test_draft(&vink, other()).await.unwrap().work_id;
    let another_author = ready(&host, OTHER, theirs.as_uuid(), "anh-nguoi-khac1").await;
    let invented = Uuid::now_v7().to_string();

    let before = written(&pool).await;
    for (label, bad) in [
        ("invented", &invented),
        ("still uploading", &pending),
        ("rejected", &rejected),
        ("another work of the same author", &my_other_work),
        ("another author", &another_author),
    ] {
        // The usable image beside it is not blamed, and does not get in either.
        let next = format!("{text}\n\nKhổ mới\n\n{}", image("Mới", bad));
        let (status, body) = save_text(&host.app, 2, &next).await;
        assert_eq!(
            (status.as_u16(), code(&body)),
            (422, "image_reference_unusable"),
            "{label}: {body}"
        );
        assert_eq!(body["error"]["field"], "document", "{label}");
        assert_eq!(body["error"]["asset_ids"], json!([bad]), "{label}");
        assert_eq!(written(&pool).await, before, "{label}");
        read(OWNER, bad)
            .send(host.address)
            .await
            .refused(404, "not_found");
    }
    let next = format!("{text}\n\n![Mới](vink-media:cho-tai-len)");
    let (status, body) = save_text(&host.app, 2, &next).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "image_reference_unusable")
    );
    assert!(body["error"].get("asset_ids").is_none(), "{body}");

    // A stale tab and a stranger learn nothing about the image they name.
    let next = image("Mới", &invented);
    let next = format!("{text}\n\n{next}");
    let (status, body) = save_text(&host.app, 1, &next).await;
    assert_eq!((status.as_u16(), code(&body)), (409, "version_conflict"));
    assert_eq!(body["error"]["current_version"], 2);
    let (status, body) = save_as(&host.app, OTHER, WORK, 2, &next).await;
    assert_eq!((status.as_u16(), code(&body)), (404, "not_found"));

    // An image is never text: alone, even with a description, it is not a draft to save.
    for only in [
        image("Bến sông lúc sớm", &mine),
        format!("# {}", image("Bến sông", &mine)),
    ] {
        let (status, body) = save_text(&host.app, 2, &only).await;
        assert_eq!(
            (status.as_u16(), code(&body)),
            (422, "validation_failed"),
            "{body}"
        );
    }

    // A suspended author changes neither text nor links.
    let reason = vink_app::domain::principal::SuspensionReason::parse("Tạm khóa trong bộ test ảnh");
    suspend_principal(&pool, author().unwrap(), &reason.unwrap())
        .await
        .unwrap();
    let (status, body) = save_text(&host.app, 2, "# Bến cũ\n\nBỏ ảnh").await;
    assert_eq!((status.as_u16(), code(&body)), (403, "principal_suspended"));
    reinstate_principal(&pool, author().unwrap()).await.unwrap();
    assert_eq!(written(&pool).await, before);

    // A first version cannot own an image yet: nothing of the new work remains.
    let new = Uuid::now_v7();
    let create = json!({"work_id": new, "document": source("markdown", &text)});
    let (status, _, body) = call(
        &host.app,
        "POST",
        "/api/v1/drafts",
        OWNER,
        Some(ORIGIN),
        Some(create),
    )
    .await;
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "image_reference_unusable")
    );
    let works: i64 = sqlx::query_scalar("SELECT count(*) FROM works WHERE id = $1")
        .bind(new)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(works, 0);
}

// AC-02: text saved before its image was usable (an older App, or a copy) is not held hostage.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_reference_the_draft_already_had_never_blocks_the_text(pool: PgPool) {
    let host = host(&pool).await;
    let lost = Uuid::now_v7().to_string();
    let old = format!(
        "# Bến cũ\n\nKhổ một\n\n{}\n\n![Hỏng](vink-media:cho)",
        image("Ảnh cũ", &lost)
    );
    sqlx::query("UPDATE working_drafts SET title = 'Bến cũ', document = $2 WHERE work_id = $1")
        .bind(WORK)
        .bind(sqlx::types::Json(source("markdown", &old)))
        .execute(&pool)
        .await
        .unwrap();
    assert!(load(&host.app).await.get("images").is_none());
    let text = old.replace("Khổ một", "Khổ một, sửa chữ");
    let (status, saved) = save_text(&host.app, 1, &text).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert!(saved.get("image_ids").is_none());
    assert_eq!(load(&host.app).await["document"]["source"], text.as_str());
    read(OWNER, &lost)
        .send(host.address)
        .await
        .refused(404, "not_found");
    // Only what this save adds is judged.
    let more = Uuid::now_v7().to_string();
    let (status, body) =
        save_text(&host.app, 2, &format!("{text}\n\n{}", image("Mới", &more))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["asset_ids"], json!([more]));
}

// AC-02: two tabs save the same version with different images. The links are the winner's.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn two_tabs_never_mix_text_and_links(pool: PgPool) {
    let host = host(&pool).await;
    let left = ready(&host, OWNER, WORK, "anh-tab-trai-01").await;
    let right = ready(&host, OWNER, WORK, "anh-tab-phai-01").await;
    let text = |name: &str, asset: &str| format!("# {name}\n\nMưa\n\n{}", image(name, asset));
    let mut version = 1;
    for round in 0..6 {
        let (a, b) = (text("Trái", &left), text("Phải", &right));
        let (first, second) = tokio::join!(
            save_text(&host.app, version, &a),
            save_text(&host.app, version, &b),
        );
        version += 1;
        let (won, winner, lost) = if first.0 == StatusCode::OK {
            ((&a, &left), first.1, second)
        } else {
            ((&b, &right), second.1, first)
        };
        assert_eq!(winner["image_ids"], json!([won.1]), "round {round}");
        assert_eq!(lost.0, StatusCode::CONFLICT, "{}", lost.1);
        assert_eq!(lost.1["error"]["current_version"], version);
        assert_eq!(links(&pool).await, ids(&[won.1]));
        assert_eq!(load(&host.app).await["document"]["source"], won.0.as_str());
    }
}

// AC-02: a save and the removal of the image it names (#1217) never leave a link to nothing.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_save_waits_for_a_removal_and_a_link_forbids_one(pool: PgPool) {
    let host = host(&pool).await;
    let removed = ready(&host, OWNER, WORK, "anh-bi-don-0001").await;
    let kept = ready(&host, OWNER, WORK, "anh-giu-lai-001").await;
    let before = written(&pool).await;
    let delete = "DELETE FROM work_images WHERE id = $1";

    let mut cleaner = pool.begin().await.unwrap();
    let pid = backend_pid(&mut cleaner).await;
    sqlx::query(delete)
        .bind(Uuid::parse_str(&removed).unwrap())
        .execute(&mut *cleaner)
        .await
        .unwrap();
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &removed));
    let (saved, ()) = tokio::join!(save_text(&host.app, 1, &text), async {
        wait_blocked_by(&pool, pid).await;
        cleaner.commit().await.unwrap();
    });
    assert_eq!(
        (saved.0.as_u16(), code(&saved.1)),
        (422, "image_reference_unusable")
    );
    assert_eq!(written(&pool).await, before);

    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &kept));
    assert_eq!(save_text(&host.app, 1, &text).await.0, StatusCode::OK);
    let refused = sqlx::query(delete)
        .bind(Uuid::parse_str(&kept).unwrap())
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        refused
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
}

// AC-02: text, version and links are one write. A failing link takes the text back with it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_failed_link_rolls_the_text_back(pool: PgPool) {
    let host = host(&pool).await;
    let first = ready(&host, OWNER, WORK, "anh-ban-dau-001").await;
    let second = ready(&host, OWNER, WORK, "anh-lien-ket-01").await;
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Đầu", &first));
    assert_eq!(save_text(&host.app, 1, &text).await.0, StatusCode::OK);
    let before = written(&pool).await;
    sqlx::raw_sql(
        "CREATE FUNCTION refuse_link() RETURNS trigger LANGUAGE plpgsql AS
           $$ BEGIN RAISE EXCEPTION 'scripted'; END $$;
         CREATE TRIGGER refuse_link BEFORE INSERT ON working_draft_images
           FOR EACH ROW EXECUTE FUNCTION refuse_link();",
    )
    .execute(&pool)
    .await
    .unwrap();
    // The new version would drop the first link, take the second and change the text.
    let next = format!("# Nắng\n\nNắng\n\n{}", image("Hai", &second));
    let (status, body) = save_text(&host.app, 2, &next).await;
    assert!(status.is_server_error(), "{status} {body}");
    assert!(!body.to_string().contains("scripted"));
    assert_eq!(written(&pool).await, before);

    sqlx::raw_sql("DROP TRIGGER refuse_link ON working_draft_images")
        .execute(&pool)
        .await
        .unwrap();
    let (status, saved) = save_text(&host.app, 2, &next).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["image_ids"], json!([second]));

    // Not even direct SQL links an image of another work.
    let work = new_draft(&pool).await;
    let refused = sqlx::query("INSERT INTO working_draft_images VALUES ($1, $2)")
        .bind(work)
        .bind(Uuid::parse_str(&second).unwrap())
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        refused.as_database_error().unwrap().constraint(),
        Some("working_draft_images_own_image")
    );
}

/// The real resolver answers this once Vink suspended the principal behind a valid session.
struct SuspendedIdentity;

impl IdentityResolver for SuspendedIdentity {
    fn resolve<'a>(&'a self, _: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
        Box::pin(std::future::ready(Resolution::Suspended(author().unwrap())))
    }
}

// AC-03: losing the store or the right to read never turns into other bytes or a `304`.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_read_fails_closed(pool: PgPool) {
    let host = host(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let draft = create_test_draft(&vink, author()).await.unwrap();
    let work = draft.work_id.as_uuid();
    let asset = ready(&host, OWNER, work, "anh-doc-rieng-1").await;
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &asset));
    let saved = save_as(&host.app, OWNER, work, 1, &text).await;
    assert_eq!(saved.0, StatusCode::OK, "{}", saved.1);
    let ask = |held: bool| {
        let mut read = read(OWNER, &asset);
        read.work = work;
        if held { read.holding("*") } else { read }
    };

    host.store.unreadable.store(1, Ordering::SeqCst);
    let answer = ask(false).send(host.address).await;
    answer.refused(503, "dependency_unavailable");
    let answer = ask(false).send(host.address).await;
    assert_eq!(answer.status, StatusCode::OK);

    // Reading and uploading are switched apart; with neither, both routes look absent.
    let files = ImageFiles::new(host.store.clone());
    for (files, expected) in [(Some(files.clone()), 200), (None, 404)] {
        let (address, server) = listen(app_with(&pool, None, files)).await;
        assert_eq!(ask(false).send(address).await.status.as_u16(), expected);
        let upload = command("anh-khi-da-tat1", PNG, &corpus("upright.png"));
        let (status, _) = reserve_as(address, OWNER, work, &upload).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        server.abort();
    }
    let suspended = router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            Arc::new(SuspendedIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_image_files(Some(files)),
    );
    let (address, server) = listen(suspended).await;
    let answer = ask(true).send(address).await;
    answer.refused(401, "unauthenticated");
    server.abort();

    // The object was replaced behind the App's back, then lost.
    let object = object_of(&pool, &asset).await;
    host.store.delete(&object).unwrap();
    host.store.put_new(&object, b"khac").unwrap();
    ask(false).send(host.address).await.refused(500, "internal");
    host.store.delete(&object).unwrap();
    ask(false).send(host.address).await.refused(500, "internal");

    // Deleting the work closes the address at once, even for a client that holds the bytes.
    let state = format!("/api/v1/works/{work}/publication/state");
    let (_, _, body) = call(&host.app, "GET", &state, OWNER, None, None).await;
    let generation = serde_json::from_str::<Value>(&body).unwrap()["generation"].clone();
    let (status, _, body) = call(
        &host.app,
        "POST",
        &format!("/api/v1/works/{work}/delete"),
        OWNER,
        Some(ORIGIN),
        Some(
            json!({"command_key": "xoa-bai-co-anh-1", "expected_generation": generation,
            "draft_version": 2}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    ask(true).send(host.address).await.refused(404, "not_found");
    // Removing the draft row removes its links and leaves the image to reconciliation.
    sqlx::query("DELETE FROM working_drafts WHERE work_id = $1")
        .bind(work)
        .execute(&pool)
        .await
        .unwrap();
    assert!(links(&pool).await.is_empty());
    assert_eq!(states(&pool).await, ["ready"]);
}

/// A client without cookies. The App's own parser reads the credential; Identity's verification is
/// replaced by a credential that names the principal.
struct BearerIdentity;

impl IdentityResolver for BearerIdentity {
    fn resolve<'a>(&'a self, parts: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
        let resolution = vink_app::identity::presented_credential(parts)
            .and_then(PrincipalId::parse)
            .map_or(Resolution::Anonymous, Resolution::Principal);
        Box::pin(std::future::ready(resolution))
    }
}

// #1225: a session in `Authorization: Bearer` can add an image and reopen the draft, but only a
// client that also names the Product origin may write. A change to either rule must reach the
// Android and iOS section of `docs/domains/writing/editor-images.md`.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_bearer_session_adds_an_image_only_with_the_product_origin(pool: PgPool) {
    seed(&pool).await;
    let store = Arc::new(ScriptedStore::<MemoryMediaStore>::default());
    let media = MediaUploads::with_store(store.clone(), UploadLimits::TRIAL).unwrap();
    let app = router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            Arc::new(BearerIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_media_uploads(Some(media))
        .with_image_files(Some(ImageFiles::new(store.clone()))),
    );
    let ask = async |method: &str, path: &str, headers: &[(&str, &str)], body: Vec<u8>| {
        let mut request = Request::builder().method(method).uri(path);
        for &(name, value) in headers {
            request = request.header(name, value);
        }
        let response = exchange(&app, request.body(Body::from(body)).unwrap()).await;
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, bytes)
    };
    let json = |bytes: &Bytes| serde_json::from_slice::<Value>(bytes).unwrap();

    let owner = format!("Bearer {}", dev_seed::SAMPLE_AUTHOR);
    let owner = ("authorization", owner.as_str());
    let origin = ("origin", ORIGIN);
    let as_json = ("content-type", "application/json");
    let picture = corpus("upright.png");
    let reserve = command("anh-tu-dien-thoai", PNG, &picture).to_string();
    let (status, place) = ask(
        "POST",
        &images(WORK),
        &[owner, origin, as_json],
        reserve.into(),
    )
    .await;
    assert_eq!(status, 201, "{place:?}");
    let asset = json(&place)["asset_id"].as_str().unwrap().to_owned();
    let file = format!("{}/{asset}/content", images(WORK));
    let text = format!(
        "Khổ một\nđường xa\n\n{}\n\nKhổ hai",
        image("Bến sông [lúc sớm]", &asset)
    );
    let save = json!({"expected_version": 1, "document": source("markdown", &text)}).to_string();

    // Nothing is written for the right author when the Product origin is absent or foreign. The
    // refused reservation has its own key, so a write would leave a second row.
    let another = command("anh-khong-co-origin", PNG, &picture).to_string();
    let before = written(&pool).await;
    for foreign in [
        None,
        Some(("origin", "null")),
        Some(("origin", STAFF_ORIGIN)),
    ] {
        for (method, path, kind, body) in [
            ("POST", images(WORK), as_json, another.clone().into_bytes()),
            ("PUT", file.clone(), ("content-type", PNG), picture.clone()),
            ("PUT", draft_path(WORK), as_json, save.clone().into_bytes()),
        ] {
            let headers: Vec<_> = [Some(owner), Some(kind), foreign]
                .into_iter()
                .flatten()
                .collect();
            let (status, answer) = ask(method, &path, &headers, body).await;
            assert_eq!(status, 403, "{method} {path} {foreign:?}: {answer:?}");
        }
    }
    // With the origin, another account still cannot touch this draft or its place.
    let other = format!("Bearer {}", dev_seed::OTHER_PRINCIPAL);
    let other = ("authorization", other.as_str());
    for (method, path, kind, body) in [
        ("POST", images(WORK), as_json, another.into_bytes()),
        ("PUT", file.clone(), ("content-type", PNG), picture.clone()),
        ("PUT", draft_path(WORK), as_json, save.clone().into_bytes()),
    ] {
        let (status, answer) = ask(method, &path, &[other, origin, kind], body).await;
        assert_eq!(status, 404, "{method} {path}: {answer:?}");
    }
    assert_eq!(written(&pool).await, before);
    assert_eq!(states(&pool).await, ["pending"]);
    assert!(store.objects.is_empty());

    let as_png = ("content-type", PNG);
    let (status, receipt) = ask("PUT", &file, &[owner, origin, as_png], picture).await;
    assert_eq!(status, 200, "{receipt:?}");
    let (status, saved) = ask(
        "PUT",
        &draft_path(WORK),
        &[owner, origin, as_json],
        save.into(),
    )
    .await;
    assert_eq!(status, 200, "{saved:?}");
    assert_eq!(json(&saved)["image_ids"], json!([asset]));

    // Reading needs no origin. Another account, a guest and an unknown credential get nothing.
    let (status, draft) = ask("GET", &draft_path(WORK), &[owner], vec![]).await;
    assert_eq!(status, 200);
    assert_eq!(json(&draft)["document"]["source"], text.as_str());
    let (status, bytes) = ask("GET", &file, &[owner], vec![]).await;
    assert_eq!(status, 200);
    assert_eq!(bytes, store.read(&object_of(&pool, &asset).await).unwrap());
    assert_eq!(json(&receipt)["image"]["bytes"], bytes.len());
    for (headers, expected) in [
        (vec![other], 404),
        (vec![], 401),
        (vec![("authorization", "Bearer het-han")], 401),
    ] {
        for path in [&draft_path(WORK), &file] {
            let (status, answer) = ask("GET", path, &headers, vec![]).await;
            assert_eq!(status, expected, "{path} {headers:?}: {answer:?}");
        }
    }
}

async fn command_on(app: &Router, path: &str, body: Value) -> (StatusCode, Value) {
    let path = format!("/api/v1/works/{WORK}/{path}");
    let (status, _, body) = call(app, "POST", &path, OWNER, Some(ORIGIN), Some(body)).await;
    (status, serde_json::from_str(&body).unwrap())
}

/// Everything a submission may write.
async fn submitted(pool: &PgPool) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'images', (SELECT jsonb_agg(to_jsonb(i) ORDER BY i.image_id) FROM revision_images i),
            'metadata', (SELECT count(*) FROM work_metadata_snapshots),
            'revisions', (SELECT jsonb_agg(to_jsonb(r) ORDER BY r.id) FROM revisions r),
            'publications', (SELECT jsonb_agg(to_jsonb(p) ORDER BY p.work_id)
                               FROM work_publications p),
            'jobs', (SELECT count(*) FROM work_evaluation_jobs),
            'cases', (SELECT count(*) FROM moderation_cases),
            'receipts', (SELECT count(*) FROM work_publication_command_receipts))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

// AC-03 and AC-04: a client that skips its own block is still refused, text-only works keep
// working, and a submitted revision never follows the draft.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn disabled_review_and_legacy_revisions_without_links_cannot_submit_images(pool: PgPool) {
    let host = host(&pool).await;
    let app = &host.app;
    let asset = ready(&host, OWNER, WORK, "anh-gui-duyet-1").await;
    let capture = |key: &str, version: i64| {
        json!({"command_key": key, "expected_draft_version": version,
            "expected_metadata_version": 1})
    };
    let plain = "# Mưa\n\nChữ gửi duyệt";
    let with_image = format!("{plain}\n\n{}", image("Ảnh", &asset));
    assert_eq!(save_text(app, 1, plain).await.0, StatusCode::OK);
    let first = capture("gui-chi-co-chu-1", 2);
    let (status, revision) = command_on(app, "snapshots", first.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{revision}");
    let submit = |key: &str, revision: &str, generation: i64| json!({"command_key": key, "revision_id": revision, "expected_generation": generation});
    let generation = async || {
        let path = format!("/api/v1/works/{WORK}/publication/state");
        let (_, _, body) = call(app, "GET", &path, OWNER, None, None).await;
        serde_json::from_str::<Value>(&body).unwrap()["generation"]
            .as_i64()
            .unwrap()
    };
    let text_only = submit(
        "duyet-chi-chu-01",
        revision["revision_id"].as_str().unwrap(),
        generation().await,
    );
    let (status, body) = command_on(app, "publication/request-public", text_only.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = submitted(&pool).await;

    // The draft moves on: with an image, then without. The submitted revision does not.
    assert_eq!(save_text(app, 2, &with_image).await.0, StatusCode::OK);
    assert_eq!(submitted(&pool).await, before);
    let disabled = app_with(&pool, None, None);
    let (status, body) = command_on(&disabled, "snapshots", capture("gui-co-anh-0001", 3)).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "images_not_reviewable"),
        "{body}"
    );
    // The answer to an earlier command is still its answer.
    let (status, replay) = command_on(app, "snapshots", first).await;
    assert_eq!(
        (status, &replay["revision_id"]),
        (StatusCode::OK, &revision["revision_id"])
    );
    assert_eq!(submitted(&pool).await, before);

    // A revision with an image that some other path captured cannot be made public either.
    let document = Document::new(DocumentFormat::Markdown, with_image.as_str()).unwrap();
    let content = RevisionContent::new(TitledDocument::author(document, None).unwrap()).unwrap();
    let smuggled = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(smuggled)
    .bind(WORK)
    .bind(content.title().as_str())
    .bind(sqlx::types::Json(content.content().document().to_data()))
    .bind(content.hash().as_str())
    .bind(dev_seed::SAMPLE_AUTHOR)
    .execute(&pool)
    .await
    .unwrap();
    let before = submitted(&pool).await;
    for path in ["publication/request-public", "publication/submit"] {
        let command = submit(
            "duyet-co-anh-001",
            &smuggled.to_string(),
            generation().await,
        );
        let (status, body) = command_on(app, path, command).await;
        assert_eq!(
            (status.as_u16(), code(&body)),
            (422, "images_not_reviewable"),
            "{path}: {body}"
        );
    }
    let (status, body) = command_on(app, "publication/request-public", text_only).await;
    assert_eq!((status, &body["replayed"]), (StatusCode::OK, &json!(true)));

    assert_eq!(save_text(app, 3, plain).await.0, StatusCode::OK);
    assert!(links(&pool).await.is_empty());
    assert_eq!(submitted(&pool).await, before);
    // Text again, so the same draft can be submitted again.
    let (status, body) = command_on(app, "snapshots", capture("gui-lai-chi-chu1", 4)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}
