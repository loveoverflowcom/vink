//! Collection regressions exercise the App router on a real migrated PostgreSQL database.
//! Issuance is scripted; Staff purpose and the live binding, standing and seat gate approval.
use super::*;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use vink_app::identity::client::AccountDeletion;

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
        vink_app::persistence::moderation::add_admin_seat(
            &mut conn,
            "collections-test",
            PrincipalId::from_uuid(admin),
            None,
        )
        .await
        .unwrap()
    );
}

async fn decision(app: &Router, binding: Value, verdict: &str) -> (StatusCode, Value) {
    post(
        app,
        &format!("{QUEUE}/decisions"),
        ADMIN,
        Uuid::new_v4(),
        json!({"binding":binding, "verdict":verdict}),
    )
    .await
}

async fn binding(app: &Router, id: Uuid) -> Value {
    let (status, items) = get(app, QUEUE, Some(ADMIN)).await;
    assert_eq!(status, StatusCode::OK, "{items}");
    items
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["binding"]["collection_id"] == id.to_string())
        .unwrap_or_else(|| panic!("no pending binding for {id}: {items}"))["binding"]
        .clone()
}

async fn approve(app: &Router, id: Uuid, version: i64) {
    accepted(
        app,
        id,
        json!({"command":"request_public","expected_metadata_version":version}),
    )
    .await;
    let token = binding(app, id).await;
    assert_eq!(
        decision(app, token, "approve").await.0,
        StatusCode::NO_CONTENT
    );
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
    assert_eq!(
        get(&app, &owner(first), Some(OWNER)).await.1["requested_audience"],
        "private"
    );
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
            {"work_id":draft,"available":true,"title":""},
            {"work_id":WORK,"available":true,"title":dev_seed::SAMPLE_TITLE}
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

    set_admin(&pool, ADMIN).await;
    approve(&app, collection, 1).await;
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
            {"work_id":WORK,"available":true,"title":dev_seed::SAMPLE_TITLE},
            {"work_id":foreign,"available":false}
        ])
    );
    assert!(!detail.to_string().contains("Chữ riêng của tài khoản khác"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_review_binding_authority_and_withdrawal(pool: PgPool) {
    let (app, sessions) = collections_app(&pool).await;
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
    set_admin(&pool, OWNER).await;
    set_admin(&pool, ADMIN).await;
    let key = Uuid::new_v4();
    let submit = json!({"command":"request_public","expected_metadata_version":1});
    let receipt = command(&app, id, key, submit.clone()).await;
    assert_eq!(receipt.0, StatusCode::OK);
    assert_eq!(get(&app, QUEUE, Some(OWNER)).await.1, json!([]));
    let token = binding(&app, id).await;
    assert!(
        !vink_worker::evaluation_worker::EvaluationWorker::run_once(&pool, "work-only")
            .await
            .unwrap()
    );
    assert_eq!(get(&app, &public(id), None).await, missing);
    for (field, value) in [
        ("metadata_version", json!(2)),
        ("review_generation", json!(2)),
        ("evaluation_id", json!(Uuid::new_v4())),
        ("metadata_digest", json!("ff".repeat(32))),
        ("policy_version", json!(2)),
        ("collection_id", json!(Uuid::new_v4())),
    ] {
        let mut forged = token.clone();
        forged[field] = value;
        assert_eq!(
            decision(&app, forged, "approve").await.0,
            StatusCode::CONFLICT,
            "{field}"
        );
    }
    {
        let mut conn = pool.acquire().await.unwrap();
        assert!(
            vink_app::persistence::moderation::remove_admin_seat(
                &mut conn,
                "collections-test",
                PrincipalId::from_uuid(ADMIN),
                None,
            )
            .await
            .unwrap()
        );
    }
    assert_eq!(get(&app, QUEUE, Some(ADMIN)).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        decision(&app, token.clone(), "approve").await.0,
        StatusCode::FORBIDDEN
    );
    set_admin(&pool, ADMIN).await;
    // The request is admitted while the Staff session is valid, then waits on the target.
    let mut barrier = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut barrier).await;
    sqlx::query("SELECT id FROM personal_collections WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *barrier)
        .await
        .unwrap();
    let writing = tokio::spawn({
        let app = app.clone();
        let token = token.clone();
        async move { decision(&app, token, "approve").await }
    });
    wait_blocked_by(&pool, blocker).await;
    sessions.0.store(false, Ordering::SeqCst);
    barrier.commit().await.unwrap();
    let (status, body) = writing.await.unwrap();
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    sessions.0.store(true, Ordering::SeqCst);
    assert_eq!(get(&app, &public(id), None).await, missing);
    assert_eq!(
        decision(&app, token.clone(), "approve").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        decision(&app, token.clone(), "approve").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        decision(&app, token.clone(), "reject").await.0,
        StatusCode::CONFLICT
    );
    let empty = get(&app, &public(id), None).await;
    assert_eq!(empty.0, StatusCode::OK, "{empty:?}");
    assert_eq!(empty.1["readable_count"], 0);
    assert!(empty.1.get("member_count").is_none());
    assert_eq!(empty.1["members"], json!({"items":[],"next_cursor":null}));
    accepted(
        &app,
        id,
        json!({"command":"edit","expected_metadata_version":1,"name":"Ứng viên kín"}),
    )
    .await;
    assert_eq!(get(&app, &public(id), None).await, missing);
    assert_eq!(
        decision(&app, token.clone(), "approve").await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        command(
            &app,
            id,
            Uuid::new_v4(),
            json!({"command":"edit","expected_metadata_version":1,"name":"stale"})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    accepted(
        &app,
        id,
        json!({"command":"request_public","expected_metadata_version":2}),
    )
    .await;
    let fresh = binding(&app, id).await;
    accepted(&app, id, json!({"command":"make_private"})).await;
    assert_eq!(receipt, command(&app, id, key, submit).await);
    assert_eq!(
        decision(&app, fresh, "approve").await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(get(&app, &public(id), None).await, missing);
    approve(&app, id, 2).await;
    sqlx::query("UPDATE collection_metadata_policy SET version = 2")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(get(&app, &public(id), None).await, missing);
    accepted(
        &app,
        id,
        json!({"command":"request_public","expected_metadata_version":2}),
    )
    .await;
    let fresh = binding(&app, id).await;
    assert_eq!(fresh["policy_version"], 2);
    assert_eq!(
        decision(&app, fresh.clone(), "reject").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(get(&app, &public(id), None).await, missing);
    accepted(&app, id, json!({"command":"delete"})).await;
    assert_eq!(
        decision(&app, fresh, "approve").await.0,
        StatusCode::CONFLICT
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_public_snapshot_cursor_pub02_and_retirement(pool: PgPool) {
    let (app, _) = collections_app(&pool).await;
    set_admin(&pool, ADMIN).await;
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
    approve(&app, id, 1).await;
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
    let body = json!({"command":"edit","expected_metadata_version":1,"name":"Không lưu"});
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
    set_admin(&pool, ADMIN).await;
    add(&app, id, WORK).await;
    approve(&app, id, 1).await;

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
    set_admin(&pool, ADMIN).await;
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
        approve(&app, id, 1).await;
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
    accepted(&app, anchor, json!({"command":"make_private"})).await;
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

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn collections_author_delete_fences_the_last_public_member_before_payload_cleanup(
    pool: PgPool,
) {
    let (app, _) = collections_app(&pool).await;
    let id = make(&app, "Bộ có một tác phẩm").await;
    add(&app, id, WORK).await;
    set_admin(&pool, ADMIN).await;
    approve(&app, id, 1).await;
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
