//! Collection regressions exercise the App router on a real migrated PostgreSQL database.
//! Covers direct visibility (#1201), input validation, retired review routes/commands,
//! two-tab CAS, upgrade migration from pre-#1201 schema, sitemap and URL redirects.
use super::*;
use prost::Message;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use vink_app::identity::client::AccountDeletion;
use vink_app::persistence::sitemap::SitemapSection;

const OWNER: Uuid = dev_seed::SAMPLE_AUTHOR;
const ADMIN: Uuid = dev_seed::OTHER_PRINCIPAL;
const WORK: Uuid = dev_seed::SAMPLE_WORK;
const MINE: &str = "/api/v1/me/collections";
const QUEUE: &str = "/api/v1/staff/moderation/collection-metadata";

struct TestSession(AtomicBool);

impl IdentityResolver for TestSession {
    fn resolve<'a>(&'a self, parts: &'a Parts, _peer: Option<SocketAddr>) -> ResolveFuture<'a> {
        let actor = self
            .0
            .load(Ordering::SeqCst)
            .then(|| vink_app::identity::presented_credential(parts).and_then(PrincipalId::parse))
            .flatten();
        Box::pin(std::future::ready(
            actor.map_or(Resolution::Anonymous, Resolution::Principal),
        ))
    }

    fn verify_staff<'a>(&'a self, credential: &'a str) -> StaffFuture<'a> {
        let answer = if self.0.load(Ordering::SeqCst) {
            staff_test_credential("vink-identity", credential)
        } else {
            StaffCredential::Rejected
        };
        Box::pin(std::future::ready(answer))
    }
}

async fn collections_app(pool: &PgPool) -> (Router, Arc<TestSession>) {
    seed(pool).await;
    collections_app_seeded(pool).await
}

async fn collections_app_seeded(pool: &PgPool) -> (Router, Arc<TestSession>) {
    sqlx::query("INSERT INTO principal_bindings (principal_id, authority, subject_id) VALUES ($1, 'vink-identity', $2)")
        .bind(ADMIN)
        .bind(ADMIN.to_string())
        .execute(pool)
        .await
        .unwrap();
    let sessions = Arc::new(TestSession(AtomicBool::new(true)));
    let app = router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            sessions.clone(),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(staff_test_entrance())),
    );
    (app, sessions)
}

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    actor: Option<Uuid>,
    expected: Option<Uuid>,
    key: Option<Uuid>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let staff = path.starts_with(QUEUE);
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::ORIGIN, if staff { STAFF_ORIGIN } else { ORIGIN })
        .header(header::IF_NONE_MATCH, "*");
    if let Some(actor) = actor {
        req = if staff {
            req.header(
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{actor}"),
            )
        } else {
            req.header(header::AUTHORIZATION, format!("Bearer {actor}"))
        };
    }
    if let Some(expected) = expected {
        req = req.header("x-vink-expected-principal", expected.to_string());
    }
    if let Some(key) = key {
        req = req.header("idempotency-key", key.to_string());
    }
    let req = match body {
        Some(value) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(value.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = exchange(app, req).await;
    assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store", "{path}");
    assert!(!res.headers().contains_key(header::ETAG), "{path}");
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, body)
}

async fn post_pb(
    app: &Router,
    path: &str,
    actor: Uuid,
    key: Uuid,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let req = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::ORIGIN, ORIGIN)
        .header(header::AUTHORIZATION, format!("Bearer {actor}"))
        .header("x-vink-expected-principal", actor.to_string())
        .header("idempotency-key", key.to_string())
        .header(header::CONTENT_TYPE, "application/protobuf")
        .header(header::ACCEPT, "application/protobuf")
        .body(Body::from(body))
        .unwrap();
    let res = exchange(app, req).await;
    assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store", "{path}");
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, bytes)
}

async fn get(app: &Router, path: &str, actor: Option<Uuid>) -> (StatusCode, Value) {
    request(app, "GET", path, actor, actor, None, None).await
}

async fn post(
    app: &Router,
    path: &str,
    actor: Uuid,
    key: Uuid,
    body: Value,
) -> (StatusCode, Value) {
    request(
        app,
        "POST",
        path,
        Some(actor),
        Some(actor),
        Some(key),
        Some(body),
    )
    .await
}

fn id(value: &Value) -> Uuid {
    Uuid::parse_str(value["collection_id"].as_str().unwrap()).unwrap()
}

fn public(id: Uuid) -> String {
    format!("/api/v1/collections/{id}")
}
fn owner(id: Uuid) -> String {
    format!("{MINE}/{id}")
}
fn context(work: Uuid, id: Uuid) -> String {
    format!("/api/v1/works/{work}/collections/{id}/context")
}
fn related(work: Uuid) -> String {
    format!("/api/v1/works/{work}/collections")
}

async fn make(app: &Router, name: &str) -> Uuid {
    let (status, receipt) = post(app, MINE, OWNER, Uuid::new_v4(), json!({"name": name})).await;
    assert_eq!(status, StatusCode::CREATED, "{receipt}");
    id(&receipt)
}

async fn command(app: &Router, id: Uuid, key: Uuid, body: Value) -> (StatusCode, Value) {
    post(app, &format!("{MINE}/{id}/commands"), OWNER, key, body).await
}

async fn accepted(app: &Router, id: Uuid, body: Value) -> Value {
    let (status, receipt) = command(app, id, Uuid::new_v4(), body).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    receipt
}

async fn add(app: &Router, id: Uuid, work: Uuid) {
    accepted(app, id, json!({"command":"add","work_id":work})).await;
}

async fn set_admin(pool: &PgPool, admin: Uuid) {
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        vink_app::persistence::moderation::grant_admin_seat(
            &mut conn,
            "collections-test",
            PrincipalId::from_uuid(admin),
            None,
            Some(&FixtureInvalidation(admin)),
        )
        .await
        .unwrap()
    );
}

async fn set_public(app: &Router, id: Uuid, expected_metadata_version: i64) -> Value {
    accepted(
        app,
        id,
        json!({
            "command": "set_audience",
            "expected_metadata_version": expected_metadata_version,
            "audience": "public"
        }),
    )
    .await
}

async fn set_private(app: &Router, id: Uuid, expected_metadata_version: i64) -> Value {
    accepted(
        app,
        id,
        json!({
            "command": "set_audience",
            "expected_metadata_version": expected_metadata_version,
            "audience": "private"
        }),
    )
    .await
}

fn rust_metadata_digest(name: &str, description: Option<&str>) -> Vec<u8> {
    let mut hash = Sha256::new();
    hash.update(b"vink-collection-metadata-v1");
    hash.update((name.len() as u64).to_be_bytes());
    hash.update(name.as_bytes());
    match description {
        None => hash.update([0]),
        Some(text) => {
            hash.update([1]);
            hash.update(text.as_bytes());
        }
    }
    hash.finalize().to_vec()
}

fn vietnamese_exact_bytes(target_bytes: usize) -> String {
    // 'ạ' is 3 bytes in UTF-8.
    let threes = target_bytes / 3;
    let rem = target_bytes % 3;
    let mut text = "ạ".repeat(threes);
    text.push_str(&"a".repeat(rem));
    assert_eq!(text.len(), target_bytes);
    text
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_crud_membership_cas_and_opposite_retries(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let key = Uuid::new_v4();
    let body = json!({"name":"Lời riêng", "description":"Chỉ mình tôi"});
    let (a, b) = tokio::join!(
        post(&app, MINE, OWNER, key, body.clone()),
        post(&app, MINE, OWNER, key, body)
    );
    assert_eq!(a, b);
    assert_eq!(a.0, StatusCode::CREATED, "{a:?}");
    let first = id(&a.1);
    let second = make(&app, "Thư thứ hai").await;
    let mine = get(&app, MINE, Some(OWNER)).await.1;
    assert!(
        mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["member_count"] == 0)
    );
    let detail = get(&app, &owner(first), Some(OWNER)).await.1;
    assert_eq!(detail["audience"], "private");
    assert!(detail.get("requested_audience").is_none());
    assert!(detail.get("review").is_none());
    assert_eq!(
        get(&app, &owner(first), Some(ADMIN)).await,
        get(&app, &owner(Uuid::new_v4()), Some(ADMIN)).await
    );
    assert_eq!(get(&app, MINE, None).await.0, StatusCode::UNAUTHORIZED);
    let draft = crate::create_test_draft(&Vink::new(PgStore::new(pool.clone())), author())
        .await
        .unwrap()
        .work_id
        .as_uuid();
    let foreign = crate::create_test_draft(&Vink::new(PgStore::new(pool.clone())), other())
        .await
        .unwrap()
        .work_id
        .as_uuid();
    let add_work = json!({"command":"add","work_id":WORK});
    let add_key = Uuid::new_v4();
    let receipt = command(&app, first, add_key, add_work.clone()).await;
    assert_eq!(receipt.0, StatusCode::OK, "{receipt:?}");
    add(&app, second, WORK).await;
    add(&app, first, draft).await;
    let mine = get(&app, MINE, Some(OWNER)).await.1;
    let entries = mine["items"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for item in entries {
        assert_eq!(
            item["member_count"],
            if item["collection_id"] == first.to_string() {
                2
            } else {
                1
            }
        );
    }
    assert_eq!(
        accepted(&app, first, add_work.clone()).await["applied"],
        false
    );
    for denied in [foreign, Uuid::new_v4()] {
        assert_eq!(
            command(
                &app,
                first,
                Uuid::new_v4(),
                json!({"command":"add","work_id":denied})
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
    }
    let initial = get(&app, &owner(first), Some(OWNER)).await.1;
    assert_eq!(initial["order_version"], 3);
    let reorder = json!({"command":"reorder","expected_order_version":3,"work_ids":[draft, WORK]});
    let (left, right) = tokio::join!(
        command(&app, first, Uuid::new_v4(), reorder.clone()),
        command(&app, first, Uuid::new_v4(), reorder.clone()),
    );
    assert!(matches!(
        (left.0, right.0),
        (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
    ));
    let refused = command(
        &app,
        first,
        Uuid::new_v4(),
        json!({"command":"reorder","expected_order_version":4,"work_ids":[WORK,WORK]}),
    )
    .await;
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    let remove = json!({"command":"remove","work_id":WORK});
    let remove_key = Uuid::new_v4();
    let removed = command(&app, first, remove_key, remove.clone()).await;
    assert_eq!(
        receipt,
        command(&app, first, add_key, add_work.clone()).await
    );
    assert_eq!(
        get(&app, &owner(first), Some(OWNER)).await.1["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    add(&app, first, WORK).await;
    assert_eq!(removed, command(&app, first, remove_key, remove).await);
    let changed = get(&app, &owner(first), Some(OWNER)).await.1;
    assert_eq!(
        changed["members"],
        json!([
            {"work_id":draft,"available":true,"title":"","status":"private"},
            {"work_id":WORK,"available":true,"title":dev_seed::SAMPLE_TITLE,"status":"published"}
        ])
    );
    assert_eq!(changed["order_version"], 6);
    assert_eq!(
        get(&app, &owner(second), Some(OWNER)).await.1["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        command(&app, first, add_key, json!({"command":"delete"}))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mismatch = request(
        &app,
        "POST",
        MINE,
        Some(OWNER),
        Some(ADMIN),
        Some(Uuid::new_v4()),
        Some(json!({"name":"Không ghi"})),
    )
    .await;
    assert_eq!(mismatch.0, StatusCode::FORBIDDEN);
    let delete_key = Uuid::new_v4();
    let deleted = command(&app, first, delete_key, json!({"command":"delete"})).await;
    assert_eq!(deleted.0, StatusCode::OK);
    assert_eq!(
        deleted,
        command(&app, first, delete_key, json!({"command":"delete"})).await
    );
    assert_eq!(
        get(&app, &owner(first), Some(OWNER)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/works/{WORK}/publication"),
            None,
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_validation_preserves_unicode_and_enforces_exact_utf8_limits(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let max_name = vietnamese_exact_bytes(8192);
    let max_desc = vietnamese_exact_bytes(8192);
    let over_name = vietnamese_exact_bytes(8193);
    let over_desc = vietnamese_exact_bytes(8193);

    // Exact 8192 bytes UTF-8 Vietnamese succeeds on both fields; blank description allowed.
    let (status, created) = post(
        &app,
        MINE,
        OWNER,
        Uuid::new_v4(),
        json!({"name": max_name, "description": max_desc}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let first = id(&created);
    let detail = get(&app, &owner(first), Some(OWNER)).await.1;
    assert_eq!(detail["name"], max_name);
    assert_eq!(detail["description"], max_desc);

    // Duplicate names and omitted/null description allowed; NFD/NFC Unicode preserved verbatim.
    let nfd_name = "  Mu\u{0300}a mưa — ỹ ỷ ữ ợ  ".to_string();
    let dup1 = make(&app, &nfd_name).await;
    let dup2 = make(&app, &nfd_name).await;
    assert_ne!(dup1, dup2);
    assert_eq!(
        get(&app, &owner(dup1), Some(OWNER)).await.1["name"],
        nfd_name
    );
    assert_eq!(
        get(&app, &owner(dup1), Some(OWNER)).await.1["description"],
        Value::Null
    );

    // Refused creates never write rows.
    for (bad_body, expected_field) in [
        (json!({"name": ""}), "name"),
        (json!({"name": "   \t\n\u{00A0}\u{2003}"}), "name"),
        (json!({"name": "Tên\0lỗi"}), "name"),
        (json!({"name": over_name}), "name"),
        (
            json!({"name": "Hợp lệ", "description": "Mô tả\0lỗi"}),
            "description",
        ),
        (
            json!({"name": "Hợp lệ", "description": over_desc}),
            "description",
        ),
    ] {
        let (status, err) = post(&app, MINE, OWNER, Uuid::new_v4(), bad_body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad_body}");
        assert_eq!(err["error"]["code"], "validation_failed", "{err}");
        assert_eq!(err["error"]["field"], expected_field, "{err}");
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM personal_collections")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 3);

    // Edit refuses invalid metadata without touching saved data or version.
    set_public(&app, dup1, 1).await;
    let (status, err) = command(
        &app,
        dup1,
        Uuid::new_v4(),
        json!({
            "command": "edit",
            "expected_metadata_version": 2,
            "expected_audience": "public",
            "name": over_name,
            "description": null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{err}");
    assert_eq!(err["error"]["code"], "validation_failed");
    assert_eq!(err["error"]["field"], "name");
    let (status, err) = command(
        &app,
        dup1,
        Uuid::new_v4(),
        json!({
            "command": "edit",
            "expected_metadata_version": 2,
            "expected_audience": "public",
            "name": "Hợp lệ",
            "description": over_desc
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{err}");
    assert_eq!(err["error"]["code"], "validation_failed");
    assert_eq!(err["error"]["field"], "description");
    let after = get(&app, &owner(dup1), Some(OWNER)).await.1;
    assert_eq!(after["name"], nfd_name);
    assert_eq!(after["audience"], "public");
    assert_eq!(after["metadata_version"], 2);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_owner_titles_are_fenced_and_separate_from_the_public_revision(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let collection = make(&app, "Bộ riêng").await;
    add(&app, collection, WORK).await;

    let path = owner(collection);
    let title = "Chữ riêng trong bản đang viết";
    sqlx::query("UPDATE working_drafts SET title = $1 WHERE work_id = $2")
        .bind(title)
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &path, Some(OWNER)).await.1["members"][0]["title"],
        title
    );

    set_public(&app, collection, 1).await;
    let (_, public_projection) = get(&app, &public(collection), None).await;
    assert_eq!(
        public_projection["members"]["items"][0]["title"],
        dev_seed::SAMPLE_TITLE
    );
    assert!(!public_projection.to_string().contains(title));
    assert_eq!(get(&app, &path, Some(ADMIN)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, &path, None).await.0, StatusCode::UNAUTHORIZED);

    let foreign = crate::create_test_draft(&Vink::new(PgStore::new(pool.clone())), other())
        .await
        .unwrap()
        .work_id
        .as_uuid();
    sqlx::query("UPDATE working_drafts SET title = $1 WHERE work_id = $2")
        .bind("Chữ riêng của tài khoản khác")
        .bind(foreign)
        .execute(&pool)
        .await
        .unwrap();
    // Seed an unavailable reference directly to test defensive projection. The API
    // refuses adding this work to the owner's collection.
    sqlx::query("INSERT INTO personal_collection_members (collection_id, work_id, position) VALUES ($1, $2, 1)")
        .bind(collection)
        .bind(foreign)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM working_drafts WHERE work_id = $1")
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    let (_, detail) = get(&app, &path, Some(OWNER)).await;
    assert_eq!(
        detail["members"],
        json!([
            {"work_id":WORK,"available":true,"title":dev_seed::SAMPLE_TITLE,"status":"published"},
            {"work_id":foreign,"available":false}
        ])
    );
    assert!(!detail.to_string().contains("Chữ riêng của tài khoản khác"));
}

/// The owner's status and the public page read one projection: `published` exactly while the
/// public collection lists the work, and the reason stays with the owner.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_owner_member_status_agrees_with_the_public_page(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let id = make(&app, "Bộ nhiều trạng thái").await;
    add(&app, id, WORK).await;
    set_public(&app, id, 1).await;
    let review = "UPDATE work_revision_moderation SET moderation='needs_admin',decision_version=3,
        provenance_kind='ai_needs_admin',needs_admin_cause='uncertain' WHERE work_id=$1";
    let steps: [(&[&str], &str); 6] = [
        (&[], "published"),
        // A doubt about the revision readers still have does not take it from them.
        (&[review], "published"),
        (
            &[
                "DELETE FROM publications WHERE work_id=$1",
                "UPDATE work_publications SET pointer_revision_id=NULL,pointer_intent_generation=NULL,
                 review_withdrawn_revision_id=(SELECT id FROM revisions WHERE work_id=$1 LIMIT 1),
                 review_withdrawn_intent_generation=2 WHERE work_id=$1",
            ],
            "hidden",
        ),
        (
            &["UPDATE work_publications SET review_withdrawn_revision_id=NULL,
               review_withdrawn_intent_generation=NULL WHERE work_id=$1"],
            "pending",
        ),
        (
            &["UPDATE work_revision_moderation SET moderation='rejected',decision_version=4,
               provenance_kind='ai_rejected',needs_admin_cause=NULL,
               policy_reason_code='safety_policy' WHERE work_id=$1"],
            "rejected",
        ),
        (
            &["UPDATE work_publications SET audience='private',intent_revision_id=NULL,intent_generation=NULL
               WHERE work_id=$1"],
            "private",
        ),
    ];
    for (statements, expected) in steps {
        for &statement in statements {
            sqlx::query(statement)
                .bind(WORK)
                .execute(&pool)
                .await
                .unwrap_or_else(|error| panic!("{expected}: {error}"));
        }
        let (_, detail) = get(&app, &owner(id), Some(OWNER)).await;
        assert_eq!(detail["members"][0]["status"], expected);
        let (status, page) = get(&app, &public(id), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            page["readable_count"],
            u64::from(expected == "published"),
            "{expected}"
        );
        for item in page["members"]["items"].as_array().unwrap() {
            assert!(item.get("status").is_none());
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_direct_visibility_retired_review_and_two_tab_cas(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let id = make(&app, "Một bộ").await;
    let missing = get(
        &app,
        &format!("{}?cursor=invalid", public(Uuid::new_v4())),
        None,
    )
    .await;
    assert_eq!(
        missing,
        get(&app, &format!("{}?cursor=invalid", public(id)), Some(ADMIN)).await
    );
    sqlx::query("INSERT INTO principal_bindings (principal_id, authority, subject_id) VALUES ($1, 'vink-identity', $2)")
        .bind(OWNER)
        .bind(OWNER.to_string())
        .execute(&pool)
        .await
        .unwrap();
    set_admin(&pool, ADMIN).await;

    // Retired Staff and Product review routes return 404 even with Staff Admin session.
    for (method, path, origin, cookie_or_auth) in [
        (
            "GET",
            QUEUE,
            STAFF_ORIGIN,
            (
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{ADMIN}"),
            ),
        ),
        (
            "POST",
            "/api/v1/staff/moderation/collection-metadata/decisions",
            STAFF_ORIGIN,
            (
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{ADMIN}"),
            ),
        ),
        (
            "GET",
            "/api/v1/moderation/collection-metadata",
            ORIGIN,
            (header::AUTHORIZATION, format!("Bearer {ADMIN}")),
        ),
    ] {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::ORIGIN, origin)
            .header(cookie_or_auth.0, cookie_or_auth.1)
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            exchange(&app, req).await.status(),
            StatusCode::NOT_FOUND,
            "{method} {path}"
        );
    }

    // Retired JSON commands and legacy edit without expected_audience fail closed (422) without
    // modifying the collection or writing receipts.
    for (body, field) in [
        (
            json!({"command":"request_public","expected_metadata_version":1}),
            "command",
        ),
        (json!({"command":"make_private"}), "command"),
        (json!({"command":"unknown_command"}), "command"),
        (
            json!({"command":"set_audience","expected_metadata_version":1,"audience":"unknown"}),
            "body",
        ),
        (
            json!({"command":"edit","expected_metadata_version":1,"name":"Tên cũ"}),
            "expected_audience",
        ),
    ] {
        let key = Uuid::new_v4();
        let (status, err) = command(&app, id, key, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{err}");
        assert_eq!(err["error"]["code"], "validation_failed");
        assert_eq!(err["error"]["field"], field);
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM personal_collection_receipts WHERE command_key=$1)",
        )
        .bind(key)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!exists);
    }

    // Same retired commands over Protobuf (reserved tags 6 & 7, EditCommand missing field 4).
    for (raw, field) in [
        (vec![0x32u8, 0x00], "command"),
        (vec![0x3au8, 0x00], "command"),
        (
            vink_app::http::proto::collections_pb::CommandRequest {
                command: Some(
                    vink_app::http::proto::collections_pb::command_request::Command::Edit(
                        vink_app::http::proto::collections_pb::EditCommand {
                            expected_metadata_version: Some(1),
                            name: Some("Tên".into()),
                            description: None,
                            expected_audience: None,
                        },
                    ),
                ),
            }
            .encode_to_vec(),
            "expected_audience",
        ),
    ] {
        let (status, bytes) = post_pb(
            &app,
            &format!("{MINE}/{id}/commands"),
            OWNER,
            Uuid::new_v4(),
            raw,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let env =
            vink_app::http::proto::common_pb::ErrorEnvelope::decode(bytes.as_slice()).unwrap();
        let err = env.error.unwrap();
        assert_eq!(err.code, "validation_failed");
        assert_eq!(err.field.as_deref(), Some(field));
    }

    assert!(
        !vink_worker::evaluation_worker::EvaluationWorker::run_once(&pool, "work-only")
            .await
            .unwrap()
    );
    assert_eq!(get(&app, &public(id), None).await, missing);

    // Direct switch to Public (v1 -> v2); empty public collection returns 200 and readable_count=0.
    let pub_key = Uuid::new_v4();
    let pub_body = json!({
        "command": "set_audience",
        "expected_metadata_version": 1,
        "audience": "public"
    });
    let pub_receipt = command(&app, id, pub_key, pub_body.clone()).await;
    assert_eq!(pub_receipt.0, StatusCode::OK);
    assert_eq!(pub_receipt.1["applied"], true);
    let empty = get(&app, &public(id), None).await;
    assert_eq!(empty.0, StatusCode::OK, "{empty:?}");
    assert_eq!(empty.1["readable_count"], 0);
    assert!(empty.1.get("member_count").is_none());
    assert_eq!(empty.1["members"], json!({"items":[],"next_cursor":null}));

    // Idempotent no-op at current version does not bump metadata_version.
    let noop = set_public(&app, id, 2).await;
    assert_eq!(noop["applied"], false);
    assert_eq!(
        get(&app, &owner(id), Some(OWNER)).await.1["metadata_version"],
        2
    );

    // Two tabs racing from v2: edit(v2, public) vs set_audience(v2, private).
    let (left, right) = tokio::join!(
        command(
            &app,
            id,
            Uuid::new_v4(),
            json!({
                "command": "edit",
                "expected_metadata_version": 2,
                "expected_audience": "public",
                "name": "Tên mới tức thì",
                "description": "Mô tả mới"
            })
        ),
        command(
            &app,
            id,
            Uuid::new_v4(),
            json!({
                "command": "set_audience",
                "expected_metadata_version": 2,
                "audience": "private"
            })
        ),
    );
    assert!(
        matches!(
            (left.0, right.0),
            (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
        ),
        "{left:?} {right:?}"
    );
    let current = get(&app, &owner(id), Some(OWNER)).await.1;
    assert_eq!(current["metadata_version"], 3);
    // Bring to public at v3 if the private toggle won.
    let version = if current["audience"] == "private" {
        set_public(&app, id, 3).await;
        4
    } else {
        3
    };

    // Valid edit keeps audience public and updates immediately.
    accepted(
        &app,
        id,
        json!({
            "command": "edit",
            "expected_metadata_version": version,
            "expected_audience": "public",
            "name": "Tên công khai mới",
            "description": "Mô tả công khai mới"
        }),
    )
    .await;
    let live = get(&app, &public(id), None).await;
    assert_eq!(live.0, StatusCode::OK);
    assert_eq!(live.1["name"], "Tên công khai mới");
    assert_eq!(live.1["description"], "Mô tả công khai mới");

    // Stale edit (wrong version or wrong expected_audience) is refused with 409.
    assert_eq!(
        command(
            &app,
            id,
            Uuid::new_v4(),
            json!({
                "command": "edit",
                "expected_metadata_version": version,
                "expected_audience": "public",
                "name": "stale"
            })
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        command(
            &app,
            id,
            Uuid::new_v4(),
            json!({
                "command": "edit",
                "expected_metadata_version": version + 1,
                "expected_audience": "private",
                "name": "wrong-audience"
            })
        )
        .await
        .0,
        StatusCode::CONFLICT
    );

    // Sitemap & URL redirect reflect rename and immediate privacy close.
    let store = PgStore::new(pool.clone());
    assert_eq!(
        store.public_collection_name(id).await.unwrap().as_deref(),
        Some("Tên công khai mới")
    );
    let keys = store
        .sitemap_keys(SitemapSection::Collections, 10)
        .await
        .unwrap();
    assert!(keys.contains(&(id.to_string(), "Tên công khai mới".into())));

    // Probe canonical redirects through the same host and method as the Edge.
    let old_url = exchange(
        &app,
        Request::head(format!("/collections/{id}/ten-cu"))
            .header(header::HOST, "127.0.0.1:3000")
            .header("x-vink-document", "1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(old_url.status(), StatusCode::MOVED_PERMANENTLY);
    assert_eq!(
        old_url.headers()[header::LOCATION],
        format!("/collections/{id}/ten-cong-khai-moi")
    );

    // Close collection -> 404 everywhere, no Location header, absent from sitemap.
    set_private(&app, id, version + 1).await;
    assert_eq!(get(&app, &public(id), None).await, missing);
    assert_eq!(store.public_collection_name(id).await.unwrap(), None);
    assert!(
        store
            .sitemap_keys(SitemapSection::Collections, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let closed_url = exchange(
        &app,
        Request::head(format!("/collections/{id}/ten-cong-khai-moi"))
            .header(header::HOST, "127.0.0.1:3000")
            .header("x-vink-document", "1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(closed_url.status(), StatusCode::NOT_FOUND);
    assert!(!closed_url.headers().contains_key(header::LOCATION));

    // Replaying the original publish key returns the original receipt without reopening!
    assert_eq!(pub_receipt, command(&app, id, pub_key, pub_body).await);
    assert_eq!(get(&app, &public(id), None).await, missing);
    // Same key with a different payload returns 422 idempotency_key_reused.
    let (status, err) = command(
        &app,
        id,
        pub_key,
        json!({
            "command": "set_audience",
            "expected_metadata_version": 1,
            "audience": "private"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err["error"]["code"], "idempotency_key_reused");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_public_snapshot_cursor_pub02_and_retirement(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let id = make(&app, "Danh sách dài").await;
    let private = make(&app, "Tên riêng").await;
    add(&app, id, WORK).await;
    add(&app, private, WORK).await;
    let draft = crate::create_test_draft(&Vink::new(PgStore::new(pool.clone())), author())
        .await
        .unwrap()
        .work_id
        .as_uuid();
    add(&app, id, draft).await;
    let mut extra_works = Vec::new();
    for index in 0..20 {
        let work = Uuid::new_v4();
        extra_works.push(work);
        crate::conditional_reads::publish(
            &pool,
            work,
            OWNER,
            &format!("Tác phẩm {index}"),
            "Văn bản",
            time::OffsetDateTime::now_utc(),
        )
        .await;
        add(&app, id, work).await;
    }
    set_public(&app, id, 1).await;
    let (_, first) = get(&app, &public(id), None).await;
    let mine = get(&app, MINE, Some(OWNER)).await.1;
    let long = mine["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["collection_id"] == id.to_string())
        .unwrap();
    // 22 owner members include a draft, independent of the 12-row UI and 20-row public pages.
    assert_eq!(long["member_count"], 22);
    assert!(first.get("member_count").is_none());
    assert_eq!(first["readable_count"], 21);
    assert_eq!(first["members"]["items"].as_array().unwrap().len(), 20);
    assert_eq!(
        first["members"]["items"][0]["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string()
    );
    assert!(!first.to_string().contains(&draft.to_string()));
    let cursor = first["members"]["next_cursor"].as_str().unwrap();
    let page2 = format!("{}?cursor={cursor}", public(id));
    let mut hidden_moved = vec![WORK];
    hidden_moved.extend_from_slice(&extra_works);
    hidden_moved.push(draft);
    accepted(
        &app,
        id,
        json!({"command":"reorder","expected_order_version":23,"work_ids":hidden_moved}),
    )
    .await;
    let after_hidden_reorder = get(&app, &public(id), None).await.1;
    assert_eq!(after_hidden_reorder["members"]["next_cursor"], cursor);
    assert_eq!(get(&app, &page2, None).await.0, StatusCode::OK);

    accepted(&app, id, json!({"command":"remove","work_id":draft})).await;
    assert_eq!(
        get(&app, &page2, None).await.1["members"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        get(&app, &related(WORK), None).await.1["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let work_context = get(&app, &context(WORK, id), None).await.1;
    assert_eq!(work_context["position"], 1);
    assert_eq!(work_context["previous_work_id"], Value::Null);
    assert_eq!(
        get(&app, &context(WORK, private), None).await,
        (StatusCode::OK, Value::Null)
    );
    assert_eq!(
        get(&app, &related(draft), None).await.0,
        StatusCode::NOT_FOUND
    );

    // A real Publication command submits a new revision without removing the approved r1.
    let legacy_app = super::app(&pool).await;
    let (_, _, captured) = call(&legacy_app, "POST", &format!("/api/v1/works/{WORK}/snapshots"), Some(OWNER), Some(ORIGIN),
        Some(json!({"command_key":"collections-cap-01","expected_draft_version":1,"expected_metadata_version":1}))).await;
    let captured: Value = serde_json::from_str(&captured).unwrap();
    let revision = captured["revision_id"].as_str().expect("captured revision");
    let (status, _, submission) = call(&legacy_app, "POST", &format!("/api/v1/works/{WORK}/publication/request-public"), Some(OWNER), Some(ORIGIN),
        Some(json!({"command_key":"collections-pub-01","expected_generation":2,"revision_id":revision}))).await;
    assert_eq!(status, StatusCode::OK, "{submission}");
    let (_, pending) = get(&app, &public(id), None).await;
    assert_eq!(
        pending["members"]["items"][0]["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string()
    );
    let mut settings = vink_worker::evaluation_worker::EvaluationWorker::test_settings();
    settings.mock_scenario = Some("reject".to_owned());
    assert!(
        vink_worker::evaluation_worker::EvaluationWorker::pass(
            &pool,
            "collections-work-test",
            &settings
        )
        .await
        .unwrap()
        .is_some()
    );
    let (_, rejected) = get(&app, &public(id), None).await;
    assert_eq!(
        rejected["members"]["items"][0]["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string()
    );
    let revised_work = *extra_works.last().unwrap();
    let replacement = crate::conditional_reads::publish(
        &pool,
        revised_work,
        OWNER,
        "Bản công khai mới",
        "Nội dung mới",
        time::OffsetDateTime::now_utc(),
    )
    .await;
    let (_, second_page) = get(&app, &page2, None).await;
    assert_eq!(
        second_page["members"]["items"][0]["revision_id"],
        replacement.to_string()
    );
    assert_eq!(
        get(&app, &public(id), None).await.1["members"]["next_cursor"],
        cursor
    );

    let mut visible_moved = vec![WORK];
    visible_moved.extend_from_slice(&extra_works);
    visible_moved.swap(1, 2);
    accepted(
        &app,
        id,
        json!({"command":"reorder","expected_order_version":25,"work_ids":visible_moved}),
    )
    .await;
    assert_eq!(
        get(&app, &page2, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let fresh = get(&app, &public(id), None).await.1;
    let cursor = fresh["members"]["next_cursor"].as_str().unwrap();
    let page2 = format!("{}?cursor={cursor}", public(id));
    assert_eq!(get(&app, &page2, None).await.0, StatusCode::OK);

    let (status, _, state) = call(
        &legacy_app,
        "POST",
        &format!("/api/v1/works/{WORK}/publication/set-private"),
        Some(OWNER),
        Some(ORIGIN),
        Some(json!({"command_key":"collections-private-01","expected_generation":3})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(
        get(&app, &page2, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&app, &public(id), None).await.1["readable_count"], 20);
    assert_eq!(get(&app, &context(WORK, id), None).await.1, Value::Null);

    let operation = AccountDeletion {
        account_id: Uuid::new_v4(),
        operation_id: Uuid::new_v4(),
        accepted_at: time::OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .unwrap(),
    };
    sqlx::query("INSERT INTO principal_bindings (principal_id, authority, subject_id) VALUES ($1,'vink-identity',$2)")
        .bind(OWNER).bind(operation.account_id.to_string()).execute(&pool).await.unwrap();
    PgStore::new(pool.clone())
        .apply_account_deletion(operation)
        .await
        .unwrap();
    assert_eq!(get(&app, &page2, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        get(&app, &owner(id), Some(OWNER)).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM personal_collection_receipts")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_commit_rechecks_session_and_rolls_back(pool: PgPool) {
    let (app, sessions) = collections_app(&pool).await;
    let id = make(&app, "Trước khi thu hồi").await;
    let mut tx = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut tx).await;
    sqlx::query("SELECT id FROM principals WHERE id = $1 FOR UPDATE")
        .bind(OWNER)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let key = Uuid::new_v4();
    let body = json!({
        "command": "edit",
        "expected_metadata_version": 1,
        "expected_audience": "private",
        "name": "Không lưu"
    });
    let task = tokio::spawn({
        let app = app.clone();
        let body = body.clone();
        async move { command(&app, id, key, body).await }
    });
    wait_blocked_by(&pool, blocker).await;
    sessions.0.store(false, Ordering::SeqCst);
    tx.commit().await.unwrap();
    assert_eq!(task.await.unwrap().0, StatusCode::UNAUTHORIZED);
    assert!(
        !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM personal_collection_receipts WHERE command_key=$1)"
        )
        .bind(key)
        .fetch_one(&pool)
        .await
        .unwrap()
    );
    sessions.0.store(true, Ordering::SeqCst);
    assert_eq!(
        get(&app, &owner(id), Some(OWNER)).await.1["name"],
        "Trước khi thu hồi"
    );
    assert_eq!(command(&app, id, key, body).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_public_statements_share_one_snapshot(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    let id = make(&app, "Snapshot").await;
    add(&app, id, WORK).await;
    set_public(&app, id, 1).await;

    let mut writer = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut writer).await;
    sqlx::query("LOCK TABLE personal_collection_members IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    // Collection eligibility and metadata can run; the membership statement cannot.
    let task = tokio::spawn({
        let app = app.clone();
        async move { get(&app, &public(id), None).await }
    });
    wait_blocked_by(&pool, blocker).await;
    sqlx::query("DELETE FROM personal_collection_members WHERE collection_id = $1")
        .bind(id)
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("UPDATE personal_collections SET order_version = order_version + 1 WHERE id = $1")
        .bind(id)
        .execute(&mut *writer)
        .await
        .unwrap();
    writer.commit().await.unwrap();

    let (status, before) = task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(before["readable_count"], 1);
    assert_eq!(before["members"]["items"][0]["work_id"], WORK.to_string());
    let (status, after) = get(&app, &public(id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after["readable_count"], 0);
    assert_eq!(after["members"]["items"], json!([]));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_author_and_related_pages_bind_cursor_scope(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    sqlx::query("INSERT INTO principal_bindings (principal_id, authority, subject_id) VALUES ($1, 'vink-identity', $2)")
        .bind(OWNER).bind(Uuid::new_v4().to_string()).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO author_handle_names (principal_id, handle) VALUES ($1, 'tac-gia-bo-suu-tap')",
    )
    .bind(OWNER)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO author_profiles (principal_id, current_handle) VALUES ($1, 'tac-gia-bo-suu-tap')")
        .bind(OWNER).execute(&pool).await.unwrap();
    sqlx::query("UPDATE author_handle_rollout SET ready = true WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();

    let private = make(&app, "Chỉ mình tôi").await;
    add(&app, private, WORK).await;
    for i in 0..21 {
        let id = make(&app, &format!("Tập {i}")).await;
        add(&app, id, WORK).await;
        set_public(&app, id, 1).await;
    }
    let author = "/api/v1/authors/tac-gia-bo-suu-tap/collections";
    let (status, profile) = get(&app, author, None).await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["items"].as_array().unwrap().len(), 20);
    assert!(!profile.to_string().contains(&private.to_string()));
    assert!(
        profile["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["readable_count"] == 1)
    );
    let related = related(WORK);
    let (status, linked) = get(&app, &related, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(linked["items"], profile["items"]);
    let cursor = profile["next_cursor"].as_str().unwrap();
    assert_eq!(
        get(&app, &format!("{related}?cursor={cursor}"), None)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let profile_page_2 = format!("{author}?cursor={cursor}");
    assert_eq!(
        get(&app, &profile_page_2, None).await.1["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let anchor = id(&profile["items"][19]);
    set_private(&app, anchor, 2).await;
    assert_eq!(
        get(&app, &profile_page_2, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let (status, mine) = get(&app, MINE, Some(OWNER)).await;
    assert_eq!(status, StatusCode::OK);
    let owner_page_2 = format!("{MINE}?cursor={}", mine["next_cursor"].as_str().unwrap());
    assert_eq!(
        get(&app, &owner_page_2, Some(OWNER)).await.1["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let rotated = Request::get(&owner_page_2)
        .header(header::AUTHORIZATION, format!("Bearer {}", OWNER.simple()))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        exchange(&app, rotated).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test(migrations = false)]
async fn collections_migration_upgrades_existing_publication(pool: PgPool) {
    use sqlx::migrate::Migrator;
    let history = vink_app::persistence::MIGRATOR
        .migrations
        .iter()
        .filter(|migration| migration.version < 20261214000000)
        .cloned()
        .collect::<Vec<_>>();
    vink_store_postgres::migrate(&pool, &Migrator::with_migrations(history))
        .await
        .unwrap();
    seed(&pool).await;
    vink_app::persistence::migrate(&pool).await.unwrap();
    let revision: Uuid =
        sqlx::query_scalar("SELECT revision_id FROM readable_collection_works WHERE work_id=$1")
            .bind(WORK)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(revision, dev_seed::SAMPLE_REVISION);
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);
}

#[sqlx::test(migrations = false)]
async fn collections_direct_audience_migration_classifies_legacy_rows_without_leaking(
    pool: PgPool,
) {
    use sqlx::migrate::Migrator;
    let history = vink_app::persistence::MIGRATOR
        .migrations
        .iter()
        .filter(|migration| migration.version < 20270105000000)
        .cloned()
        .collect::<Vec<_>>();
    vink_store_postgres::migrate(&pool, &Migrator::with_migrations(history))
        .await
        .unwrap();
    seed(&pool).await;

    // Create a second active principal who is temporarily suspended.
    let suspended_owner = Uuid::new_v4();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Tác giả tạm khóa')")
        .bind(suspended_owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason) VALUES ($1, $2, 'test')",
    )
    .bind(Uuid::new_v4())
    .bind(suspended_owner)
    .execute(&pool)
    .await
    .unwrap();

    // Vary one legacy fact at a time around a valid public row.
    #[derive(Clone, Copy)]
    struct Legacy {
        owner: Uuid,
        desc: Option<&'static str>,
        meta_ver: i64,
        order_ver: i64,
        audience: &'static str,
        rev_gen: i64,
        status: &'static str,
        policy: Option<i64>,
        verdict: Option<&'static str>,
        bad_digest: bool,
        decision_version: Option<i64>,
    }
    async fn seed_row(pool: &PgPool, name: &str, row: Legacy) -> Uuid {
        let id = Uuid::new_v4();
        let eval = (row.status != "idle").then(Uuid::new_v4);
        let digest = eval.map(|_| {
            if row.bad_digest {
                vec![0xAB; 32]
            } else {
                rust_metadata_digest(name, row.desc)
            }
        });
        sqlx::query(
            "INSERT INTO personal_collections
              (id, owner_id, name, description, metadata_version, order_version, audience,
               review_generation, evaluation_id, metadata_digest, policy_version, review_status)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(row.owner)
        .bind(name)
        .bind(row.desc)
        .bind(row.meta_ver)
        .bind(row.order_ver)
        .bind(row.audience)
        .bind(row.rev_gen)
        .bind(eval)
        .bind(digest.as_deref())
        .bind(row.policy)
        .bind(row.status)
        .execute(pool)
        .await
        .unwrap();
        if let (Some(eval_id), Some(d), Some(verdict)) = (eval, digest, row.verdict) {
            sqlx::query(
                "INSERT INTO collection_metadata_decisions
                  (evaluation_id, collection_id, moderator_id, metadata_version,
                   review_generation, metadata_digest, policy_version, verdict)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(eval_id)
            .bind(id)
            .bind(ADMIN)
            .bind(row.decision_version.unwrap_or(row.meta_ver))
            .bind(row.rev_gen)
            .bind(d.as_slice())
            .bind(row.policy)
            .bind(verdict)
            .execute(pool)
            .await
            .unwrap();
        }
        id
    }

    let approved = Legacy {
        owner: OWNER,
        desc: None,
        meta_ver: 1,
        order_ver: 1,
        audience: "public",
        rev_gen: 1,
        status: "approved",
        policy: Some(1),
        verdict: Some("approved"),
        bad_digest: false,
        decision_version: None,
    };
    let idle = Legacy {
        status: "idle",
        policy: None,
        verdict: None,
        ..approved
    };
    let private_idle = seed_row(
        &pool,
        "Riêng tư",
        Legacy {
            audience: "private",
            rev_gen: 0,
            ..idle
        },
    )
    .await;
    let valid_desc_name = "Công khai hợp lệ — tiếng Việt";
    let valid_desc = "Mô tả có dấu ỹ ỷ ữ ợ";
    let valid_public = seed_row(
        &pool,
        valid_desc_name,
        Legacy {
            desc: Some(valid_desc),
            meta_ver: 3,
            order_ver: 4,
            rev_gen: 2,
            ..approved
        },
    )
    .await;
    sqlx::query("INSERT INTO personal_collection_members (collection_id, work_id, position) VALUES ($1, $2, 0)")
        .bind(valid_public).bind(WORK).execute(&pool).await.unwrap();
    let empty_public = seed_row(&pool, "Công khai rỗng", approved).await;
    let susp_name = "Tạm đình chỉ";
    let suspended_valid = seed_row(
        &pool,
        susp_name,
        Legacy {
            owner: suspended_owner,
            meta_ver: 2,
            ..approved
        },
    )
    .await;
    let public_idle = seed_row(
        &pool,
        "Đã sửa chờ gửi",
        Legacy {
            meta_ver: 2,
            ..idle
        },
    )
    .await;
    let pending = Legacy {
        status: "pending",
        verdict: None,
        ..approved
    };
    let public_pending = seed_row(&pool, "Đang chờ", pending).await;
    let public_rejected = seed_row(
        &pool,
        "Bị từ chối",
        Legacy {
            status: "rejected",
            verdict: Some("rejected"),
            ..approved
        },
    )
    .await;
    let public_retryable = seed_row(
        &pool,
        "Thử lại",
        Legacy {
            status: "retryable",
            ..pending
        },
    )
    .await;
    let stale_policy = seed_row(
        &pool,
        "Policy cũ",
        Legacy {
            policy: Some(2),
            ..approved
        },
    )
    .await;
    let missing_decision = seed_row(
        &pool,
        "Thiếu quyết định",
        Legacy {
            verdict: None,
            ..approved
        },
    )
    .await;
    let mismatched = seed_row(
        &pool,
        "Sai phiên bản",
        Legacy {
            meta_ver: 2,
            decision_version: Some(1),
            ..approved
        },
    )
    .await;
    // Both SQL records agree on the digest, but it does not match the stored text.
    let bad_digest = seed_row(
        &pool,
        "Sai digest",
        Legacy {
            bad_digest: true,
            ..approved
        },
    )
    .await;
    let blank_approved = seed_row(&pool, " \u{00A0}\u{2003}", approved).await;

    // Seed an existing add receipt so we prove receipts survive upgrade unchanged.
    let kept_key = Uuid::new_v4();
    let add_digest = vink_app::application::collections::Command::Add(
        vink_app::domain::ids::CollectionId::from_uuid(valid_public),
        WorkId::from_uuid(WORK),
    )
    .digest();
    sqlx::query(
        "INSERT INTO personal_collection_receipts (actor_id, command_key, digest, collection_id, applied)
         VALUES ($1,$2,$3,$4,true)",
    )
    .bind(OWNER)
    .bind(kept_key)
    .bind(add_digest.as_slice())
    .bind(valid_public)
    .execute(&pool)
    .await
    .unwrap();

    let cursor_key: Uuid =
        sqlx::query_scalar("SELECT cursor_key FROM personal_collections WHERE id=$1")
            .bind(valid_public)
            .fetch_one(&pool)
            .await
            .unwrap();
    // Run upgrade migration (#1201).
    vink_app::persistence::migrate(&pool).await.unwrap();
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);

    // Check table audience classification.
    let audience_of = |id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT audience FROM personal_collections WHERE id=$1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(audience_of(valid_public).await, "public");
    assert_eq!(audience_of(empty_public).await, "public");
    assert_eq!(audience_of(suspended_valid).await, "public");
    for hidden in [
        private_idle,
        public_idle,
        public_pending,
        public_rejected,
        public_retryable,
        stale_policy,
        missing_decision,
        mismatched,
        bad_digest,
        blank_approved,
    ] {
        assert_eq!(
            audience_of(hidden).await,
            "private",
            "row {hidden} must stay private"
        );
    }

    // Check public view, sitemap and redirect helper before lifting suspension.
    let visible: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM public_personal_collections ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let mut expected_visible = vec![valid_public, empty_public];
    expected_visible.sort();
    assert_eq!(visible, expected_visible);
    let store = PgStore::new(pool.clone());
    assert_eq!(
        store
            .public_collection_name(valid_public)
            .await
            .unwrap()
            .as_deref(),
        Some(valid_desc_name)
    );
    assert_eq!(
        store.public_collection_name(bad_digest).await.unwrap(),
        None
    );
    assert_eq!(
        store.public_collection_name(suspended_valid).await.unwrap(),
        None
    );

    // Lifting temporary suspension restores visibility of the previously valid public collection.
    sqlx::query(
        "UPDATE principal_suspensions SET lifted_at = clock_timestamp() WHERE principal_id = $1",
    )
    .bind(suspended_owner)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        store
            .public_collection_name(suspended_valid)
            .await
            .unwrap()
            .as_deref(),
        Some(susp_name)
    );

    // Verify IDs, versions, members, receipts and historical decision audit rows were preserved.
    let (meta_ver, order_ver): (i64, i64) = sqlx::query_as(
        "SELECT metadata_version, order_version FROM personal_collections WHERE id=$1",
    )
    .bind(valid_public)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((meta_ver, order_ver), (3, 4));
    let decisions: i64 = sqlx::query_scalar("SELECT count(*) FROM collection_metadata_decisions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(decisions, 8);
    let preserved: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT FROM personal_collections c JOIN personal_collection_members m ON m.collection_id=c.id
            WHERE c.id=$1 AND c.cursor_key=$2 AND c.description=$3 AND m.work_id=$4 AND m.position=0
        )",
    )
    .bind(valid_public)
    .bind(cursor_key)
    .bind(valid_desc)
    .bind(WORK)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(preserved);
    let (app, _) = collections_app_seeded(&pool).await;
    let replayed = command(
        &app,
        valid_public,
        kept_key,
        json!({"command":"add","work_id":WORK}),
    )
    .await;
    assert_eq!(replayed.0, StatusCode::OK);
    assert_eq!(replayed.1["applied"], true);

    // A post-upgrade write clears the old approval pointer and keeps the audit row.
    set_private(&app, valid_public, 3).await;
    let reset: bool = sqlx::query_scalar(
        "SELECT review_status='idle' AND evaluation_id IS NULL AND metadata_digest IS NULL
                AND policy_version IS NULL AND review_generation=2 AND order_version=4
                AND EXISTS (SELECT FROM collection_metadata_decisions WHERE collection_id=$1)
           FROM personal_collections WHERE id=$1",
    )
    .bind(valid_public)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(reset);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_author_delete_fences_the_last_public_member_before_payload_cleanup(
    pool: PgPool,
) {
    let (app, _) = collections_app(&pool).await;
    let id = make(&app, "Bộ có một tác phẩm").await;
    add(&app, id, WORK).await;
    set_public(&app, id, 1).await;
    assert_eq!(get(&app, &public(id), None).await.1["readable_count"], 1);
    assert_eq!(get(&app, &context(WORK, id), None).await.0, StatusCode::OK);
    let path = format!("/api/v1/works/{WORK}/delete");
    let (status, body) = post(
        &app,
        &path,
        OWNER,
        Uuid::new_v4(),
        json!({"command_key":"collection-delete-work","expected_generation":2}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        get(&app, &owner(id), Some(OWNER)).await.1["members"],
        json!([{"work_id":WORK,"available":false}])
    );
    let (status, page) = get(&app, &public(id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["readable_count"], 0);
    assert_eq!(page["members"]["items"], json!([]));
    assert_eq!(
        get(&app, &context(WORK, id), None).await,
        (StatusCode::OK, Value::Null)
    );
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT title IS NOT NULL FROM revisions WHERE id = $1")
            .bind(dev_seed::SAMPLE_REVISION)
            .fetch_one(&pool)
            .await
            .unwrap()
    );
}
