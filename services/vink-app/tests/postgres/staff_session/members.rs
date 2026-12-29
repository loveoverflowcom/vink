use super::*;

async fn seat_fixture(pool: &PgPool, admin: Uuid) {
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "fixture",
        PrincipalId::from_uuid(admin),
        None,
    )
    .await
    .unwrap();
}

async fn staff_resource(
    app: &Router,
    method: &str,
    path: &str,
    actor: Uuid,
    body: Option<Value>,
    expected: StatusCode,
) -> Value {
    let (status, cache, body) = call(
        app,
        method,
        &format!("/api/v1/staff{path}"),
        Some(actor),
        Some(ORIGIN),
        body,
    )
    .await;
    assert_eq!(status, expected, "{method} {path}: {body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    if body.is_empty() {
        Value::Null
    } else {
        json(&body)
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_members_appointments_and_history_share_the_existing_directory(pool: PgPool) {
    let app = app(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    let first = dev_seed::SAMPLE_AUTHOR;
    let second = MODERATOR;
    sqlx::query("INSERT INTO principals(id,display_name) VALUES($1,'Thành viên thử')")
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
    seat_fixture(&pool, admin).await;
    let group = staff_resource(
        &app,
        "POST",
        "/moderation/groups",
        admin,
        Some(json!({"name":"Nhóm thử"})),
        StatusCode::CREATED,
    )
    .await;
    let group = group["group_id"].as_str().unwrap();
    let path = format!("/moderation/groups/{group}");
    staff_resource(
        &app,
        "POST",
        &format!("{path}/members"),
        admin,
        Some(json!({"principal_id":first})),
        StatusCode::NO_CONTENT,
    )
    .await;
    let detail = staff_resource(&app, "GET", &path, admin, None, StatusCode::OK).await;
    assert_eq!(detail["members"], json!([first]));
    let groups = staff_resource(
        &app,
        "GET",
        "/moderation/groups",
        admin,
        None,
        StatusCode::OK,
    )
    .await;
    assert!(groups.as_array().unwrap().contains(&detail));
    let legacy = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
    for (id, kind, grantee, cap, origin) in [
        (legacy[0], "principal", first, "works", "admin"),
        (
            legacy[1],
            "principal",
            first,
            "comments",
            "inherited_comment",
        ),
        (
            legacy[2],
            "group",
            Uuid::parse_str(group).unwrap(),
            "comments",
            "admin",
        ),
    ] {
        sqlx::query("INSERT INTO moderation_grants(id,grantee_kind,grantee_id,capability,scope_kind,origin) VALUES($1,$2,$3,$4,'global',$5)")
            .bind(id).bind(kind).bind(grantee).bind(cap).bind(origin).execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO moderation_directory_audit(id,admin_id,change,grant_id,created_at) SELECT gen_random_uuid(),$1,'granted',g,now() FROM unnest($2::uuid[]) g")
        .bind(admin).bind([legacy[0], legacy[2]]).execute(&pool).await.unwrap();
    let role = |subject| format!("/members/{subject}/moderator");
    let expiry = (time::OffsetDateTime::now_utc() + time::Duration::days(1))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let why = json!({"reason":"Bổ nhiệm thử"});
    let appointment = staff_resource(
        &app,
        "POST",
        &role(first),
        admin,
        Some(json!({"reason":"Có hạn","expires_at":expiry})),
        StatusCode::CREATED,
    )
    .await;
    staff_resource(
        &app,
        "POST",
        &role(second),
        admin,
        Some(why.clone()),
        StatusCode::CREATED,
    )
    .await;
    let renewed = staff_resource(
        &app,
        "PATCH",
        &role(first),
        admin,
        Some(why.clone()),
        StatusCode::OK,
    )
    .await;
    assert_eq!(renewed, appointment);
    let page = staff_resource(&app, "GET", "/members", admin, None, StatusCode::OK).await;
    let find = |id: Uuid| {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["principal_id"] == id.to_string())
            .unwrap()
    };
    assert_eq!(find(first)["is_moderator"], true);
    assert_eq!(find(second)["is_moderator"], true);
    assert_eq!(find(admin)["is_moderator"], false);
    let old = staff_resource(
        &app,
        "GET",
        "/moderation/grants",
        admin,
        None,
        StatusCode::OK,
    )
    .await;
    staff_resource(
        &app,
        "DELETE",
        &role(first),
        admin,
        Some(why),
        StatusCode::NO_CONTENT,
    )
    .await;
    let page = staff_resource(&app, "GET", "/members", admin, None, StatusCode::OK).await;
    let row = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["principal_id"] == first.to_string())
        .unwrap();
    assert_eq!(row["is_moderator"], false);
    assert_eq!(row["group_ids"], json!([group]));
    for id in legacy {
        assert!(row["grant_ids"].as_array().unwrap().contains(&json!(id)));
    }
    let history = staff_resource(
        &app,
        "GET",
        "/moderation/grants",
        admin,
        None,
        StatusCode::OK,
    )
    .await;
    for id in legacy {
        let before = old
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == id.to_string())
            .unwrap();
        assert!(history.as_array().unwrap().contains(before));
    }
    let events:Vec<String>=sqlx::query_scalar("SELECT action FROM moderator_appointment_events WHERE grant_id=$1 AND admin_id=$2 ORDER BY recorded_at,id")
        .bind(Uuid::parse_str(appointment["grant_id"].as_str().unwrap()).unwrap()).bind(admin).fetch_all(&pool).await.unwrap();
    assert_eq!(events, ["appointed", "renewed", "revoked"]);

    // Seats, grants, appointments and group membership name the person acted on; a group has none.
    let audit = staff_resource(&app, "GET", "/system/audit", admin, None, StatusCode::OK).await;
    let items = audit["items"].as_array().unwrap();
    let event = |action: &str| items.iter().find(|e| e["action_kind"] == action).unwrap();
    let person = |action: &str| event(action)["target_person"]["principal_id"].clone();
    let grantee = |grant: Uuid| {
        let created = items
            .iter()
            .find(|e| e["action_kind"] == "grant_created" && e["target_id"] == grant.to_string());
        created.unwrap()["target_person"]["principal_id"].clone()
    };
    assert_eq!(grantee(legacy[0]), first.to_string());
    assert_eq!(grantee(legacy[2]), Value::Null);
    // The operator seated this Admin: the source names no actor, so no role is claimed.
    let seated = event("seat_added");
    assert!(seated["actor_id"].is_null() && seated.get("actor").is_none());
    assert!(seated.get("actor_role").is_none());
    assert_eq!(event("moderator_renewed")["actor_role"], "admin");
    assert_eq!(person("seat_added"), admin.to_string());
    assert_eq!(person("moderator_renewed"), first.to_string());
    assert_eq!(person("group_member_added"), first.to_string());
    assert_eq!(person("group_created"), Value::Null);
    let seats = staff_resource(&app, "GET", "/admin-seats", admin, None, StatusCode::OK).await;
    assert_eq!(seats[0]["principal_id"], admin.to_string());

    let page1 = staff_resource(&app, "GET", "/members?limit=1", admin, None, StatusCode::OK).await;
    let cursor = page1["next_cursor"].as_str().unwrap();
    let page2 = staff_resource(
        &app,
        "GET",
        &format!("/members?limit=1&cursor={cursor}"),
        admin,
        None,
        StatusCode::OK,
    )
    .await;
    assert_ne!(
        page1["items"][0]["principal_id"],
        page2["items"][0]["principal_id"]
    );
    staff_resource(
        &app,
        "GET",
        &format!("/members?q=changed&limit=1&cursor={cursor}"),
        admin,
        None,
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    let named = staff_resource(
        &app,
        "GET",
        "/members?q=Th%C3%A0nh%20vi%C3%AAn",
        admin,
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(named["items"].as_array().unwrap().len(), 1);
    assert_eq!(named["items"][0]["principal_id"], second.to_string());
    assert_eq!(named["items"][0]["is_moderator"], true);
    // This principal has no native Identity binding. Keep the wire allowlist exact.
    assert_eq!(named["items"][0]["email_status"], "absent");
    assert!(named["items"][0].get("verified_email").is_none());
    let mut fields: Vec<_> = named["items"][0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort();
    assert_eq!(
        fields,
        [
            "account_kind",
            "admin_seat",
            "appointment_expires_at",
            "appointment_id",
            "display_name",
            "email_status",
            "grant_ids",
            "group_ids",
            "handle",
            "is_moderator",
            "principal_id",
            "standing"
        ]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn simultaneous_staff_seat_revocations_leave_one_seat_and_one_audit(pool: PgPool) {
    let app = app(&pool).await;
    let a = dev_seed::OTHER_PRINCIPAL;
    let b = dev_seed::SAMPLE_AUTHOR;
    seat_fixture(&pool, a).await;
    staff_resource(
        &app,
        "POST",
        "/admin-seats",
        a,
        Some(json!({"principal_id":b,"reason":"Cùng quản trị"})),
        StatusCode::CREATED,
    )
    .await;
    let list = staff_resource(&app, "GET", "/admin-seats", a, None, StatusCode::OK).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    let mut barrier = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE moderation_admin_seats IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await
        .unwrap();
    let removing = |actor: Uuid| {
        let app = app.clone();
        tokio::spawn(async move {
            call(
                &app,
                "DELETE",
                &format!("/api/v1/staff/admin-seats/{actor}"),
                Some(actor),
                Some(ORIGIN),
                Some(json!({"reason":"Thu hồi đồng thời","confirm_last_seat_revocation":true})),
            )
            .await
        })
    };
    let first = removing(a);
    let second = removing(b);
    wait_blocked(&pool, 2).await;
    barrier.commit().await.unwrap();
    let responses = [first.await.unwrap(), second.await.unwrap()];
    assert_eq!(
        responses
            .iter()
            .filter(|r| r.0 == StatusCode::NO_CONTENT)
            .count(),
        1,
        "{responses:?}"
    );
    let refused = responses
        .iter()
        .find(|r| r.0 == StatusCode::FORBIDDEN)
        .unwrap();
    assert_eq!(
        json(&refused.2)["error"]["code"],
        "reauthentication_required"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM moderation_admin_seats")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let changes:Vec<(String,Uuid)>=sqlx::query_as("SELECT operator,principal_id FROM moderation_admin_audit WHERE action='remove' AND reason='Thu hồi đồng thời'")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].0, format!("staff:{}", changes[0].1));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_appointment_waiting_for_revoked_actor_rolls_back(pool: PgPool) {
    let app = app(&pool).await;
    let actor = dev_seed::OTHER_PRINCIPAL;
    let target = dev_seed::SAMPLE_AUTHOR;
    seat_fixture(&pool, actor).await;
    let mut revoking = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut revoking).await;
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id=$1")
        .bind(actor)
        .execute(&mut *revoking)
        .await
        .unwrap();
    let write = tokio::spawn(async move {
        call(
            &app,
            "POST",
            &format!("/api/v1/staff/members/{target}/moderator"),
            Some(actor),
            Some(ORIGIN),
            Some(json!({"reason":"Thử khóa"})),
        )
        .await
    });
    wait_blocked_by(&pool, blocker).await;
    revoking.commit().await.unwrap();
    let (status, _, body) = write.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json(&body)["error"]["code"], "staff_ineligible");
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM moderator_appointment_events WHERE admin_id=$1")
            .bind(actor)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(events, 0);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_seat_write_rolls_back_when_reauth_expires_in_lock_queue(pool: PgPool) {
    let app = app(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    seat_fixture(&pool, admin).await;
    let target = dev_seed::SAMPLE_AUTHOR;
    let mut held = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut held).await;
    sqlx::query("LOCK TABLE moderation_admin_seats IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *held)
        .await
        .unwrap();
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/staff/admin-seats")
        .header(header::ORIGIN, STAFF_ORIGIN)
        .header(header::CONTENT_TYPE, "application/json")
        .header(
            header::COOKIE,
            format!("{STAFF_SESSION_COOKIE}=expiring-staff-{admin}"),
        )
        .body(Body::from(
            json!({"principal_id":target,"reason":"Thử hết cửa sổ xác thực"}).to_string(),
        ))
        .unwrap();
    let write = tokio::spawn(async move { exchange(&app, request).await });
    wait_blocked_by(&pool, blocker).await;
    tokio::time::sleep(std::time::Duration::from_millis(2050)).await;
    held.commit().await.unwrap();
    let response = write.await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["error"]["code"],
        "reauthentication_required"
    );
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM moderation_admin_seats WHERE principal_id=$1),
        (SELECT count(*) FROM moderation_admin_audit WHERE principal_id=$1)",
    )
    .bind(target)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (0, 0));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_self_removal_drains_existing_seat_reader_before_standing_lock(pool: PgPool) {
    let app = app(&pool).await;
    let actor = dev_seed::OTHER_PRINCIPAL;
    seat_fixture(&pool, actor).await;
    seat_fixture(&pool, dev_seed::SAMPLE_AUTHOR).await;
    let mut admitted = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut admitted).await;
    sqlx::query("SELECT principal_id FROM moderation_admin_seats WHERE principal_id=$1 FOR SHARE")
        .bind(actor)
        .fetch_one(&mut *admitted)
        .await
        .unwrap();
    let deleting = tokio::spawn(async move {
        staff_resource(
            &app,
            "DELETE",
            &format!("/admin-seats/{actor}"),
            actor,
            Some(json!({"reason":"Thu hồi sau giao dịch đã nhận"})),
            StatusCode::NO_CONTENT,
        )
        .await
    });
    wait_blocked_by(&pool, blocker).await;
    // The earlier admitted writer can finish taking its normal standing fence.
    sqlx::query("SELECT id FROM principals WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(actor)
        .fetch_one(&mut *admitted)
        .await
        .unwrap();
    admitted.commit().await.unwrap();
    deleting.await.unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn no_path_gives_a_bot_a_moderation_role(owner: PgPool) {
    use vink_app::application::ports::StoreError;
    use vink_app::domain::discussion::moderation::GrantNote;
    use vink_app::domain::principal::PenName;
    use vink_app::persistence::{appoint_moderator, bot};
    let (pool, role) = principal::runtime_pool(&owner).await;
    let app = app(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    let member = dev_seed::SAMPLE_AUTHOR;
    seat_fixture(&pool, admin).await;
    let bot = bot::create(
        &PgStore::new(pool.clone()),
        Uuid::now_v7(),
        &PenName::parse("Bút Đỏ").unwrap(),
    )
    .await
    .unwrap()
    .bound
    .principal;
    let id = bot.as_uuid();
    let group = staff_resource(
        &app,
        "POST",
        "/moderation/groups",
        admin,
        Some(json!({"name":"Nhóm thử"})),
        StatusCode::CREATED,
    )
    .await;
    let group = Uuid::parse_str(group["group_id"].as_str().unwrap()).unwrap();
    let traces = || async {
        sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64)>(
            "SELECT (SELECT count(*) FROM moderation_admin_seats),
                    (SELECT count(*) FROM moderation_grants),
                    (SELECT count(*) FROM moderation_group_members),
                    (SELECT count(*) FROM moderation_admin_audit),
                    (SELECT count(*) FROM moderator_appointment_events),
                    (SELECT count(*) FROM moderation_directory_audit)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = traces().await;

    // An approval can hold the bot while waiting for its Admin (bot ID first).
    // A role change that already holds the Admin must never wait for the bot.
    let mut approving = owner.begin().await.unwrap();
    let pid = backend_pid(&mut approving).await;
    sqlx::query("SELECT id FROM principals WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_one(&mut *approving)
        .await
        .unwrap();
    for (method, path, body, code) in [
        (
            "POST",
            format!("/members/{id}/moderator"),
            Some(json!({"reason":"Bổ nhiệm thử"})),
            "bot_role_forbidden",
        ),
        (
            "POST",
            "/admin-seats".to_owned(),
            Some(json!({"principal_id":id,"reason":"Cấp ghế thử"})),
            "bot_role_forbidden",
        ),
        (
            "POST",
            format!("/moderation/groups/{group}/members"),
            Some(json!({"principal_id":id})),
            "bot_role_forbidden",
        ),
        (
            "DELETE",
            format!("/moderation/groups/{group}/members/{id}"),
            None,
            "membership_unchanged",
        ),
    ] {
        let refused = tokio::select! {
            response = staff_resource(&app, method, &path, admin, body, StatusCode::CONFLICT) => response,
            () = wait_blocked_by(&owner, pid) => panic!("{path} waited for the bot while holding the Admin"),
        };
        assert_eq!(refused["error"]["code"], code, "{path}");
    }
    approving.rollback().await.unwrap();
    // The legacy grant endpoint rejects all direct capability grants in V1.
    let refused = staff_resource(
        &app,
        "POST",
        "/moderation/grants",
        admin,
        Some(json!({"grantee_kind":"principal","grantee_id":id,"capability":"works","scope_kind":"global"})),
        StatusCode::UNPROCESSABLE_ENTITY,
    ).await;
    assert_eq!(
        refused["error"]["message"],
        "moderator_appointment_required"
    );

    // Missing targets retain each endpoint's existing error, never a bot conflict.
    let missing = Uuid::now_v7();
    for (path, body, status, code) in [
        (
            format!("/members/{missing}/moderator"),
            json!({"reason":"Bổ nhiệm thử"}),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            "/admin-seats".to_owned(),
            json!({"principal_id":missing,"reason":"Cấp ghế thử"}),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            format!("/moderation/groups/{group}/members"),
            json!({"principal_id":missing}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
    ] {
        let error = staff_resource(&app, "POST", &path, admin, Some(body), status).await;
        assert_eq!(error["error"]["code"], code, "{path}");
        if status == StatusCode::UNPROCESSABLE_ENTITY {
            assert_eq!(error["error"]["message"], "unknown_principal");
        }
    }
    // Operator commands.
    let note = GrantNote::parse("Bổ nhiệm thử").unwrap();
    let missing = PrincipalId::from_uuid(missing);
    assert_eq!(
        appoint_moderator(&pool, missing, &note, None).await,
        Err(StoreError::UnknownPrincipal)
    );
    assert_eq!(
        moderation::add_admin_seat(&mut pool.acquire().await.unwrap(), "fixture", missing, None)
            .await,
        Err(StoreError::UnknownPrincipal)
    );
    assert_eq!(
        appoint_moderator(&pool, bot, &note, None).await,
        Err(StoreError::BotRoleForbidden)
    );
    assert_eq!(
        moderation::add_admin_seat(&mut pool.acquire().await.unwrap(), "fixture", bot, None).await,
        Err(StoreError::BotRoleForbidden)
    );
    assert_eq!(traces().await, before);

    // Direct SQL, by insertion and by moving an existing row of a member.
    sqlx::query(
        "INSERT INTO moderation_group_members (group_id, principal_id, added_by) VALUES ($1, $2, $3)",
    )
    .bind(group)
    .bind(member)
    .bind(admin)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO moderation_grants (id, grantee_kind, grantee_id, capability, scope_kind, origin)
         VALUES (gen_random_uuid(), 'principal', $1, 'works', 'global', 'admin'),
                (gen_random_uuid(), 'group', $2, 'comments', 'global', 'admin')",
    )
    .bind(member)
    .bind(group)
    .execute(&pool)
    .await
    .unwrap();
    let before = traces().await;
    for (statement, constraint) in [
        (
            "INSERT INTO moderation_admin_seats (principal_id) VALUES ($1)",
            "moderation_admin_seats_member_fkey",
        ),
        (
            "UPDATE moderation_admin_seats SET principal_id = $1",
            "moderation_admin_seats_member_fkey",
        ),
        (
            "INSERT INTO moderation_group_members (group_id, principal_id, added_by)
             SELECT id, $1, created_by FROM moderation_groups",
            "moderation_group_members_member_fkey",
        ),
        (
            "UPDATE moderation_group_members SET principal_id = $1",
            "moderation_group_members_member_fkey",
        ),
        (
            "INSERT INTO moderation_grants (id, grantee_kind, grantee_id, capability, scope_kind, origin)
             VALUES (gen_random_uuid(), 'principal', $1, 'moderator', 'global', 'admin')",
            "moderation_grants_member_fkey",
        ),
        (
            "INSERT INTO moderation_grants (id, grantee_kind, grantee_id, capability, scope_kind, origin)
             VALUES (gen_random_uuid(), 'principal', $1, 'comments', 'global', 'admin')",
            "moderation_grants_member_fkey",
        ),
        (
            "UPDATE moderation_grants SET grantee_id = $1 WHERE grantee_kind = 'principal'",
            "moderation_grants_member_fkey",
        ),
        (
            "UPDATE moderation_grants SET grantee_kind = 'principal', grantee_id = $1
              WHERE grantee_kind = 'group'",
            "moderation_grants_member_fkey",
        ),
    ] {
        let Err(sqlx::Error::Database(error)) =
            sqlx::query(statement).bind(id).execute(&pool).await
        else {
            panic!("accepted: {statement}");
        };
        assert_eq!(error.constraint(), Some(constraint), "{statement}");
    }
    assert_eq!(traces().await, before);
    // A member still receives every role.
    appoint_moderator(&pool, PrincipalId::from_uuid(member), &note, None)
        .await
        .unwrap();
    seat_fixture(&pool, member).await;
    // The existing immutable-appointment trigger rejects this before the composite FK.
    let moved = sqlx::query(
        "UPDATE moderation_grants SET grantee_id = $1 WHERE appointment_principal_id = $2",
    )
    .bind(id)
    .bind(member)
    .execute(&pool)
    .await;
    assert!(matches!(moved, Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23514")));
    principal::drop_runtime(&owner, pool, role).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn group_membership_reports_a_disappearing_principal_as_missing(pool: PgPool) {
    let app = app(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    seat_fixture(&pool, admin).await;
    let group = staff_resource(
        &app,
        "POST",
        "/moderation/groups",
        admin,
        Some(json!({"name":"Nhóm thử"})),
        StatusCode::CREATED,
    )
    .await;
    let path = format!(
        "/moderation/groups/{}/members",
        group["group_id"].as_str().unwrap()
    );
    let target = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Tạm')")
        .bind(target)
        .execute(&pool)
        .await
        .unwrap();
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM principals WHERE id = $1")
        .bind(target)
        .execute(&mut *deleting)
        .await
        .unwrap();
    let adding = tokio::spawn(async move {
        staff_resource(
            &app,
            "POST",
            &path,
            admin,
            Some(json!({"principal_id":target})),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await
    });
    wait_blocked(&pool, 1).await;
    deleting.commit().await.unwrap();
    let refused = adding.await.unwrap();
    assert_eq!(refused["error"]["code"], "validation_failed");
    assert_eq!(refused["error"]["message"], "unknown_principal");
}
