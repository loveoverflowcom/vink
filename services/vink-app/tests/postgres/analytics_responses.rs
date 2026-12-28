//! The `responses` source of the Staff analytics read model (#1032, Epic #971) on the #1026
//! fixture (`analytics_fixture`):
//!
//! - AC-01: the Top candidates and the comment days equal an oracle built from the raw rows with
//!   the public read rules (Thấm selected on the readable publication's revision; comments
//!   approved and not removed), also after a Thấm is withdrawn, a revision changes, a comment is
//!   removed and two works tie;
//! - AC-02: a work withdrawn or hidden after the pass leaves the read at once, with the worker
//!   stopped; so does a Thấm candidate whose public revision changed;
//! - AC-03: a deleted work or account stays out after a replay of an old pass's rows;
//! - AC-04: no statement of the source reads a saved work or a view count.

use std::collections::BTreeMap;

use sqlx::PgPool;
use time::macros::datetime;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;
use vink_app::domain::analytics::period::{self, RETAINED_DAYS};
use vink_app::domain::analytics::top::TOP_CANDIDATES;
use vink_app::domain::ids::WorkId;
use vink_app::persistence::analytics::responses::{
    self, Board, COMMENT_DAYS_SQL, ResponsesRead, ResponsesReport, TOP_READ_SQL, TOP_SQL,
};
use vink_app::persistence::analytics::{self, Bounds, Clock, Failure, Pass};
use vink_app::persistence::work_view;

use super::analytics_fixture::{SMALL, load};

/// The fixture's anchor (12:00 on 10/12/2026 in Vietnam).
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);

async fn pass_at(pool: &PgPool, at: OffsetDateTime) -> ResponsesReport {
    match responses::pass(pool, Bounds::default(), Clock::At(at)).await {
        Ok(Pass::Done(report)) => report,
        other => panic!("pass did not complete: {other:?}"),
    }
}

async fn read(pool: &PgPool) -> ResponsesRead {
    let days = period::DayRange::new(period::oldest_retained(NOW), period::day_of(NOW)).unwrap();
    responses::read_responses(pool, days, 2_000).await.unwrap()
}

/// A stored candidate: `(rank, work, revision, value, roots, replies)`.
type Stored = (i16, Uuid, Option<Uuid>, i64, Option<i64>, Option<i64>);

async fn stored(pool: &PgPool, board: &str) -> Vec<Stored> {
    sqlx::query_as(
        "SELECT rank, work_id, revision_id, value, roots, replies FROM analytics_top_works
          WHERE board = $1 ORDER BY rank",
    )
    .bind(board)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The public Thấm of every readable work, as the work page counts them, ranked.
async fn endorsed_oracle(pool: &PgPool) -> Vec<Stored> {
    let rows: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
        "SELECT p.work_id, p.revision_id, e.selected
           FROM readable_work_publications p
           JOIN work_endorsements e ON e.work_id = p.work_id AND e.revision_id = p.revision_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut counts: BTreeMap<(Uuid, Uuid), i64> = BTreeMap::new();
    for (work, revision, selected) in rows {
        if selected {
            *counts.entry((work, revision)).or_default() += 1;
        }
    }
    let mut ranked: Vec<((Uuid, Uuid), i64)> = counts.into_iter().collect();
    ranked.sort_by(|(a, x), (b, y)| y.cmp(x).then(a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(TOP_CANDIDATES)
        .enumerate()
        .map(|(i, ((work, revision), n))| (i as i16 + 1, work, Some(revision), n, None, None))
        .collect()
}

/// Every comment with what the public rule needs: `(work, kind, review, removal, created_at)`
/// for the threads of readable works.
async fn comments(pool: &PgPool) -> Vec<(Uuid, String, String, Option<String>, OffsetDateTime)> {
    sqlx::query_as(
        "SELECT t.work_id, c.kind, c.review, c.removal, c.created_at
           FROM comments c
           JOIN discussion_threads t ON t.id = c.thread_id
           JOIN readable_work_publications p ON p.work_id = t.work_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

fn public(review: &str, removal: &Option<String>) -> bool {
    review == "approved" && removal.is_none()
}

async fn commented_oracle(pool: &PgPool) -> Vec<Stored> {
    let mut counts: BTreeMap<Uuid, (i64, i64)> = BTreeMap::new();
    for (work, kind, review, removal, _) in comments(pool).await {
        if public(&review, &removal) {
            let entry = counts.entry(work).or_default();
            if kind == "root" {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
    }
    let mut ranked: Vec<(Uuid, (i64, i64))> = counts.into_iter().collect();
    ranked.sort_by(|(a, x), (b, y)| (y.0 + y.1).cmp(&(x.0 + x.1)).then(a.cmp(b)));
    ranked
        .into_iter()
        .take(TOP_CANDIDATES)
        .enumerate()
        .map(|(i, (work, (roots, replies)))| {
            (
                i as i16 + 1,
                work,
                None,
                roots + replies,
                Some(roots),
                Some(replies),
            )
        })
        .collect()
}

/// Public roots and replies of every retained day, by Vietnam day of creation, zeros included.
async fn days_oracle(pool: &PgPool) -> Vec<(Date, i64, i64)> {
    let oldest = period::oldest_retained(NOW);
    let today = period::day_of(NOW);
    let mut days: BTreeMap<Date, (i64, i64)> = BTreeMap::new();
    let mut day = oldest;
    while day <= today {
        days.insert(day, (0, 0));
        day = day.next_day().unwrap();
    }
    for (_, kind, review, removal, created_at) in comments(pool).await {
        if !public(&review, &removal) {
            continue;
        }
        if let Some(entry) = days.get_mut(&period::day_of(created_at)) {
            if kind == "root" {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
    }
    days.into_iter().map(|(day, (r, p))| (day, r, p)).collect()
}

async fn comment_days(pool: &PgPool) -> Vec<(Date, i64, i64)> {
    sqlx::query_as("SELECT day, roots, replies FROM analytics_comment_days ORDER BY day")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// The stored rows equal the oracle, and the read keeps every candidate (nothing left since).
async fn assert_converged(pool: &PgPool) {
    assert_eq!(stored(pool, "endorsed").await, endorsed_oracle(pool).await);
    assert_eq!(
        stored(pool, "commented").await,
        commented_oracle(pool).await
    );
    assert_eq!(comment_days(pool).await, days_oracle(pool).await);
    let read = read(pool).await;
    assert!(read.candidates.iter().all(|c| c.title.is_some()));
}

fn eligible(read: &ResponsesRead, board: Board) -> Vec<Uuid> {
    read.candidates
        .iter()
        .filter(|c| c.board == board && c.title.is_some())
        .map(|c| c.work)
        .collect()
}

/// A readable work and an earlier revision of it, among the Thấm candidates.
async fn candidate_with_earlier_revision(pool: &PgPool) -> (Uuid, Uuid) {
    sqlx::query_as(
        "SELECT t.work_id, r.id FROM analytics_top_works t
           JOIN readable_work_publications p ON p.work_id = t.work_id
           JOIN revisions r ON r.work_id = t.work_id AND r.id <> p.revision_id
          WHERE t.board = 'endorsed' ORDER BY t.rank, r.id LIMIT 1",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// AC-01: candidates and days equal the public read model over many works, after a retry, a Thấm
/// withdrawn, a revision change, a removed comment and a tie.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_responses_rollup_matches_the_public_read_model(pool: PgPool) {
    load(&pool, SMALL).await;
    let report = pass_at(&pool, NOW).await;
    assert_eq!(report.days, RETAINED_DAYS);
    assert_eq!(report.chunks, 3);
    assert_eq!(report.watermark, NOW);
    assert_eq!(
        report.candidates,
        (TOP_CANDIDATES as u64, TOP_CANDIDATES as u64),
        "the small corpus has more than K works with Thấm and with comments"
    );
    assert_converged(&pool).await;
    let first = stored(&pool, "endorsed").await;
    assert!(comment_days(&pool).await.iter().any(|d| d.1 > 0 && d.2 > 0));

    // Retry: the same rows.
    pass_at(&pool, NOW).await;
    assert_eq!(stored(&pool, "endorsed").await, first);

    // A tie: the leader loses Thấm until it equals the second; the lower work id ranks first.
    let (leader, second) = (first[0], first[1]);
    let surplus = leader.3 - second.3;
    sqlx::query(
        "UPDATE work_endorsements SET selected = false, version = version + 1,
                accepted_order = accepted_order + 1
          WHERE (work_id, revision_id, actor_id) IN (
                SELECT work_id, revision_id, actor_id FROM work_endorsements
                 WHERE work_id = $1 AND revision_id = $2 AND selected
                 ORDER BY actor_id LIMIT $3)",
    )
    .bind(leader.1)
    .bind(leader.2)
    .bind(surplus)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;
    let tied = stored(&pool, "endorsed").await;
    assert_eq!(tied[0].3, tied[1].3);
    assert!(tied[0].1 < tied[1].1, "ties rank by work id");

    // One more Thấm withdrawn: the former leader falls below the second.
    sqlx::query(
        "UPDATE work_endorsements SET selected = false, version = version + 1,
                accepted_order = accepted_order + 1
          WHERE (work_id, revision_id, actor_id) IN (
                SELECT work_id, revision_id, actor_id FROM work_endorsements
                 WHERE work_id = $1 AND revision_id = $2 AND selected
                 ORDER BY actor_id LIMIT 1)",
    )
    .bind(leader.1)
    .bind(leader.2)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;
    let after = stored(&pool, "endorsed").await;
    assert_eq!((after[0].1, after[0].3), (second.1, second.3));

    // A new public revision: Thấm on the old one no longer count.
    let (work, earlier) = candidate_with_earlier_revision(&pool).await;
    sqlx::query(
        "UPDATE publications SET revision_id = $2, generation = generation + 1 WHERE work_id = $1",
    )
    .bind(work)
    .bind(earlier)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;

    // A public comment removed by moderation leaves the Top and its day.
    let top = stored(&pool, "commented").await[0];
    let day_before = comment_days(&pool).await;
    let removed: OffsetDateTime = sqlx::query_scalar(
        "UPDATE comments SET removal = 'moderation', moderation_version = moderation_version + 1
          WHERE id = (SELECT c.id FROM comments c
                        JOIN discussion_threads t ON t.id = c.thread_id
                       WHERE t.work_id = $1 AND c.review = 'approved' AND c.removal IS NULL
                         AND c.created_at >= $2
                       ORDER BY c.id LIMIT 1)
         RETURNING created_at",
    )
    .bind(top.1)
    .bind(period::day_start(period::oldest_retained(NOW)))
    .fetch_one(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;
    let moved = stored(&pool, "commented")
        .await
        .into_iter()
        .find(|row| row.1 == top.1)
        .unwrap();
    assert_eq!(moved.3, top.3 - 1);
    let removed_day = period::day_of(removed);
    let before = day_before.iter().find(|d| d.0 == removed_day).unwrap();
    let after = comment_days(&pool).await;
    let after = after.iter().find(|d| d.0 == removed_day).unwrap();
    assert_eq!(before.1 + before.2 - 1, after.1 + after.2);
}

/// AC-02 and AC-03: candidates that left the public catalog after the pass are gone from the very
/// next read with the worker stopped; a replay of the old rows does not bring them back.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn works_that_leave_are_gone_at_the_next_read_and_stay_gone(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    type Row = (
        String,
        i16,
        Uuid,
        Option<Uuid>,
        i64,
        Option<i64>,
        Option<i64>,
    );
    let old_rows: Vec<Row> = sqlx::query_as(
        "SELECT board, rank, work_id, revision_id, value, roots, replies
               FROM analytics_top_works ORDER BY board, rank",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let endorsed = stored(&pool, "endorsed").await;
    let commented = stored(&pool, "commented").await;
    let withdrawn = endorsed[0].1;
    let hidden = commented[0].1;
    let deleted = endorsed
        .iter()
        .map(|row| row.1)
        .find(|work| *work != withdrawn && *work != hidden)
        .unwrap();
    // An author with a candidate among the comments, none of whose works were picked above.
    let retired: (Uuid, Uuid) = sqlx::query_as(
        "SELECT w.owner_id, w.id FROM analytics_top_works t JOIN works w ON w.id = t.work_id
          WHERE t.board = 'commented'
            AND w.owner_id NOT IN (SELECT owner_id FROM works WHERE id = ANY($1))
          ORDER BY t.rank LIMIT 1",
    )
    .bind(vec![withdrawn, hidden, deleted])
    .fetch_one(&pool)
    .await
    .unwrap();
    let (changed, earlier) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT t.work_id, r.id FROM analytics_top_works t
           JOIN readable_work_publications p ON p.work_id = t.work_id
           JOIN revisions r ON r.work_id = t.work_id AND r.id <> p.revision_id
           JOIN works w ON w.id = t.work_id
          WHERE t.board = 'endorsed' AND NOT t.work_id = ANY($1) AND w.owner_id <> $2
          ORDER BY t.rank, r.id LIMIT 1",
    )
    .bind(vec![withdrawn, hidden, deleted])
    .bind(retired.0)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Withdrawn after review: the pointer goes.
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(withdrawn)
        .execute(&pool)
        .await
        .unwrap();
    // Hidden by the owner's lifecycle while the pointer row is still there.
    sqlx::query(
        "UPDATE work_publications SET lifecycle = 'removed', audience = 'private',
                intent_revision_id = NULL, intent_generation = NULL, pointer_revision_id = NULL,
                pointer_intent_generation = NULL, generation = generation + 1
          WHERE work_id = $1",
    )
    .bind(hidden)
    .execute(&pool)
    .await
    .unwrap();
    // Deleted: the owner's erase in the deleting transaction.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(deleted)
        .execute(&mut *tx)
        .await
        .unwrap();
    work_view::erase_work(&mut tx, WorkId::from_uuid(deleted))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // The author's account is deleted: the fence alone retires every work of theirs.
    sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('fixture', $1::text, $1) ON CONFLICT DO NOTHING",
    )
    .bind(retired.0)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES (gen_random_uuid(), gen_random_uuid(), now(), $1)",
    )
    .bind(retired.0)
    .execute(&pool)
    .await
    .unwrap();
    // A new public revision of a Thấm candidate: the count was for the old one.
    sqlx::query(
        "UPDATE publications SET revision_id = $2, generation = generation + 1 WHERE work_id = $1",
    )
    .bind(changed)
    .bind(earlier)
    .execute(&pool)
    .await
    .unwrap();

    // No pass ran: the read alone drops them.
    let gone = [withdrawn, hidden, deleted, retired.1];
    let check = |read: &ResponsesRead| {
        let endorsed = eligible(read, Board::Endorsed);
        let commented = eligible(read, Board::Commented);
        for work in gone {
            assert!(
                !endorsed.contains(&work) && !commented.contains(&work),
                "{work}"
            );
        }
        assert!(!endorsed.contains(&changed));
        assert!(!endorsed.is_empty() && !commented.is_empty());
    };
    check(&read(&pool).await);

    // The next pass leaves none of them among the candidates...
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;
    let names: Vec<Uuid> = sqlx::query_scalar("SELECT work_id FROM analytics_top_works")
        .fetch_all(&pool)
        .await
        .unwrap();
    for work in gone {
        assert!(!names.contains(&work), "{work}");
    }

    // ...and an old pass's rows replayed on top do not bring them back.
    sqlx::query("DELETE FROM analytics_top_works")
        .execute(&pool)
        .await
        .unwrap();
    for (board, rank, work, revision, value, roots, replies) in &old_rows {
        sqlx::query(
            "INSERT INTO analytics_top_works
                 (board, rank, work_id, revision_id, value, roots, replies, computed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(board)
        .bind(rank)
        .bind(work)
        .bind(revision)
        .bind(value)
        .bind(roots)
        .bind(replies)
        .bind(NOW - Duration::minutes(10))
        .execute(&pool)
        .await
        .unwrap();
    }
    check(&read(&pool).await);
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;
}

/// AC-04: the job and the read never touch a saved work or a view count, by plan, not by name.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_responses_statements_read_no_saved_work_and_no_view_count(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let relations = async |sql: &str, binds: u8| -> Vec<String> {
        let explain = format!("EXPLAIN (FORMAT JSON) {sql}");
        let mut query = sqlx::query_scalar::<_, serde_json::Value>(sqlx::AssertSqlSafe(explain));
        match binds {
            0 => {}
            1 => query = query.bind(TOP_CANDIDATES as i64),
            _ => {
                let days = period::DayRange::new(period::day_of(NOW), period::day_of(NOW)).unwrap();
                let span = days.span().unwrap();
                query = query
                    .bind(days.first())
                    .bind(days.last())
                    .bind(span.start)
                    .bind(span.end)
                    .bind(period::DAY_OFFSET.whole_seconds());
            }
        }
        let mut tx = pool.begin().await.unwrap();
        let plan = query.fetch_one(&mut *tx).await.unwrap();
        tx.rollback().await.unwrap();
        let mut names = Vec::new();
        let mut stack = vec![plan];
        while let Some(node) = stack.pop() {
            match node {
                serde_json::Value::Object(map) => {
                    if let Some(serde_json::Value::String(name)) = map.get("Relation Name") {
                        names.push(name.clone());
                    }
                    stack.extend(map.into_iter().map(|(_, v)| v));
                }
                serde_json::Value::Array(items) => stack.extend(items),
                _ => {}
            }
        }
        names.sort();
        names.dedup();
        names
    };
    for (sql, binds) in [(TOP_READ_SQL, 0), (TOP_SQL, 1), (COMMENT_DAYS_SQL, 5)] {
        let names = relations(sql, binds).await;
        assert!(names.iter().any(|n| n == "publications"), "{names:?}");
        for name in &names {
            assert!(
                !name.contains("saved") && !name.starts_with("work_view"),
                "{name} in {names:?}"
            );
        }
    }
}

/// The source's own lease, retention and failure: days older than the retained ones are purged;
/// a locked candidate table fails this source only; a disabled job marks it too.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_responses_source_purges_fails_and_switches_on_its_own(pool: PgPool) {
    let oldest = period::oldest_retained(NOW);
    for back in 1..=3 {
        sqlx::query(
            "INSERT INTO analytics_comment_days (day, roots, replies, computed_at)
             VALUES ($1, 1, 1, now() - interval '1 day')",
        )
        .bind(oldest - Duration::days(back))
        .execute(&pool)
        .await
        .unwrap();
    }
    let report = pass_at(&pool, NOW).await;
    assert_eq!(report.purged, 3);
    assert_eq!(report.candidates, (0, 0));
    let days = comment_days(&pool).await;
    assert_eq!(days.len() as i64, RETAINED_DAYS);
    assert_eq!(days[0].0, oldest);
    assert!(days.iter().all(|d| d.1 == 0 && d.2 == 0));
    let state = async |source: &str| -> (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
        Option<String>,
    ) {
        sqlx::query_as(
            "SELECT coverage_from, watermark, failure FROM analytics_source_state WHERE source = $1",
        )
        .bind(source)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(
        state("responses").await,
        (Some(period::day_start(oldest)), Some(NOW), None)
    );
    // The views source is untouched by this pass.
    assert_eq!(state("views").await, (None, None, None));

    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE analytics_top_works IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    assert_eq!(
        responses::pass(
            &pool,
            Bounds::default(),
            Clock::At(NOW + Duration::minutes(5))
        )
        .await,
        Err(Failure::Lock)
    );
    blocker.rollback().await.unwrap();
    let (_, watermark, failure) = state("responses").await;
    assert_eq!((watermark, failure.as_deref()), (Some(NOW), Some("lock")));
    assert_eq!(state("views").await.2, None);
    let lease: Option<Uuid> = sqlx::query_scalar(
        "SELECT lease_holder FROM analytics_source_state WHERE source = 'responses'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(lease, None, "a failed pass releases its lease");

    analytics::mark_disabled(&pool).await.unwrap();
    let disabled: Vec<bool> = sqlx::query_scalar(
        "SELECT disabled_at IS NOT NULL FROM analytics_source_state ORDER BY source",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        disabled,
        [true, true, true, true],
        "contributors, identity_accounts, responses, views"
    );
    pass_at(&pool, NOW + Duration::minutes(10)).await;
    let (_, watermark, failure) = state("responses").await;
    assert_eq!(
        (watermark, failure),
        (Some(NOW + Duration::minutes(10)), None)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_responses_migration_rolls_back_and_reapplies_over_populated_data(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let owner: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM comments), (SELECT count(*) FROM work_endorsements)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    // Backouts run newest first: the contributors source (#1033) is rolled back before this one.
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20270102000000_analytics_accounts.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261231000000_analytics_contributors.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261230000000_analytics_responses.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let gone: (bool, bool, i64) = sqlx::query_as(
        "SELECT to_regclass('analytics_top_works') IS NULL,
                to_regclass('analytics_comment_days') IS NULL,
                (SELECT count(*) FROM analytics_source_state)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gone, (true, true, 1));
    // The views source still runs on the rolled-back schema.
    assert!(matches!(
        analytics::pass(&pool, Bounds::default(), Clock::At(NOW)).await,
        Ok(Pass::Done(_))
    ));

    for up in [
        include_str!("../../migrations/20261230000000_analytics_responses.sql"),
        include_str!("../../migrations/20261231000000_analytics_contributors.sql"),
    ] {
        sqlx::raw_sql(up).execute(&pool).await.unwrap();
    }
    assert!(stored(&pool, "endorsed").await.is_empty());
    pass_at(&pool, NOW).await;
    assert_converged(&pool).await;
    let after: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM comments), (SELECT count(*) FROM work_endorsements)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after, owner);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn bots_leave_both_boards_before_the_candidate_cut_but_not_member_discussion(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let comments = comment_days(&pool).await;
    let bot = super::analytics_fixture::bot(&pool).await;
    // Give the bot the entire previous Top K on both boards, not just the ten shown.
    let old: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE works SET owner_id = $1 WHERE id IN (SELECT work_id FROM analytics_top_works)
         RETURNING id",
    )
    .bind(bot)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(old.len() >= TOP_CANDIDATES);
    let stale = read(&pool).await;
    assert_eq!(stale.candidates.len(), 2 * TOP_CANDIDATES);
    assert!(stale.candidates.iter().all(|row| row.title.is_none()));

    pass_at(&pool, NOW).await;
    let fresh = read(&pool).await;
    for board in [Board::Endorsed, Board::Commented] {
        let rows = eligible(&fresh, board);
        assert_eq!(rows.len(), TOP_CANDIDATES);
        assert!(rows.iter().all(|id| !old.contains(id)));
    }
    assert_eq!(comment_days(&pool).await, comments);
}
