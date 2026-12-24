use super::*;

const PROFILE: &str = "/api/v1/me/profile";
const AVATAR: &str = "/api/v1/me/profile/avatar";

async fn put(
    app: &Router,
    path: &'static str,
    actor: Option<Uuid>,
    body: Value,
) -> (StatusCode, Option<String>, String) {
    call(app, "PUT", path, actor, Some(ORIGIN), Some(body)).await
}

fn command(owner: Uuid, version: i64, avatar: Option<&str>) -> Value {
    json!({
        "principal_id": owner,
        "expected_version": version,
        "command_id": Uuid::new_v4(),
        "avatar_id": avatar,
    })
}

#[sqlx::test(migrations = false)]
async fn profile_avatar_migration_preserves_legacy_privacy_and_public_shape(pool: PgPool) {
    let migrator = &vink_app::persistence::MIGRATOR;
    migrator
        .run_to(TAXONOMY_SHADOW_MIGRATION, &pool)
        .await
        .unwrap();
    let app = app(&pool).await;
    let owner = super::handle::create(&pool, "legacy-avatar", "Gió cũ")
        .await
        .as_uuid();
    sqlx::query(
        "UPDATE author_profiles SET policies = jsonb_set(policies, '{avatar}', '\"self\"'),
                profile_version = 7, bio = 'Dòng cũ' WHERE principal_id = $1",
    )
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap();

    migrator.run(&pool).await.unwrap();
    let (status, cache, body) = call(&app, "GET", PROFILE, Some(owner), None, None).await;
    assert_eq!((status.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let profile = json(&body);
    assert_eq!(profile["profile_version"], 7);
    assert_eq!(profile["bio"], "Dòng cũ");
    assert_eq!(profile["policies"]["avatar"], "self");
    assert_eq!(
        profile["avatar_picker"],
        json!({ "current": null, "has_selection": false, "legacy_notice": true })
    );
    let public = format!("/api/v1/authors/{}", profile["handle"].as_str().unwrap());
    let (_, _, body) = call(&app, "GET", &public, None, None, None).await;
    assert!(json(&body)["author"].get("avatar").is_none());
    assert!(!body.contains("legacy_notice"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn profile_avatar_http_cas_receipt_and_legacy_put_share_one_owner(pool: PgPool) {
    let app = app(&pool).await;
    let owner = super::handle::create(&pool, "avatar-owner", "Vệt mực")
        .await
        .as_uuid();
    let other = super::handle::create(&pool, "avatar-other", "Mưa cuối chiều")
        .await
        .as_uuid();
    sqlx::query("UPDATE author_profiles SET policies = jsonb_set(policies, '{avatar}', '\"self\"') WHERE principal_id = $1")
        .bind(owner).execute(&pool).await.unwrap();

    let list = format!("{AVATAR}/catalogue");
    assert_eq!(call(&app, "GET", &list, None, None, None).await.0, 401);
    let (status, cache, body) = call(&app, "GET", &list, Some(owner), None, None).await;
    assert_eq!((status.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let catalogue = json(&body);
    let first = catalogue[0]["id"].as_str().unwrap();
    let second = catalogue[1]["id"].as_str().unwrap();
    let first_command = command(owner, 0, Some(first));
    assert_eq!(put(&app, AVATAR, None, first_command.clone()).await.0, 401);
    assert_eq!(
        put(&app, AVATAR, Some(other), first_command.clone())
            .await
            .0,
        403
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            AVATAR,
            Some(owner),
            Some("https://other.example"),
            Some(first_command.clone())
        )
        .await
        .0,
        403
    );
    for rejected in ["unknown-avatar", "https://example.test/other.webp"] {
        let (status, _, body) =
            put(&app, AVATAR, Some(owner), command(owner, 0, Some(rejected))).await;
        assert_eq!(status, 422);
        assert_eq!(json(&body)["error"]["field"], "avatar_id");
    }
    let mut missing = first_command.clone();
    missing.as_object_mut().unwrap().remove("avatar_id");
    assert_eq!(put(&app, AVATAR, Some(owner), missing).await.0, 422);

    // Two tab commands against the same starting version can never both advance it.
    let second_command = command(owner, 0, Some(second));
    let (a, b) = tokio::join!(
        put(&app, AVATAR, Some(owner), first_command.clone()),
        put(&app, AVATAR, Some(owner), second_command.clone())
    );
    let (winner, receipt, loser) = match (a.0.as_u16(), b.0.as_u16()) {
        (200, 409) => (first_command, a, b),
        (409, 200) => (second_command, b, a),
        other => panic!("expected exactly one successful commit: {other:?}"),
    };
    assert_eq!(receipt.1.as_deref(), Some("no-store"));
    assert_eq!(json(&loser.2)["error"]["current_version"], 1);
    let receipt = json(&receipt.2);
    let chosen = winner["avatar_id"].as_str().unwrap();
    let current = &receipt["profile"];
    assert_eq!(receipt["accepted_version"], 1);
    assert_eq!(current["avatar_picker"]["current"]["id"], chosen);
    assert_eq!(current["avatar_picker"]["legacy_notice"], false);
    assert_eq!(current["policies"]["avatar"], "self");

    let path = format!(
        "{AVATAR}/receipts/{}",
        winner["command_id"].as_str().unwrap()
    );
    assert_eq!(
        call(&app, "GET", &path, Some(other), None, None).await.0,
        404
    );
    assert_eq!(
        json(&call(&app, "GET", &path, Some(owner), None, None).await.2),
        receipt
    );
    let mut reused = winner.clone();
    reused["avatar_id"] = Value::Null;
    let invalid = put(&app, AVATAR, Some(owner), reused).await;
    assert_eq!(invalid.0, 422);
    assert_eq!(json(&invalid.2)["error"]["code"], "idempotency_key_reused");

    let legacy = json!({
        "principal_id":owner, "expected_version":1, "pen_name":current["pen_name"],
        "bio":"Dòng do client cũ sửa", "policies":current["policies"]
    });
    let (status, _, body) = put(&app, PROFILE, Some(owner), legacy).await;
    assert_eq!(status, 200);
    let edited = json(&body);
    assert_eq!(edited["avatar_picker"]["current"]["id"], chosen);
    let retry = json(&put(&app, AVATAR, Some(owner), winner.clone()).await.2);
    assert_eq!(retry["accepted_version"], 1);
    assert_eq!(retry["profile"]["profile_version"], 2);
    assert_eq!(retry["profile"]["bio"], "Dòng do client cũ sửa");

    let handle = current["handle"].as_str().unwrap();
    let public = format!("/api/v1/authors/{handle}");
    for viewer in [None, Some(other), Some(owner)] {
        let (_, _, body) = call(&app, "GET", &public, viewer, None, None).await;
        assert_eq!(json(&body)["author"]["avatar"]["id"], chosen);
        assert!(!body.contains("legacy_notice"));
    }
    let search = format!("/api/v1/authors?q=%40{handle}");
    let (_, _, body) = call(&app, "GET", &search, None, None, None).await;
    assert!(body.contains(chosen), "{body}");

    let owner_id = PrincipalId::from_uuid(owner);
    let other_id = PrincipalId::from_uuid(other);
    let store = PgStore::new(pool.clone());
    let (_, actors) = store
        .notification_facts(other_id, &[], &[], &[], &[], &[owner_id])
        .await
        .unwrap();
    let identity = vink_app::http::contract::AuthorProjection::from(&actors[&owner_id]);
    assert_eq!(
        serde_json::to_value(identity).unwrap()["avatar"]["id"],
        chosen
    );

    let cleared = put(&app, AVATAR, Some(owner), command(owner, 2, None)).await;
    assert_eq!(cleared.0, 200, "{}", cleared.2);
    assert_eq!(
        json(&cleared.2)["profile"]["avatar_picker"],
        json!({ "current": null, "has_selection": false, "legacy_notice": false })
    );
    assert_eq!(
        call(&app, "GET", &path, Some(owner), None, None).await.0,
        404
    );
    assert_eq!(put(&app, AVATAR, Some(owner), winner).await.0, 409);
    let (_, _, body) = call(&app, "GET", &public, None, None, None).await;
    assert!(json(&body)["author"].get("avatar").is_none());

    // A regular member can choose a robot after clearing their image.
    let robot = catalogue
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["id"] == "robot-but-do")
        .unwrap();
    assert_eq!(robot["collection"], "robot");
    let (status, _, body) = put(
        &app,
        AVATAR,
        Some(owner),
        command(owner, 3, Some("robot-but-do")),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(&json(&body)["profile"]["avatar_picker"]["current"], robot);
    let mut tx = pool.begin().await.unwrap();
    vink_app::persistence::handle::retire(&mut tx, PrincipalId::from_uuid(owner))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (status, _, body) = call(&app, "GET", &public, None, None, None).await;
    assert_eq!(status, 200);
    assert_eq!(json(&body), json!({"state":"gone"}));
    assert!(!body.contains("robot-but-do"));
    // Social retirement alone leaves the private session and account projection usable.
    let (_, _, body) = call(&app, "GET", "/api/v1/auth/session", Some(owner), None, None).await;
    let session = json(&body);
    assert_eq!(session["state"], "active");
    assert_eq!(session["account"]["display_name"], "Vệt mực");
    assert!(session["account"].get("avatar").is_none());
    let remaining: (Option<String>, Option<Uuid>) = sqlx::query_as(
        "SELECT avatar_id, avatar_command_id FROM author_profiles WHERE principal_id = $1",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, (None, None));
}
