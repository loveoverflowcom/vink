use super::*;
use vink_app::domain::moderation::authority::{ModerationDirectory, ReviewCapability};
use vink_app::persistence::moderation::load_moderation_directory;

/// The session projection is navigation data. Public responses expose only the
/// writer's current badge, including when a different principal reviewed the comment.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn auth_moderation_profile_and_discussion_follow_live_grants(pool: PgPool) {
    let vink = super::discussion::discussion(&pool).await;
    let app = app_router(&pool);
    let writer = super::handle::create(&pool, "badge-writer", "Mưa hạ").await;
    let id = writer.as_uuid();
    let profile = vink.store().own_profile(writer).await.unwrap();
    let path = format!("/api/v1/authors/{}", profile.handle);
    let reviewer = Uuid::from_u128(0x5555_5555_5555_4555_8555_5555_5555_5555);
    sqlx::query("INSERT INTO principal_bindings(principal_id,authority,subject_id) VALUES($1,'vink-identity','reviewer-fixture')")
        .bind(reviewer).execute(&pool).await.unwrap();
    vink_app::persistence::handle::backfill(&pool)
        .await
        .unwrap();
    let reviewer_handle = vink
        .store()
        .own_handle(PrincipalId::from_uuid(reviewer))
        .await
        .unwrap()
        .handle;
    let reviewer_id = reviewer.to_string();
    let root = super::discussion::published(&vink, Some(writer), None, "Mưa").await;
    super::discussion::published(&vink, Some(writer), Some(root), "Nắng").await;
    let base = format!("/api/v1/works/{}/discussion", dev_seed::SAMPLE_WORK);
    let session = async |expected: Option<(bool, bool)>| {
        let now = OffsetDateTime::now_utc();
        let directory = load_moderation_directory(&mut *pool.acquire().await.unwrap(), now)
            .await
            .unwrap();
        let mut product = directory.facts().clone();
        product.admins.clear();
        let product = ModerationDirectory::restore(product).unwrap();
        let works = product.has_any_capability(writer, ReviewCapability::Works, now);
        let comments = product.has_any_capability(writer, ReviewCapability::Comments, now);
        assert_eq!((works || comments).then_some((works, comments)), expected);
        let expected =
            expected.map(|(works, comments)| json!({ "works": works, "comments": comments }));
        for (path, embedded) in [
            ("/api/v1/auth/session", true),
            ("/api/v1/auth/session/account", false),
        ] {
            let (status, cache, body) = call(&app, "GET", path, Some(id), None, None).await;
            assert_eq!((status.as_u16(), cache.as_deref()), (200, Some("no-store")));
            let value = json(&body);
            let account = if embedded { &value["account"] } else { &value };
            assert_eq!(account["principal_id"], id.to_string());
            assert_eq!(account.get("moderation"), expected.as_ref());
        }
    };
    let badges = async |expected: bool| {
        let (_, _, own) = call(&app, "GET", "/api/v1/me/profile", Some(id), None, None).await;
        assert_eq!(json(&own)["is_moderator"], expected);
        let linked = get(&app, &format!("{base}/public/comments/{root}"), &[]).await;
        assert_eq!(linked.status, StatusCode::OK);
        assert_eq!(
            linked.json()["root"]["comment"]["author"]["is_moderator"],
            expected
        );
        for suffix in ["", "/public"] {
            let (_, _, body) =
                call(&app, "GET", &format!("{base}{suffix}"), None, None, None).await;
            let page = json(&body);
            let thread = page["roots"]
                .as_array()
                .unwrap()
                .iter()
                .find(|thread| thread["root"]["comment"]["comment_id"] == root.to_string())
                .unwrap();
            assert_eq!(
                thread["root"]["comment"]["author"]["is_moderator"],
                expected
            );
            assert_eq!(thread["preview"][0]["author"]["is_moderator"], expected);
            let (_, _, replies) = call(
                &app,
                "GET",
                &format!("{base}{suffix}/roots/{root}/replies"),
                None,
                None,
                None,
            )
            .await;
            assert_eq!(
                json(&replies)["replies"][0]["author"]["is_moderator"],
                expected
            );
            // Independent reviewer fixture identity and internal decision fields must stay private.
            for private in [
                reviewer_id.as_str(),
                reviewer_handle.as_str(),
                "Kiểm duyệt viên",
                "reviewer_id",
                "moderator_grant_id",
            ] {
                assert!(!body.contains(private) && !replies.contains(private));
            }
        }
    };
    sqlx::query("INSERT INTO moderation_admin_seats(principal_id) VALUES ($1)")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(None).await;
    badges(false).await;
    let absent = get(&app, &path, &[]).await;
    absent.assert_full();
    assert_eq!(absent.json()["is_moderator"], false);

    let group = Uuid::new_v4();
    sqlx::query("INSERT INTO moderation_groups(id, name, created_by) VALUES ($1,'badge-group',$2)")
        .bind(group)
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO moderation_group_members(group_id, principal_id, added_by) VALUES ($1,$2,$2)",
    )
    .bind(group)
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO moderation_grants(id, grantee_kind, grantee_id, capability, scope_kind, scope_work_id, origin)
                 VALUES (gen_random_uuid(),'principal',$1,'works','work',$2,'admin')")
        .bind(id).bind(dev_seed::SAMPLE_WORK).execute(&pool).await.unwrap();
    session(Some((true, false))).await;
    get(&app, &path, &[absent.etag()])
        .await
        .assert_not_modified(absent.etag());
    sqlx::query("INSERT INTO moderation_grants(id, grantee_kind, grantee_id, capability, scope_kind, origin)
                 VALUES (gen_random_uuid(),'group',$1,'comments','global','admin')")
        .bind(group).execute(&pool).await.unwrap();
    session(Some((true, true))).await;
    badges(true).await;
    let present = get(&app, &path, &[absent.etag()]).await;
    present.assert_full();
    assert_eq!(present.json()["is_moderator"], true);
    assert_ne!(present.etag(), absent.etag());
    sqlx::query("DELETE FROM moderation_group_members WHERE group_id=$1 AND principal_id=$2")
        .bind(group)
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(Some((true, false))).await;
    let removed = get(&app, &path, &[present.etag()]).await;
    removed.assert_full();
    assert_eq!(removed.etag(), absent.etag());
    sqlx::query("UPDATE moderation_grants SET expires_at = now() WHERE grantee_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(None).await;

    sqlx::query("INSERT INTO discussion_moderator_grants(id,principal_id,note) VALUES(gen_random_uuid(),$1,'fixture')")
        .bind(id).execute(&pool).await.unwrap();
    session(Some((false, true))).await;
    badges(true).await;
    sqlx::query("UPDATE discussion_moderator_grants SET revoked_at=now() WHERE principal_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(None).await;
    badges(false).await;
    get(&app, &path, &[present.etag()]).await.assert_full();
    sqlx::query("UPDATE moderation_grants SET scope_kind='global', scope_work_id=NULL, expires_at=NULL WHERE grantee_id=$1")
        .bind(id).execute(&pool).await.unwrap();
    session(Some((true, false))).await;
    sqlx::query("UPDATE moderation_grants SET expires_at=CURRENT_TIMESTAMP WHERE grantee_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(None).await;
    let expired = get(&app, &path, &[present.etag()]).await;
    expired.assert_full();
    assert_eq!(expired.json()["is_moderator"], false);
    sqlx::query("UPDATE moderation_grants SET expires_at=NULL WHERE grantee_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(Some((true, false))).await;
    sqlx::query("UPDATE moderation_grants SET revoked=true WHERE grantee_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    session(None).await;
    assert_eq!(
        get(&app, &path, &[present.etag()]).await.json()["is_moderator"],
        false
    );
    sqlx::query(
        "INSERT INTO moderation_grants(id,grantee_kind,grantee_id,capability,scope_kind,origin)
                 VALUES(gen_random_uuid(),'principal',$1,'comments','global','admin')",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    session(Some((false, true))).await;
    sqlx::query("INSERT INTO principal_suspensions(id,principal_id,reason) VALUES(gen_random_uuid(),$1,'fixture')")
        .bind(id).execute(&pool).await.unwrap();
    // HeaderIdentity keeps presenting this principal even while suspended. The read model
    // must independently suppress all grants; production identity also checks standing.
    session(None).await;
    let suspended = get(&app, &path, &[present.etag()]).await;
    suspended.assert_full();
    assert_eq!(suspended.json()["is_moderator"], false);
}
