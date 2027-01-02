//! PostgreSQL integration tests. Each test gets a fresh database with all migrations applied
//! (`#[sqlx::test]`), so `DATABASE_URL` must be a test harness credential that may create
//! databases. Run with `cargo xtask verify postgres`, which passes `VINK_TEST_DATABASE_URL`.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgConnection, PgPool};
use tower::ServiceExt;
use uuid::Uuid;
use vink_app::application::{DraftError, SaveDraft, Vink};
use vink_app::dev_seed;
use vink_app::domain::document::{Document, DocumentData, DocumentFormat, TitledDocument};
use vink_app::domain::draft::DraftVersion;
use vink_app::domain::ids::{PrincipalId, WorkId};
use vink_app::domain::revision::RevisionContent;
use vink_app::http::{AppState, StaffEntrance, router};
use vink_app::identity::{
    DirectoryFuture, IdentityClient, IdentityResolver, PrincipalDirectory, Resolution,
    ResolveFuture, STAFF_SESSION_COOKIE, StaffCredential, StaffFuture,
};
use vink_app::persistence::{PgStore, SchemaState, schema_state};

/// Cargo sets CARGO_BIN_EXE only for the package under test. Resolve the sibling
/// executable from Cargo's artifact message, including custom target directories.
fn worker_binary() -> &'static std::path::Path {
    static BINARY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BINARY.get_or_init(|| {
        let output = std::process::Command::new(env!("CARGO"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "build",
                "--locked",
                "-p",
                "vink-worker",
                "--bin",
                "vink-worker",
                "--message-format=json-render-diagnostics",
            ])
            .stderr(std::process::Stdio::inherit())
            .output()
            .expect("build Worker process fixture");
        assert!(output.status.success(), "Worker build failed");
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|message| {
                message["target"]["name"] == "vink-worker" && message["executable"].is_string()
            })
            .and_then(|message| message["executable"].as_str().map(PathBuf::from))
            .expect("Cargo reported the Worker executable")
    })
}

const PROFILE_FIELDS_MIGRATION: i64 = 20261125000000;
const PUBLIC_ATTRIBUTION_MIGRATION: i64 = 20261125010000;
const AUTHOR_FOLLOW_MIGRATION: i64 = 20261126000000;
const NOTIFICATION_OUTBOX_MIGRATION: i64 = 20261127000000;
const FOLLOWING_FEED_ORDER_MIGRATION: i64 = 20261127010000;
const AUTHOR_DISCOVERY_MIGRATION: i64 = 20261128000000;
const SOCIAL_RETIREMENT_MIGRATION: i64 = 20261129000000;
const WORK_VIEWS_MIGRATION: i64 = 20261130000000;
const PUBLIC_ENDORSER_LIST_MIGRATION: i64 = 20261201000000;
const COMMENT_UNG_NOTIFICATION_MIGRATION: i64 = 20261203000000;
const SAVED_WORKS_MIGRATION: i64 = 20261204000000;
const ACCOUNT_DELETION_MIGRATION: i64 = 20261205000000;
const EVALUATOR_MESSAGE_MIGRATION: i64 = 20261207000000;
const REPUTATION_OUTBOX_MIGRATION: i64 = 20261208000000;
const REPUTATION_PROJECTION_MIGRATION: i64 = 20261209000000;
const REPUTATION_STATISTICS_MIGRATION: i64 = 20261210000000;
const REPUTATION_COVERAGE_MIGRATION: i64 = 20261210010000;
const REPUTATION_RECOVERY_MIGRATION: i64 = 20261211000000;
const REPUTATION_READ_MIGRATION: i64 = 20261212000000;
const REPUTATION_GROWTH_SCORE_MIGRATION: i64 = 20261213000000;
const COLLECTIONS_MIGRATION: i64 = 20261214000000;
const AUTHOR_WORK_DELETION_MIGRATION: i64 = 20261215000000;
const RECOVERY_FENCE_MIGRATION: i64 = 20261216000000;
const TAXONOMY_V2_MIGRATION: i64 = 20261217000000;
const WORK_APPEAL_AUTHOR_REASON_MIGRATION: i64 = 20261218000000;
const TAXONOMY_SHADOW_MIGRATION: i64 = 20261219000000;
const PRODUCT_MODERATION_MIGRATION: i64 = 20261221000000;
const STAFF_AUTHORITY_MIGRATION: i64 = 20261222000000;
const POST_MODERATION_MIGRATION: i64 = 20261223000000;
const MODERATION_HISTORY_MIGRATION: i64 = 20261224000000;
const STAFF_SYSTEM_MIGRATION: i64 = 20261225000000;
const USER_REPORTS_MIGRATION: i64 = 20261226000000;
const DRAFT_KEY_UNICODE_MIGRATION: i64 = 20261227000000;
const ANALYTICS_VIEWS_MIGRATION: i64 = 20261228000000;
const ANALYTICS_GROUPS_MIGRATION: i64 = 20261229000000;
const ANALYTICS_RESPONSES_MIGRATION: i64 = 20261230000000;
const ANALYTICS_CONTRIBUTORS_MIGRATION: i64 = 20261231000000;
const ANALYTICS_ACCOUNTS_MIGRATION: i64 = 20270102000000;
const DRAFT_LABEL_MIGRATION: i64 = 20270103110600;
const RECENT_READS_MIGRATION: i64 = 20270104000000;
const COLLECTIONS_DIRECT_AUDIENCE_MIGRATION: i64 = 20270105000000;
const WORK_IMAGES_MIGRATION: i64 = 20270106000000;
const WORKING_DRAFT_IMAGES_MIGRATION: i64 = 20270107000000;
const REVISION_IMAGES_MIGRATION: i64 = 20270109000000;
const WORK_IMAGE_RECLAIM_MIGRATION: i64 = 20270108000000;
const PRINCIPAL_KIND_MIGRATION: i64 = 20270110000000;
const REPUTATION_MEMBER_RECIPIENTS_MIGRATION: i64 = 20270111000000;
const WORK_REVIEW_LEVEL_MIGRATION: i64 = 20270112000000;
const PUBLIC_AUTHOR_ACCOUNT_KIND_MIGRATION: i64 = 20270113000000;
const WORK_REJECTION_KIND_MIGRATION: i64 = 20270114000000;
const BOT_SUBMISSION_MIGRATION: i64 = 20270115000000;
const ANALYTICS_MEMBERS_MIGRATION: i64 = 20270116000000;
const REPORT_CONTENT_CHANGED_MIGRATION: i64 = 20270117000000;
const SKETCHES_MIGRATION: i64 = 20270119000000;
const ESCALATED_REPORT_STATUS_MIGRATION: i64 = 20270118000000;
const ANALYTICS_SEARCH_MIGRATION: i64 = 20270101000000;
const PROFILE_AVATAR_MIGRATION: i64 = 20261220000000;
const COMMENT_FORMAT_MIGRATION: i64 = 20261206000000;
const ORIGIN: &str = "http://127.0.0.1:3000";
const STAFF_TEST_AUTHORITY: &str = "vink-router-fixture";
const STAFF_ORIGIN: &str = "http://localhost:3001";

#[path = "postgres/abuse.rs"]
mod abuse;
#[path = "postgres/account_deletion.rs"]
mod account_deletion;
#[path = "postgres/analytics_contributors.rs"]
mod analytics_contributors;
#[path = "postgres/analytics_fixture.rs"]
mod analytics_fixture;
#[path = "postgres/analytics_groups.rs"]
mod analytics_groups;
#[path = "postgres/analytics_measure.rs"]
mod analytics_measure;
#[path = "postgres/analytics_responses.rs"]
mod analytics_responses;
#[path = "postgres/analytics_search.rs"]
mod analytics_search;
#[path = "postgres/analytics_views.rs"]
mod analytics_views;
#[path = "postgres/author_account_kind.rs"]
mod author_account_kind;
#[path = "postgres/author_delete.rs"]
mod author_delete;
#[path = "postgres/author_discovery.rs"]
mod author_discovery;
#[path = "postgres/author_works.rs"]
mod author_works;
#[path = "postgres/automation.rs"]
mod automation;
#[path = "postgres/bot_publication.rs"]
mod bot_publication;
#[path = "postgres/sketches.rs"]
mod sketches;

#[path = "postgres/canonical_document.rs"]
mod canonical_document;
#[path = "postgres/collections.rs"]
mod collections;
#[path = "postgres/commit_fence.rs"]
mod commit_fence;
#[path = "postgres/conditional_reads.rs"]
mod conditional_reads;
#[path = "postgres/content_storage_rfc.rs"]
mod content_storage_rfc;
#[path = "postgres/discovery.rs"]
mod discovery;
#[path = "postgres/discovery_measure.rs"]
mod discovery_measure;
#[path = "postgres/discovery_v2.rs"]
mod discovery_v2;
#[path = "postgres/discussion.rs"]
mod discussion;
#[path = "postgres/document_budget.rs"]
mod document_budget;
#[path = "support/document_budget.rs"]
mod document_corpus;
#[path = "postgres/draft_http_budget.rs"]
mod draft_http_budget;
#[path = "postgres/drafts.rs"]
mod drafts;
#[path = "postgres/endorsement.rs"]
mod endorsement;
#[path = "postgres/feed.rs"]
mod feed;
#[path = "postgres/first_publication.rs"]
mod first_publication;
#[path = "postgres/follow.rs"]
mod follow;
#[path = "postgres/handle.rs"]
mod handle;
#[path = "postgres/moderation_queue.rs"]
mod moderation_queue;
#[path = "postgres/notification.rs"]
mod notification;
#[path = "postgres/notification_gateway.rs"]
mod notification_gateway;
#[path = "postgres/outbox.rs"]
mod outbox;
#[path = "postgres/post_review.rs"]
mod post_review;
#[path = "postgres/principal.rs"]
mod principal;
#[path = "postgres/profile_avatar.rs"]
mod profile_avatar;
#[path = "postgres/profile_works.rs"]
mod profile_works;
#[path = "postgres/publication.rs"]
mod publication;
#[path = "postgres/publication_policy.rs"]
mod publication_policy;
#[path = "postgres/publication_state.rs"]
mod publication_state;
#[path = "postgres/publication_state_budget.rs"]
mod publication_state_budget;
#[path = "postgres/read_snapshots.rs"]
mod read_snapshots;
#[path = "postgres/reports.rs"]
mod reports;
#[path = "postgres/reputation_factorial.rs"]
mod reputation_factorial;
#[path = "postgres/reputation_http.rs"]
mod reputation_http;
#[path = "postgres/reputation_load.rs"]
mod reputation_load;
#[path = "postgres/reputation_outbox.rs"]
mod reputation_outbox;
#[path = "postgres/reputation_projection.rs"]
mod reputation_projection;
#[path = "postgres/reputation_statistics.rs"]
mod reputation_statistics;
#[path = "postgres/saved_works.rs"]
mod saved_works;
#[path = "postgres/sitemap.rs"]
mod sitemap;
#[path = "postgres/social_retirement.rs"]
mod social_retirement;
#[path = "postgres/staff_session.rs"]
mod staff_session;
#[path = "postgres/storage_errors.rs"]
mod storage_errors;
#[path = "postgres/submitted_revision.rs"]
mod submitted_revision;
#[path = "postgres/taxonomy.rs"]
mod taxonomy;
#[path = "postgres/taxonomy_api.rs"]
mod taxonomy_api;
#[path = "postgres/taxonomy_bench.rs"]
mod taxonomy_bench;
#[path = "postgres/taxonomy_jobs.rs"]
mod taxonomy_jobs;
#[path = "postgres/taxonomy_v2.rs"]
mod taxonomy_v2;
#[path = "postgres/work_images.rs"]
mod work_images;
#[path = "postgres/work_moderation.rs"]
mod work_moderation;
#[path = "postgres/work_view.rs"]
mod work_view;
#[path = "postgres/work_view_intake.rs"]
mod work_view_intake;
#[path = "postgres/work_view_lifecycle.rs"]
mod work_view_lifecycle;
#[path = "postgres/work_view_reads.rs"]
mod work_view_reads;

fn principal(id: Uuid) -> Option<PrincipalId> {
    Some(PrincipalId::from_uuid(id))
}

fn author() -> Option<PrincipalId> {
    principal(dev_seed::SAMPLE_AUTHOR)
}

fn other() -> Option<PrincipalId> {
    principal(dev_seed::OTHER_PRINCIPAL)
}

/// A default document whose lines are joined by `\n` and stanzas by one blank line.
fn doc(blocks: &[&[&str]]) -> DocumentData {
    source("default", &stanzas(blocks))
}

fn stanzas(blocks: &[&[&str]]) -> String {
    blocks
        .iter()
        .map(|lines| lines.join("\n"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn create_input(text: &str) -> Value {
    json!({"work_id": Uuid::now_v7(), "document": source("markdown", text)})
}

/// Version one always has authored content. Tests of the creation contract
/// supply their own identifier and document directly.
async fn create_test_draft(
    vink: &Vink<PgStore>,
    actor: Option<PrincipalId>,
) -> Result<vink_app::domain::draft::WorkingDraft, DraftError> {
    vink.create_draft(actor, WorkId::generate(), source("markdown", "Mưa"))
        .await
}

fn source(format: &str, source: &str) -> DocumentData {
    DocumentData {
        format: format.into(),
        source: source.into(),
    }
}

/// Author writes use a leading H1. Literal fixture constructors above remain useful for historical rows.
fn save(work_id: WorkId, expected_version: i64, title: &str, document: DocumentData) -> SaveDraft {
    SaveDraft {
        work_id,
        expected_version,
        title: None,
        document: if title.trim().is_empty() {
            source("markdown", &document.source)
        } else {
            source(
                "markdown",
                &format!(
                    "# {}\n\n{}",
                    vink_markdown_text::name::escape_title(title.trim()),
                    document.source
                ),
            )
        },
    }
}

/// A default document with its title, as a store would build it.
fn titled(title: &str, document: DocumentData) -> TitledDocument {
    TitledDocument::author(Document::parse(document).unwrap(), Some(title)).unwrap()
}

/// Republish a sample revision with a new leading H1 and its corresponding canonical hash.
async fn revised_sample(conn: &mut PgConnection) -> Uuid {
    let id = Uuid::now_v7();
    let raw: sqlx::types::Json<DocumentData> =
        sqlx::query_scalar("SELECT document FROM revisions WHERE id = $1")
            .bind(dev_seed::SAMPLE_REVISION)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    let (heading, body) = raw.source.split_once('\n').unwrap();
    let document = Document::new(
        DocumentFormat::Markdown,
        format!("{heading} (bản sửa)\n{body}"),
    )
    .unwrap();
    let content = RevisionContent::new(TitledDocument::author(document, None).unwrap()).unwrap();
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         SELECT $1, work_id, $3, $4, $5, created_by FROM revisions WHERE id = $2",
    )
    .bind(id)
    .bind(dev_seed::SAMPLE_REVISION)
    .bind(content.title().as_str())
    .bind(sqlx::types::Json(content.content().document().to_data()))
    .bind(content.hash().as_str())
    .execute(conn)
    .await
    .unwrap();
    id
}

// Each SQLx test owns its database. Only that database gets a controlled clock.
async fn advance_bot_day(pool: &PgPool) {
    sqlx::raw_sql("DO $clock$
        DECLARE next_day timestamptz := bot_submission_now() + interval '1 day';
        BEGIN
            EXECUTE format('CREATE OR REPLACE FUNCTION bot_submission_now() RETURNS timestamptz LANGUAGE sql VOLATILE AS %L',
                           format('SELECT %L::timestamptz', next_day));
        END $clock$").execute(pool).await.unwrap();
}

// Lock-wait helpers for race tests (shared by the taxonomy and discussion suites).
async fn backend_pid(conn: &mut PgConnection) -> i32 {
    sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(conn)
        .await
        .unwrap()
}

const WAIT_DEADLINE: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(10);

/// Returns once some backend of this database is blocked on a lock held by `blocker`.
async fn wait_blocked_by(pool: &PgPool, blocker: i32) {
    let deadline = Instant::now() + WAIT_DEADLINE;
    loop {
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                             WHERE datname = current_database()
                               AND $1 = ANY (pg_blocking_pids(pid)))",
        )
        .bind(blocker)
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "no backend became blocked by {blocker}"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// Returns once at least `n` backends of this database are blocked on locks.
async fn wait_blocked(pool: &PgPool, n: i64) {
    let deadline = Instant::now() + WAIT_DEADLINE;
    loop {
        let blocked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked >= n {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "expected {n} blocked backend(s), saw {blocked}"
        );
        tokio::time::sleep(POLL).await;
    }
}

fn evaluator_approval() -> vink_app::domain::moderation::WorkEvaluatorAnswer {
    vink_app::domain::moderation::WorkEvaluatorAnswer::from_json(
        r#"{"verdict":"approve","message":"Đã duyệt bản gửi thử."}"#,
    )
}

async fn seeded(pool: &PgPool) -> Vink<PgStore> {
    seed(pool).await;
    Vink::new(PgStore::new(pool.clone()))
}

/// The canonical document cutover (#255). Upgrade tests of older migrations stop before it.
const CANONICAL_DOCUMENT_MIGRATION: i64 = 20_261_122_000_000;
const HANDLE_MIGRATION: i64 = 20_261_124_000_000;
const FIRST_PUBLICATION_MIGRATION: i64 = 20_261_123_000_000;

async fn before_cutover(pool: &PgPool) -> bool {
    let applied: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE version = $1)")
            .bind(CANONICAL_DOCUMENT_MIGRATION)
            .fetch_one(pool)
            .await
            .unwrap();
    !applied
}

/// Older migration fixtures sometimes exercise a current store against a deliberately staged
/// schema. There can be no retired accounts at that boundary. Provide only an empty read model
/// for the current standing queries. Drop it if the fixture migrates to the latest schema.
async fn legacy_standing_fixture(pool: &PgPool) {
    sqlx::query(
        "CREATE VIEW account_deletions AS
         SELECT NULL::uuid AS principal_id, NULL::uuid AS account_id WHERE false",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Only for current publication readers running against a pre-MOD-17 schema.
/// Remove the fixture columns before applying the real migrations.
async fn legacy_review_level_fixture(pool: &PgPool) {
    sqlx::raw_sql(
        "ALTER TABLE work_publications ADD COLUMN min_review_level text NOT NULL DEFAULT 'automatic';
         ALTER TABLE work_revision_moderation ADD COLUMN review_level text NOT NULL DEFAULT 'automatic',
             ADD COLUMN reason_kind text;
         ALTER TABLE principals ADD COLUMN kind text NOT NULL DEFAULT 'member';",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Older migrations run with the projection available at their point in history. Cases
/// using the current App on a staged schema create this fixture until the real view migrates.
async fn legacy_publication_fixture(pool: &PgPool) {
    sqlx::query("CREATE VIEW readable_work_publications AS SELECT * FROM publications")
        .execute(pool)
        .await
        .unwrap();
}

/// Add the Taxonomy V2 catalog schema (#736) the current catalog writer expects to a staged
/// migration fixture. It depends only on objects older than the canonical cutover.
async fn legacy_taxonomy_v2_fixture(pool: &PgPool) {
    sqlx::raw_sql(include_str!(
        "../migrations/20261217000000_taxonomy_v2_catalog.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// Add the body format expected by the current writer to a staged migration fixture.
async fn legacy_comment_format_fixture(pool: &PgPool) {
    sqlx::raw_sql(include_str!(
        "../migrations/20261206000000_comment_body_format.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// The dev-seed sample. On a schema older than the canonical cutover this writes the rows exactly
/// as binaries of that time did (retired `{schema_version, blocks}` shape, v1 content hash); the
/// current runtime never reads that shape, so such tests check older migrations at SQL level.
async fn seed(pool: &PgPool) {
    if before_cutover(pool).await {
        sqlx::raw_sql(include_str!("support/pre_cutover_seed.sql"))
            .execute(pool)
            .await
            .unwrap();
    } else {
        dev_seed::apply(pool).await.unwrap();
    }
}

/// Applies every pending migration older than the canonical cutover, then proves the cutover
/// itself refuses this database while its immutable pre-cutover revisions exist.
async fn upgrade_before_cutover(pool: &PgPool) -> vink_app::persistence::MigrationReport {
    use sqlx::migrate::Migrator;
    let all_below: Vec<_> = vink_app::persistence::MIGRATOR
        .migrations
        .iter()
        .filter(|m| m.version < CANONICAL_DOCUMENT_MIGRATION)
        .cloned()
        .collect();
    let report = vink_store_postgres::migrate(pool, &Migrator::with_migrations(all_below))
        .await
        .unwrap();
    let revisions: i64 = sqlx::query_scalar("SELECT count(*) FROM revisions")
        .fetch_one(pool)
        .await
        .unwrap();
    if revisions > 0 {
        let refused = vink_app::persistence::migrate(pool).await.unwrap_err();
        assert!(refused.to_string().contains("cutover blocked"), "{refused}");
    }
    report
}

fn sample_work() -> WorkId {
    WorkId::from_uuid(dev_seed::SAMPLE_WORK)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn fresh_database_migrates_to_current_schema(pool: PgPool) {
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);
    // Seeding twice is a no-op, never a failure or a duplicate.
    seeded(&pool).await;
    seeded(&pool).await;
    let works: i64 = sqlx::query_scalar("SELECT count(*) FROM works")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(works, 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn confirmed_save_survives_a_new_connection_pool(pool: PgPool) {
    let vink = seeded(&pool).await;
    let draft = crate::create_test_draft(&vink, author()).await.unwrap();
    assert_eq!(draft.version, DraftVersion::FIRST);
    let saved = vink
        .save_draft(
            author(),
            save(
                draft.work_id,
                1,
                "Nháp",
                doc(&[&["Dòng một,", "dòng hai."], &["Đoạn sau."]]),
            ),
        )
        .await
        .unwrap();
    assert_eq!(saved.version.get(), 2);

    // Simulate a process restart: close every connection and read through a new pool.
    let options = pool.connect_options();
    pool.close().await;
    let reopened = PgPoolOptions::new()
        .connect_with((*options).clone())
        .await
        .unwrap();
    let loaded = Vink::new(PgStore::new(reopened))
        .load_draft(author(), draft.work_id)
        .await
        .unwrap();
    assert_eq!(loaded.version.get(), 2);
    assert_eq!(loaded.content.title().as_str(), "Nháp");
    assert_eq!(
        loaded.content.document().to_data(),
        source("markdown", "# Nháp\n\nDòng một,\ndòng hai.\n\nĐoạn sau.")
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn empty_save_preserves_the_previous_draft(pool: PgPool) {
    let vink = seeded(&pool).await;
    let draft = vink
        .create_draft(author(), WorkId::generate(), source("markdown", "Mưa"))
        .await
        .unwrap();
    let result = vink
        .save_draft(author(), save(draft.work_id, 1, "  ", doc(&[])))
        .await;
    assert!(matches!(result, Err(DraftError::Invalid(_))));
    assert_eq!(
        vink.load_draft(author(), draft.work_id).await.unwrap(),
        draft
    );
    assert_eq!(
        vink.publication(draft.work_id).await,
        Err(vink_app::application::ReadError::NotFound)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn another_actor_cannot_read_list_or_write_a_private_draft(pool: PgPool) {
    let vink = seeded(&pool).await;
    let work = sample_work();
    assert_eq!(
        vink.load_draft(other(), work).await,
        Err(DraftError::NotFound)
    );
    assert!(vink.list_drafts(other()).await.unwrap().is_empty());
    assert_eq!(
        vink.save_draft(other(), save(work, 1, "Chiếm", doc(&[&["ghi đè"]])))
            .await,
        Err(DraftError::NotFound)
    );
    assert_eq!(
        vink.load_draft(None, work).await,
        Err(DraftError::Unauthenticated)
    );

    let untouched = vink.load_draft(author(), work).await.unwrap();
    assert_eq!(untouched.version, DraftVersion::FIRST);
    assert_eq!(untouched.content.title().as_str(), dev_seed::SAMPLE_TITLE);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn unknown_principal_is_not_an_authenticated_actor(pool: PgPool) {
    let vink = seeded(&pool).await;
    assert_eq!(
        vink.create_draft(
            principal(Uuid::now_v7()),
            crate::WorkId::generate(),
            crate::source("markdown", "Mưa")
        )
        .await
        .err(),
        Some(DraftError::Unauthenticated)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn stale_expected_version_conflicts_without_writing(pool: PgPool) {
    let vink = seeded(&pool).await;
    let work = sample_work();
    vink.save_draft(author(), save(work, 1, "Tab A", doc(&[&["bản của tab A"]])))
        .await
        .unwrap();
    let stale = vink
        .save_draft(author(), save(work, 1, "Tab B", doc(&[&["bản của tab B"]])))
        .await;
    assert_eq!(
        stale,
        Err(DraftError::VersionConflict {
            current: DraftVersion::new(2).unwrap()
        })
    );
    let stored = vink.load_draft(author(), work).await.unwrap();
    assert_eq!(stored.version.get(), 2);
    assert_eq!(stored.content.title().as_str(), "Tab A");
    assert_eq!(
        stored.content.document().to_data(),
        source("markdown", "# Tab A\n\nbản của tab A")
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_saves_of_one_version_have_exactly_one_winner(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let work = sample_work();
    let barrier = Arc::new(tokio::sync::Barrier::new(8));
    let tasks: Vec<_> = (0..8)
        .map(|i| {
            let vink = vink.clone();
            let barrier = barrier.clone();
            tokio::spawn(async move {
                let text = format!("người viết {i}");
                barrier.wait().await;
                let result = vink
                    .save_draft(author(), save(work, 1, &text, doc(&[&[text.as_str()]])))
                    .await;
                (text, result)
            })
        })
        .collect();
    let mut winners = Vec::new();
    for task in tasks {
        let (text, result) = task.await.unwrap();
        match result {
            Ok(saved) => {
                assert_eq!(saved.version.get(), 2);
                winners.push(text);
            }
            Err(error) => assert_eq!(
                error,
                DraftError::VersionConflict {
                    current: DraftVersion::new(2).unwrap()
                }
            ),
        }
    }
    assert_eq!(winners.len(), 1, "exactly one save may apply");
    let stored = vink.load_draft(author(), work).await.unwrap();
    assert_eq!(stored.version.get(), 2);
    assert_eq!(stored.content.title().as_str(), winners[0]);
    assert_eq!(
        stored.content.document().source(),
        format!("# {0}\n\n{0}", winners[0])
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn vietnamese_text_lines_and_stanzas_round_trip(pool: PgPool) {
    let vink = seeded(&pool).await;
    let draft = crate::create_test_draft(&vink, author()).await.unwrap();
    // "Thuở" with a combining hook above, and indentation inside a stanza.
    let input = doc(&[
        &[
            "Thuo\u{031B}\u{0309} ấy, trăng còn non,",
            "    gió đầu ngõ ỹ ỷ ữ ợ Đ.",
        ],
        &["Khổ hai — một dòng."],
    ]);
    let input_copy = source("markdown", &format!("# Thử dấu\n\n{}", input.source));
    vink.save_draft(author(), save(draft.work_id, 1, "Thử dấu", input))
        .await
        .unwrap();
    let stored = vink.load_draft(author(), draft.work_id).await.unwrap();
    // The source is lossless: the combining marks stay decomposed (no NFC on save).
    assert_eq!(stored.content.document().to_data(), input_copy);
    assert_ne!(
        stored
            .content
            .document()
            .source()
            .strip_prefix("# Thử dấu\n\n")
            .unwrap(),
        stanzas(&[
            &["Thuở ấy, trăng còn non,", "    gió đầu ngõ ỹ ỷ ữ ợ Đ."],
            &["Khổ hai — một dòng."],
        ])
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn public_read_serves_the_published_snapshot_not_the_draft(pool: PgPool) {
    let vink = seeded(&pool).await;
    let work = sample_work();
    vink.save_draft(
        author(),
        save(work, 1, "Tiêu đề đang sửa", doc(&[&["Bản sửa riêng tư."]])),
    )
    .await
    .unwrap();

    let public = vink.publication(work).await.unwrap();
    assert_eq!(public.content.title().as_str(), dev_seed::SAMPLE_TITLE);
    let lines: Vec<String> = public
        .content
        .document()
        .source()
        .lines()
        .map(str::to_owned)
        .collect();
    assert!(lines.iter().any(|l| l == dev_seed::PUBLISHED_STANZAS[0][0]));
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("riêng tư") || l == dev_seed::DRAFT_ONLY_LINE)
    );
    let listed = vink
        .discover_works(vink_app::application::discovery::DiscoverWorks::default())
        .await
        .unwrap()
        .works;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].title.as_str(), dev_seed::SAMPLE_TITLE);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn snapshots_are_immutable_and_pointers_stay_within_their_work(pool: PgPool) {
    seeded(&pool).await;
    let update = sqlx::query("UPDATE revisions SET title = 'đổi' WHERE id = $1")
        .bind(dev_seed::SAMPLE_REVISION)
        .execute(&pool)
        .await;
    assert!(update.is_err(), "revision UPDATE must be rejected");

    let foreign_work = Uuid::now_v7();
    sqlx::query("INSERT INTO works (id, owner_id) VALUES ($1, $2)")
        .bind(foreign_work)
        .bind(dev_seed::OTHER_PRINCIPAL)
        .execute(&pool)
        .await
        .unwrap();
    let pointer = sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at)
         VALUES ($1, $2, 1, now())",
    )
    .bind(foreign_work)
    .bind(dev_seed::SAMPLE_REVISION)
    .execute(&pool)
    .await;
    assert!(
        pointer.is_err(),
        "a pointer cannot reference another work's revision"
    );
}

/// Test-only resolver: takes the principal from a header. Production never trusts headers.
struct HeaderIdentity;

impl IdentityResolver for HeaderIdentity {
    fn resolve<'a>(&'a self, parts: &'a Parts, _peer: Option<SocketAddr>) -> ResolveFuture<'a> {
        let resolution = parts
            .headers
            .get("x-test-principal")
            .and_then(|value| value.to_str().ok())
            .and_then(PrincipalId::parse)
            .map_or(Resolution::Anonymous, Resolution::Principal);
        Box::pin(std::future::ready(resolution))
    }

    fn verify_staff<'a>(&'a self, credential: &'a str) -> StaffFuture<'a> {
        Box::pin(std::future::ready(staff_test_credential(
            STAFF_TEST_AUTHORITY,
            credential,
        )))
    }
}

fn staff_test_credential(authority: &str, credential: &str) -> StaffCredential {
    use vink_app::domain::principal::SubjectKey;
    match credential {
        "down" => StaffCredential::Unavailable,
        value => {
            // `stale-staff-<id>`: signed in ten minutes ago, outside the reauthentication window.
            let short = value.starts_with("expiring-");
            let value = value.strip_prefix("expiring-").unwrap_or(value);
            let (stale, value) = match value.strip_prefix("stale-") {
                Some(rest) => (true, rest),
                None => (false, value),
            };
            value
                .strip_prefix("staff-")
                .filter(|subject| PrincipalId::parse(subject).is_some())
                .and_then(|subject| SubjectKey::new(authority, subject))
                .map_or(StaffCredential::Rejected, |subject| {
                    let mut facts = staff_session_facts(subject, stale);
                    if short {
                        facts.authenticated_at -=
                            time::Duration::minutes(5) - time::Duration::seconds(2);
                        facts.expires_at = facts.authenticated_at + time::Duration::hours(8);
                    }
                    StaffCredential::Subject(facts)
                })
        }
    }
}

/// A scripted Identity with no pending request. Real invalidation on a
/// separate database is exercised by the two-factor live scenario.
struct FixtureInvalidation(Uuid);

impl vink_app::persistence::moderation::RecoveryInvalidator for FixtureInvalidation {
    fn invalidate(&self, subject: Uuid) -> vink_app::persistence::moderation::InvalidateFuture<'_> {
        assert_eq!(subject, self.0);
        Box::pin(std::future::ready(Ok(())))
    }
}

/// Identity's facts for a scripted Staff session: signed in now, or ten minutes ago (`stale`),
/// with the eight-hour Staff lifetime (#747 Q14).
fn staff_session_facts(
    subject: vink_app::domain::principal::SubjectKey,
    stale: bool,
) -> vink_app::identity::StaffSessionFacts {
    let now = time::OffsetDateTime::now_utc();
    let authenticated_at = if stale {
        now - time::Duration::minutes(10)
    } else {
        now
    };
    vink_app::identity::StaffSessionFacts {
        subject,
        authenticated_at,
        expires_at: authenticated_at + time::Duration::hours(8),
    }
}

/// Script the subject binding for these router tests; the seat and standing are still real rows.
/// Staff session and collection-write tests also exercise the actual bound subject in PostgreSQL.
struct StaffTestDirectory(Vink<PgStore>);

impl PrincipalDirectory for StaffTestDirectory {
    fn lookup<'a>(
        &'a self,
        subject: &'a vink_app::domain::principal::SubjectKey,
    ) -> DirectoryFuture<'a> {
        if subject.authority() != STAFF_TEST_AUTHORITY {
            return self.0.lookup(subject);
        }
        Box::pin(std::future::ready(Ok(PrincipalId::parse(subject.id())
            .map(|principal| {
                vink_app::application::ports::BoundPrincipal {
                    principal,
                    standing: vink_app::domain::principal::Standing::Active,
                }
            }))))
    }
}

fn staff_test_entrance() -> StaffEntrance {
    StaffEntrance::new(
        STAFF_ORIGIN,
        IdentityClient::new(PathBuf::from("/nonexistent/identity.sock"), 0),
        false,
    )
}

async fn app(pool: &PgPool) -> Router {
    seed(pool).await;
    app_router(pool)
}

fn app_router(pool: &PgPool) -> Router {
    router_with_store(pool, PgStore::new(pool.clone()))
}

fn router_with_store(pool: &PgPool, store: PgStore) -> Router {
    router(
        AppState::new(
            Vink::new(store),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(staff_test_entrance()))
        .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
            pool.clone(),
        ))))),
    )
}

/// Upper bound for one in-process HTTP exchange: the handler and its whole response body. A stuck
/// request fails its own test with its route instead of holding the lane until the CI job is
/// cancelled (#1042).
const HTTP_EXCHANGE_LIMIT: Duration = Duration::from_secs(60);

/// Sends `request` through `app` and buffers the whole body within [`HTTP_EXCHANGE_LIMIT`].
/// Every in-process (`oneshot`) request of this lane goes through here.
async fn exchange(app: &Router, request: Request<Body>) -> axum::response::Response {
    exchange_within(HTTP_EXCHANGE_LIMIT, app, request).await
}

/// Panics with method, path and the stalled stage when the exchange outlives `limit`. The returned
/// response carries the already-read body, so callers keep reading it as before.
async fn exchange_within(
    limit: Duration,
    app: &Router,
    request: Request<Body>,
) -> axum::response::Response {
    let deadline = tokio::time::Instant::now() + limit;
    let route = format!("{} {}", request.method(), request.uri().path());
    let stalled = |stage: &str| -> ! {
        panic!("HTTP {route} stalled {stage}: no result within {limit:?} (#1042)")
    };
    let Ok(response) = tokio::time::timeout_at(deadline, app.clone().oneshot(request)).await else {
        stalled("before the response head");
    };
    let (parts, body) = response.unwrap().into_parts();
    let Ok(body) = tokio::time::timeout_at(deadline, body.collect()).await else {
        stalled("while reading the response body");
    };
    axum::response::Response::from_parts(parts, Body::from(body.unwrap().to_bytes()))
}

/// A body that never yields a frame, standing in for a response whose stream stops.
struct StalledBody;

impl axum::body::HttpBody for StalledBody {
    type Data = axum::body::Bytes;
    type Error = std::convert::Infallible;
    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Pending
    }
}

fn stalled_routes() -> Router {
    use axum::routing::get;
    Router::new()
        .route(
            "/ok",
            get(|| async { ([(header::CACHE_CONTROL, "no-store")], "đủ") }),
        )
        .route("/head", get(std::future::pending::<&'static str>))
        .route("/body", get(|| async { Body::new(StalledBody) }))
}

async fn stalled_exchange(path: &str) -> String {
    let request = Request::get(path).body(Body::empty()).unwrap();
    let app = stalled_routes();
    let task =
        tokio::spawn(
            async move { exchange_within(Duration::from_millis(200), &app, request).await },
        );
    let outcome = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("the exchange deadline did not fire");
    *outcome
        .unwrap_err()
        .into_panic()
        .downcast::<String>()
        .unwrap()
}

#[tokio::test]
async fn a_stalled_exchange_fails_with_its_route_and_stage() {
    assert_eq!(
        stalled_exchange("/head").await,
        "HTTP GET /head stalled before the response head: no result within 200ms (#1042)"
    );
    assert_eq!(
        stalled_exchange("/body?x=1").await,
        "HTTP GET /body stalled while reading the response body: no result within 200ms (#1042)"
    );
    let response = exchange_within(
        Duration::from_millis(200),
        &stalled_routes(),
        Request::get("/ok").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], "đủ".as_bytes());
}

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    actor: Option<Uuid>,
    origin: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Option<String>, String) {
    let mut request = Request::builder().method(method).uri(path);
    let staff = path.starts_with("/api/v1/staff/");
    if let Some(actor) = actor {
        request = if staff {
            request.header(
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{actor}"),
            )
        } else {
            request.header("x-test-principal", actor.to_string())
        };
    }
    if let Some(origin) = origin {
        request = request.header(
            header::ORIGIN,
            if staff && origin == ORIGIN {
                STAFF_ORIGIN
            } else {
                origin
            },
        );
    }
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();
    let response = exchange(app, request).await;
    let status = response.status();
    let cache = response
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, cache, String::from_utf8(bytes.to_vec()).unwrap())
}

fn test_trace() -> (
    Arc<std::sync::Mutex<Vec<u8>>>,
    impl tracing::Subscriber + Send + Sync,
) {
    use std::io::Write;
    use std::sync::Mutex;
    #[derive(Clone)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);
    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buffer = Buffer(Arc::new(Mutex::new(Vec::new())));
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    (buffer.0, subscriber)
}

fn json(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn api_distinguishes_outcomes_and_keeps_drafts_private(pool: PgPool) {
    let app = app(&pool).await;
    let path = format!("/api/v1/drafts/{}", dev_seed::SAMPLE_WORK);
    let author = Some(dev_seed::SAMPLE_AUTHOR);

    let (status, _, body) = call(&app, "GET", &path, None, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json(&body)["error"]["code"], "unauthenticated");

    let (status, _, _) = call(
        &app,
        "GET",
        &path,
        Some(dev_seed::OTHER_PRINCIPAL),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, cache, body) = call(&app, "GET", &path, author, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&body)["version"], 1);

    let request = json!({
        "expected_version": 1,
        "document": { "format": "markdown", "source": "# Sửa qua API\n\nMột dòng." }
    });
    let (status, _, body) = call(
        &app,
        "PUT",
        &path,
        author,
        Some("http://evil.example"),
        Some(request.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _, _) = call(&app, "PUT", &path, author, None, Some(request.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "missing Origin is refused");

    let (status, _, body) = call(
        &app,
        "PUT",
        &path,
        author,
        Some(ORIGIN),
        Some(request.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["version"], 2);

    let (status, _, body) = call(&app, "PUT", &path, author, Some(ORIGIN), Some(request)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "version_conflict");
    assert_eq!(json(&body)["error"]["current_version"], 2);

    let invalid = json!({
        "expected_version": 2,
        "title": "x",
        "document": { "format": "default", "source": "a\u{0}b" }
    });
    let (status, _, body) = call(&app, "PUT", &path, author, Some(ORIGIN), Some(invalid)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json(&body)["error"]["field"], "document");

    let (status, _, body) = call(
        &app,
        "POST",
        "/api/v1/drafts",
        author,
        Some(ORIGIN),
        Some(create_input("Mưa")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(json(&body)["version"], 1);

    let (status, _, _) = call(&app, "GET", "/api/v1/drafts/not-a-uuid", author, None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn invalid_http_save_input_never_changes_the_durable_draft(pool: PgPool) {
    let app = app(&pool).await;
    let path = format!("/api/v1/drafts/{}", dev_seed::SAMPLE_WORK);
    let actor = Some(dev_seed::SAMPLE_AUTHOR);
    let (_, _, before) = call(&app, "GET", &path, actor, None, None).await;
    let valid = json!({
        "expected_version": 1,
        "document": { "format": "markdown", "source": "đêm xuống" }
    });
    let mut cases = Vec::new();
    for (key, value, field) in [
        ("expected_version", json!(0), "expected_version"),
        ("title", json!("Đợi\ntrăng"), "title"),
        ("title", json!("Đợi trăng"), "title"),
        (
            "document",
            json!({"format":"default","source":"Đợi"}),
            "document",
        ),
        (
            "document",
            json!({ "format": "asciidoc", "source": "= Tên" }),
            "document",
        ),
        (
            "document",
            json!({ "format": "html", "source": "<b>x</b>" }),
            "document",
        ),
        (
            "document",
            json!({ "format": "markdown", "source": "đêm\u{0}xuống" }),
            "document",
        ),
        (
            "document",
            json!({ "format": "markdown", "source": "đêm\u{2028}" }),
            "document",
        ),
        (
            "document",
            json!({ "format": "markdown", "source": "ư".repeat(200_001) }),
            "document",
        ),
        // The retired shape is not read anywhere, including here.
        (
            "document",
            json!({ "schema_version": 1, "blocks": [] }),
            "body",
        ),
        ("document", json!({ "format": "default" }), "body"),
        (
            "document",
            json!({ "format": "default", "source": "", "html": "<b>x</b>" }),
            "body",
        ),
    ] {
        let mut input = valid.clone();
        input[key] = value;
        cases.push((input, field));
    }
    for (input, field) in cases {
        let (status, cache, body) =
            call(&app, "PUT", &path, actor, Some(ORIGIN), Some(input)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        assert_eq!(json(&body)["error"]["code"], "validation_failed");
        assert_eq!(json(&body)["error"]["field"], field);
        let (status, _, after) = call(&app, "GET", &path, actor, None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json(&after),
            json(&before),
            "rejected {field} input mutated the draft"
        );
    }
    let (status, _, body) = call(
        &app,
        "PUT",
        &path,
        None,
        Some(ORIGIN),
        Some(json!({ "document": 7 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json(&body)["error"]["code"], "unauthenticated");
}

/// #1042: every test in this lane builds its own router while another thread may be rendering.
/// Building one must never park the Resources of a page another router is serving.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reader_pages_render_while_other_routers_are_built(pool: PgPool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    /// Ends the builder loop on every exit, including a failed assertion: the runtime waits
    /// for blocking tasks when it shuts down.
    struct Stop(Arc<AtomicBool>);
    impl Drop for Stop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let app = app(&pool).await;
    let stop = Stop(Arc::new(AtomicBool::new(false)));
    let builder = tokio::task::spawn_blocking({
        let (pool, stop) = (pool.clone(), stop.0.clone());
        move || {
            let mut built = 0_u32;
            while !stop.load(Ordering::Relaxed) {
                drop(app_router(&pool));
                built += 1;
            }
            built
        }
    });
    let path = format!("/w/{}/mau-mua-tren-pho-cu", dev_seed::SAMPLE_WORK);
    for _ in 0..20 {
        let request = Request::get(&path).body(Body::empty()).unwrap();
        let response = exchange_within(Duration::from_secs(10), &app, request).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&body).contains(dev_seed::SAMPLE_TITLE));
    }
    drop(stop);
    assert!(builder.await.unwrap() > 0, "no router was built meanwhile");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn server_html_has_public_content_and_never_private_drafts(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let private_title = "Tiêu đề mới chỉ ở nháp riêng";
    vink.save_draft(
        author(),
        save(
            sample_work(),
            1,
            private_title,
            doc(&[&[dev_seed::DRAFT_ONLY_LINE]]),
        ),
    )
    .await
    .unwrap();

    // An immutable revision is still private until the publication pointer selects it.
    let unpublished = Uuid::now_v7();
    let revision = RevisionContent::new(titled(
        "Snapshot chưa công khai",
        doc(&[&["Văn bản chỉ có trong snapshot chưa công khai."]]),
    ))
    .unwrap();
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(unpublished)
    .bind(work)
    .bind(revision.title().as_str())
    .bind(sqlx::types::Json(revision.content().document().to_data()))
    .bind(revision.hash().as_str())
    .bind(dev_seed::SAMPLE_AUTHOR)
    .execute(&pool)
    .await
    .unwrap();

    let (status, _, html) = call(
        &app,
        "GET",
        &format!("/w/{work}/mau-mua-tren-pho-cu"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        html.contains(
            "<title>[Mẫu] Mưa trên phố cũ — Tác giả mẫu (dữ liệu phát triển) | Vink</title>"
        ),
        "{html}"
    );
    assert!(html.contains(r#"rel="canonical""#));
    assert!(html.contains(&format!("{ORIGIN}/w/{work}/mau-mua-tren-pho-cu")));
    // Hydration separators between Markdown text nodes are invisible in the Reader.
    let rendered = html.replace("<!>", "");
    for line in dev_seed::PUBLISHED_STANZAS.iter().flat_map(|s| s.iter()) {
        assert!(rendered.contains(line), "missing published line {line}");
    }
    assert!(
        !html.contains(dev_seed::DRAFT_ONLY_LINE),
        "draft text leaked into reader HTML"
    );

    let (status, _, body) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{work}/publication"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.contains(dev_seed::DRAFT_ONLY_LINE));
    assert!(!body.contains(private_title));
    assert!(!body.contains("Snapshot chưa công khai"));
    assert_eq!(
        json(&body)["revision_id"],
        dev_seed::SAMPLE_REVISION.to_string()
    );
    assert!(!html.contains(private_title) && !html.contains("Snapshot chưa công khai"));
    assert!(html.contains(&format!(r#"data-revision="{}""#, dev_seed::SAMPLE_REVISION)));

    // The desk page is server-rendered as a shell; even the owner's draft is fetched later.
    let (status, _, html) = call(
        &app,
        "GET",
        &format!("/desk/{work}"),
        Some(dev_seed::SAMPLE_AUTHOR),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!html.contains(dev_seed::DRAFT_ONLY_LINE));

    let (status, _, html) = call(&app, "GET", "/", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains(dev_seed::SAMPLE_TITLE));
    // #225 keeps the count scoped to this page, including a partial final page.
    assert!(html.contains("Khám phá") && html.contains("1 tác phẩm"));
    assert!(!html.contains(private_title) && !html.contains("Snapshot chưa công khai"));

    let (status, _, body) = call(&app, "GET", "/api/v1/works", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["works"].as_array().unwrap().len(), 1);
    assert!(body.contains(dev_seed::SAMPLE_TITLE) && !body.contains(private_title));

    let private_work = crate::create_test_draft(&vink, author())
        .await
        .unwrap()
        .work_id;
    for path in [
        format!("/tac-pham/{private_work}"),
        format!("/api/v1/works/{private_work}/publication"),
    ] {
        let (status, _, _) = call(&app, "GET", &path, None, None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "private work: {path}");
    }

    let (status, _, _) = call(
        &app,
        "GET",
        &format!("/tac-pham/{}", Uuid::now_v7()),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn no_publications_is_an_empty_collection_and_not_an_outage(pool: PgPool) {
    let app = app(&pool).await;
    sqlx::query("DELETE FROM publications")
        .execute(&pool)
        .await
        .unwrap();
    let (status, _, html) = call(&app, "GET", "/", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("Chưa có tác phẩm công khai."));
    assert!(!html.contains("Tạm thời chưa đọc được"));
    assert!(!html.contains(dev_seed::SAMPLE_TITLE) && !html.contains(dev_seed::DRAFT_ONLY_LINE));
    let (status, _, body) = call(&app, "GET", "/api/v1/works", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json(&body),
        json!({ "works": [], "filters": { "q": null, "tags": [] }, "next_cursor": null })
    );
    let (status, _, _) = call(
        &app,
        "GET",
        &format!("/w/{}/mau-mua-tren-pho-cu", dev_seed::SAMPLE_WORK),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Appoint through the operator owner; historical-grant controls seed the old rows explicitly.
async fn appoint(pool: &PgPool, actor: Uuid) -> Uuid {
    use vink_app::domain::discussion::moderation::GrantNote;
    use vink_app::persistence::{GrantOutcome, appoint_moderator};
    let result = appoint_moderator(
        pool,
        PrincipalId::from_uuid(actor),
        &GrantNote::parse("Moderator fixture").unwrap(),
        None,
    )
    .await
    .unwrap();
    match result {
        GrantOutcome::Granted(id) | GrantOutcome::Existing(id) => id,
    }
}

/// Sends a raw HTTP request with explicit headers and binary payload, returning status, response
/// headers and raw response bytes (used by Protobuf negotiation and refusal tests).
async fn send_raw_request(
    app: &Router,
    method: &str,
    path: &str,
    actor: Option<Uuid>,
    extra_headers: &[(&str, &str)],
    body: Vec<u8>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut request = Request::builder().method(method).uri(path);
    let staff = path.starts_with("/api/v1/staff/");
    if let Some(actor) = actor {
        request = if staff {
            request.header(
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{actor}"),
            )
        } else {
            request.header("x-test-principal", actor.to_string())
        };
    }
    for (name, value) in extra_headers {
        request = request.header(*name, *value);
    }
    let response = exchange(app, request.body(Body::from(body)).unwrap()).await;
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}
