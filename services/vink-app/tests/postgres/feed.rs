//! #296: the production Feed query and HTTP router on migrated PostgreSQL. Fixture SQL
//! installs approved pointers; the Follow and Retirement writes use their real owners.
use std::collections::BTreeSet;

use super::{
    follow::{get_with_headers, seed_author},
    *,
};
use time::{OffsetDateTime, macros::datetime};
use vink_app::{
    application::{
        follow::SetFollowInput,
        social_retirement::{SocialRetirement, SocialRetirementProgress},
    },
    domain::revision::ContentHash,
    persistence::feed::{FEED_PAGE_SIZE, FOLLOWING_FEED_PAGE_SQL},
};

const PATH: &str = "/api/v1/me/following-feed";
const SESSION: (&str, &str) = ("cookie", "__Host-vink_session=feed-session-one");
const SESSION_B: (&str, &str) = ("cookie", "__Host-vink_session=feed-session-two");
const AT: OffsetDateTime = datetime!(2026-11-19 00:00 UTC);

async fn works(pool: &PgPool, owner: PrincipalId, count: i64, title: &str) -> Vec<Uuid> {
    let data = doc(&[&["Nguồn của revision công khai."]]);
    let hash = ContentHash::of(&titled(title, data.clone()))
        .as_str()
        .to_owned();
    let mut tx = pool.begin().await.unwrap();
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO works(id, owner_id)
         SELECT gen_random_uuid(), $1 FROM generate_series(1, $2::bigint) RETURNING id",
    )
    .bind(owner.as_uuid())
    .bind(count)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO revisions(id, work_id, title, document, content_hash, created_by)
         SELECT work, work, $2, $3, $4, $5 FROM unnest($1::uuid[]) AS work",
    )
    .bind(&ids)
    .bind(title)
    .bind(sqlx::types::Json(data))
    .bind(hash)
    .bind(owner.as_uuid())
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO publications(work_id, revision_id, generation, published_at)
         SELECT work, work, 1, $2 FROM unnest($1::uuid[]) AS work",
    )
    .bind(&ids)
    .bind(AT)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    ids
}

async fn set_follow(
    store: &PgStore,
    viewer: PrincipalId,
    handle: &str,
    order: i64,
    following: bool,
) {
    store
        .set_follow(
            viewer,
            handle,
            SetFollowInput {
                command_id: Uuid::new_v4(),
                expected_order: order,
                following,
            },
        )
        .await
        .unwrap();
}

async fn get(
    router: &Router,
    path: &str,
    who: Option<PrincipalId>,
    session: (&str, &str),
    status: u16,
) -> Value {
    let (code, cache, etag, body) = get_with_headers(
        router,
        path,
        who.map(|id| id.as_uuid()),
        &[session, ("if-none-match", "*")],
    )
    .await;
    assert_eq!(code.as_u16(), status, "{path}: {body}");
    assert_eq!(cache.as_deref(), Some("private, no-store"));
    assert_eq!(etag, None);
    json(&body)
}

fn ids(body: &Value, field: &str) -> Vec<Uuid> {
    body[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| Uuid::parse_str(card["work_id"].as_str().unwrap()).unwrap())
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn moderator_badge_updates_public_validators_and_retained_feed(pool: PgPool) {
    use vink_app::domain::discussion::moderation::GrantNote;
    use vink_app::persistence::{GrantOutcome, appoint_moderator, revoke_moderator};

    let router = app(&pool).await;
    let store = PgStore::new(pool.clone());
    let viewer = seed_author(&pool, Uuid::new_v4(), "Người đọc", "badge-viewer").await;
    let writer = seed_author(
        &pool,
        Uuid::new_v4(),
        "Nguyễn Thị Phương Thảo",
        "badge-writer",
    )
    .await;
    let work = works(&pool, writer, 1, "Đọc vai trò hiện hành").await[0];
    set_follow(&store, viewer, "badge-writer", 0, true).await;

    let profile = "/api/v1/authors/badge-writer";
    let reader = format!("/api/v1/works/{work}/reader");
    let publication = format!("/api/v1/works/{work}/publication");
    let listing = "/api/v1/works?q=vai%20tr%C3%B2";
    let retained_path = format!("{PATH}?seen={work}");
    let paths = [profile, &reader, &publication, listing];
    let public_reads = async |old_tags: Option<&[String]>, expected: bool| {
        let mut tags = Vec::new();
        for (index, path) in paths.iter().enumerate() {
            let header = old_tags.map(|tags| [("if-none-match", tags[index].as_str())]);
            let (status, cache, etag, body) =
                get_with_headers(&router, path, None, header.as_ref().map_or(&[], |h| &h[..]))
                    .await;
            assert_eq!(status, StatusCode::OK, "{path}: {body}");
            assert_eq!(cache.as_deref(), Some("private, no-cache"));
            let tag = etag.unwrap();
            if let Some(old) = old_tags {
                assert_ne!(tag, old[index], "{path}");
            }
            let value = json(&body);
            if *path == profile {
                assert_eq!(value["is_moderator"], expected);
            } else {
                let work_id = work.to_string();
                let author = if *path == listing {
                    &value["works"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|card| card["work_id"] == work_id)
                        .expect("published work in search")["author"]
                } else {
                    &value["author"]
                };
                assert_eq!(author["kind"], "linked");
                assert_eq!(
                    author.get("is_moderator"),
                    expected.then_some(&Value::Bool(true))
                );
                assert_eq!(author.as_object().unwrap().len(), 4 + usize::from(expected));
            }
            tags.push(tag);
        }
        tags
    };
    let feeds = async |expected: bool| {
        for (url, field) in [(PATH, "works"), (retained_path.as_str(), "retained")] {
            let body = get(&router, url, Some(viewer), SESSION, 200).await;
            let work_id = work.to_string();
            let card = body[field]
                .as_array()
                .unwrap()
                .iter()
                .find(|card| card["work_id"] == work_id)
                .expect("the work stays in the feed");
            assert_eq!(card["author"]["kind"], "linked");
            assert_eq!(
                card["author"].get("is_moderator"),
                expected.then_some(&Value::Bool(true))
            );
        }
    };

    sqlx::query("INSERT INTO moderation_admin_seats(principal_id) VALUES ($1)")
        .bind(writer.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let ordinary = public_reads(None, false).await;
    feeds(false).await;

    let note = GrantNote::parse("Bổ nhiệm V1").unwrap();
    let expiry = OffsetDateTime::now_utc() + time::Duration::seconds(6);
    assert!(matches!(
        appoint_moderator(&pool, writer, &note, Some(expiry))
            .await
            .unwrap(),
        GrantOutcome::Granted(_)
    ));
    let active = public_reads(Some(&ordinary), true).await;
    feeds(true).await;
    sqlx::query("SELECT pg_sleep(GREATEST(EXTRACT(EPOCH FROM ($1::timestamptz-clock_timestamp())),0)::float8 + 0.02)")
        .bind(expiry).execute(&pool).await.unwrap();
    assert_eq!(public_reads(Some(&active), false).await, ordinary);
    feeds(false).await;
    revoke_moderator(&pool, writer).await.unwrap();

    assert!(matches!(
        appoint_moderator(&pool, writer, &note, None).await.unwrap(),
        GrantOutcome::Granted(_)
    ));
    assert_eq!(public_reads(Some(&ordinary), true).await, active);
    feeds(true).await;
    revoke_moderator(&pool, writer).await.unwrap();
    assert_eq!(public_reads(Some(&active), false).await, ordinary);
    feeds(false).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn first_public_keyset_live_revocation_cursor_and_no_store(pool: PgPool) {
    let router = app(&pool).await;
    let store = PgStore::new(pool.clone());
    let viewer = seed_author(&pool, Uuid::new_v4(), "Người đọc", "feed-nguoi-doc").await;
    let other = seed_author(&pool, Uuid::new_v4(), "Thành viên", "feed-thanh-vien").await;
    let author = seed_author(&pool, Uuid::new_v4(), "Trăng non", "feed-trang-non").await;
    let poet = seed_author(&pool, Uuid::new_v4(), "Mây trắng", "feed-may-trang").await;
    seed_author(&pool, Uuid::new_v4(), "Bản thảo", "feed-ban-thao").await;
    let outside = seed_author(&pool, Uuid::new_v4(), "Ngoài dòng", "feed-ngoai-dong").await;

    let mut expected = works(&pool, author, 28, "Tác phẩm trước Follow").await;
    let by_poet = works(&pool, poet, 7, "Bài của Mây trắng").await;
    expected.extend_from_slice(&by_poet);
    works(&pool, outside, 700, "Không theo dõi").await;
    // Fixture-only updates create adversarial ties across pages and ensure the
    // recently replaced pointer sorts by the original first-public instant.
    sqlx::raw_sql("ALTER TABLE work_first_publications DISABLE TRIGGER guard_first_publication")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE work_first_publications SET first_published_at=$1 WHERE work_id=ANY($2::uuid[])",
    )
    .bind(AT)
    .bind(&expected)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "ALTER TABLE work_first_publications ENABLE TRIGGER guard_first_publication; ANALYZE",
    )
    .execute(&pool)
    .await
    .unwrap();
    expected.sort_unstable_by(|a, b| b.cmp(a));

    let guest = get(&router, &format!("{PATH}?q=forged"), None, SESSION, 401).await;
    assert_eq!(guest["error"]["code"], "unauthenticated");
    let no_follows = get(&router, PATH, Some(other), SESSION_B, 200).await;
    assert_eq!(no_follows["has_following"], false);
    set_follow(&store, other, "feed-ban-thao", 0, true).await;
    let no_works = get(&router, PATH, Some(other), SESSION_B, 200).await;
    assert_eq!(no_works["has_following"], true);
    assert!(ids(&no_works, "works").is_empty());
    set_follow(&store, viewer, "feed-trang-non", 0, true).await;
    set_follow(&store, viewer, "feed-may-trang", 0, true).await;

    let head = get(&router, PATH, Some(viewer), SESSION, 200).await;
    assert_eq!(ids(&head, "works"), expected[..FEED_PAGE_SIZE]);
    assert!(head["works"].as_array().unwrap().iter().all(|card| {
        card.get("document").is_none()
            && card.get("body").is_none()
            && card["published_at"] == "2026-11-19T00:00:00Z"
    }));
    assert_eq!(head["viewer"], viewer.as_uuid().to_string());
    let cursor = head["next_cursor"].as_str().unwrap();
    let next_path = format!("{PATH}?cursor={cursor}");
    for (who, session) in [(other, SESSION), (viewer, SESSION_B)] {
        let restart = get(&router, &next_path, Some(who), session, 200).await;
        assert_eq!(restart, json!({"state":"restart"}));
    }
    for wrong_scope in ["q=sai", "mode=works", "tag=tho"] {
        get(
            &router,
            &format!("{next_path}&{wrong_scope}"),
            Some(viewer),
            SESSION,
            422,
        )
        .await;
    }
    let first_tail = get(&router, &next_path, Some(viewer), SESSION, 200).await;
    assert_eq!(ids(&first_tail, "works"), expected[12..24]);
    let deep = expected[15];
    let around = get(
        &router,
        &format!("{PATH}?around={deep}"),
        Some(viewer),
        SESSION,
        200,
    )
    .await;
    assert_eq!(ids(&around, "works")[0], deep);

    const RETURN_SCOPE: &str = "x-vink-feed-return-scope";
    let read_return = |session: (&str, &str), hint: Option<&str>| {
        let mut request = Request::get(format!("{PATH}?around={deep}"))
            .header("x-test-principal", viewer.as_uuid().to_string())
            .header(session.0, session.1);
        if let Some(hint) = hint {
            request = request.header(RETURN_SCOPE, hint);
        }
        router.clone().oneshot(request.body(Body::empty()).unwrap())
    };
    let original = read_return(SESSION, None).await.unwrap();
    assert_eq!(original.status(), StatusCode::OK);
    let original_scope = original.headers()[RETURN_SCOPE].to_str().unwrap();
    assert_eq!(original_scope.len(), 64);
    let same = read_return(SESSION, Some(original_scope)).await.unwrap();
    assert_eq!(same.headers()[RETURN_SCOPE], original_scope);
    let body = same.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        ids(&json(std::str::from_utf8(&body).unwrap()), "works")[0],
        deep
    );

    let new = read_return(SESSION_B, Some(original_scope)).await.unwrap();
    assert_eq!(new.status(), StatusCode::OK);
    assert_ne!(new.headers()[RETURN_SCOPE], original_scope);
    let body = new.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        ids(&json(std::str::from_utf8(&body).unwrap()), "works"),
        expected[..FEED_PAGE_SIZE]
    );

    let replacement = expected[0];
    let replaced = Uuid::new_v4();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO revisions(id, work_id, title, document, content_hash, created_by)
         SELECT $1, work_id, 'Revision mới', document, $3, created_by
           FROM revisions WHERE id=$2",
    )
    .bind(replaced)
    .bind(replacement)
    .bind(
        ContentHash::of(&titled(
            "Revision mới",
            doc(&[&["Nguồn của revision công khai."]]),
        ))
        .as_str(),
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE publications SET revision_id=$1, generation=2, published_at=now() WHERE work_id=$2",
    )
    .bind(replaced)
    .bind(replacement)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    // Withdraw a card from the already displayed page, without invalidating the boundary.
    let withdrawn = expected[1];
    sqlx::query("DELETE FROM publications WHERE work_id=$1")
        .bind(withdrawn)
        .execute(&pool)
        .await
        .unwrap();
    let seen = expected[..12]
        .iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let page = get(
        &router,
        &format!("{next_path}&seen={seen}"),
        Some(viewer),
        SESSION,
        200,
    )
    .await;
    assert_eq!(ids(&page, "works"), expected[12..24]);
    let mut expected_retained = expected[..12].to_vec();
    expected_retained.remove(1);
    assert_eq!(ids(&page, "retained"), expected_retained);
    assert_eq!(page["retained"][0]["title"], "Revision mới");
    assert_eq!(
        page["retained"][0]["published_at"],
        head["works"][0]["published_at"]
    );
    let fallback = get(
        &router,
        &format!("{PATH}?around={withdrawn}"),
        Some(viewer),
        SESSION,
        200,
    )
    .await;
    assert_eq!(ids(&fallback, "works")[0], replacement);

    // Reinsert a pointer: the persisted first timestamp and the rank are unchanged.
    sqlx::query("INSERT INTO publications(work_id, revision_id, generation, published_at) VALUES ($1,$1,3,now())")
        .bind(withdrawn).execute(&pool).await.unwrap();
    let restored = get(&router, PATH, Some(viewer), SESSION, 200).await;
    assert_eq!(ids(&restored, "works"), expected[..12]);
    assert_eq!(
        restored["works"][1]["published_at"],
        head["works"][1]["published_at"]
    );

    // Exercise the real graph writer. A stale cursor either restarts if its
    // boundary disappeared, or skips revoked works before filling the page.
    let boundary = expected[11];
    sqlx::query("DELETE FROM publications WHERE work_id=$1")
        .bind(boundary)
        .execute(&pool)
        .await
        .unwrap();
    let restart = get(&router, &next_path, Some(viewer), SESSION, 200).await;
    assert_eq!(restart, json!({"state": "restart"}));
    sqlx::query("INSERT INTO publications(work_id, revision_id, generation, published_at) VALUES ($1,$1,2,now())")
        .bind(boundary).execute(&pool).await.unwrap();
    let poet_owned: BTreeSet<_> = by_poet.into_iter().collect();
    set_follow(&store, viewer, "feed-may-trang", 1, false).await;
    let after = get(&router, &next_path, Some(viewer), SESSION, 200).await;
    if poet_owned.contains(&boundary) {
        assert_eq!(after["state"], "restart");
    } else {
        let allowed: Vec<_> = expected[12..]
            .iter()
            .filter(|id| !poet_owned.contains(id))
            .copied()
            .take(12)
            .collect();
        assert_eq!(ids(&after, "works"), allowed);
    }
    set_follow(&store, viewer, "feed-may-trang", 2, true).await;
    let lookup = "/api/v1/authors?q=%40feed-may-trang";
    let (status, _, before) = call(&router, "GET", lookup, None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&before)["authors"][0]["href"], "/@feed-may-trang");

    let retirement = SocialRetirement::new(poet, Uuid::new_v4()).unwrap();
    assert_eq!(
        store.fence_social_retirement(retirement).await.unwrap(),
        SocialRetirementProgress::Fenced
    );
    let edge_pending_cleanup: bool = sqlx::query_scalar(
        "SELECT active FROM author_follows WHERE follower_id=$1 AND followee_id=$2",
    )
    .bind(viewer.as_uuid())
    .bind(poet.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(edge_pending_cleanup);
    let (status, cache, after) = call(&router, "GET", lookup, None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&after)["authors"], json!([]));
    let after_retire = get(
        &router,
        &format!("{PATH}?seen={seen}"),
        Some(viewer),
        SESSION,
        200,
    )
    .await;
    assert!(
        ids(&after_retire, "retained")
            .iter()
            .all(|id| !poet_owned.contains(id))
    );
    assert_eq!(
        ids(&after_retire, "retained").contains(&boundary),
        !poet_owned.contains(&boundary)
    );

    assert_eq!(
        store.step_social_retirement(retirement).await.unwrap(),
        SocialRetirementProgress::Complete
    );

    let disabled = router_with_feed_off(&pool);
    get(&disabled, PATH, Some(viewer), SESSION, 404).await;
    let (_, _, _, html) = get_with_headers(
        &disabled,
        "/?mode=following",
        Some(viewer.as_uuid()),
        &[SESSION],
    )
    .await;
    assert!(html.contains(r#"href="/" aria-current="page""#));
    assert!(!html.contains("data-feed-state="));
    assert!(!html.contains("id=\"explore-mode-following\""));
    let response = get(&router, PATH, Some(viewer), SESSION, 200).await;
    assert_eq!(
        ids(&response, "works").len(),
        12,
        "rollback never rewrites graph or dates"
    );
    let (_, _, _, ssr) = get_with_headers(
        &router,
        "/?mode=following",
        Some(viewer.as_uuid()),
        &[SESSION],
    )
    .await;
    let (_, _, _, guest_ssr) = get_with_headers(&router, "/?mode=following", None, &[]).await;
    for html in [&ssr, &guest_ssr] {
        // Both documents show public Tất cả until the browser confirms membership (#704).
        assert!(html.contains(r#"href="/" aria-current="page""#));
        assert!(!html.contains("data-feed-state="));
        assert!(!html.contains(r#"id="explore-mode-authors""#));
        assert!(!html.contains(r#"id="explore-mode-following""#));
        assert!(!html.contains(&viewer.as_uuid().to_string()));
    }

    // Inspect the actual production keyset SQL, with a selective graph and larger
    // unrelated corpus. This statement never has a revision/document node.
    let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {FOLLOWING_FEED_PAGE_SQL}",
    )))
    .bind(viewer.as_uuid())
    .bind(AT)
    .bind(boundary)
    .bind(false)
    .bind(13_i64)
    .fetch_all(&pool)
    .await
    .unwrap();
    let plan = plan.join("\n");
    eprintln!("Following Feed PG plan:\n{plan}");
    assert!(
        plan.starts_with("Limit ") && plan.contains("rows=13"),
        "{plan}"
    );
    assert!(
        !plan.contains("revisions") && !plan.contains("working_drafts"),
        "{plan}"
    );
}

fn router_with_feed_off(pool: &PgPool) -> Router {
    router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_following_feed_enabled(false),
    )
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn protobuf_following_feed_preserves_order_restart_and_private_cache(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::{common_pb, discovery_pb};

    let app = app(&pool).await;
    let store = PgStore::new(pool.clone());
    let viewer = Uuid::now_v7();
    let author = Uuid::now_v7();
    let viewer_id = seed_author(&pool, viewer, "Người đọc feed", "reader-pb").await;
    let author_id = seed_author(&pool, author, "Tác giả feed", "author-pb").await;
    set_follow(&store, viewer_id, "author-pb", 0, true).await;
    let published = works(&pool, author_id, 2, "Bài feed Protobuf").await;

    // Anonymous caller receives 401 Protobuf ErrorEnvelope with no-store.
    let (s_anon, h_anon, b_anon) = send_raw_request(
        &app,
        "GET",
        PATH,
        None,
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_anon, StatusCode::UNAUTHORIZED);
    assert_eq!(h_anon[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_anon[header::CACHE_CONTROL], "private, no-store");
    assert_eq!(
        common_pb::ErrorEnvelope::decode(b_anon.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "unauthenticated"
    );

    // Authenticated viewer gets Protobuf page with private, no-store and return scope header.
    let (status, headers, body) = send_raw_request(
        &app,
        "GET",
        PATH,
        Some(viewer),
        &[SESSION, ("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
    assert!(headers.get("x-vink-feed-return-scope").is_some());
    let decoded = discovery_pb::FollowingFeedResponse::decode(body.as_slice()).unwrap();
    match decoded.state.unwrap() {
        discovery_pb::following_feed_response::State::Page(page) => {
            assert_eq!(page.viewer, viewer.to_string());
            assert!(page.has_following);
            assert_eq!(page.works.len(), published.len());
        }
        other => panic!("expected page state, got {other:?}"),
    }

    // Invalid cursor returns Restart branch in Protobuf.
    let (s_restart, h_restart, b_restart) = send_raw_request(
        &app,
        "GET",
        &format!("{PATH}?cursor=invalid-cursor"),
        Some(viewer),
        &[SESSION, ("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_restart, StatusCode::OK);
    assert_eq!(h_restart[header::CONTENT_TYPE], "application/protobuf");
    let restart = discovery_pb::FollowingFeedResponse::decode(b_restart.as_slice()).unwrap();
    assert!(matches!(
        restart.state,
        Some(discovery_pb::following_feed_response::State::Restart(_))
    ));
}
