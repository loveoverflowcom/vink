//! Subject → principal bindings and suspensions on real PostgreSQL (D-05/S-03 spike). Identity is
//! not involved here: these tests check the App-owned half — exactly one principal per subject,
//! no implicit linking, immutable bindings, suspension standing and isolation between accounts.

use vink_app::application::ports::{PrincipalStore, StoreError};
use vink_app::application::profile::ProfileError;
use vink_app::domain::principal::{PenName, PrincipalKind, Standing, SubjectKey, SuspensionReason};
use vink_app::persistence::bot::{self, BotEdit, BotError};
use vink_app::persistence::{
    SuspensionOutcome, active_suspensions, reinstate_principal, suspend_principal,
};

use super::*;

fn subject(authority: &str, id: &str) -> SubjectKey {
    SubjectKey::new(authority, id).unwrap()
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_first_requests_provision_exactly_one_principal_without_orphans(pool: PgPool) {
    let vink = Arc::new(Vink::new(PgStore::new(pool.clone())));
    let key = subject("vink-identity", "018f3c2e-0000-7000-8000-00000000a001");
    let before = count(&pool, "SELECT count(*) FROM principals").await;
    let tasks = (0..12)
        .map(|i| {
            let (vink, key) = (vink.clone(), key.clone());
            tokio::spawn(async move {
                vink.provision_principal(&key, &format!("Người viết {i}"))
                    .await
                    .unwrap()
            })
        })
        .collect::<Vec<_>>();
    let mut principals = Vec::new();
    let mut created = 0;
    for task in tasks {
        let provisioned = task.await.unwrap();
        created += usize::from(provisioned.created);
        assert_eq!(provisioned.bound.standing, Standing::Active);
        principals.push(provisioned.bound.principal);
    }
    principals.dedup();
    assert_eq!(principals.len(), 1, "{principals:?}");
    assert_eq!(created, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM author_profiles").await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM author_handle_names").await,
        1
    );
    // Losers rolled back their candidate principal: no orphan rows.
    assert_eq!(
        count(&pool, "SELECT count(*) FROM principals").await,
        before + 1
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM principal_bindings").await,
        1
    );
    // A retry after a lost answer returns the same principal and keeps the first pen name.
    let again = vink.provision_principal(&key, "Tên khác").await.unwrap();
    assert!(!again.created);
    assert_eq!(again.bound.principal, principals[0]);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn distinct_subjects_never_share_a_principal(pool: PgPool) {
    let vink = Vink::new(PgStore::new(pool.clone()));
    // Same pen name, same subject id under two authorities, two ids under one authority: three
    // principals. The App never sees an email, so it cannot link by one.
    let mut principals = Vec::new();
    for key in [
        subject("vink-identity", "a"),
        subject("vink-identity", "b"),
        subject("oidc:https://issuer.example", "a"),
    ] {
        principals.push(
            vink.provision_principal(&key, "Trùng Tên")
                .await
                .unwrap()
                .bound
                .principal,
        );
    }
    principals.sort();
    principals.dedup();
    assert_eq!(principals.len(), 3);
    assert_eq!(
        vink.principal_for_subject(&subject("vink-identity", "c"))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn bindings_cannot_move_be_deleted_or_attach_a_second_subject(pool: PgPool) {
    let vink = Vink::new(PgStore::new(pool.clone()));
    let mine = vink
        .provision_principal(&subject("vink-identity", "mine"), "Của tôi")
        .await
        .unwrap()
        .bound
        .principal;
    let theirs = vink
        .provision_principal(&subject("vink-identity", "theirs"), "Của họ")
        .await
        .unwrap()
        .bound
        .principal;
    for statement in [
        "UPDATE principal_bindings SET principal_id = $1 WHERE subject_id = 'mine'",
        "DELETE FROM principal_bindings WHERE principal_id = $1",
    ] {
        let target = if statement.starts_with("UPDATE") {
            theirs
        } else {
            mine
        };
        assert!(
            sqlx::query(statement)
                .bind(target.as_uuid())
                .execute(&pool)
                .await
                .is_err(),
            "{statement}"
        );
    }
    // A second subject for an existing principal is refused by the schema (no implicit linking).
    let linked = sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id) VALUES ('x', 'y', $1)",
    )
    .bind(mine.as_uuid())
    .execute(&pool)
    .await;
    assert!(linked.is_err());
    // A provisioning that fails part-way leaves nothing: a candidate id that collides with an
    // existing principal must not bind the new subject to that principal.
    let store = PgStore::new(pool.clone());
    let failed = store
        .provision_principal(
            &subject("vink-identity", "hijack"),
            mine,
            &PenName::parse("Chiếm quyền").unwrap(),
        )
        .await;
    assert!(
        matches!(failed, Err(StoreError::Integrity(_))),
        "{failed:?}"
    );
    assert_eq!(
        store
            .principal_for_subject(&subject("vink-identity", "hijack"))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_pen_name_change_keeps_the_principal_its_binding_and_its_drafts(pool: PgPool) {
    let vink = Vink::new(PgStore::new(pool.clone()));
    let key = subject("vink-identity", "doi-ten");
    let principal = vink
        .provision_principal(&key, "Bút Danh Cũ")
        .await
        .unwrap()
        .bound
        .principal;
    let draft = crate::create_test_draft(&vink, Some(principal))
        .await
        .unwrap();
    // No rename command exists yet; the row is changed directly as a labelled fixture.
    sqlx::query("UPDATE principals SET display_name = 'Bút Danh Mới' WHERE id = $1")
        .bind(principal.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let bound = vink.principal_for_subject(&key).await.unwrap().unwrap();
    assert_eq!(bound.principal, principal);
    let drafts = vink.list_drafts(Some(principal)).await.unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].work_id, draft.work_id);
    // Another account's principal cannot see or write it.
    let other = vink
        .provision_principal(&subject("vink-identity", "nguoi-khac"), "Người Khác")
        .await
        .unwrap()
        .bound
        .principal;
    assert_eq!(
        vink.load_draft(Some(other), draft.work_id).await,
        Err(DraftError::NotFound)
    );
    assert!(vink.list_drafts(Some(other)).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn suspension_closes_the_principal_until_lifted_and_keeps_history(pool: PgPool) {
    let vink = Vink::new(PgStore::new(pool.clone()));
    let key = subject("vink-identity", "bi-dinh-chi");
    let principal = vink
        .provision_principal(&key, "Bị Đình Chỉ")
        .await
        .unwrap()
        .bound
        .principal;
    let reason = SuspensionReason::parse("Spam lặp lại (báo cáo #12)").unwrap();
    let SuspensionOutcome::Suspended(first) =
        suspend_principal(&pool, principal, &reason).await.unwrap()
    else {
        panic!("not suspended");
    };
    assert_eq!(
        suspend_principal(&pool, principal, &reason).await.unwrap(),
        SuspensionOutcome::AlreadySuspended(first)
    );
    assert_eq!(
        vink.principal_for_subject(&key)
            .await
            .unwrap()
            .unwrap()
            .standing,
        Standing::Suspended
    );
    // Provisioning again (a retry) cannot hand back an active principal.
    let again = vink.provision_principal(&key, "Tên mới").await.unwrap();
    assert_eq!(again.bound.standing, Standing::Suspended);
    let listed = active_suspensions(&pool).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].reason, "Spam lặp lại (báo cáo #12)");

    assert_eq!(
        reinstate_principal(&pool, principal).await.unwrap(),
        Some(first)
    );
    assert_eq!(reinstate_principal(&pool, principal).await.unwrap(), None);
    assert_eq!(
        vink.principal_for_subject(&key)
            .await
            .unwrap()
            .unwrap()
            .standing,
        Standing::Active
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM principal_suspensions WHERE lifted_at IS NOT NULL"
        )
        .await,
        1
    );
    assert_eq!(
        suspend_principal(&pool, PrincipalId::from_uuid(Uuid::now_v7()), &reason).await,
        Err(StoreError::UnknownPrincipal)
    );
}

// Exercise the same DML privileges as the App runtime (services/postgres/provision/owner.sql).
pub(super) async fn runtime_pool(owner: &PgPool) -> (PgPool, String) {
    let role = format!("principal_1278_{}", Uuid::now_v7().simple());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE ROLE {role} NOLOGIN;
         GRANT USAGE ON SCHEMA public TO {role};
         GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {role};
         GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO {role};
         REVOKE INSERT, UPDATE, DELETE ON _sqlx_migrations FROM {role};"
    )))
    .execute(owner)
    .await
    .unwrap();
    let selected = role.clone();
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .after_connect(move |conn, _| {
            let sql = format!("SET ROLE {selected}");
            Box::pin(async move {
                sqlx::query(sqlx::AssertSqlSafe(sql)).execute(conn).await?;
                Ok(())
            })
        })
        .connect_with(owner.connect_options().as_ref().clone())
        .await
        .unwrap();
    (pool, role)
}

pub(super) async fn drop_runtime(owner: &PgPool, pool: PgPool, role: String) {
    pool.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP OWNED BY {role}; DROP ROLE {role};"
    )))
    .execute(owner)
    .await
    .unwrap();
}

/// The constraint that refused a statement.
fn refused_by<T: std::fmt::Debug>(result: Result<T, sqlx::Error>) -> String {
    match result {
        Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or_default().to_owned(),
        other => panic!("not refused by PostgreSQL: {other:?}"),
    }
}

async fn new_bot(pool: &PgPool, subject: Uuid, name: &str) -> PrincipalId {
    let created = bot::create(
        &PgStore::new(pool.clone()),
        subject,
        &PenName::parse(name).unwrap(),
    )
    .await
    .unwrap();
    assert!(created.created);
    created.bound.principal
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn principal_kind_is_fixed_and_matches_its_binding_in_direct_sql(owner: PgPool) {
    let (pool, role) = runtime_pool(&owner).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let member = vink
        .provision_principal(&subject("vink-identity", "thanh-vien"), "Thành viên")
        .await
        .unwrap()
        .bound
        .principal;
    let bot = new_bot(&pool, Uuid::now_v7(), "Bút Đỏ").await;
    for (principal, kind) in [(member, "bot"), (bot, "member")] {
        let changed = sqlx::query("UPDATE principals SET kind = $2 WHERE id = $1")
            .bind(principal.as_uuid())
            .bind(kind)
            .execute(&pool)
            .await;
        assert_eq!(refused_by(changed), "principals_kind_immutable");
    }

    // An older App names no kind: the row is a member, so only a member binding fits it.
    let bind = |principal: Uuid, authority: &'static str| {
        sqlx::query(
            "INSERT INTO principal_bindings (authority, subject_id, principal_id)
             VALUES ($1, $2, $3)",
        )
        .bind(authority)
        .bind(Uuid::now_v7().to_string())
        .bind(principal)
        .execute(&pool)
    };
    let unbound = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Bản App cũ')")
        .bind(unbound)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        refused_by(bind(unbound, "vink-automation").await),
        "principal_bindings_kind_fkey"
    );
    bind(unbound, "vink-identity").await.unwrap();
    // Binding first cannot pre-claim a missing principal, even in a transaction.
    let mut tx = pool.begin().await.unwrap();
    let missing = sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('vink-automation', 'premature', gen_random_uuid())",
    )
    .execute(&mut *tx)
    .await;
    assert!(matches!(missing, Err(sqlx::Error::Database(e)) if e.is_foreign_key_violation()));
    tx.rollback().await.unwrap();

    // A bot row with a member binding, with no binding, and with an unknown kind.
    let insert = |kind: &'static str| {
        sqlx::query("INSERT INTO principals (id, display_name, kind) VALUES ($1, 'Bot', $2)")
            .bind(Uuid::from_u128(0x1278))
            .bind(kind)
    };
    let mut tx = pool.begin().await.unwrap();
    insert("bot").execute(&mut *tx).await.unwrap();
    let wrong = sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('vink-identity', 'bot-gia', $1)",
    )
    .bind(Uuid::from_u128(0x1278))
    .execute(&mut *tx)
    .await;
    assert_eq!(refused_by(wrong), "principal_bindings_kind_fkey");
    drop(tx);
    let mut tx = pool.begin().await.unwrap();
    insert("bot").execute(&mut *tx).await.unwrap();
    assert_eq!(refused_by(tx.commit().await), "principals_bot_binding");
    assert_eq!(
        refused_by(insert("robot").execute(&pool).await),
        "principals_kind_check"
    );

    // The original UUID gets a valid member binding. The moved bot still needs its own.
    let mut tx = pool.begin().await.unwrap();
    insert("bot").execute(&mut *tx).await.unwrap();
    sqlx::query("UPDATE principals SET id = gen_random_uuid() WHERE id = $1")
        .bind(Uuid::from_u128(0x1278))
        .execute(&mut *tx)
        .await
        .unwrap();
    insert("member").execute(&mut *tx).await.unwrap();
    sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('vink-identity', 'replacement', $1)",
    )
    .bind(Uuid::from_u128(0x1278))
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(refused_by(tx.commit().await), "principals_bot_binding");

    // The member entrance cannot make a bot out of an automation subject either.
    let before = count(&pool, "SELECT count(*) FROM principals").await;
    assert!(
        vink.provision_principal(&SubjectKey::automation(Uuid::now_v7()), "Đi nhầm cửa")
            .await
            .is_err()
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM principals").await,
        before
    );
    drop_runtime(&owner, pool, role).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_unknown_stored_principal_kind_is_an_integrity_error(pool: PgPool) {
    let id = Uuid::now_v7();
    sqlx::raw_sql("ALTER TABLE principals DROP CONSTRAINT principals_kind_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO principals (id, display_name, kind) VALUES ($1, 'Hỏng', 'robot')")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let kind = bot::principal_kind(&pool, PrincipalId::from_uuid(id)).await;
    assert!(matches!(kind, Err(StoreError::Integrity(_))), "{kind:?}");
    assert_eq!(
        bot::principal_kind(&pool, PrincipalId::from_uuid(Uuid::now_v7())).await,
        Err(StoreError::UnknownPrincipal)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_bot_commands_create_one_principal_with_profile_and_handle(pool: PgPool) {
    let automation = Uuid::now_v7();
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE principal_bindings IN SHARE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let tasks = (0..2)
        .map(|i| {
            let store = PgStore::new(pool.clone());
            tokio::spawn(async move {
                let name = PenName::parse(&format!("Bút Đỏ {i}")).unwrap();
                bot::create(&store, automation, &name).await.unwrap()
            })
        })
        .collect::<Vec<_>>();
    // Both candidates have inserted a principal and are waiting to write their binding.
    wait_blocked(&pool, 2).await;
    gate.commit().await.unwrap();
    let mut created = 0;
    let mut principals = Vec::new();
    for task in tasks {
        let bot = task.await.unwrap();
        created += usize::from(bot.created);
        principals.push(bot.bound.principal);
    }
    principals.dedup();
    assert_eq!((created, principals.len()), (1, 1));
    let listed = bot::list(&pool).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].principal, principals[0]);
    assert_eq!(listed[0].subject, automation.to_string());
    assert_eq!(listed[0].avatar_id, None);
    assert!(listed[0].handle.is_some());
    assert_eq!(
        count(&pool, "SELECT count(*) FROM principals WHERE kind = 'bot'").await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM author_handle_names").await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM author_profiles").await,
        1
    );
    let again = bot::create(
        &PgStore::new(pool.clone()),
        automation,
        &PenName::parse("Tên khác").unwrap(),
    )
    .await
    .unwrap();
    assert!(!again.created);
    assert_eq!(again.bound.principal, principals[0]);
    assert_eq!(bot::list(&pool).await.unwrap(), listed);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_bot_principal_is_suspended_and_reinstated_like_a_member(pool: PgPool) {
    let store = PgStore::new(pool.clone());
    let automation = Uuid::now_v7();
    let bot = new_bot(&pool, automation, "Bút Đỏ").await;
    let reason = SuspensionReason::parse("Đăng sai nguồn").unwrap();
    assert!(matches!(
        suspend_principal(&pool, bot, &reason).await.unwrap(),
        SuspensionOutcome::Suspended(_)
    ));
    let standing = || async {
        store
            .principal_for_subject(&SubjectKey::automation(automation))
            .await
            .unwrap()
            .unwrap()
            .standing
    };
    assert_eq!(standing().await, Standing::Suspended);
    assert_eq!(
        bot::list(&pool).await.unwrap()[0].standing,
        Standing::Suspended
    );
    assert!(matches!(
        bot::edit(&store, bot, BotEdit::Bio(None)).await,
        Err(BotError::Profile(ProfileError::Store(
            StoreError::PrincipalSuspended
        )))
    ));
    assert!(reinstate_principal(&pool, bot).await.unwrap().is_some());
    assert_eq!(standing().await, Standing::Active);
}

#[sqlx::test(migrations = false)]
async fn the_principal_kind_migration_reads_existing_rows_as_members(pool: PgPool) {
    use vink_app::persistence::{MIGRATOR, migrate};
    let prior = sqlx::migrate::Migrator::with_migrations(
        MIGRATOR
            .iter()
            .filter(|m| m.version < PRINCIPAL_KIND_MIGRATION)
            .cloned()
            .collect(),
    );
    prior.run(&pool).await.unwrap();
    let member = Uuid::now_v7();
    let group = Uuid::now_v7();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO principals (id, display_name) VALUES ('{member}', 'Có từ trước');
         INSERT INTO principal_bindings (authority, subject_id, principal_id)
             VALUES ('vink-identity', 'co-tu-truoc', '{member}');
         INSERT INTO moderation_admin_seats (principal_id) VALUES ('{member}');
         INSERT INTO moderation_groups (id, name, created_by) VALUES ('{group}', 'Nhóm cũ', '{member}');
         INSERT INTO moderation_group_members (group_id, principal_id, added_by)
             VALUES ('{group}', '{member}', '{member}');
         INSERT INTO moderation_grants (id, grantee_kind, grantee_id, capability, scope_kind, origin)
             VALUES (gen_random_uuid(), 'principal', '{member}', 'moderator', 'global', 'admin'),
                    (gen_random_uuid(), 'principal', '{member}', 'works', 'global', 'admin'),
                    (gen_random_uuid(), 'group', '{group}', 'comments', 'global', 'admin');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied.first(),
        Some(&PRINCIPAL_KIND_MIGRATION)
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM principals WHERE kind <> 'member'"
        )
        .await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM moderation_grants").await,
        3
    );
    assert_eq!(
        bot::principal_kind(&pool, PrincipalId::from_uuid(member)).await,
        Ok(PrincipalKind::Member)
    );
}

#[sqlx::test(migrations = false)]
async fn principal_kind_rollback_refuses_to_turn_a_bot_into_a_member(pool: PgPool) {
    const DOWN: &str =
        include_str!("../../migrations-rollback/20270110000000_principal_kind.down.sql");
    let migrator = sqlx::migrate::Migrator::with_migrations(
        vink_app::persistence::MIGRATOR
            .iter()
            .filter(|m| m.version <= PRINCIPAL_KIND_MIGRATION)
            .cloned()
            .collect(),
    );
    migrator.run(&pool).await.unwrap();
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    migrator.run(&pool).await.unwrap();
    let bot = new_bot(&pool, Uuid::now_v7(), "Bút Đỏ").await;
    let mut conn = pool.acquire().await.unwrap();
    let error = sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().message(),
        "rollback would turn bot accounts into members"
    );
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    assert_eq!(
        bot::principal_kind(&pool, bot).await,
        Ok(PrincipalKind::Bot)
    );
    let applied: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM _sqlx_migrations WHERE version = $1 AND success)",
    )
    .bind(PRINCIPAL_KIND_MIGRATION)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(applied);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn moderator_appointment_cannot_race_bot_creation(pool: PgPool) {
    use vink_app::domain::discussion::moderation::GrantNote;
    use vink_app::persistence::appoint_moderator;
    let bot = PrincipalId::from_uuid(Uuid::now_v7());
    let note = GrantNote::parse("Bổ nhiệm thử").unwrap();
    let mut creating = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO principals (id, display_name, kind) VALUES ($1, 'Bút Đỏ', 'bot')")
        .bind(bot.as_uuid())
        .execute(&mut *creating)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id)
         VALUES ($1, 'vink-automation', $2)",
    )
    .bind(bot.as_uuid())
    .bind(Uuid::now_v7().to_string())
    .execute(&mut *creating)
    .await
    .unwrap();
    assert_eq!(
        appoint_moderator(&pool, bot, &note, None).await,
        Err(StoreError::UnknownPrincipal)
    );
    creating.commit().await.unwrap();
    assert_eq!(
        appoint_moderator(&pool, bot, &note, None).await,
        Err(StoreError::BotRoleForbidden)
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM moderation_grants").await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM moderator_appointment_events").await,
        0
    );
}
