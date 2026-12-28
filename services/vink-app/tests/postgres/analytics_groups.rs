//! Group and content rollups of the Staff analytics read model (#1031, Epic #971) on the #1026
//! fixture (`analytics_fixture`):
//!
//! - AC-01: the main groups, “Chưa phân loại” included, add up to the site rows day by day; group,
//!   theme and atom rows equal an oracle built from the raw rows;
//! - AC-03: the content windows equal an oracle over `work_first_publications`; `legacy` and
//!   `unknown` works never count as new and are counted as left out;
//! - AC-04: a merge, a retirement, an Admin override, a revision change and a withdrawn work all
//!   reach the rows at the next pass.
//!
//! The classification oracle is the domain projection discovery applies to a public work
//! (`classify_sources` over the catalog tree), fed by plain SQL reads, never the rollup's SQL view.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::PgPool;
use time::macros::datetime;
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use vink_app::application::classification::{ClassificationAuthority, OverrideTag};
use vink_app::domain::analytics::period;
use vink_app::domain::analytics::window::{OLD_AFTER_DAYS, Window};
use vink_app::domain::ids::TagId;
use vink_app::domain::taxonomy::{
    CatalogTree, Override, OverrideAction, OverrideKind, TagFacet, TagStatus, TreeNode, WorkTags,
    classify_sources,
};
use vink_app::persistence::analytics::{
    self, Bounds, Clock, ContentWindow, Pass, PassReport, windows,
};

use super::analytics_fixture::{SMALL, load, tag_id};
use super::taxonomy_v2::{merge, retire};
use super::*;

/// The fixture's anchor (12:00 on 10/12/2026 in Vietnam).
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);

async fn pass_at(pool: &PgPool, at: OffsetDateTime) -> PassReport {
    match analytics::pass(pool, Bounds::default(), Clock::At(at)).await {
        Ok(Pass::Done(report)) => report,
        other => panic!("pass did not complete: {other:?}"),
    }
}

fn tag(n: u32) -> TagId {
    TagId::parse(&tag_id(n)).unwrap()
}

/// A readable work's owner, main group and ascending root themes.
type Class = (Uuid, Option<Uuid>, Vec<Uuid>);

/// Every readable work's public classification, projected by the domain rule discovery uses
/// (`classify_sources` over the catalog tree, no AI set) from rows read with plain SQL: the bound
/// snapshot's tags in slot order and the effective overrides of the public revision.
async fn classes(pool: &PgPool) -> BTreeMap<Uuid, Class> {
    let id = TagId::from_uuid;
    type TagRow = (
        Uuid,
        String,
        Option<Uuid>,
        String,
        Option<Uuid>,
        Option<Uuid>,
    );
    let tags: Vec<TagRow> =
        sqlx::query_as("SELECT id, facet, parent_id, status, merged_into, successor_id FROM tags")
            .fetch_all(pool)
            .await
            .unwrap();
    let nodes = tags
        .into_iter()
        .map(|(tag, facet, parent, status, into, successor)| TreeNode {
            id: id(tag),
            facet: match facet.as_str() {
                "form" => TagFacet::Form,
                _ => TagFacet::Theme,
            },
            parent: parent.map(id),
            state: match status.as_str() {
                "active" => TagStatus::Active,
                "merged" => TagStatus::Merged {
                    into: id(into.unwrap()),
                },
                _ => TagStatus::Retired {
                    successor: successor.map(id),
                },
            },
        })
        .collect();
    let tree = CatalogTree::restore(nodes).unwrap();
    let works: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT p.work_id, w.owner_id, p.revision_id FROM readable_work_publications p
           JOIN works w ON w.id = p.work_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let snapshot_tags: Vec<(Uuid, i16, Uuid)> = sqlx::query_as(
        "SELECT p.work_id, s.slot, s.tag_id FROM readable_work_publications p
           JOIN work_metadata_snapshot_tags s ON s.snapshot_id = p.metadata_snapshot_id
          ORDER BY p.work_id, s.slot",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let overrides: Vec<(Uuid, Uuid, String)> =
        sqlx::query_as("SELECT revision_id, tag_id, action FROM revision_tag_overrides")
            .fetch_all(pool)
            .await
            .unwrap();
    let mut out = BTreeMap::new();
    for (work, owner, revision) in works {
        let mut form = None;
        let mut themes = Vec::new();
        for (_, slot, tag) in snapshot_tags.iter().filter(|row| row.0 == work) {
            if *slot == 0 {
                form = Some(id(*tag));
            } else {
                themes.push(id(*tag));
            }
        }
        let author = WorkTags::restore(form, themes).unwrap();
        let applied: Vec<Override> = overrides
            .iter()
            .filter(|row| row.0 == revision)
            .map(|(_, tag, action)| Override {
                tag: id(*tag),
                action: match action.as_str() {
                    "add" => OverrideAction::Add,
                    _ => OverrideAction::Exclude,
                },
            })
            .collect();
        let classification = classify_sources(&author, &[], &applied, &tree).unwrap();
        let themes: BTreeSet<Uuid> = classification
            .roots()
            .iter()
            .chain(classification.parents())
            .map(TagId::as_uuid)
            .collect();
        out.insert(
            work,
            (
                owner,
                classification.form().map(|f| f.as_uuid()),
                themes.into_iter().collect(),
            ),
        );
    }
    out
}

async fn view_rows(pool: &PgPool) -> BTreeMap<Uuid, Class> {
    let rows: Vec<(Uuid, Uuid, Option<Uuid>, Vec<Uuid>)> =
        sqlx::query_as("SELECT work_id, owner_id, form_id, themes FROM analytics_work_classes")
            .fetch_all(pool)
            .await
            .unwrap();
    rows.into_iter()
        .map(|(work, owner, form, themes)| (work, (owner, form, themes)))
        .collect()
}

/// Views, works and authors of one cell.
type Sums = (i64, i64, i64);

#[derive(Debug, Default, PartialEq, Eq)]
struct Rollup {
    site: BTreeMap<Date, Sums>,
    forms: BTreeMap<(Date, Option<Uuid>), Sums>,
    themes: BTreeMap<(Date, Uuid), Sums>,
    atoms: BTreeMap<(Date, Option<Uuid>, Vec<Uuid>), Sums>,
}

async fn rollup(pool: &PgPool) -> Rollup {
    let site: Vec<(Date, i64, i64, i64)> =
        sqlx::query_as("SELECT day, views, works, authors FROM analytics_view_days")
            .fetch_all(pool)
            .await
            .unwrap();
    let groups: Vec<(Date, String, Option<Uuid>, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, facet, tag_id, views, works, authors FROM analytics_view_group_days",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    type AtomRow = (Date, Option<Uuid>, Vec<Uuid>, i64, i64, i64);
    let atoms: Vec<AtomRow> = sqlx::query_as(
        "SELECT day, form_id, themes, views, works, authors FROM analytics_view_atom_days",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut out = Rollup {
        site: site
            .into_iter()
            .map(|(d, v, w, a)| (d, (v, w, a)))
            .collect(),
        ..Rollup::default()
    };
    for (day, facet, tag, v, w, a) in groups {
        match facet.as_str() {
            "form" => assert!(out.forms.insert((day, tag), (v, w, a)).is_none()),
            "theme" => assert!(out.themes.insert((day, tag.unwrap()), (v, w, a)).is_none()),
            other => panic!("facet {other}"),
        }
    }
    for (day, form, themes, v, w, a) in atoms {
        assert!(out.atoms.insert((day, form, themes), (v, w, a)).is_none());
    }
    out
}

#[derive(Default)]
struct Acc(i64, BTreeSet<Uuid>, BTreeSet<Uuid>);

impl Acc {
    fn add(&mut self, views: i64, work: Uuid, owner: Uuid) {
        self.0 += views;
        self.1.insert(work);
        self.2.insert(owner);
    }

    fn sums(&self) -> Sums {
        (self.0, self.1.len() as i64, self.2.len() as i64)
    }
}

fn done<K: Ord>(cells: BTreeMap<K, Acc>) -> BTreeMap<K, Sums> {
    cells.into_iter().map(|(k, acc)| (k, acc.sums())).collect()
}

/// The rollup the source implies on the computed days: per day, the readable works' views by
/// classification. Days are the site rows the pass wrote.
async fn oracle(pool: &PgPool) -> Rollup {
    let classes = classes(pool).await;
    let days: BTreeSet<Date> = sqlx::query_scalar("SELECT day FROM analytics_view_days")
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .collect();
    let rows: Vec<(Uuid, Date, i64)> =
        sqlx::query_as("SELECT work_id, day, views FROM work_view_days")
            .fetch_all(pool)
            .await
            .unwrap();
    let mut site: BTreeMap<Date, Acc> = days.iter().map(|d| (*d, Acc::default())).collect();
    let mut forms = BTreeMap::<_, Acc>::new();
    let mut themes = BTreeMap::<_, Acc>::new();
    let mut atoms = BTreeMap::<_, Acc>::new();
    for (work, day, views) in rows {
        let (Some((owner, form, work_themes)), true) = (classes.get(&work), days.contains(&day))
        else {
            continue;
        };
        site.get_mut(&day).unwrap().add(views, work, *owner);
        forms
            .entry((day, *form))
            .or_default()
            .add(views, work, *owner);
        for theme in work_themes {
            themes
                .entry((day, *theme))
                .or_default()
                .add(views, work, *owner);
        }
        atoms
            .entry((day, *form, work_themes.clone()))
            .or_default()
            .add(views, work, *owner);
    }
    Rollup {
        site: done(site),
        forms: done(forms),
        themes: done(themes),
        atoms: done(atoms),
    }
}

async fn assert_converged(pool: &PgPool) -> Rollup {
    assert_eq!(view_rows(pool).await, classes(pool).await);
    let rollup = rollup(pool).await;
    assert_eq!(rollup, oracle(pool).await);
    // The main groups partition every day's site row; the atoms do too.
    for (day, (views, _, _)) in &rollup.site {
        let grouped: i64 = rollup
            .forms
            .iter()
            .filter(|((d, _), _)| d == day)
            .map(|(_, c)| c.0)
            .sum();
        let atomised: i64 = rollup
            .atoms
            .iter()
            .filter(|((d, _, _), _)| d == day)
            .map(|(_, c)| c.0)
            .sum();
        assert_eq!((grouped, atomised), (*views, *views), "{day}");
    }
    rollup
}

/// A readable work with a form, views on the anchor's day and an earlier revision.
async fn work_with_earlier_revision(pool: &PgPool, skip: i64) -> (Uuid, Uuid, Uuid) {
    sqlx::query_as(
        "SELECT p.work_id, p.revision_id, r.id FROM readable_work_publications p
           JOIN work_view_days d ON d.work_id = p.work_id AND d.day = $1
           JOIN revisions r ON r.work_id = p.work_id AND r.id <> p.revision_id
          ORDER BY p.work_id OFFSET $2 LIMIT 1",
    )
    .bind(period::day_of(NOW))
    .bind(skip)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn add_child(vink: &Vink<PgStore>, work: Uuid, revision: Uuid, child: TagId) {
    let expected: i64 = sqlx::query_scalar(
        "SELECT coalesce((SELECT version FROM revision_tag_override_heads WHERE revision_id = $1), 1)",
    )
    .bind(revision)
    .fetch_one(vink.store().pool())
    .await
    .unwrap();
    let request = OverrideTag {
        expected_version: expected,
        work: work.to_string(),
        revision: revision.to_string(),
        tag: child.to_string(),
        kind: OverrideKind::Add,
        reason: "FIXTURE phân loại thống kê".into(),
    }
    .validate()
    .unwrap();
    vink.override_revision_tag(ClassificationAuthority::operator(), request)
        .await
        .unwrap();
}

/// AC-01: on the corpus, with Admin children on some revisions, the main groups (unclassified
/// included) add up to the site rows and the themes count each work once per root.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn groups_partition_the_site_by_the_public_classification(pool: PgPool) {
    load(&pool, SMALL).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    // “Tuổi thơ” lifts “Ký ức” on one work; “Mưa phùn” lifts “Mùa” on another.
    for (skip, child) in [(0, 0x21), (1, 0x22), (2, 0x21)] {
        let (work, revision, _) = work_with_earlier_revision(&pool, skip).await;
        add_child(&vink, work, revision, tag(child)).await;
    }
    pass_at(&pool, NOW).await;
    let first = assert_converged(&pool).await;

    let unclassified = first
        .forms
        .keys()
        .filter(|(_, form)| form.is_none())
        .count();
    assert!(unclassified > 0, "the corpus has unclassified works");
    let forms: BTreeSet<_> = first.forms.keys().filter_map(|(_, f)| *f).collect();
    assert_eq!(forms.len(), 3);
    // Themes are roots: a child the Admin added counts under its root, never as a row.
    let today = period::day_of(NOW);
    let themed: i64 = first
        .themes
        .iter()
        .filter(|((d, _), _)| *d == today)
        .map(|(_, c)| c.0)
        .sum();
    assert!(themed > 0);
    for child in [0x21, 0x22] {
        assert!(first.themes.keys().all(|(_, t)| *t != tag(child).as_uuid()));
    }
    // Retry: the same rows.
    pass_at(&pool, NOW).await;
    assert_eq!(rollup(&pool).await, first);
}

/// AC-04: a merged theme, a retired form, an Admin child, a revision change and a withdrawn work
/// reach the rows at the next pass; the old groups leave no row.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn groups_converge_after_reclassification_revision_change_and_withdrawal(pool: PgPool) {
    load(&pool, SMALL).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (child_work, child_revision, earlier) = work_with_earlier_revision(&pool, 0).await;
    add_child(&vink, child_work, child_revision, tag(0x21)).await;
    pass_at(&pool, NOW).await;
    let first = assert_converged(&pool).await;
    let que_huong = tag(0x16).as_uuid();
    let truyen_ngan = tag(3).as_uuid();
    assert!(first.themes.keys().any(|(_, t)| *t == que_huong));
    assert!(first.forms.keys().any(|(_, f)| *f == Some(truyen_ngan)));

    // “Quê hương” merges into “Gia đình”; “Truyện ngắn” retires (its works become unclassified).
    merge(&vink, tag(0x16), tag(0x11)).await.unwrap();
    retire(&vink, tag(3), None).await.unwrap();
    // The child's revision stops being public: the pointer moves to an earlier one.
    sqlx::query(
        "UPDATE publications SET revision_id = $2, generation = generation + 1 WHERE work_id = $1",
    )
    .bind(child_work)
    .bind(earlier)
    .execute(&pool)
    .await
    .unwrap();
    // A work with views today is withdrawn.
    let (gone, _, _) = work_with_earlier_revision(&pool, 3).await;
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();

    pass_at(&pool, NOW).await;
    let second = assert_converged(&pool).await;
    assert!(second.themes.keys().all(|(_, t)| *t != que_huong));
    assert!(second.forms.keys().all(|(_, f)| *f != Some(truyen_ngan)));
    assert!(
        second
            .atoms
            .keys()
            .all(|(_, f, themes)| { *f != Some(truyen_ngan) && !themes.contains(&que_huong) })
    );
    let classes = view_rows(&pool).await;
    assert!(!classes.contains_key(&gone));
    assert_ne!(second, first);
}

/// One window from the raw rows (see the migration's comment on `analytics_content_windows`).
async fn window_oracle(pool: &PgPool, window: Window) -> ContentWindow {
    type Row = (
        Uuid,
        Uuid,
        Option<String>,
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
    );
    let works: Vec<Row> = sqlx::query_as(
        "SELECT p.work_id, w.owner_id, f.provenance, f.first_published_at, f.legacy_published_at
           FROM readable_work_publications p
           JOIN works w ON w.id = p.work_id
           LEFT JOIN work_first_publications f ON f.work_id = p.work_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let views: Vec<(Uuid, i64)> =
        sqlx::query_as("SELECT work_id, views FROM work_view_days WHERE day BETWEEN $1 AND $2")
            .bind(window.first())
            .bind(window.last())
            .fetch_all(pool)
            .await
            .unwrap();
    let mut viewed: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (work, n) in views {
        *viewed.entry(work).or_default() += n;
    }
    let (start, end, old_until) = (window.start(), window.end(), window.old_until());
    assert_eq!(start - old_until, time::Duration::days(OLD_AFTER_DAYS));
    let (mut fresh, mut inexact, mut all, mut old, mut other) = (
        Acc::default(),
        0_u64,
        Acc::default(),
        Acc::default(),
        Acc::default(),
    );
    for (work, owner, provenance, first, legacy) in works {
        let exact = provenance.as_deref() == Some("exact");
        if exact && first.is_some_and(|at| start <= at && at < end) {
            fresh.add(1, work, owner);
        }
        match provenance.as_deref() {
            Some("unknown") => inexact += 1,
            Some("legacy") if legacy.is_some_and(|at| at >= start) => inexact += 1,
            _ => {}
        }
        let Some(&n) = viewed.get(&work) else {
            continue;
        };
        all.add(n, work, owner);
        let proven = match provenance.as_deref() {
            Some("exact") => first,
            Some("legacy") => legacy,
            _ => None,
        };
        if proven.is_some_and(|at| at <= old_until) {
            old.add(n, work, owner);
        } else {
            other.add(n, work, owner);
        }
    }
    let n = |x: usize| x as u64;
    ContentWindow {
        window,
        new_works: n(fresh.1.len()),
        new_authors: n(fresh.2.len()),
        inexact_works: inexact,
        viewed_works: n(all.1.len()),
        viewed_views: all.0 as u64,
        viewed_authors: n(all.2.len()),
        old_works: n(old.1.len()),
        old_views: old.0 as u64,
        old_authors: n(old.2.len()),
        other_authors: n(other.2.len()),
    }
}

/// AC-03: every window a pass computes equals the oracle; exact first publications count as new,
/// `legacy`/`unknown` ones never do and are counted as left out; older works need a proven date.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn content_windows_match_the_first_publications(pool: PgPool) {
    load(&pool, SMALL).await;
    let report = pass_at(&pool, NOW).await;
    let wanted = windows(period::day_of(NOW));
    assert_eq!(report.windows, wanted.len());
    // Read back in the order `windows` gives.
    let read = async || {
        let mut rows = analytics::read_content(&pool, &wanted, 2_000)
            .await
            .unwrap()
            .windows;
        rows.sort_by_key(|row| row.window);
        rows
    };
    let got = read().await;
    assert_eq!(got.len(), wanted.len());
    let mut expected = Vec::new();
    for window in &wanted {
        expected.push(window_oracle(&pool, *window).await);
    }
    assert_eq!(got, expected);
    // The corpus exercises every part: new works, works left out, older and newer works read.
    let month = expected.iter().find(|w| w.window.days() == 30).unwrap();
    assert!(month.new_works > 0 && month.inexact_works > 0, "{month:?}");
    assert!(
        month.old_works > 0 && month.old_works < month.viewed_works,
        "{month:?}"
    );

    // A withdrawn work leaves every window at the next pass.
    let (gone,): (Uuid,) = sqlx::query_as(
        "SELECT p.work_id FROM readable_work_publications p
           JOIN work_first_publications f ON f.work_id = p.work_id AND f.provenance = 'exact'
           JOIN work_view_days d ON d.work_id = p.work_id AND d.day = $1
          ORDER BY p.work_id LIMIT 1",
    )
    .bind(period::day_of(NOW))
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    pass_at(&pool, NOW).await;
    let mut after = Vec::new();
    for window in &wanted {
        after.push(window_oracle(&pool, *window).await);
    }
    assert_eq!(read().await, after);
    assert_ne!(after, expected);

    // A window no pass computed is absent, never zeros.
    let stale = Window::new(period::day_of(NOW) - time::Duration::days(3), 7).unwrap();
    let missing = analytics::read_content(&pool, &[stale], 2_000)
        .await
        .unwrap();
    assert!(missing.windows.is_empty());
}

/// The migration on a database that already holds data: rolled back, the group rows, the windows
/// and the classification view go and every other row stays; applied again, the next pass
/// rebuilds them from the source (derived data only).
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_groups_migration_rolls_back_and_reapplies_over_populated_data(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let before = assert_converged(&pool).await;
    let site_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM analytics_view_days")
        .fetch_one(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261229000000_analytics_groups.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let gone: (bool, bool, bool, bool, i64) = sqlx::query_as(
        "SELECT to_regclass('analytics_view_group_days') IS NULL,
                to_regclass('analytics_view_atom_days') IS NULL,
                to_regclass('analytics_content_windows') IS NULL,
                to_regclass('analytics_work_classes') IS NULL,
                (SELECT count(*) FROM analytics_view_days)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gone, (true, true, true, true, site_rows));

    sqlx::raw_sql(include_str!(
        "../../migrations/20261229000000_analytics_groups.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert!(rollup(&pool).await.forms.is_empty());
    pass_at(&pool, NOW).await;
    assert_eq!(assert_converged(&pool).await, before);
}

/// Even hundreds of published bot works with views cannot help a cell pass ANL-03.
/// Compare every retained group, atom and window with the same corpus minus those pointers.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn bot_works_do_not_open_cells_or_change_windows_even_after_republication(pool: PgPool) {
    use vink_app::domain::analytics::disclosure::{ViewsCell, disclose_views};
    load(&pool, SMALL).await;
    let bot = super::analytics_fixture::bot(&pool).await;
    sqlx::query("UPDATE works SET owner_id = $1 WHERE id::text < '8'")
        .bind(bot)
        .execute(&pool)
        .await
        .unwrap();

    // Three new days beyond the fixture anchor. Pick five works by two members
    // and a sixth by a third member, then add every bot work to every day.
    sqlx::query(
        "WITH authors AS (
             SELECT owner_id, array_agg(work_id ORDER BY work_id) AS ids
               FROM readable_work_publications JOIN works ON id = work_id
              WHERE owner_id <> $1 GROUP BY owner_id HAVING count(*) >= 3
              ORDER BY owner_id LIMIT 3
         ), numbered AS (
             SELECT row_number() OVER (ORDER BY owner_id)::int AS n, ids FROM authors
         ), samples(d, per_author) AS (
             VALUES (1, ARRAY[2,1,1]), (2, ARRAY[3,2,0]), (3, ARRAY[2,2,1])
         )
         INSERT INTO work_view_days (work_id, day, views)
         SELECT w.id, date '2026-12-10' + d, 7
           FROM works w JOIN readable_work_publications p ON p.work_id = w.id
          CROSS JOIN samples
          WHERE w.owner_id = $1 OR EXISTS (
             SELECT FROM numbered WHERE w.id = ANY(ids[1:per_author[n]]))",
    )
    .bind(bot)
    .execute(&pool)
    .await
    .unwrap();

    let end = NOW + time::Duration::days(3);
    let snapshot = async || {
        pass_at(&pool, end).await;
        let windows = analytics::read_content(&pool, &windows(period::day_of(end)), 2000)
            .await
            .unwrap()
            .windows;
        (rollup(&pool).await, windows)
    };
    let mixed = snapshot().await;
    for (offset, works, authors, visible) in [(1, 4, 3, false), (2, 5, 2, false), (3, 5, 3, true)] {
        let day = period::day_of(NOW) + time::Duration::days(offset);
        assert_eq!(mixed.0.site[&day], (7 * works, works, authors));
        let cell = |(v, w, a): Sums| ViewsCell {
            views: v as u64,
            works: w as u64,
            authors: a as u64,
        };
        let groups: Vec<_> = mixed
            .0
            .forms
            .iter()
            .filter(|((d, _), _)| *d == day)
            .map(|((_, key), value)| (*key, cell(*value)))
            .collect();
        assert_eq!(
            disclose_views(cell(mixed.0.site[&day]), &groups)
                .unwrap()
                .total_visible(),
            visible
        );
    }
    let removed = sqlx::query(
        "DELETE FROM publications p USING works w WHERE p.work_id = w.id AND w.owner_id = $1",
    )
    .bind(bot)
    .execute(&pool)
    .await
    .unwrap()
    .rows_affected();
    assert!(removed > 100);
    assert_eq!(mixed, snapshot().await);
    // Restore the pointers through the normal human-approval guard.
    sqlx::query(
        "INSERT INTO work_revision_moderation
             (work_id, revision_id, decision_version, moderation, provenance_kind, admin_actor,
              admin_verdict, admin_reason, review_level)
         SELECT w.id, wp.pointer_revision_id, 2, 'approved', 'admin',
                (SELECT id FROM principals WHERE kind = 'member' ORDER BY id LIMIT 1),
                'approve', 'Duyệt mẫu', 'moderator'
           FROM works w JOIN work_publications wp ON wp.work_id = w.id
          WHERE w.owner_id = $1 AND wp.pointer_revision_id IS NOT NULL",
    )
    .bind(bot)
    .execute(&pool)
    .await
    .unwrap();
    let restored = sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at, metadata_snapshot_id)
         SELECT w.id, wp.pointer_revision_id, 3, now(), m.id
           FROM works w JOIN work_publications wp ON wp.work_id = w.id
           LEFT JOIN work_metadata_snapshots m ON m.work_id = w.id
          WHERE w.owner_id = $1 AND wp.pointer_revision_id IS NOT NULL",
    ).bind(bot).execute(&pool).await.unwrap().rows_affected();
    assert_eq!(restored, removed);
    assert_eq!(mixed, snapshot().await);
}
