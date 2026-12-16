use super::{ORIGIN, app, backend_pid, call, exchange, json, wait_blocked_by};
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::PgPool;
use std::collections::BTreeSet;
use uuid::Uuid;
use vink_app::application::Vink;
use vink_app::application::follow::{FollowError, SetFollowInput};
use vink_app::application::handle::HandleCommand;
use vink_app::domain::handle::Intent;
use vink_app::domain::ids::PrincipalId;
use vink_app::persistence::{PgStore, handle};

const OWN_SESSION: (&str, &str) = ("cookie", "__Host-vink_session=fixture-own-session-1");
const OTHER_OWN_SESSION: (&str, &str) = ("cookie", "__Host-vink_session=fixture-own-session-2");

pub(super) async fn seed_author(
    pool: &PgPool,
    id: Uuid,
    pen_name: &str,
    handle_name: &str,
) -> PrincipalId {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, $2)")
        .bind(id)
        .bind(pen_name)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id) VALUES ($1, 'vink-identity', $2)",
    )
    .bind(id)
    .bind(format!("sub-{id}"))
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("INSERT INTO author_handle_names (principal_id, handle) VALUES ($1, $2)")
        .bind(id)
        .bind(handle_name)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO author_profiles (principal_id, current_handle, setup_complete) VALUES ($1, $2, true)",
    )
    .bind(id)
    .bind(handle_name)
    .execute(&mut *tx)
    .await
    .unwrap();
    // Even after rollout, the deferred inventory guard sees this profile and its binding
    // in one transaction. Enable the real backfill gate after the first fixture author.
    let ready: bool = sqlx::query_scalar("SELECT ready FROM author_handle_rollout WHERE singleton")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    if !ready {
        handle::backfill(pool).await.unwrap();
    }
    PrincipalId::from_uuid(id)
}

pub(super) async fn get_with_headers(
    router: &Router,
    path: &str,
    actor: Option<Uuid>,
    headers: &[(&str, &str)],
) -> (StatusCode, Option<String>, Option<String>, String) {
    let mut req = Request::builder().method(Method::GET).uri(path);
    if let Some(id) = actor {
        req = req.header("x-test-principal", id.to_string());
    }
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let resp = exchange(router, req.body(Body::empty()).unwrap()).await;
    let status = resp.status();
    let cache = resp
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let etag = resp
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        cache,
        etag,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

fn follow_body(cmd: Uuid, expected_order: i64, following: bool) -> Value {
    json!({
        "command_id": cmd,
        "expected_order": expected_order,
        "following": following,
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_auth_self_forged_fields_gone_and_suspended_boundaries(pool: PgPool) {
    let app = app(&pool).await;
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let c = Uuid::new_v4();
    seed_author(&pool, a, "An", "an-may").await;
    seed_author(&pool, b, "Bình", "binh-yen").await;
    seed_author(&pool, c, "Châu", "chau-au").await;

    // Guest cannot call PUT /relationship/me (401 no-store).
    let (code, cache, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/binh-yen/relationship/me",
        None,
        Some(ORIGIN),
        Some(follow_body(Uuid::new_v4(), 0, true)),
    )
    .await;
    assert_eq!(
        (code.as_u16(), cache.as_deref()),
        (401, Some("no-store")),
        "{body}"
    );

    // Client-supplied actor_id / follower_id rejected with 422 before mutation.
    for extra in ["actor_id", "follower_id"] {
        let forged = json!({
            "command_id": Uuid::new_v4(),
            "expected_order": 0,
            "following": true,
            extra: a
        });
        let (code, cache, body) = call(
            &app,
            "PUT",
            "/api/v1/authors/binh-yen/relationship/me",
            Some(c),
            Some(ORIGIN),
            Some(forged),
        )
        .await;
        assert_eq!(
            (code.as_u16(), cache.as_deref()),
            (422, Some("no-store")),
            "{extra}: {body}"
        );
    }

    // Self-follow returns 403 self_follow.
    let (code, cache, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/an-may/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(Uuid::new_v4(), 0, true)),
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (403, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "self_follow");

    // Viewer relationship on self returns `kind: "self"`, `can_follow: false`, own counts/hrefs.
    let (code, cache, body) = call(
        &app,
        "GET",
        "/api/v1/authors/an-may/relationship/me",
        Some(a),
        None,
        None,
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    assert_eq!(json(&body)["kind"], "self");
    assert_eq!(json(&body)["can_follow"], false);

    // Target with 0 works is still followable.
    let (code, _, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/binh-yen/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(Uuid::new_v4(), 0, true)),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(json(&body)["following"], true);

    // Suspended actor -> 403.
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason) VALUES ($1, $2, 'test')",
    )
    .bind(Uuid::new_v4())
    .bind(a)
    .execute(&pool)
    .await
    .unwrap();
    let (code, cache, _) = call(
        &app,
        "PUT",
        "/api/v1/authors/chau-au/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(Uuid::new_v4(), 0, true)),
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (403, Some("no-store")));

    // Suspended target -> viewer sees can_follow=false; PUT returns 409 target_unavailable.
    sqlx::query("DELETE FROM principal_suspensions WHERE principal_id = $1")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason) VALUES ($1, $2, 'test')",
    )
    .bind(Uuid::new_v4())
    .bind(c)
    .execute(&pool)
    .await
    .unwrap();
    let (code, _, body) = call(
        &app,
        "GET",
        "/api/v1/authors/chau-au/relationship/me",
        Some(a),
        None,
        None,
    )
    .await;
    assert_eq!(code, 200);
    assert_eq!(json(&body)["can_follow"], false);
    let (code, cache, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/chau-au/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(Uuid::new_v4(), 0, true)),
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (409, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "target_unavailable");

    // Rename B so `binh-yen` becomes an alias -> public followers returns `state: "alias"` with no-store.
    let vink = Vink::new(PgStore::new(pool.clone()));
    vink.store()
        .set_handle(
            PrincipalId::from_uuid(b),
            &HandleCommand {
                command_id: Uuid::new_v4(),
                principal_id: b,
                expected_version: 0,
                intent: Intent::Rename,
                handle: "binh-moi".into(),
            },
        )
        .await
        .unwrap();
    let (code, cache, _, body) =
        get_with_headers(&app, "/api/v1/authors/binh-yen/followers", None, &[]).await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    assert_eq!(json(&body)["state"], "alias");
    assert_eq!(json(&body)["href"], "/@binh-moi/nguoi-theo-doi");

    for method in [Method::GET, Method::HEAD] {
        let response = exchange(
            &app,
            Request::builder()
                .method(method)
                .uri("/@binh-yen/nguoi-theo-doi/?cursor=opaque")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(
            response.headers()[header::LOCATION],
            "/@binh-moi/followers?cursor=opaque"
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }

    // Retire B -> old & new handles return 410 profile_gone (no-store) on all follow routes.
    let mut tx = pool.begin().await.unwrap();
    handle::retire(&mut tx, PrincipalId::from_uuid(b))
        .await
        .unwrap();
    tx.commit().await.unwrap();

    for path in [
        "/api/v1/authors/binh-yen/followers",
        "/api/v1/authors/binh-moi/followers",
        "/api/v1/authors/binh-moi/following",
    ] {
        let (code, cache, _, body) = get_with_headers(&app, path, None, &[]).await;
        assert_eq!(
            (code.as_u16(), cache.as_deref()),
            (410, Some("no-store")),
            "{path}: {body}"
        );
        assert_eq!(json(&body)["error"]["code"], "profile_gone");
    }
    let (code, cache, body) = call(
        &app,
        "GET",
        "/api/v1/authors/binh-moi/relationship/me",
        Some(a),
        None,
        None,
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (410, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "profile_gone");

    let (code, cache, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/binh-moi/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(Uuid::new_v4(), 1, false)),
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (410, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "profile_gone");
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_concurrency_aba_receipts_and_db_triggers(pool: PgPool) {
    let app = app(&pool).await;
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    seed_author(&pool, a, "An", "an-con").await;
    seed_author(&pool, b, "Bình", "binh-con").await;

    // Two concurrent writes on the same (A -> B) pair at expected_order = 0:
    // exactly one 200 accepted (order=1) and one 409 version_conflict (observed.order=1).
    let cmd_race_1 = Uuid::new_v4();
    let cmd_race_2 = Uuid::new_v4();
    let (r1, r2) = tokio::join!(
        call(
            &app,
            "PUT",
            "/api/v1/authors/binh-con/relationship/me",
            Some(a),
            Some(ORIGIN),
            Some(follow_body(cmd_race_1, 0, true)),
        ),
        call(
            &app,
            "PUT",
            "/api/v1/authors/binh-con/relationship/me",
            Some(a),
            Some(ORIGIN),
            Some(follow_body(cmd_race_2, 0, true)),
        ),
    );
    let (winner, loser, winner_cmd) = match (r1.0.as_u16(), r2.0.as_u16()) {
        (200, 409) => (r1, r2, cmd_race_1),
        (409, 200) => (r2, r1, cmd_race_2),
        other => panic!("expected (200, 409), got {other:?}"),
    };
    let wj = json(&winner.2);
    assert_eq!(wj["outcome"], "accepted");
    assert_eq!(wj["following"], true);
    assert_eq!(wj["pair_version"], 1);
    assert_eq!(wj["accepted_order"], 1);
    let lj = json(&loser.2);
    assert_eq!(lj["error"]["code"], "version_conflict");
    assert_eq!(lj["error"]["follow"]["following"], true);
    assert_eq!(lj["error"]["follow"]["accepted_order"], 1);

    // Opposite direction concurrently (Unfollow A->B at order 1 vs Follow B->A at order 0):
    // canonical lock order prevents deadlock.
    let (u_ab, f_ba) = tokio::join!(
        call(
            &app,
            "PUT",
            "/api/v1/authors/binh-con/relationship/me",
            Some(a),
            Some(ORIGIN),
            Some(follow_body(Uuid::new_v4(), 1, false)),
        ),
        call(
            &app,
            "PUT",
            "/api/v1/authors/an-con/relationship/me",
            Some(b),
            Some(ORIGIN),
            Some(follow_body(Uuid::new_v4(), 0, true)),
        ),
    );
    assert_eq!(u_ab.0, 200, "{}", u_ab.2);
    assert_eq!(f_ba.0, 200, "{}", f_ba.2);

    // ABA: A already went Follow (order 1, cmd winner_cmd) -> Unfollow (order 2).
    // Now replay `winner_cmd` (old Follow) -> MUST return `outcome: "replayed"` with committed
    // `(true, order 1)` and observed `(false, order 2)` WITHOUT reactivating edge!
    let (code, cache, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/binh-con/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(winner_cmd, 0, true)),
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let rj = json(&body);
    assert_eq!(rj["outcome"], "replayed");
    assert_eq!(rj["following"], false);
    assert_eq!(rj["pair_version"], 2);
    assert_eq!(rj["accepted_order"], 2);
    assert_eq!(rj["committed"]["following"], true);
    assert_eq!(rj["committed"]["accepted_order"], 1);

    // Receipt GET reports both historical commit and current state.
    let (code, cache, body) = call(
        &app,
        "GET",
        &format!("/api/v1/me/follows/receipts/{winner_cmd}"),
        Some(a),
        None,
        None,
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let rec = json(&body);
    assert_eq!(rec["committed"]["accepted_order"], 1);
    assert_eq!(rec["observed"]["following"], false);
    assert_eq!(rec["observed"]["accepted_order"], 2);

    // Reusing `winner_cmd` with a different intent -> 422 follow_key_reused.
    let (code, cache, body) = call(
        &app,
        "PUT",
        "/api/v1/authors/binh-con/relationship/me",
        Some(a),
        Some(ORIGIN),
        Some(follow_body(winner_cmd, 0, false)),
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (422, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "follow_key_reused");

    // DB constraints & triggers refuse parity break, order regression, DELETE, and receipt mutation.
    assert!(
        sqlx::query(
            "UPDATE author_follows SET accepted_order = 1 WHERE follower_id = $1 AND followee_id = $2",
        )
        .bind(a)
        .bind(b)
        .execute(&pool)
        .await
        .is_err()
    );
    assert!(
        sqlx::query(
            "UPDATE author_follows SET active = true, version = 2, accepted_order = 3 WHERE follower_id = $1 AND followee_id = $2",
        )
        .bind(a)
        .bind(b)
        .execute(&pool)
        .await
        .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM author_follows")
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE author_follow_receipts SET desired_following = false")
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM author_follow_receipts")
            .execute(&pool)
            .await
            .is_err()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_receipt_write_failure_rolls_back_edge_and_count(pool: PgPool) {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let actor = seed_author(&pool, a, "An", "an-roll").await;
    seed_author(&pool, b, "Bình", "binh-roll").await;
    let store = PgStore::new(pool.clone());
    let accepted = Uuid::new_v4();
    store
        .set_follow(
            actor,
            "binh-roll",
            SetFollowInput {
                command_id: accepted,
                expected_order: 0,
                following: true,
            },
        )
        .await
        .unwrap();

    // Only this scratch database rejects the receipt for the next Unfollow. The production
    // store still reaches the normal edge-update → receipt-insert transaction boundary.
    sqlx::query(
        "ALTER TABLE author_follow_receipts
         ADD CONSTRAINT test_reject_unfollow_receipt CHECK (desired_following)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let failed = Uuid::new_v4();
    let result = store
        .set_follow(
            actor,
            "binh-roll",
            SetFollowInput {
                command_id: failed,
                expected_order: 1,
                following: false,
            },
        )
        .await;
    assert!(matches!(result, Err(FollowError::Store(_))), "{result:?}");

    let row: (bool, i64, i64) = sqlx::query_as(
        "SELECT active, version, accepted_order FROM author_follows
          WHERE follower_id = $1 AND followee_id = $2",
    )
    .bind(a)
    .bind(b)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, (true, 1, 1));
    let receipts: Vec<Uuid> =
        sqlx::query_scalar("SELECT command_id FROM author_follow_receipts WHERE actor_id = $1")
            .bind(a)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(receipts, vec![accepted]);

    let router = app(&pool).await;
    let (code, _, _, body) =
        get_with_headers(&router, "/api/v1/authors/binh-roll/followers", None, &[]).await;
    assert_eq!(code, 200, "{body}");
    let list = json(&body);
    assert_eq!(list["count"], 1);
    assert_eq!(list["people"].as_array().unwrap().len(), 1);
    assert_eq!(list["people"][0]["handle"], "an-roll");
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_retire_lock_wait_both_orders_index_scan_and_count_list_equality(pool: PgPool) {
    let store = PgStore::new(pool.clone());
    let app = app(&pool).await;

    // Seed target T plus 26 followers so page count = 3 (12 + 12 + 2 = 26).
    let t = Uuid::new_v4();
    let t_id = seed_author(&pool, t, "Trang", "trang-tho").await;
    let mut followers = Vec::new();
    for i in 0..26u32 {
        let u = Uuid::new_v4();
        let handle = format!("doc-gia-{i:02}");
        seed_author(&pool, u, &format!("Độc giả {i:02}"), &handle).await;
        let (code, _, body) = call(
            &app,
            "PUT",
            "/api/v1/authors/trang-tho/relationship/me",
            Some(u),
            Some(ORIGIN),
            Some(follow_body(Uuid::new_v4(), 0, true)),
        )
        .await;
        assert_eq!(code, 200, "{body}");
        followers.push((u, handle));
    }

    // Verify EXPLAIN uses partial index `author_follows_followers_active_idx` when seqscan is off.
    let mut conn = pool.acquire().await.unwrap();
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    let plan: Value = sqlx::query_scalar(
        "EXPLAIN (FORMAT JSON)
         SELECT f.follower_id
           FROM author_follows f
          WHERE f.followee_id = $1 AND f.active
          ORDER BY f.active_since DESC, f.cursor_key ASC
          LIMIT 13",
    )
    .bind(t)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert!(
        plan.to_string()
            .contains("author_follows_followers_active_idx"),
        "expected partial active index scan in plan: {plan}"
    );
    let plan_following: Value = sqlx::query_scalar(
        "EXPLAIN (FORMAT JSON)
         SELECT f.followee_id
           FROM author_follows f
          WHERE f.follower_id = $1 AND f.active
          ORDER BY f.active_since DESC, f.cursor_key ASC
          LIMIT 13",
    )
    .bind(followers[0].0)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert!(
        plan_following
            .to_string()
            .contains("author_follows_following_active_idx"),
        "expected partial active following index scan in plan: {plan_following}"
    );
    tx.rollback().await.unwrap();

    // Paginate all followers and verify exact equality with profile & list count (26).
    let (code, _, prof_body) =
        call(&app, "GET", "/api/v1/authors/trang-tho", None, None, None).await;
    assert_eq!(code, 200);
    assert_eq!(json(&prof_body)["relationships"]["followers_count"], 26);

    let mut seen_handles = BTreeSet::new();
    let mut total_rows = 0usize;
    let mut cursor: Option<String> = None;
    let mut first_cursor: Option<String> = None;
    let mut pages = 0usize;
    loop {
        pages += 1;
        let path = match &cursor {
            Some(c) => format!("/api/v1/authors/trang-tho/followers?cursor={c}"),
            None => "/api/v1/authors/trang-tho/followers".into(),
        };
        let (code, _, _, body) = get_with_headers(&app, &path, None, &[]).await;
        assert_eq!(code, 200, "{body}");
        let v = json(&body);
        assert_eq!(v["count"], 26);
        let people = v["people"].as_array().unwrap();
        total_rows += people.len();
        for p in people {
            assert!(seen_handles.insert(p["handle"].as_str().unwrap().to_owned()));
        }
        match v["next_cursor"].as_str() {
            Some(next) => {
                if first_cursor.is_none() {
                    first_cursor = Some(next.to_owned());
                }
                cursor = Some(next.to_owned());
            }
            None => break,
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(total_rows, 26);
    assert_eq!(seen_handles.len(), 26);

    // Cross-target/cross-scope reuse of a real cursor triggers `state: "restart"`, never leakage.
    let cross = first_cursor.unwrap();
    let (code, cache, _, cross_body) = get_with_headers(
        &app,
        &format!("/api/v1/authors/doc-gia-00/followers?cursor={cross}"),
        None,
        &[],
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    assert_eq!(json(&cross_body)["state"], "restart");
    let (code, cache, _, cross_own) = get_with_headers(
        &app,
        &format!("/api/v1/me/relationships/followers?cursor={cross}"),
        Some(t),
        &[OWN_SESSION],
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    assert_eq!(json(&cross_own)["state"], "restart");

    // A private cursor paginates within the issuing authenticated session only.
    let own_path = "/api/v1/me/relationships/followers";
    let (code, cache, _, first_own) =
        get_with_headers(&app, own_path, Some(t), &[OWN_SESSION]).await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let first_own = json(&first_own);
    assert_eq!(first_own["people"].as_array().unwrap().len(), 12);
    let own_cursor = first_own["next_cursor"].as_str().unwrap();
    let next = format!("{own_path}?cursor={own_cursor}");
    let (code, _, _, page) = get_with_headers(&app, &next, Some(t), &[OWN_SESSION]).await;
    assert_eq!(code, 200);
    let page = json(&page);
    assert_eq!(page["state"], "page");
    assert_eq!(page["people"].as_array().unwrap().len(), 12);
    for person in page["people"].as_array().unwrap() {
        assert!(!first_own["people"].as_array().unwrap().contains(person));
    }
    let (code, cache, _, page) = get_with_headers(&app, &next, Some(t), &[OTHER_OWN_SESSION]).await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    assert_eq!(json(&page)["state"], "restart");

    // Order 1: retire(T) locks principals(T) FOR UPDATE while concurrent set_follow waits and fails Gone.
    let contender = Uuid::new_v4();
    let contender_id = seed_author(&pool, contender, "Kiên", "kien-tri").await;
    let mut blocker = pool.begin().await.unwrap();
    let pid = backend_pid(&mut blocker).await;
    sqlx::query("SELECT 1 FROM principals WHERE id = $1 FOR UPDATE")
        .bind(t)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();

    let store_waiter = store.clone();
    let task = tokio::spawn(async move {
        store_waiter
            .set_follow(
                contender_id,
                "trang-tho",
                SetFollowInput {
                    command_id: Uuid::new_v4(),
                    expected_order: 0,
                    following: true,
                },
            )
            .await
    });
    wait_blocked_by(&pool, pid).await;
    handle::retire(&mut blocker, t_id).await.unwrap();
    blocker.commit().await.unwrap();

    let res = task.await.unwrap();
    assert!(matches!(res, Err(FollowError::Gone)), "got {res:?}");

    // Every edge of retired T is now inactive with even version and incremented order.
    let active_left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM author_follows WHERE followee_id = $1 AND active")
            .bind(t)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(active_left, 0);
    // Remaining followers have updated following count (0) excluding retired T.
    let own = store
        .viewer_relationship(PrincipalId::from_uuid(followers[0].0), "doc-gia-00")
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(own).unwrap()["own_relationships"]["following_count"],
        0
    );

    // Partial batch retirement preserves version parity & accepted_order increment across calls.
    let batch_target = Uuid::new_v4();
    let batch_target_id = seed_author(&pool, batch_target, "Bách", "bach-batch").await;
    for i in 0..5u32 {
        let p = Uuid::new_v4();
        seed_author(&pool, p, &format!("Bạn {i}"), &format!("ban-{i:02}")).await;
        let (code, _, _) = call(
            &app,
            "PUT",
            "/api/v1/authors/bach-batch/relationship/me",
            Some(p),
            Some(ORIGIN),
            Some(follow_body(Uuid::new_v4(), 0, true)),
        )
        .await;
        assert_eq!(code, 200);
    }
    let mut btx = pool.begin().await.unwrap();
    assert_eq!(
        vink_app::persistence::follow::retire_edges_batch(&mut btx, batch_target_id, 2)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        vink_app::persistence::follow::retire_edges_batch(&mut btx, batch_target_id, 2)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        vink_app::persistence::follow::retire_edges_batch(&mut btx, batch_target_id, 2)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        vink_app::persistence::follow::retire_edges_batch(&mut btx, batch_target_id, 2)
            .await
            .unwrap(),
        0
    );
    btx.commit().await.unwrap();
    let parities: Vec<(bool, i64, i64)> = sqlx::query_as(
        "SELECT active, version, accepted_order FROM author_follows WHERE followee_id = $1",
    )
    .bind(batch_target)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(parities, vec![(false, 2, 2); 5]);

    // Order 2: set_follow holds pair principal locks first, while concurrent retire(C) waits cleanly.
    let mut lo_id = Uuid::new_v4();
    let mut hi_id = Uuid::new_v4();
    if lo_id > hi_id {
        std::mem::swap(&mut lo_id, &mut hi_id);
    }
    seed_author(&pool, lo_id, "Lộc", "loc-la").await;
    seed_author(&pool, hi_id, "Hiền", "hien-hoa").await;
    let mut follow_blocker = pool.begin().await.unwrap();
    let pid2 = backend_pid(&mut follow_blocker).await;
    sqlx::query("SELECT 1 FROM principals WHERE id = $1 FOR UPDATE")
        .bind(lo_id)
        .fetch_one(&mut *follow_blocker)
        .await
        .unwrap();
    sqlx::query("SELECT 1 FROM principals WHERE id = $1 FOR UPDATE")
        .bind(hi_id)
        .fetch_one(&mut *follow_blocker)
        .await
        .unwrap();

    let pool_retire = pool.clone();
    let retire_task = tokio::spawn(async move {
        let mut rtx = pool_retire.begin().await.unwrap();
        handle::retire(&mut rtx, PrincipalId::from_uuid(lo_id))
            .await
            .unwrap();
        rtx.commit().await.unwrap();
    });
    wait_blocked_by(&pool, pid2).await;
    follow_blocker.commit().await.unwrap();
    retire_task.await.unwrap();
    let after_retire = store
        .set_follow(
            contender_id,
            "loc-la",
            SetFollowInput {
                command_id: Uuid::new_v4(),
                expected_order: 0,
                following: true,
            },
        )
        .await;
    assert!(matches!(after_retire, Err(FollowError::Gone)));
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_policy_matrix_rights_before_cursor_and_mutual_isolation(pool: PgPool) {
    let store = PgStore::new(pool.clone());
    let app = app(&pool).await;

    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let c = Uuid::new_v4();
    let a_id = seed_author(&pool, a, "An", "an-pol").await;
    seed_author(&pool, b, "Bình", "binh-pol").await;
    let c_id = seed_author(&pool, c, "Châu", "chau-pol").await;

    // A & B follow each other (mutual); B also has C follow later -> public followers > 0.
    // A keeps following_list = "self" (default); B has followers_list = "everyone".
    for (actor, target_handle) in [(a, "binh-pol"), (b, "an-pol"), (c, "binh-pol")] {
        let (code, _, _) = call(
            &app,
            "PUT",
            &format!("/api/v1/authors/{target_handle}/relationship/me"),
            Some(actor),
            Some(ORIGIN),
            Some(follow_body(Uuid::new_v4(), 0, true)),
        )
        .await;
        assert_eq!(code, 200);
    }

    // Mutual isolation: A and B see `mutual: true` in viewer overlay; C sees `mutual: false`;
    // guest public endpoints NEVER contain `mutual`.
    let (_, _, avb) = call(
        &app,
        "GET",
        "/api/v1/authors/binh-pol/relationship/me",
        Some(a),
        None,
        None,
    )
    .await;
    assert_eq!(json(&avb)["mutual"], true);
    let (_, _, bva) = call(
        &app,
        "GET",
        "/api/v1/authors/an-pol/relationship/me",
        Some(b),
        None,
        None,
    )
    .await;
    assert_eq!(json(&bva)["mutual"], true);
    let (_, _, cvb) = call(
        &app,
        "GET",
        "/api/v1/authors/binh-pol/relationship/me",
        Some(c),
        None,
        None,
    )
    .await;
    assert_eq!(json(&cvb)["mutual"], false);
    let (_, _, cva) = call(
        &app,
        "GET",
        "/api/v1/authors/an-pol/relationship/me",
        Some(c),
        None,
        None,
    )
    .await;
    assert_eq!(json(&cva)["mutual"], false);

    // Cross-policy: A's public following is 403 (`following_list: self`), yet A appears in B's
    // public followers list (`followers_list: everyone`) AND owns `/me/relationships/following`.
    let (code, cache, _, body) = get_with_headers(
        &app,
        "/api/v1/authors/an-pol/following?cursor=bogus",
        None,
        &[],
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (403, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "relationship_list_private");

    for (handle, direction, expected) in
        [("an-pol", "following", 403), ("binh-pol", "followers", 422)]
    {
        let (status, cache, _, _) = get_with_headers(
            &app,
            &format!("/api/v1/authors/{handle}/{direction}?cursor=a&cursor=b"),
            None,
            &[],
        )
        .await;
        assert_eq!(
            (status.as_u16(), cache.as_deref()),
            (expected, Some("no-store"))
        );
    }

    let (code, _, _, body) =
        get_with_headers(&app, "/api/v1/authors/binh-pol/followers", None, &[]).await;
    assert_eq!(code, 200);
    assert!(!body.contains("mutual"));
    assert!(
        json(&body)["people"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["handle"] == "an-pol")
    );

    let (code, cache, _, body) = get_with_headers(
        &app,
        "/api/v1/me/relationships/following",
        Some(a),
        &[OWN_SESSION],
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let own_following = json(&body);
    assert_eq!(own_following["count"], 1);
    assert_eq!(own_following["people"][0]["author"]["handle"], "binh-pol");
    assert_eq!(own_following["people"][0]["mutual"], true);

    // Followers retains independent grants; a legacy mixed Following pair is private.
    sqlx::query(
        r#"UPDATE author_profiles SET policies = '{
            "pen_name":"everyone","avatar":"everyone","bio":"everyone","date_of_birth":"self",
            "followers_list":"everyone","followers_count":"self",
            "following_list":"everyone","following_count":"self"
        }'::jsonb WHERE principal_id = $1"#,
    )
    .bind(b)
    .execute(&pool)
    .await
    .unwrap();
    let (code, _, _, flist) =
        get_with_headers(&app, "/api/v1/authors/binh-pol/followers", None, &[]).await;
    assert_eq!(code, 200);
    assert!(json(&flist).get("count").is_none());
    let (code, _, _, prof) = get_with_headers(&app, "/api/v1/authors/binh-pol", None, &[]).await;
    assert_eq!(code, 200);
    assert_eq!(
        json(&prof)["relationships"]["followers_href"],
        "/@binh-pol/nguoi-theo-doi"
    );
    assert!(
        json(&prof)["relationships"]
            .get("followers_count")
            .is_none()
    );
    assert!(json(&prof)["relationships"].get("following_href").is_none());
    assert!(
        json(&prof)["relationships"]
            .get("following_count")
            .is_none()
    );

    // Capture valid public ETag while followers_list=everyone; also get a valid public cursor if possible.
    let (code, _, etag_opt, _) =
        get_with_headers(&app, "/api/v1/authors/binh-pol/followers", None, &[]).await;
    assert_eq!(code, 200);
    let etag = etag_opt.unwrap();
    // Same ETag returns 304 while list is still public.
    let (code, _, _, _) = get_with_headers(
        &app,
        "/api/v1/authors/binh-pol/followers",
        None,
        &[("if-none-match", &etag)],
    )
    .await;
    assert_eq!(code, 304);

    // Reverse: `followers_list = self, followers_count = everyone`!
    sqlx::query(
        r#"UPDATE author_profiles SET policies = '{
            "pen_name":"everyone","avatar":"everyone","bio":"everyone","date_of_birth":"self",
            "followers_list":"self","followers_count":"everyone",
            "following_list":"self","following_count":"everyone"
        }'::jsonb WHERE principal_id = $1"#,
    )
    .bind(b)
    .execute(&pool)
    .await
    .unwrap();
    // Stale valid ETag MUST receive 403 no-store (rights BEFORE If-None-Match, NEVER 304!).
    let (code, cache, _, body) = get_with_headers(
        &app,
        "/api/v1/authors/binh-pol/followers",
        None,
        &[("if-none-match", &etag)],
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (403, Some("no-store")));
    assert_eq!(json(&body)["error"]["code"], "relationship_list_private");

    // Profile exposes counts WITHOUT hrefs!
    let (code, _, _, prof) = get_with_headers(&app, "/api/v1/authors/binh-pol", None, &[]).await;
    assert_eq!(code, 200);
    assert_eq!(json(&prof)["relationships"]["followers_count"], 2);
    assert!(json(&prof)["relationships"].get("followers_href").is_none());
    assert!(
        json(&prof)["relationships"]
            .get("following_count")
            .is_none()
    );
    assert!(json(&prof)["relationships"].get("following_href").is_none());

    // Cursor mismatch returns `state: "restart"` rather than leaking across scopes/directions.
    let (code, cache, _, body) = get_with_headers(
        &app,
        "/api/v1/me/relationships/followers?cursor=invalid-token",
        Some(a),
        &[OWN_SESSION],
    )
    .await;
    assert_eq!((code.as_u16(), cache.as_deref()), (200, Some("no-store")));
    assert_eq!(json(&body)["state"], "restart");

    // Batch membership API & `followed_principals_in` store handoff (#296/#295).
    let (code, cache, _, body) = get_with_headers(
        &app,
        "/api/v1/me/follows/membership?handles=binh-pol,an-pol,chau-pol,khong-ton-tai",
        Some(a),
        &[],
    )
    .await;
    assert_eq!(
        (code.as_u16(), cache.as_deref()),
        (200, Some("no-store")),
        "{body}"
    );
    let items = json(&body)["items"].as_array().unwrap().clone();
    // `an-pol` is self so omitted; `khong-ton-tai` missing so omitted; `binh-pol` followed + mutual; `chau-pol` not followed.
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["handle"], "binh-pol");
    assert_eq!(items[0]["following"], true);
    assert_eq!(items[0]["mutual"], true);
    assert_eq!(items[1]["handle"], "chau-pol");
    assert_eq!(items[1]["following"], false);

    let set = store
        .followed_principals_in(a_id, &[PrincipalId::from_uuid(b), c_id, a_id])
        .await
        .unwrap();
    assert!(set.contains(&PrincipalId::from_uuid(b)));
    assert!(!set.contains(&c_id));
    assert!(!set.contains(&a_id));
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_visibility_versioned_pair_and_revocation(pool: PgPool) {
    let app = app(&pool).await;
    let owner = Uuid::new_v4();
    let other = Uuid::new_v4();
    seed_author(&pool, owner, "An", "an-quyen").await;
    seed_author(&pool, other, "Bình", "binh-quyen").await;
    let edit = "/api/v1/me/profile";
    let author = "/api/v1/authors/an-quyen";
    let following = "/api/v1/authors/an-quyen/following";
    let viewer = "/api/v1/authors/an-quyen/relationship/me";

    let (status, _, own) = call(&app, "GET", edit, Some(owner), None, None).await;
    assert_eq!(status, 200);
    let mut own = json(&own);
    assert_eq!(own["profile_version"], 0);
    assert_eq!(own["policies"]["following_list"], "self");
    assert_eq!(own["policies"]["following_count"], "self");

    let body = |own: &Value, list: &str, count: &str, intent: Option<&str>| {
        let mut policies = own["policies"].clone();
        policies["following_list"] = list.into();
        policies["following_count"] = count.into();
        let mut body = serde_json::json!({
            "principal_id": owner, "expected_version": own["profile_version"],
            "pen_name": own["pen_name"], "bio": own["bio"], "policies": policies
        });
        if let Some(intent) = intent {
            body["following_visibility"] = intent.into();
        }
        body
    };
    for (actor, request, expected) in [
        (
            None,
            body(&own, "everyone", "everyone", Some("everyone")),
            401,
        ),
        (
            Some(other),
            body(&own, "everyone", "everyone", Some("everyone")),
            403,
        ),
        (Some(owner), body(&own, "everyone", "everyone", None), 422),
        (
            Some(owner),
            body(&own, "everyone", "everyone", Some("self")),
            422,
        ),
        (
            Some(owner),
            body(&own, "everyone", "self", Some("everyone")),
            422,
        ),
    ] {
        assert_eq!(
            call(&app, "PUT", edit, actor, Some(ORIGIN), Some(request))
                .await
                .0,
            expected
        );
    }

    for (list, count) in [("everyone", "self"), ("self", "everyone")] {
        sqlx::query(
            "UPDATE author_profiles
                SET policies = policies || jsonb_build_object('following_list', $2::text, 'following_count', $3::text)
              WHERE principal_id = $1",
        )
        .bind(owner).bind(list).bind(count).execute(&pool).await.unwrap();
        for actor in [None, Some(other)] {
            let (status, _, _, profile) = get_with_headers(&app, author, actor, &[]).await;
            assert_eq!(status, 200);
            let relationships = &json(&profile)["relationships"];
            assert!(relationships.get("following_count").is_none());
            assert!(relationships.get("following_href").is_none());
            let (status, cache, _, denial) = get_with_headers(&app, following, actor, &[]).await;
            assert_eq!((status.as_u16(), cache.as_deref()), (403, Some("no-store")));
            assert_eq!(json(&denial)["error"]["code"], "relationship_list_private");
        }
        let (status, _, _, own_view) =
            get_with_headers(&app, viewer, Some(owner), &[OWN_SESSION]).await;
        assert_eq!(status, 200);
        assert_eq!(
            json(&own_view)["own_relationships"]["following_visibility"],
            "self"
        );
    }

    // An unrelated current CAS safely normalizes mixed storage and retains an unrelated narrowing.
    let mut bio_change = body(&own, "self", "self", None);
    bio_change["bio"] = "Giới thiệu riêng".into();
    bio_change["policies"]["bio"] = "self".into();
    let (status, _, stored) = call(
        &app,
        "PUT",
        edit,
        Some(owner),
        Some(ORIGIN),
        Some(bio_change),
    )
    .await;
    assert_eq!(status, 200);
    own = json(&stored);

    let mut unauthorized = body(&own, "everyone", "everyone", Some("everyone"));
    unauthorized["policies"]["bio"] = "everyone".into();
    assert_eq!(
        call(
            &app,
            "PUT",
            edit,
            Some(owner),
            Some(ORIGIN),
            Some(unauthorized)
        )
        .await
        .0,
        422
    );
    let request = body(&own, "everyone", "everyone", Some("everyone"));
    let (first, second) = tokio::join!(
        call(
            &app,
            "PUT",
            edit,
            Some(owner),
            Some(ORIGIN),
            Some(request.clone())
        ),
        call(&app, "PUT", edit, Some(owner), Some(ORIGIN), Some(request)),
    );
    let first_won = first.0 == StatusCode::OK;
    let (accepted, stale) = if first_won {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(accepted.0, 200);
    assert_eq!(stale.0, 409);
    own = json(&accepted.2);
    assert_eq!(own["profile_version"], 2);
    assert_eq!(own["policies"]["bio"], "self");

    let mut validators = None;
    for actor in [None, Some(other)] {
        let (status, _, profile_etag, profile) = get_with_headers(&app, author, actor, &[]).await;
        assert_eq!(status, 200);
        let profile = json(&profile);
        assert!(profile.get("bio").is_none());
        assert_eq!(profile["relationships"]["following_count"], 0);
        assert_eq!(
            profile["relationships"]["following_href"],
            "/@an-quyen/dang-theo-doi"
        );
        assert!(!profile.to_string().contains("following_visibility"));
        let (status, _, list_etag, list) = get_with_headers(&app, following, actor, &[]).await;
        assert_eq!(status, 200);
        assert_eq!(json(&list)["people"], serde_json::json!([]));
        assert_eq!(json(&list)["count"], 0);
        validators = Some((profile_etag.unwrap(), list_etag.unwrap()));
    }
    let (profile_etag, list_etag) = validators.unwrap();

    let request = body(&own, "self", "self", Some("self"));
    let (status, _, stored) =
        call(&app, "PUT", edit, Some(owner), Some(ORIGIN), Some(request)).await;
    assert_eq!(status, 200);
    assert_eq!(json(&stored)["profile_version"], 3);

    for actor in [None, Some(other)] {
        let (status, _, _, profile) =
            get_with_headers(&app, author, actor, &[("if-none-match", &profile_etag)]).await;
        assert_eq!(status, 200);
        let relationships = &json(&profile)["relationships"];
        assert!(relationships.get("following_count").is_none());
        assert!(relationships.get("following_href").is_none());
        let (status, cache, validator, denial) = get_with_headers(
            &app,
            &format!("{following}?cursor=not-a-cursor"),
            actor,
            &[("if-none-match", &list_etag)],
        )
        .await;
        assert_eq!(
            (status.as_u16(), cache.as_deref(), validator),
            (403, Some("no-store"), None)
        );
        assert_eq!(json(&denial)["error"]["code"], "relationship_list_private");
    }
    let (status, _, _, others_view) =
        get_with_headers(&app, viewer, Some(other), &[OTHER_OWN_SESSION]).await;
    assert_eq!(status, 200);
    assert!(json(&others_view).get("own_relationships").is_none());
    let (status, _, _, own_list) = get_with_headers(
        &app,
        "/api/v1/me/relationships/following",
        Some(owner),
        &[OWN_SESSION],
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(json(&own_list)["count"], 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn pilot_follow_protobuf_negotiation_cache_errors_and_compatibility_matrix(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::{common_pb, follow_pb};

    let alice_id = Uuid::now_v7();
    let bob_id = Uuid::now_v7();
    let alice = seed_author(&pool, alice_id, "An Nhiên", "an-nhien").await;
    let bob = seed_author(&pool, bob_id, "Bình Minh", "binh-minh").await;
    let app = app(&pool).await;

    async fn send_raw(
        router: &Router,
        method: Method,
        path: &str,
        actor: Option<Uuid>,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(id) = actor {
            req = req.header("x-test-principal", id.to_string());
        }
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let resp = exchange(router, req.body(Body::from(body)).unwrap()).await;
        let status = resp.status();
        let resp_headers = resp.headers().clone();
        let bytes = resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        (status, resp_headers, bytes)
    }

    let put_path = "/api/v1/authors/an-nhien/relationship/me";
    let followers_path = "/api/v1/authors/an-nhien/followers";

    // 1. Origin guard and session-before-body checks still fail closed.
    let valid_cmd = Uuid::now_v7();
    let req_pb = follow_pb::SetFollowRequest {
        command_id: Some(valid_cmd.to_string()),
        expected_order: Some(0),
        following: Some(true),
    }
    .encode_to_vec();
    let (status, _, _) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        req_pb.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Anonymous caller with malformed/wrong Content-Type gets 401 before payload validation.
    let (status, headers, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        None,
        &[
            ("origin", ORIGIN),
            ("content-type", "text/plain"),
            ("accept", "application/protobuf"),
        ],
        b"not protobuf".to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let err_env = common_pb::ErrorEnvelope::decode(body.as_slice()).unwrap();
    assert_eq!(err_env.error.unwrap().code, "unauthenticated");

    // 2. 415 Unsupported Media Type, 413 Payload Too Large, 406 Not Acceptable, 422 missing optional fields.
    let (status, headers, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "text/plain"),
            ("accept", "application/protobuf"),
        ],
        req_pb.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(body.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "unsupported_media_type"
    );

    let (status, headers, _) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        vec![0u8; 4097],
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");

    let (status, headers, _) = send_raw(
        &app,
        Method::GET,
        followers_path,
        None,
        &[("accept", "text/html")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_ACCEPTABLE);
    assert_eq!(headers[header::VARY], "Accept");

    let missing_following = follow_pb::SetFollowRequest {
        command_id: Some(Uuid::now_v7().to_string()),
        expected_order: Some(0),
        following: None,
    }
    .encode_to_vec();
    let (status, _, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        missing_following,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let err = common_pb::ErrorEnvelope::decode(body.as_slice())
        .unwrap()
        .error
        .unwrap();
    assert_eq!(err.code, "validation_failed");
    assert_eq!(err.field.as_deref(), Some("following"));

    // 3. Successful PUT via application/protobuf (simulates timeout-after-commit: caller drops response,
    // reconciles via receipt, and never writes a second time).
    let (status, headers, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        req_pb.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::VARY], "Accept");
    let set_resp = follow_pb::SetFollowResponse::decode(body.as_slice()).unwrap();
    assert_eq!(set_resp.target_handle, "an-nhien");
    assert_eq!(
        set_resp.outcome,
        follow_pb::SetFollowOutcome::Accepted as i32
    );
    assert!(set_resp.following);
    assert_eq!(set_resp.accepted_order, 1);

    // Caller reconciles after simulated ACK drop via receipt endpoint -> DB still has exactly 1 write.
    let (receipt_status, _, _, receipt_body) = get_with_headers(
        &app,
        &format!("/api/v1/me/follows/receipts/{valid_cmd}"),
        Some(bob_id),
        &[],
    )
    .await;
    assert_eq!(receipt_status, StatusCode::OK);
    let receipt_json = json(&receipt_body);
    assert_eq!(receipt_json["committed"]["accepted_order"], 1);
    assert_eq!(receipt_json["observed"]["accepted_order"], 1);

    // Replaying exact same command_id + payload returns `replayed` without advancing accepted_order.
    let (status, _, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        req_pb,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let replay_resp = follow_pb::SetFollowResponse::decode(body.as_slice()).unwrap();
    assert_eq!(
        replay_resp.outcome,
        follow_pb::SetFollowOutcome::Replayed as i32
    );
    assert_eq!(replay_resp.accepted_order, 1);

    // Typed 409 version_conflict carries FollowObserved in Protobuf.
    let stale_req = follow_pb::SetFollowRequest {
        command_id: Some(Uuid::now_v7().to_string()),
        expected_order: Some(0),
        following: Some(false),
    }
    .encode_to_vec();
    let (status, _, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        stale_req,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let conflict_env = common_pb::ErrorEnvelope::decode(body.as_slice())
        .unwrap()
        .error
        .unwrap();
    assert_eq!(conflict_env.code, "version_conflict");
    assert_eq!(conflict_env.follow.unwrap().accepted_order, 1);

    // Self-follow returns 403 self_follow in Protobuf.
    let self_req = follow_pb::SetFollowRequest {
        command_id: Some(Uuid::now_v7().to_string()),
        expected_order: Some(0),
        following: Some(true),
    }
    .encode_to_vec();
    let (status, _, body) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(alice_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/protobuf"),
            ("accept", "application/protobuf"),
        ],
        self_req,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        common_pb::ErrorEnvelope::decode(body.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "self_follow"
    );

    // 4. GET public_followers representation negotiation, Vary: Accept, representation-specific ETag/304.
    let (status_json, hdr_json, body_json) = send_raw(
        &app,
        Method::GET,
        followers_path,
        None,
        &[("accept", "application/json")],
        Vec::new(),
    )
    .await;
    assert_eq!(status_json, StatusCode::OK);
    assert_eq!(hdr_json[header::CONTENT_TYPE], "application/json");
    assert_eq!(hdr_json[header::VARY], "Accept");
    let etag_json = hdr_json[header::ETAG].to_str().unwrap().to_owned();
    assert_eq!(json(&String::from_utf8(body_json).unwrap())["count"], 1);

    let (status_pb, hdr_pb, body_pb) = send_raw(
        &app,
        Method::GET,
        followers_path,
        None,
        &[("accept", "application/protobuf, application/json;q=0.5")],
        Vec::new(),
    )
    .await;
    assert_eq!(status_pb, StatusCode::OK);
    assert_eq!(hdr_pb[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(hdr_pb[header::VARY], "Accept");
    let etag_pb = hdr_pb[header::ETAG].to_str().unwrap().to_owned();
    assert_ne!(etag_json, etag_pb);
    let pb_list = follow_pb::PublicRelationshipListResponse::decode(body_pb.as_slice()).unwrap();
    match pb_list.state.unwrap() {
        follow_pb::public_relationship_list_response::State::Page(page) => {
            assert_eq!(page.count, Some(1));
            assert_eq!(page.people.len(), 1);
            assert_eq!(page.people[0].handle, "binh-minh");
        }
        other => panic!("expected page, got {other:?}"),
    }

    // Matching Protobuf ETag returns 304; cross-representation JSON ETag returns 200 Protobuf!
    let (status_304, hdr_304, body_304) = send_raw(
        &app,
        Method::GET,
        followers_path,
        None,
        &[
            ("accept", "application/protobuf"),
            ("if-none-match", &etag_pb),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(status_304, StatusCode::NOT_MODIFIED);
    assert!(body_304.is_empty());
    assert_eq!(hdr_304[header::VARY], "Accept");
    assert_eq!(hdr_304[header::ETAG], etag_pb.as_str());

    let (status_cross, hdr_cross, _) = send_raw(
        &app,
        Method::GET,
        followers_path,
        None,
        &[
            ("accept", "application/protobuf"),
            ("if-none-match", &etag_json),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(status_cross, StatusCode::OK);
    assert_eq!(hdr_cross[header::CONTENT_TYPE], "application/protobuf");

    // 5. Compatibility matrix: old JSON client against new dual-codec server.
    let old_json_put = serde_json::to_vec(&serde_json::json!({
        "command_id": Uuid::now_v7(),
        "expected_order": 1,
        "following": false
    }))
    .unwrap();
    let (status_old, hdr_old, body_old) = send_raw(
        &app,
        Method::PUT,
        put_path,
        Some(bob_id),
        &[
            ("origin", ORIGIN),
            ("content-type", "application/json"),
            ("accept", "application/json"),
        ],
        old_json_put,
    )
    .await;
    assert_eq!(status_old, StatusCode::OK);
    assert_eq!(hdr_old[header::CONTENT_TYPE], "application/json");
    assert_eq!(
        json(&String::from_utf8(body_old).unwrap())["following"],
        false
    );

    // 6. Read permission check runs BEFORE If-None-Match: making followers private turns matching ETag into 403!
    let _ = bob;
    let (prof_status, _, _, prof_body) =
        get_with_headers(&app, "/api/v1/me/profile", Some(alice_id), &[OWN_SESSION]).await;
    assert_eq!(prof_status, StatusCode::OK);
    let own_prof = json(&prof_body);
    let mut hide = serde_json::json!({
        "principal_id": alice.to_string(),
        "expected_version": own_prof["profile_version"],
        "pen_name": own_prof["pen_name"],
        "bio": own_prof["bio"],
        "policies": own_prof["policies"],
    });
    hide["policies"]["followers_list"] = "self".into();
    let (edit_status, _, _) = call(
        &app,
        "PUT",
        "/api/v1/me/profile",
        Some(alice_id),
        Some(ORIGIN),
        Some(hide),
    )
    .await;
    assert_eq!(edit_status, StatusCode::OK);

    let (status_priv, hdr_priv, body_priv) = send_raw(
        &app,
        Method::GET,
        followers_path,
        None,
        &[
            ("accept", "application/protobuf"),
            ("if-none-match", &etag_pb),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(status_priv, StatusCode::FORBIDDEN);
    for path in ["/@an-nhien/followers", "/@an-nhien/nguoi-theo-doi"] {
        for method in [Method::GET, Method::HEAD] {
            let response = exchange(
                &app,
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
            if path.ends_with("/followers") {
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
                assert!(!response.headers().contains_key(header::LOCATION));
            } else {
                assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
                assert_eq!(response.headers()[header::LOCATION], "/@an-nhien/followers");
            }
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
    assert_eq!(hdr_priv[header::CACHE_CONTROL], "no-store");
    assert_eq!(hdr_priv[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(body_priv.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "relationship_list_private"
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn follow_preserves_issued_reserved_handle_but_refuses_new_assignments(pool: PgPool) {
    let id = Uuid::now_v7();
    let actor = seed_author(&pool, id, "Tác giả cũ", "me").await;
    let store = PgStore::new(pool.clone());
    let app = super::app_router(&pool);
    let response = exchange(
        &app,
        Request::head("/@me")
            .header("x-vink-document", "1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-vink-public-path"], "/@me");
    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/architecture/canonical-urls-fixtures.json"
    ))
    .unwrap();
    for name in cases["reserved_handles"]["approved_additions"]
        .as_array()
        .unwrap()
    {
        let name = name.as_str().unwrap();
        let command = HandleCommand {
            command_id: Uuid::new_v4(),
            principal_id: id,
            expected_version: 0,
            intent: Intent::Rename,
            handle: name.into(),
        };
        let result = store.set_handle(actor, &command).await;
        if name == "me" {
            assert!(result.is_ok(), "{result:?}");
        } else {
            assert!(matches!(
                result,
                Err(vink_app::application::handle::HandleError::Invalid)
            ));
        }
    }
}
