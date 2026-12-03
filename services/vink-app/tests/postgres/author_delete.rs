//! Real App router and isolated PostgreSQL fixtures for the terminal work fence.
use super::*;
use vink_app::domain::moderation::EvaluationRefusal;
use vink_app::identity::client::AccountDeletion;
use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job, scripted_outcome};

const AUTHOR: Uuid = dev_seed::SAMPLE_AUTHOR;
const READER: Uuid = dev_seed::OTHER_PRINCIPAL;
const WORK: Uuid = dev_seed::SAMPLE_WORK;
const REVISION: Uuid = dev_seed::SAMPLE_REVISION;

fn work_path(suffix: &str) -> String {
    format!("/api/v1/works/{WORK}/{suffix}")
}

async fn delete(
    app: &Router,
    actor: Option<Uuid>,
    key: &str,
    expected: i64,
) -> (StatusCode, Value) {
    let (status, cache, body) = call(
        app,
        "POST",
        &work_path("delete"),
        actor,
        Some(ORIGIN),
        Some(json!({"command_key":key,"expected_generation":expected})),
    )
    .await;
    assert_eq!(cache.as_deref(), Some("no-store"));
    (status, json(&body))
}

async fn claim_public_review(app: &Router, pool: &PgPool) -> String {
    work_moderation::seat_admin(pool, READER).await;
    let (status, _, body) = call(
        app,
        "POST",
        &format!("/api/v1/staff/moderation/works/{WORK}/revisions/{REVISION}/cases"),
        Some(READER),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case = json(&body)["case_id"].as_str().unwrap().to_owned();
    let prefix = format!("/api/v1/staff/moderation/works/cases/{case}");
    let (status, _, body) = call(
        app,
        "POST",
        &format!("{prefix}/claim"),
        Some(READER),
        Some(ORIGIN),
        Some(json!({"expected_version":1})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    prefix
}

pub(super) async fn withdraw(app: &Router, pool: &PgPool) -> String {
    let prefix = claim_public_review(app, pool).await;
    let (status, _, body) = call(
        app,
        "POST",
        &format!("{prefix}/conclude"),
        Some(READER),
        Some(ORIGIN),
        Some(
            json!({"expected_version":2,"verdict":"rejected","reason":"Fixture từ chối xuất bản"}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    prefix
}

async fn bind_account(pool: &PgPool) -> AccountDeletion {
    let account = AccountDeletion {
        account_id: Uuid::new_v4(),
        operation_id: Uuid::new_v4(),
        accepted_at: time::OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .unwrap(),
    };
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id)
                 VALUES ($1, 'vink-identity', $2)",
    )
    .bind(AUTHOR)
    .bind(account.account_id.to_string())
    .execute(pool)
    .await
    .unwrap();
    account
}

async fn retire(pool: &PgPool) {
    let account = bind_account(pool).await;
    PgStore::new(pool.clone())
        .apply_account_deletion(account)
        .await
        .unwrap();
}

async fn assert_hidden_terminal(pool: &PgPool) {
    let terminal: (String, String) = sqlx::query_as(
        "SELECT lifecycle, deletion_provenance FROM work_publications WHERE work_id = $1",
    )
    .bind(WORK)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(terminal, ("author_deleted".into(), "hidden".into()));
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT document IS NOT NULL FROM revisions WHERE id = $1")
            .bind(REVISION)
            .fetch_one(pool)
            .await
            .unwrap()
    );
}

async fn assert_reader_withdrawn(app: &Router) {
    let (status, _, body) = call(app, "GET", &work_path("reader"), None, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["status"], "review_withdrawn");
}

async fn assert_no_reader(app: &Router) {
    let (status, _, body) = call(app, "GET", &work_path("reader"), Some(READER), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_legacy_removed_reader_stays_closed_for_every_role(pool: PgPool) {
    let app = app(&pool).await;
    let admin = Uuid::new_v4();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Quản trị fixture')")
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    work_moderation::seat_admin(&pool, admin).await;

    let projection = work_path("publication");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&projection)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let old_etag = response.headers()[header::ETAG].clone();
    assert_eq!(
        saved_works::change(&app, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );

    // Model a persisted legacy terminal row, with the manuscript and Saved membership
    // still in the database. These writes are fixture setup for otherwise unreachable state.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id=$1")
        .bind(WORK)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE work_publications SET lifecycle='removed', audience='private',
         intent_revision_id=NULL, intent_generation=NULL, pointer_revision_id=NULL,
         pointer_intent_generation=NULL WHERE work_id=$1",
    )
    .bind(WORK)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    for actor in [None, Some(AUTHOR), Some(READER), Some(admin)] {
        let (status, cache, body) =
            call(&app, "GET", &work_path("reader"), actor, None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        assert_eq!(json(&body)["error"]["code"], "not_found");

        let mut req = Request::builder()
            .uri(&projection)
            .header(header::IF_NONE_MATCH, &old_etag);
        if let Some(actor) = actor {
            req = req.header("x-test-principal", actor.to_string());
        }
        let response = app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "old ETag must never give 304"
        );
        assert!(response.headers().get(header::ETAG).is_none());
    }
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([])
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_reader_stays_404_after_withdrawal(pool: PgPool) {
    let app = app(&pool).await;
    let old_case = withdraw(&app, &pool).await;
    assert_reader_withdrawn(&app).await;
    assert_eq!(
        call(&app, "GET", &old_case, Some(READER), None, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        delete(&app, Some(AUTHOR), "delete-withdrawn", 2).await.0,
        StatusCode::OK
    );
    assert_hidden_terminal(&pool).await;
    assert_no_reader(&app).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn account_delete_reader_stays_404_after_withdrawal(pool: PgPool) {
    let app = app(&pool).await;
    withdraw(&app, &pool).await;
    assert_reader_withdrawn(&app).await;
    retire(&pool).await;
    assert_hidden_terminal(&pool).await;
    assert_no_reader(&app).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_never_restores_another_readers_saved_row_after_withdrawal(pool: PgPool) {
    let app = app(&pool).await;
    assert_eq!(
        saved_works::change(&app, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"][0]["kind"],
        "readable"
    );
    withdraw(&app, &pool).await;
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([])
    );
    assert_eq!(
        delete(&app, Some(AUTHOR), "delete-saved", 2).await.0,
        StatusCode::OK
    );
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([])
    );
    assert_hidden_terminal(&pool).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn account_delete_never_restores_another_readers_saved_row_after_withdrawal(pool: PgPool) {
    let app = app(&pool).await;
    assert_eq!(
        saved_works::change(&app, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    withdraw(&app, &pool).await;
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([])
    );
    retire(&pool).await;
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([])
    );
    assert_hidden_terminal(&pool).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_rechecks_ownership_and_rolls_back_every_effect_with_the_receipt(
    pool: PgPool,
) {
    let app = app(&pool).await;
    let discovery = "/api/v1/works?q=mau&limit=24";
    let (status, _, body) = call(&app, "GET", discovery, None, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(&WORK.to_string()), "{body}");
    work_moderation::seat_admin(&pool, READER).await;
    assert_eq!(
        delete(&app, None, "delete-guest", 2).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        delete(&app, Some(READER), "delete-admin", 2).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        delete(&app, Some(AUTHOR), "delete-stale", 1).await.0,
        StatusCode::CONFLICT
    );

    assert_eq!(
        saved_works::change(&app, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    sqlx::query("INSERT INTO work_view_totals (work_id, views, updated_at) VALUES ($1, 3, now())")
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE FUNCTION fail_delete_receipt() RETURNS trigger LANGUAGE plpgsql AS
         $$BEGIN RAISE EXCEPTION 'injected delete receipt failure'; END;$$;
         CREATE TRIGGER fail_delete_receipt BEFORE INSERT ON work_publication_command_receipts
             FOR EACH ROW WHEN (NEW.operation = 'delete') EXECUTE FUNCTION fail_delete_receipt();",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        delete(&app, Some(AUTHOR), "delete-retry", 2).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        call(&app, "GET", &work_path("publication"), None, None, None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT views FROM work_view_totals WHERE work_id = $1")
            .bind(WORK)
            .fetch_one(&pool)
            .await
            .unwrap(),
        3
    );
    sqlx::raw_sql("DROP TRIGGER fail_delete_receipt ON work_publication_command_receipts; DROP FUNCTION fail_delete_receipt();")
        .execute(&pool).await.unwrap();

    let (a, b) = tokio::join!(
        delete(&app, Some(AUTHOR), "delete-retry", 2),
        delete(&app, Some(AUTHOR), "delete-retry", 2),
    );
    assert_eq!(a.0, StatusCode::OK, "{a:?}");
    assert_eq!(b.0, StatusCode::OK, "{b:?}");
    assert_eq!(a.1["outcome"], "deleted");
    assert_eq!(a.1["generation"], 3);
    assert_ne!(a.1["replayed"], b.1["replayed"]);
    assert_eq!(
        delete(&app, Some(AUTHOR), "delete-retry", 3).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (status, _, body) = call(&app, "GET", &work_path("reader"), None, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        json(&body),
        json!({"status":"author_deleted","work_id":WORK})
    );
    let (status, _, search) = call(&app, "GET", discovery, None, None, None).await;
    assert_eq!(status, StatusCode::OK, "{search}");
    assert!(!search.contains(&WORK.to_string()), "{search}");
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([{"kind":"author_deleted","work_id":WORK,"generation":2}])
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/drafts/{WORK}"),
            Some(AUTHOR),
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &work_path("publication/state"),
            Some(AUTHOR),
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "GET", &work_path("publication"), None, None, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let totals: i64 =
        sqlx::query_scalar("SELECT count(*) FROM work_view_totals WHERE work_id = $1")
            .bind(WORK)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(totals, 0);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_fences_a_leased_evaluator_and_owner_resubmission(pool: PgPool) {
    let app = app(&pool).await;
    let (status, _, body) = call(
        &app, "POST", &work_path("snapshots"), Some(AUTHOR), Some(ORIGIN),
        Some(json!({"command_key":"delete-job-snapshot","expected_draft_version":1,"expected_metadata_version":1})),
    ).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let revision = json(&body)["revision_id"].clone();
    let request = |key: &str, expected| json!({"command_key":key,"expected_generation":expected,"revision_id":revision});
    assert_eq!(
        call(
            &app,
            "POST",
            &work_path("publication/submit"),
            Some(AUTHOR),
            Some(ORIGIN),
            Some(request("delete-job-submit", 2))
        )
        .await
        .0,
        StatusCode::OK
    );
    let claim = claim_job(&pool, "late-worker", 120, Some("approve"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        delete(&app, Some(AUTHOR), "delete-leased", 3).await.0,
        StatusCode::OK
    );
    let answer = scripted_outcome(&claim, &["approve"]);
    assert_eq!(
        finish_job(&pool, "late-worker", &claim, answer, 1)
            .await
            .unwrap(),
        JobOutcome::Refused(EvaluationRefusal::TargetGone)
    );
    assert!(
        claim_job(&pool, "late-worker", 120, Some("approve"))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &work_path("publication/submit"),
            Some(AUTHOR),
            Some(ORIGIN),
            Some(request("delete-job-submit", 2))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(&app, "GET", &work_path("publication"), None, None, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

async fn pause_delete(pool: &PgPool) -> (sqlx::Transaction<'static, sqlx::Postgres>, i32) {
    sqlx::raw_sql(
        "CREATE FUNCTION pause_delete_receipt() RETURNS trigger LANGUAGE plpgsql AS
         $$BEGIN PERFORM pg_advisory_xact_lock(691042); RETURN NEW; END;$$;
         CREATE TRIGGER pause_delete_receipt BEFORE INSERT ON work_publication_command_receipts
             FOR EACH ROW WHEN (NEW.operation = 'delete') EXECUTE FUNCTION pause_delete_receipt();",
    )
    .execute(pool)
    .await
    .unwrap();
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(691042)")
        .execute(&mut *gate)
        .await
        .unwrap();
    let blocker = backend_pid(&mut gate).await;
    (gate, blocker)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_commits_before_concurrent_draft_edit_and_saved_add(pool: PgPool) {
    let app = app(&pool).await;
    let (gate, blocker) = pause_delete(&pool).await;
    let retiring = {
        let app = app.clone();
        tokio::spawn(async move { delete(&app, Some(AUTHOR), "delete-racing-edit", 2).await })
    };
    wait_blocked_by(&pool, blocker).await;
    let stale_edit = {
        let app = app.clone();
        tokio::spawn(async move {
            call(&app, "PUT", &format!("/api/v1/drafts/{WORK}"), Some(AUTHOR), Some(ORIGIN),
                Some(json!({"expected_version":1,"title":"Bản chỉnh đến muộn","document":{"format":"default","source":"Fixture"}}))).await
        })
    };
    let saved = {
        let app = app.clone();
        tokio::spawn(async move { saved_works::change(&app, "PUT", WORK, 1).await })
    };
    wait_blocked(&pool, 3).await;
    gate.commit().await.unwrap();
    assert_eq!(retiring.await.unwrap().0, StatusCode::OK);
    assert_eq!(stale_edit.await.unwrap().0, StatusCode::NOT_FOUND);
    assert_eq!(saved.await.unwrap().0, StatusCode::NOT_FOUND);
    assert_eq!(
        saved_works::page(&app, READER, None).await["items"],
        json!([])
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT version FROM working_drafts WHERE work_id=$1")
            .bind(WORK)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
}

struct RestoredApp {
    pool: PgPool,
    admin: PgPool,
    target: String,
}

impl RestoredApp {
    async fn remove(self) {
        self.pool.close().await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {}",
            self.target
        )))
        .execute(&self.admin)
        .await
        .unwrap();
        self.admin.close().await;
    }
}

async fn restore_app_snapshot(pool: &PgPool) -> RestoredApp {
    restore_app_copy(pool, false).await
}

/// `infra/production/backup.sh`: the App dump omits the restore fence row.
async fn restore_app_backup(pool: &PgPool) -> RestoredApp {
    restore_app_copy(pool, true).await
}

async fn restore_app_copy(pool: &PgPool, backup_sh: bool) -> RestoredApp {
    use std::process::Command;

    let options = pool.connect_options();
    let source = options.get_database().unwrap();
    let target = format!("vink_691_restore_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.as_ref().clone().database("postgres"))
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE {target} TEMPLATE template0"
    )))
    .execute(&admin)
    .await
    .unwrap();

    let dir = std::env::temp_dir().join(&target);
    std::fs::create_dir(&dir).unwrap();
    let backup = dir.join("app.dump");
    let pg = |tool: &str, database: &str| {
        let mut command = Command::new(tool);
        command
            .env("PGHOST", options.get_host())
            .env("PGPORT", options.get_port().to_string())
            .env("PGUSER", options.get_username())
            .env("PGDATABASE", database)
            .env("PGCONNECT_TIMEOUT", "5")
            .arg("--no-password");
        command
    };
    let dump = pg("pg_dump", source)
        .args(backup_sh.then_some("--exclude-table-data=app_recovery_fence"))
        .args(["--format=custom", "--file"])
        .arg(&backup)
        .output()
        .unwrap();
    assert!(
        dump.status.success(),
        "{}",
        String::from_utf8_lossy(&dump.stderr)
    );
    let restore = pg("pg_restore", &target)
        .args([
            "--exit-on-error",
            "--no-owner",
            "--no-privileges",
            "--dbname",
            &target,
        ])
        .arg(&backup)
        .output()
        .unwrap();
    assert!(
        restore.status.success(),
        "{}",
        String::from_utf8_lossy(&restore.stderr)
    );

    let pool = PgPoolOptions::new()
        .connect_with(options.as_ref().clone().database(&target))
        .await
        .unwrap();
    std::fs::remove_file(backup).unwrap();
    std::fs::remove_dir(dir).unwrap();
    RestoredApp {
        pool,
        admin,
        target,
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "local backup fixture: requires pg_dump and pg_restore"]
async fn author_delete_issuance_survives_physical_copy_but_not_logical_load(pool: PgPool) {
    use vink_app::persistence::recovery::{self, Closed, Fence};

    let original = recovery::fence(&pool).await.unwrap();
    assert!(original.is_open());
    let restored = restore_app_snapshot(&pool).await;
    assert_eq!(
        recovery::fence(&restored.pool).await.unwrap(),
        Fence::Closed(Closed::Unsealed)
    );
    restored.remove().await;

    sqlx::query("VACUUM FREEZE app_recovery_fence")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(recovery::fence(&pool).await.unwrap(), original);
    let options = pool.connect_options();
    let source = options.get_database().unwrap();
    assert!(
        source
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    );
    let target = format!("vink_691_template_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.as_ref().clone().database("postgres"))
        .await
        .unwrap();
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE {target} TEMPLATE \"{source}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
    let copy = PgPoolOptions::new()
        .connect_with(options.as_ref().clone().database(&target))
        .await
        .unwrap();
    assert_eq!(recovery::fence(&copy).await.unwrap(), original);
    RestoredApp {
        pool: copy,
        admin,
        target,
    }
    .remove()
    .await;
}

#[sqlx::test(migrations = false)]
#[ignore = "local backup fixture: requires pg_dump and pg_restore"]
async fn author_delete_populated_legacy_dump_stays_closed_after_migrate(pool: PgPool) {
    use sqlx::migrate::Migrator;
    use vink_app::persistence::{MIGRATOR, recovery};

    let legacy = Migrator::with_migrations(
        MIGRATOR
            .migrations
            .iter()
            .filter(|migration| migration.version < 20261216000000)
            .cloned()
            .collect(),
    );
    legacy.run(&pool).await.unwrap();
    dev_seed::apply(&pool).await.unwrap();
    let copy = restore_app_snapshot(&pool).await;
    MIGRATOR.run(&copy.pool).await.unwrap();
    assert_eq!(
        recovery::fence(&copy.pool).await.unwrap(),
        recovery::Fence::Closed(recovery::Closed::Missing)
    );
    let url = super::outbox::database_url(&copy.pool);
    let guarded = recovery::serving_pool(&url, false).unwrap();
    assert!(guarded.acquire().await.is_err());
    guarded.close().await;
    copy.remove().await;
}

/// The database in service may hold data when the fence migration arrives. It opens once with
/// `live` evidence; any fence history (a restored copy of an opened database) refuses it.
#[sqlx::test(migrations = false)]
async fn author_delete_live_evidence_opens_only_a_fence_without_history(pool: PgPool) {
    use sqlx::migrate::Migrator;
    use vink_app::persistence::{MIGRATOR, recovery};

    let legacy = Migrator::with_migrations(
        MIGRATOR
            .migrations
            .iter()
            .filter(|migration| migration.version < 20261216000000)
            .cloned()
            .collect(),
    );
    legacy.run(&pool).await.unwrap();
    dev_seed::apply(&pool).await.unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    assert_eq!(
        recovery::fence(&pool).await.unwrap(),
        recovery::Fence::Closed(recovery::Closed::Missing)
    );
    assert!(recovery::open_live(&pool, " ").await.is_err());
    assert!(recovery::open_live(&pool, "release 1").await.unwrap());
    assert_eq!(
        recovery::fence(&pool).await.unwrap(),
        recovery::Fence::Open {
            evidence: "live".into()
        }
    );
    assert!(!recovery::open_live(&pool, "release 2").await.unwrap());
    let url = super::outbox::database_url(&pool);
    let guarded = recovery::serving_pool(&url, false).unwrap();
    drop(guarded.acquire().await.unwrap());
    guarded.close().await;

    assert!(recovery::close(&pool, "suspect copy").await.unwrap());
    assert!(matches!(
        recovery::open_live(&pool, "release 3").await,
        Err(recovery::RecoveryError::Refused(_))
    ));
    assert!(!recovery::fence(&pool).await.unwrap().is_open());
    let audit: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT action, evidence FROM app_recovery_fence_changes ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        audit,
        [
            ("opened".to_string(), Some("live".to_string())),
            ("closed".to_string(), None)
        ]
    );
}

/// An empty database opens at migration; `live` is then a no-op a release may repeat.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_live_evidence_is_idempotent_on_an_open_fence(pool: PgPool) {
    use vink_app::persistence::recovery;

    assert!(!recovery::open_live(&pool, "release").await.unwrap());
    assert_eq!(
        recovery::fence(&pool).await.unwrap(),
        recovery::Fence::Open {
            evidence: "migration".into()
        }
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "local backup fixture: requires pg_dump, pg_restore and credentials for the SQLx test cluster"]
async fn author_delete_survives_a_post_commit_postgresql_backup_and_restore(pool: PgPool) {
    let original = app(&pool).await;
    assert_eq!(
        saved_works::change(&original, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    withdraw(&original, &pool).await;
    assert_eq!(
        saved_works::page(&original, READER, None).await["items"],
        json!([])
    );
    let before = restore_app_snapshot(&pool).await;
    assert_eq!(
        delete(&original, Some(AUTHOR), "delete-before-backup", 2)
            .await
            .0,
        StatusCode::OK
    );
    let after = restore_app_snapshot(&pool).await;

    // The pre-fence snapshot has no terminal history to apply. It never serves a Router in
    // this drill; opening it requires an independently recovered fence first.
    let persisted_before: (String, bool) = sqlx::query_as(
        "SELECT lifecycle, EXISTS (SELECT 1 FROM work_publication_command_receipts
                                    WHERE work_id = $1 AND operation = 'delete')
           FROM work_publications WHERE work_id = $1",
    )
    .bind(WORK)
    .fetch_one(&before.pool)
    .await
    .unwrap();
    assert_eq!(persisted_before, ("active".into(), false));

    let restored_app = app_router(&after.pool);
    assert_hidden_terminal(&after.pool).await;
    assert_no_reader(&restored_app).await;
    assert_eq!(
        saved_works::page(&restored_app, READER, None).await["items"],
        json!([])
    );
    let (status, receipt) = delete(&restored_app, Some(AUTHOR), "delete-before-backup", 2).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(receipt["replayed"], true);
    assert_eq!(receipt["generation"], 3);
    drop(restored_app);
    before.remove().await;
    after.remove().await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "local backup fixture: requires pg_dump, pg_restore and credentials for the SQLx test cluster"]
async fn account_delete_survives_post_commit_restore_and_reapplies_retained_receipt(pool: PgPool) {
    let original = app(&pool).await;
    let operation = bind_account(&pool).await;
    assert_eq!(
        saved_works::change(&original, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    withdraw(&original, &pool).await;
    assert_reader_withdrawn(&original).await;
    let before = restore_app_snapshot(&pool).await;
    let source = PgStore::new(pool.clone());
    assert!(
        source
            .apply_account_deletion(operation)
            .await
            .unwrap()
            .is_some()
    );
    let after = restore_app_snapshot(&pool).await;

    // Obtain the rollback-surviving receipt from the intact source App, then use
    // the production account applier on the older copy before constructing its Router.
    let (account_id, operation_id, accepted_at): (Uuid, Uuid, time::OffsetDateTime) =
        sqlx::query_as(
            "SELECT account_id, operation_id, accepted_at FROM account_deletions
                         WHERE principal_id = $1",
        )
        .bind(AUTHOR)
        .fetch_one(&pool)
        .await
        .unwrap();
    let retained = AccountDeletion {
        account_id,
        operation_id,
        accepted_at,
    };
    let existing: i64 = sqlx::query_scalar("SELECT count(*) FROM account_deletions")
        .fetch_one(&before.pool)
        .await
        .unwrap();
    assert_eq!(existing, 0);
    let post_commit = app_router(&after.pool);
    assert_hidden_terminal(&after.pool).await;
    assert_no_reader(&post_commit).await;
    assert_eq!(
        saved_works::page(&post_commit, READER, None).await["items"],
        json!([])
    );
    let post_store = PgStore::new(after.pool.clone());
    let post_replay = post_store.apply_account_deletion(retained).await.unwrap();
    assert!(post_replay.is_some());
    drop(post_commit);

    let replay_store = PgStore::new(before.pool.clone());
    let first = replay_store.apply_account_deletion(retained).await.unwrap();
    let retry = replay_store.apply_account_deletion(retained).await.unwrap();
    assert_eq!(first, post_replay);
    assert_eq!(retry, first);
    assert_hidden_terminal(&before.pool).await;
    replay_store.purge_account_deletion(retained).await.unwrap();
    if let Some(social) = first {
        replay_store.step_social_retirement(social).await.unwrap();
    }
    let replayed = app_router(&before.pool);
    assert_no_reader(&replayed).await;
    assert_eq!(
        saved_works::page(&replayed, READER, None).await["items"],
        json!([])
    );
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT document IS NULL AND NOT EXISTS (SELECT 1 FROM working_drafts WHERE work_id = $2)
               FROM revisions WHERE id = $1",
        )
        .bind(REVISION)
        .bind(WORK)
        .fetch_one(&before.pool)
        .await
        .unwrap()
    );
    drop(replayed);
    before.remove().await;
    after.remove().await;
}

async fn ready(app: &Router) -> (StatusCode, Value) {
    let (status, _, body) = call(app, "GET", "/health/ready", None, None, None).await;
    (status, json(&body))
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "local backup fixture: requires pg_dump, pg_restore and credentials for the SQLx test cluster"]
async fn author_delete_restore_stays_closed_until_newer_receipts_are_reapplied(pool: PgPool) {
    use vink_app::application::taxonomy_provider::Scenario;
    use vink_app::domain::taxonomy::OverrideKind;
    use vink_app::persistence::recovery::{self, Closed, Evidence, Fence, RecoveryError};
    use vink_app::persistence::taxonomy_jobs::{self as jobs, Run};

    let original = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let root = taxonomy_v2::create(&vink, "theme", "Làng ven sông").await;
    let chip = taxonomy_v2::create_child(&vink, root, "Bến nước").await;
    let shadow = taxonomy_v2::create_child(&vink, root, "Con đò").await;
    taxonomy_v2::act(&vink, OverrideKind::Add, chip)
        .await
        .unwrap();
    taxonomy_jobs::grant(&pool).await;
    jobs::enqueue(
        &pool,
        REVISION,
        AUTHOR,
        Run {
            request_id: Uuid::now_v7(),
            scenario: Scenario::Manual,
            children: vec![shadow.as_uuid()],
        },
    )
    .await
    .unwrap();
    assert!(vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
    assert_eq!(
        jobs::snapshot(&pool, REVISION, AUTHOR)
            .await
            .unwrap()
            .shadow,
        vec![shadow.as_uuid()]
    );

    // The complete fixture must be present before taking the stale backup.
    let article = work_path("publication");
    let published = discovery::get(&original, &article, None).await;
    assert_eq!(published.status, StatusCode::OK);
    assert_eq!(published.json()["child_tags"][0]["slug"], "bến-nước");
    assert_eq!(published.json()["child_tags"].as_array().unwrap().len(), 1);
    let public_etag = published.headers[header::ETAG].to_str().unwrap();
    let child_search = discovery::search(None, &["bến-nước"], None, None);
    let found = discovery::get(&original, &child_search, None).await;
    assert_eq!(found.status, StatusCode::OK);
    assert_eq!(found.json()["works"][0]["work_id"], json!(WORK));
    let search_etag = found.headers[header::ETAG].to_str().unwrap();
    let taxonomy_rows = |copy: PgPool| async move {
        sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(
            "SELECT
                (SELECT count(*) FROM revision_tag_overrides WHERE revision_id = $1),
                (SELECT count(*) FROM revision_tag_override_changes WHERE revision_id = $1),
                (SELECT count(reason) FROM revision_tag_override_changes WHERE revision_id = $1),
                (SELECT count(*) FROM taxonomy_fixture_grants WHERE revision_id = $1),
                (SELECT count(*) FROM taxonomy_jobs WHERE revision_id = $1)",
        )
        .bind(REVISION)
        .fetch_one(&copy)
        .await
        .unwrap()
    };
    assert_eq!(taxonomy_rows(pool.clone()).await, (1, 1, 1, 1, 1));
    assert_eq!(ready(&original).await.1["checks"]["recovery"], "open");
    assert_eq!(
        saved_works::change(&original, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    let stale_source = recovery::export(&pool).await.unwrap();
    assert!(stale_source.work_deletions.is_empty());
    // The nightly backup (backup.sh) runs before the author deletes the public work.
    let before = restore_app_backup(&pool).await;
    let (status, receipt) = delete(&original, Some(AUTHOR), "delete-after-backup", 2).await;
    assert_eq!(
        (status, receipt["generation"].clone()),
        (StatusCode::OK, json!(3))
    );
    let after = restore_app_backup(&pool).await;

    // Every logical restore starts closed: no process may serve or work on it.
    for copy in [&before.pool, &after.pool] {
        assert_eq!(
            recovery::fence(copy).await.unwrap(),
            Fence::Closed(Closed::Missing)
        );
        let refusal = recovery::require_open(copy, "vink-app serve")
            .await
            .unwrap_err();
        assert!(refusal.contains("recovery fence is closed"), "{refusal}");
        let (status, body) = ready(&app_router(copy)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        assert_eq!(body["checks"]["recovery"], "closed");
        assert!(matches!(
            recovery::export(copy).await,
            Err(RecoveryError::Refused(_))
        ));
        assert!(matches!(
            recovery::open(copy, Evidence::Reapplied, "verify: no reapply yet").await,
            Err(RecoveryError::Refused(_))
        ));
        assert!(matches!(
            recovery::open(
                copy,
                Evidence::Physical {
                    end_lsn: "0/0".into()
                },
                "verify: a logical copy is not a physical recovery"
            )
            .await,
            Err(RecoveryError::Refused(_))
        ));
    }
    let lifecycle = |pool: PgPool| async move {
        sqlx::query_scalar::<_, String>(
            "SELECT lifecycle FROM work_publications WHERE work_id = $1",
        )
        .bind(WORK)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(lifecycle(before.pool.clone()).await, "active");
    assert_eq!(taxonomy_rows(before.pool.clone()).await, (1, 1, 1, 1, 1));
    assert_eq!(taxonomy_rows(after.pool.clone()).await, (0, 1, 0, 0, 0));

    // A source that lacks a deletion the copy already holds is older or diverged.
    let refusal = recovery::reapply(
        &PgStore::new(after.pool.clone()),
        &stale_source,
        "verify: stale source",
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&refusal, RecoveryError::Refused(m) if m.contains("lacks the deletion")),
        "{refusal:?}"
    );

    // The intact live database is the newer source: its receipts close the gap.
    let source = recovery::export(&pool).await.unwrap();
    assert_eq!(source.work_deletions.len(), 1);
    let store = PgStore::new(before.pool.clone());
    let report = recovery::reapply(&store, &source, "verify: reapply after restore")
        .await
        .unwrap();
    assert_eq!((report.works_applied, report.works_present), (1, 0));
    let retry = recovery::reapply(&store, &source, "verify: reapply retry")
        .await
        .unwrap();
    assert_eq!((retry.works_applied, retry.works_present), (0, 1));
    assert_eq!(
        recovery::fence(&before.pool).await.unwrap(),
        Fence::Closed(Closed::Reapplied)
    );
    assert!(
        recovery::require_open(&before.pool, "vink-worker")
            .await
            .is_err()
    );
    assert_eq!(lifecycle(before.pool.clone()).await, "author_deleted");

    recovery::open(
        &before.pool,
        Evidence::Reapplied,
        "verify: reapplied from live",
    )
    .await
    .unwrap();
    recovery::require_open(&before.pool, "vink-app serve")
        .await
        .unwrap();
    assert!(matches!(
        recovery::reapply(&store, &source, "verify: open is live").await,
        Err(RecoveryError::Refused(_))
    ));
    assert!(matches!(
        recovery::open(&before.pool, Evidence::Reapplied, "verify: twice").await,
        Err(RecoveryError::Refused(_))
    ));

    let reopened = app_router(&before.pool);
    assert_eq!(ready(&reopened).await.1["checks"]["recovery"], "open");
    assert_eq!(taxonomy_rows(before.pool.clone()).await, (0, 1, 0, 0, 0));
    assert!(
        jobs::snapshot(&before.pool, REVISION, AUTHOR)
            .await
            .is_err()
    );
    let projection = discovery::get(&reopened, &article, Some(public_etag)).await;
    assert_eq!(projection.status, StatusCode::NOT_FOUND);
    assert!(!projection.headers.contains_key(header::ETAG));
    let filtered = discovery::get(&reopened, &child_search, Some(search_etag)).await;
    assert_eq!(filtered.status, StatusCode::OK);
    assert_eq!(filtered.json()["works"], json!([]));
    assert_ne!(filtered.headers[header::ETAG], search_etag);
    let (status, _, body) = call(&reopened, "GET", &work_path("reader"), None, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        json(&body),
        json!({"status":"author_deleted","work_id":WORK})
    );
    assert_eq!(
        saved_works::page(&reopened, READER, None).await["items"],
        json!([{"kind":"author_deleted","work_id":WORK,"generation":2}])
    );
    let (status, replay) = delete(&reopened, Some(AUTHOR), "delete-after-backup", 2).await;
    assert_eq!(
        (status, replay["replayed"].clone()),
        (StatusCode::OK, json!(true))
    );
    assert_eq!(
        delete(&reopened, Some(AUTHOR), "delete-new-key", 3).await.0,
        StatusCode::CONFLICT
    );
    let audit: Vec<String> =
        sqlx::query_scalar("SELECT action FROM app_recovery_fence_changes ORDER BY id")
            .fetch_all(&before.pool)
            .await
            .unwrap();
    assert_eq!(audit, ["opened", "reapplied", "reapplied", "opened"]);

    // Closing the live database stops it again until new evidence.
    assert!(
        recovery::close(&before.pool, "verify: close")
            .await
            .unwrap()
    );
    assert!(
        recovery::require_open(&before.pool, "vink-app serve")
            .await
            .is_err()
    );
    drop(reopened);
    before.remove().await;
    after.remove().await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "local backup fixture: requires pg_dump and pg_restore"]
async fn author_delete_restore_uses_source_hidden_even_if_the_snapshot_was_public(pool: PgPool) {
    use vink_app::persistence::recovery::{self, Evidence};
    let original = app(&pool).await;
    assert_eq!(
        saved_works::change(&original, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    let before = restore_app_backup(&pool).await;
    withdraw(&original, &pool).await;
    let (status, original_receipt) =
        delete(&original, Some(AUTHOR), "restore-hidden-proof", 2).await;
    assert_eq!(status, StatusCode::OK);
    let export = recovery::export(&pool).await.unwrap();
    recovery::reapply(
        &PgStore::new(before.pool.clone()),
        &export,
        "verify hidden authority",
    )
    .await
    .unwrap();
    recovery::open(&before.pool, Evidence::Reapplied, "verify hidden recovery")
        .await
        .unwrap();
    let reopened = app_router(&before.pool);
    assert_no_reader(&reopened).await;
    assert_eq!(
        saved_works::page(&reopened, READER, None).await["items"],
        json!([])
    );
    let (status, receipt) = delete(&reopened, Some(AUTHOR), "restore-hidden-proof", 2).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(receipt["generation"], original_receipt["generation"]);
    assert_eq!(receipt["replayed"], true);
    before.remove().await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "local backup fixture: requires pg_dump, pg_restore and credentials for the SQLx test cluster"]
async fn account_delete_restore_reapplies_the_live_receipt_before_opening(pool: PgPool) {
    use vink_app::persistence::recovery::{self, Evidence};

    let original = app(&pool).await;
    let operation = bind_account(&pool).await;
    assert_eq!(
        saved_works::change(&original, "PUT", WORK, 1).await.0,
        StatusCode::OK
    );
    let before = restore_app_backup(&pool).await;
    withdraw(&original, &pool).await;
    let source = PgStore::new(pool.clone());
    let social = source.apply_account_deletion(operation).await.unwrap();
    source.purge_account_deletion(operation).await.unwrap();
    if let Some(social) = social {
        source.step_social_retirement(social).await.unwrap();
    }

    let export = recovery::export(&pool).await.unwrap();
    assert_eq!(export.account_deletions.len(), 1);
    assert_eq!(
        export.account_deletions[0].operation_id,
        operation.operation_id
    );
    let report = recovery::reapply(
        &PgStore::new(before.pool.clone()),
        &export,
        "verify: account receipt from live",
    )
    .await
    .unwrap();
    assert_eq!((report.accounts_applied, report.accounts_present), (1, 0));
    recovery::open(
        &before.pool,
        Evidence::Reapplied,
        "verify: account reapplied",
    )
    .await
    .unwrap();
    let reopened = app_router(&before.pool);
    assert_no_reader(&reopened).await;
    assert_eq!(
        saved_works::page(&reopened, READER, None).await["items"],
        json!([])
    );
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT document IS NULL AND NOT EXISTS (SELECT 1 FROM working_drafts WHERE work_id = $2)
               FROM revisions WHERE id = $1",
        )
        .bind(REVISION)
        .bind(WORK)
        .fetch_one(&before.pool)
        .await
        .unwrap()
    );
    drop(reopened);
    before.remove().await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_commits_before_concurrent_submit_and_review(pool: PgPool) {
    let app = app(&pool).await;
    let case = claim_public_review(&app, &pool).await;
    let (status, _, body) = call(
        &app, "POST", &work_path("snapshots"), Some(AUTHOR), Some(ORIGIN),
        Some(json!({"command_key":"delete-race-capture","expected_draft_version":1,"expected_metadata_version":1})),
    ).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let revision = json(&body)["revision_id"].clone();
    let (gate, blocker) = pause_delete(&pool).await;
    let retiring = {
        let app = app.clone();
        tokio::spawn(async move { delete(&app, Some(AUTHOR), "delete-race-submit", 2).await })
    };
    wait_blocked_by(&pool, blocker).await;
    let submitting = {
        let app = app.clone();
        tokio::spawn(async move {
            call(&app, "POST", &work_path("publication/submit"), Some(AUTHOR), Some(ORIGIN),
                Some(json!({"command_key":"late-submit-delete","revision_id":revision,"expected_generation":2}))).await
        })
    };
    let reviewing = {
        let app = app.clone();
        tokio::spawn(async move {
            call(
                &app,
                "POST",
                &format!("{case}/conclude"),
                Some(READER),
                Some(ORIGIN),
                Some(json!({"expected_version":2,"verdict":"rejected","reason":"Fixture"})),
            )
            .await
        })
    };
    wait_blocked(&pool, 3).await;
    gate.commit().await.unwrap();
    assert_eq!(retiring.await.unwrap().0, StatusCode::OK);
    let (status, _, body) = submitting.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "work_unavailable");
    let (status, _, body) = reviewing.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "case_closed");
    let (jobs, concluded): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM work_evaluation_jobs WHERE work_id=$1),
                (SELECT count(*) FROM moderation_cases WHERE work_id=$1 AND state='concluded')",
    )
    .bind(WORK)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((jobs, concluded), (0, 0));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_delete_commits_before_concurrent_tham(pool: PgPool) {
    use vink_app::application::endorsement::SetWorkEndorsement;

    let app = app(&pool).await;
    let (gate, blocker) = pause_delete(&pool).await;
    let retiring =
        tokio::spawn(async move { delete(&app, Some(AUTHOR), "delete-race-tham", 2).await });
    wait_blocked_by(&pool, blocker).await;
    let endorsing = {
        let vink = Vink::new(PgStore::new(pool.clone()));
        tokio::spawn(async move {
            vink.set_work_endorsement(
                other(),
                SetWorkEndorsement {
                    work_id: sample_work(),
                    revision: REVISION.to_string(),
                    command_key: Uuid::new_v4().to_string(),
                    expected_order: 1,
                    endorsed: true,
                },
            )
            .await
        })
    };
    wait_blocked(&pool, 2).await;
    gate.commit().await.unwrap();
    assert_eq!(retiring.await.unwrap().0, StatusCode::OK);
    assert!(endorsing.await.unwrap().is_err());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM work_endorsements WHERE work_id=$1")
            .bind(WORK)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}
