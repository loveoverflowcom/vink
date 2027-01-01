//! #1487 on real PostgreSQL: a broken stored value is one ERROR line that names the module which
//! found it. Another domain's name, a second copy of the detail and the author's text stay out.

use std::future::Future;

use tokio::sync::watch;
use tracing::instrument::WithSubscriber;
use vink_app::application::catalog::CuratorAuthority;
use vink_app::application::drafts::SearchDrafts;
use vink_app::application::ports::{AuthorPublicationStore, StoreError};
use vink_app::domain::ids::TagId;
use vink_app::domain::taxonomy::{CatalogChange, CatalogCommand, TagFacet, TagLabel};
use vink_app::persistence::{change_catalog, reputation};
use vink_worker::evaluation_worker::EvaluationWorker;

use super::discussion::{discussion, published};
use super::*;

/// Text only its author may read. No log line may carry it.
const PRIVATE: &str = "MARKER-1487 chỉ tác giả đọc";

/// Runs `read` and returns its answer with every ERROR line it logged.
async fn errors_of<T>(read: impl Future<Output = T>) -> (T, Vec<String>) {
    let (buffer, subscriber) = test_trace();
    let answer = read.with_subscriber(subscriber).await;
    (answer, lines(&buffer, "ERROR"))
}

fn lines(buffer: &std::sync::Mutex<Vec<u8>>, level: &str) -> Vec<String> {
    String::from_utf8(buffer.lock().unwrap().clone())
        .unwrap()
        .lines()
        .filter(|line| line.trim_start().starts_with(level))
        .map(str::to_owned)
        .collect()
}

/// One line, naming `source` and what is broken. Only Discussion's own faults may say so.
#[track_caller]
fn assert_one_fault(lines: &[String], source: &str, what: &str) {
    assert_eq!(lines.len(), 1, "one line per fault: {lines:#?}");
    let line = &lines[0];
    assert!(line.contains(&format!("source={source}:")), "{line}");
    assert!(line.contains(what), "{line}");
    assert_eq!(
        line.to_lowercase().contains("discussion"),
        source == "discussion.rs",
        "{line}"
    );
    assert!(!line.contains("MARKER-1487"), "{line}");
}

async fn sql(pool: &PgPool, statements: &'static str) {
    sqlx::raw_sql(statements).execute(pool).await.unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_broken_reputation_row_is_reported_by_reputation(pool: PgPool) {
    sql(
        &pool,
        "ALTER TABLE reputation_activation DROP CONSTRAINT reputation_activation_epoch;
         UPDATE reputation_activation SET active = true, epoch = 0",
    )
    .await;
    let (answer, errors) = errors_of(reputation::activation(&pool)).await;
    assert_eq!(
        answer,
        Err(StoreError::Integrity(
            "stored reputation activation: 0".into()
        ))
    );
    assert_one_fault(&errors, "reputation.rs", "stored reputation activation: 0");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_broken_tag_is_reported_by_taxonomy(pool: PgPool) {
    let vink = seeded(&pool).await;
    let expected = vink.catalog_listing().await.unwrap().version;
    change_catalog(
        &pool,
        CuratorAuthority::operator(),
        &CatalogCommand {
            expected,
            change: CatalogChange::Create {
                id: TagId::generate(),
                facet: TagFacet::Theme,
                label: TagLabel::parse("Biển").unwrap(),
                description: None,
                parent: None,
            },
        },
    )
    .await
    .unwrap();
    // Replica mode skips the trigger that ties a tag change to a catalog version.
    sql(
        &pool,
        "BEGIN; SET LOCAL session_replication_role = replica;
         UPDATE tags SET label = label || ' ' WHERE label = 'Biển'; COMMIT",
    )
    .await;
    let (answer, errors) = errors_of(vink.catalog_listing()).await;
    assert!(answer.is_err());
    assert_one_fault(&errors, "taxonomy/mod.rs", "stored tag label");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_broken_comment_is_reported_by_discussion(pool: PgPool) {
    let vink = discussion(&pool).await;
    published(&vink, author(), None, PRIVATE).await;
    sql(
        &pool,
        "ALTER TABLE comments DROP CONSTRAINT comments_body_format_check;
         UPDATE comments SET body_format = 'corrupt'",
    )
    .await;
    let (answer, errors) = errors_of(vink.public_discussion(sample_work(), None, None)).await;
    assert!(answer.is_err());
    assert_one_fault(&errors, "discussion.rs", "stored comment format: corrupt");
}

/// A work waiting for its evaluation whose stored audience generation is below the first one.
async fn work_with_a_broken_generation(pool: &PgPool) -> WorkId {
    let vink = seeded(pool).await;
    let work = create_test_draft(&vink, author()).await.unwrap().work_id;
    vink.save_draft(author(), save(work, 1, "Bản mới", doc(&[&[PRIVATE]])))
        .await
        .unwrap();
    let captured = vink
        .capture_snapshot(author(), work, "snapshot-1487", 2, 1)
        .await
        .unwrap();
    vink.request_public(author(), work, "public-1487", captured.revision_id, 1)
        .await
        .unwrap();
    sql(
        pool,
        "DO $$ DECLARE rule text; BEGIN
           FOR rule IN SELECT conname FROM pg_constraint
                        WHERE conrelid = 'work_publications'::regclass AND contype = 'c' LOOP
             EXECUTE format('ALTER TABLE work_publications DROP CONSTRAINT %I', rule);
           END LOOP;
         END $$;
         UPDATE work_publications SET generation = 0, intent_generation = 0
          WHERE intent_revision_id IS NOT NULL",
    )
    .await;
    work
}

/// Before #1487 this answered 500 and left nothing for the operator to read.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_broken_publication_fact_is_reported_by_the_shared_reader(pool: PgPool) {
    let work = work_with_a_broken_generation(&pool).await;
    let store = PgStore::new(pool.clone());
    let (answer, errors) =
        errors_of(store.load_author_publication_state(author().unwrap(), work)).await;
    assert!(
        matches!(answer, Err(StoreError::Integrity(_))),
        "{answer:?}"
    );
    assert_one_fault(&errors, "work_state.rs", "generation invalid: 0");
}

/// The worker adds its own decision to the store's line and does not repeat the detail.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_worker_reports_its_failed_pass_without_repeating_the_fault(pool: PgPool) {
    work_with_a_broken_generation(&pool).await;
    let (buffer, subscriber) = test_trace();
    let (stop, stopped) = watch::channel(false);
    let worker = EvaluationWorker::new(pool.clone(), EvaluationWorker::test_settings(), None);
    let failed = async {
        while !lines(&buffer, "ERROR")
            .iter()
            .any(|line| line.contains("evaluation worker pass error"))
        {
            tokio::time::sleep(POLL).await;
        }
        stop.send(true).unwrap();
    };
    tokio::time::timeout(
        WAIT_DEADLINE,
        async { tokio::join!(worker.run(stopped), failed) }.with_subscriber(subscriber),
    )
    .await
    .unwrap_or_else(|_| {
        panic!(
            "the pass fails on the broken job: {:#?}",
            lines(&buffer, "INFO")
        )
    });
    let errors = lines(&buffer, "ERROR");
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_one_fault(&errors[..1], "work_state.rs", "generation invalid: 0");
    assert!(!errors[1].contains("generation invalid"), "{}", errors[1]);
    assert!(
        errors[1].contains("storage integrity error"),
        "{}",
        errors[1]
    );
}

/// The shared reader of stored content names the domain that asked for it. A list that only
/// decorates its rows with an excerpt keeps the row and reports nothing.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_drifted_title_is_reported_by_its_reader_and_not_by_a_decorated_list(pool: PgPool) {
    let vink = seeded(&pool).await;
    let work = create_test_draft(&vink, author()).await.unwrap().work_id;
    vink.save_draft(author(), save(work, 1, PRIVATE, doc(&[&[PRIVATE]])))
        .await
        .unwrap();
    sqlx::query("UPDATE working_drafts SET title = 'Tên lệch' WHERE work_id = $1")
        .bind(work.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let (draft, errors) = errors_of(vink.load_draft(author(), work)).await;
    assert_eq!(draft, Err(DraftError::Internal));
    assert_one_fault(&errors, "postgres.rs", "stored title");

    let (listed, errors) =
        errors_of(vink.search_author_works(author(), SearchDrafts::default())).await;
    let card = listed
        .unwrap()
        .works
        .into_iter()
        .find(|card| card.work_id == work)
        .expect("the card stays");
    assert_eq!(card.excerpt, None);
    assert_eq!(errors, Vec::<String>::new());
}
