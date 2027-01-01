//! #1487 on real PostgreSQL: what every paged read takes from the shared read snapshot. Queries of
//! one read see one state, PostgreSQL refuses a write under it, and the connection goes back to the
//! pool as it came. The moderation queues' own `SET LOCAL` has its test in `moderation_queue.rs`.

use tracing::instrument::WithSubscriber;
use vink_app::application::discovery::DiscoverWorks;
use vink_app::domain::discussion::settings::CommentsMode;

use super::discussion::{discussion, published};
use super::*;

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_discussion_page_keeps_one_snapshot_across_a_concurrent_commit(pool: PgPool) {
    let vink = discussion(&pool).await;
    published(&vink, author(), None, "Gốc đã hiện").await;

    let mut writer = pool.begin().await.unwrap();
    let pid = backend_pid(&mut writer).await;
    sqlx::query("LOCK TABLE comments IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    let reader_pool = pool.clone();
    let reading = tokio::spawn(async move {
        Vink::new(PgStore::new(reader_pool))
            .public_discussion(sample_work(), None, None)
            .await
    });
    // The read has its thread settings and now waits for the comments.
    wait_blocked_by(&pool, pid).await;
    sqlx::query(
        "UPDATE discussion_threads SET comments_open = false,
                settings_generation = settings_generation + 1 WHERE work_id = $1",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .execute(&mut *writer)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE comments SET removal = 'author', body = NULL,
                moderation_version = moderation_version + 1",
    )
    .execute(&mut *writer)
    .await
    .unwrap();
    writer.commit().await.unwrap();

    let before = reading.await.unwrap().unwrap();
    assert_eq!(before.page().settings.mode(), CommentsMode::Open);
    assert_eq!(before.page().roots.len(), 1, "both queries read one state");
    let after = vink
        .public_discussion(sample_work(), None, None)
        .await
        .unwrap();
    assert_eq!(after.page().settings.mode(), CommentsMode::Closed);
    assert_eq!(after.page().roots.len(), 0);
}

/// The transaction settings a borrower of this connection would inherit.
async fn inherited(connection: &PgPool) -> (String, String, String) {
    sqlx::query_as(
        "SELECT current_setting('transaction_isolation'), current_setting('transaction_read_only'),
                current_setting('plan_cache_mode')",
    )
    .fetch_one(connection)
    .await
    .unwrap()
}

async fn probes(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM probe_rows")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_snapshot_read_refuses_a_write_and_returns_a_clean_connection(pool: PgPool) {
    let vink = discussion(&pool).await;
    published(&vink, author(), None, "Gốc đã hiện").await;
    // One connection, so the next borrower is always the one the read just returned.
    let pinned = PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let clean = inherited(&pinned).await;
    assert_eq!(
        (clean.0.as_str(), clean.1.as_str()),
        ("read committed", "off")
    );
    let reads = Vink::new(PgStore::new(pinned.clone()));
    let comments = reads.public_discussion(sample_work(), None, None).await;
    assert_eq!(comments.unwrap().page().roots.len(), 1);
    assert_eq!(inherited(&pinned).await, clean, "after a commit");
    let works = reads.discover_works(DiscoverWorks::default()).await;
    assert!(!works.unwrap().works.is_empty());
    assert_eq!(inherited(&pinned).await, clean, "after a commit");

    // The view both reads join now writes a row for every author it returns.
    let view: String =
        sqlx::query_scalar("SELECT pg_get_viewdef('public_author_attribution'::regclass)")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE probe_rows (at timestamptz NOT NULL DEFAULT now());
         CREATE FUNCTION probe_write() RETURNS boolean LANGUAGE plpgsql VOLATILE AS
         $$ BEGIN INSERT INTO probe_rows DEFAULT VALUES; RETURN true; END $$",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE OR REPLACE VIEW public_author_attribution AS
         SELECT shown.* FROM ({}) shown WHERE probe_write()",
        view.trim_end_matches(';')
    )))
    .execute(&pool)
    .await
    .unwrap();

    let (buffer, subscriber) = test_trace();
    async {
        let comments = reads.public_discussion(sample_work(), None, None).await;
        assert!(comments.is_err());
        assert_eq!(inherited(&pinned).await, clean, "after a refusal");
        let works = reads.discover_works(DiscoverWorks::default()).await;
        assert!(works.is_err());
        assert_eq!(inherited(&pinned).await, clean, "after a refusal");
    }
    .with_subscriber(subscriber)
    .await;
    let log = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
    let refusals = log
        .lines()
        .filter(|line| line.contains("ERROR") && line.contains("in a read-only transaction"))
        .count();
    assert_eq!(refusals, 2, "{log}");

    // Control: the same view does write outside a snapshot, on the same connection.
    assert_eq!(probes(&pool).await, 0);
    sqlx::query("SELECT count(*) FROM public_author_attribution")
        .execute(&pinned)
        .await
        .unwrap();
    assert!(probes(&pool).await > 0);
    pinned.close().await;
}
