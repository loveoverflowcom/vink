//! FIXTURE corpus of the Staff analytics sources (#1026, Epic #971), shared by the measurement in
//! `analytics_measure.rs` and the analytics slices after it (#1028–#1035).
//!
//! Every value is a function of [`SEED`], the row index and [`ANCHOR`]: no `random()`, no clock.
//! The same size therefore loads the same rows on every machine, which [`checksum`] proves. The
//! corpus covers what the metric dictionary distinguishes (docs/domains/analytics/metric-dictionary.md):
//!
//! - works that are public with an exact first publication, public with a `legacy` or `unknown`
//!   one, once public and withdrawn after review or removed by an admin (views kept, no pointer),
//!   and never public, each with its `work_publications` state;
//! - a form for 90% of public works and none for the rest ("Chưa phân loại"), 0–2 root themes
//!   (authors choose roots only, Q16; the catalog also holds two child themes);
//! - per-day views from the counting start (a mid-day instant, so the first day is partial) to
//!   the anchor's day, skewed by a per-work popularity, with totals and 24-hour receipts that
//!   agree with them;
//! - Thấm on the current and on earlier revisions, some withdrawn;
//! - root comments and replies in every review state, removed by moderation and by the author.
//!
//! The schema's own guards run, except two triggers: `initialize_first_publication` and
//! `record_first_publication` stamp `clock_timestamp()`, and `legacy`/`unknown` provenance is only
//! written by the history backfill. Both are disabled inside the loading transaction and the rows
//! are written to satisfy the table's CHECK; the triggers are enabled again before commit.

use sqlx::{AssertSqlSafe, PgPool};
use vink_app::domain::taxonomy::TagLabel;

/// Fixed seed of every derived value.
pub(super) const SEED: &str = "vink-analytics-971";
/// The fixture's "now": 12:00 on 10/12/2026 in Vietnam. Days are Vietnam days.
pub(super) const ANCHOR: &str = "2026-12-10 05:00:00+00";

/// One corpus size. Readers are four per author.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Size {
    pub name: &'static str,
    pub works: i64,
    pub authors: i64,
}

/// Roughly today's development catalog: every plan shape is visible but tables fit in cache.
pub(super) const SMALL: Size = Size {
    name: "small",
    works: 1_000,
    authors: 100,
};
/// A first-year target: per-day views pass 150 000 rows.
pub(super) const MEDIUM: Size = Size {
    name: "medium",
    works: 10_000,
    authors: 600,
};
/// Five times the target, to see where a plan changes shape.
pub(super) const LARGE: Size = Size {
    name: "large",
    works: 50_000,
    authors: 2_500,
};

pub(super) fn size(name: &str) -> Option<Size> {
    [SMALL, MEDIUM, LARGE].into_iter().find(|s| s.name == name)
}

/// Form tags (`a1…01`–`a1…03`), theme roots (`a1…11`–`a1…16`) and two child themes.
pub(super) const FORMS: [(u32, &str); 3] = [(1, "Thơ"), (2, "Tản văn"), (3, "Truyện ngắn")];
const THEMES: [(u32, &str, Option<u32>); 8] = [
    (0x11, "Gia đình", None),
    (0x12, "Ký ức", None),
    (0x13, "Đô thị", None),
    (0x14, "Mùa", None),
    (0x15, "Tình yêu", None),
    (0x16, "Quê hương", None),
    (0x21, "Tuổi thơ", Some(0x12)),
    (0x22, "Mưa phùn", Some(0x14)),
];

pub(super) fn tag_id(n: u32) -> String {
    format!("a1000000-0000-4000-8000-{n:012x}")
}

fn catalog_sql() -> String {
    let mut sql = String::new();
    let forms = FORMS.iter().map(|(n, text)| (*n, *text, None, "form"));
    let themes = THEMES
        .iter()
        .map(|(n, text, parent)| (*n, *text, *parent, "theme"));
    for (n, text, parent, facet) in forms.chain(themes) {
        let label = TagLabel::parse(text).unwrap();
        let slug = label.slug();
        let (id, label, slug) = (tag_id(n), label.as_str(), slug.as_str());
        let parent = parent.map_or("NULL".to_owned(), |p| format!("'{}'", tag_id(p)));
        sql.push_str(&format!(
            "INSERT INTO tags (id, facet, label, slug, status, parent_id)
             VALUES ('{id}', '{facet}', '{label}', '{slug}', 'active', {parent});
             INSERT INTO tag_names (slug, tag_id, kind) VALUES ('{slug}', '{id}', 'canonical');
             UPDATE tag_catalog SET version = version + 1;
             INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, slug, changed,
                                              authority, parent_id)
             SELECT version, 'create', '{id}', '{slug}', true, 'operator', {parent} FROM tag_catalog;\n"
        ));
    }
    sql
}

/// The loading statements, in order, for one size.
fn corpus_sql(size: Size) -> Vec<String> {
    let (works, authors) = (size.works, size.authors);
    let readers = authors * 4;
    let forms = FORMS.map(|(n, _)| format!("'{}'", tag_id(n))).join(",");
    let roots = THEMES
        .iter()
        .filter(|(_, _, parent)| parent.is_none())
        .map(|(n, _, _)| format!("'{}'", tag_id(*n)))
        .collect::<Vec<_>>();
    let root_count = roots.len();
    let roots = roots.join(",");
    vec![
        // h(k): a 60-bit deterministic hash of the seed and a key; u(k): the same in [0, 1).
        format!(
            "CREATE FUNCTION pg_temp.h(k text) RETURNS bigint LANGUAGE sql IMMUTABLE AS
             $$ SELECT ('x' || substr(md5('{SEED}:' || k), 1, 15))::bit(60)::bigint $$"
        ),
        "CREATE FUNCTION pg_temp.u(k text) RETURNS double precision LANGUAGE sql IMMUTABLE AS
         $$ SELECT pg_temp.h(k) / 1152921504606846976.0 $$"
            .to_owned(),
        format!(
            "CREATE FUNCTION pg_temp.id(k text) RETURNS uuid LANGUAGE sql IMMUTABLE AS
             $$ SELECT md5('{SEED}:' || k)::uuid $$"
        ),
        format!(
            "INSERT INTO principals (id, display_name, created_at)
             SELECT pg_temp.id('author' || a), 'Tác giả ' || a,
                    timestamptz '{ANCHOR}' - interval '600 days' + a * interval '1 hour'
               FROM generate_series(1, {authors}) AS a
             UNION ALL
             SELECT pg_temp.id('reader' || r), 'Người đọc ' || r,
                    timestamptz '{ANCHOR}' - interval '500 days' + r * interval '7 minutes'
               FROM generate_series(1, {readers}) AS r"
        ),
        // Class by n: 0–79 public/exact, 80–84 public/legacy, 85–86 public/unknown,
        // 87–89 withdrawn (exact, no pointer), 90–99 never public. Popularity 5..45.
        format!(
            "CREATE TEMP TABLE fx_work ON COMMIT DROP AS
             SELECT n, pg_temp.id('work' || n) AS work_id,
                    pg_temp.id('author' || (1 + floor({authors} * pg_temp.u('owner' || n) ^ 2)::bigint)) AS owner_id,
                    pg_temp.h('class' || n) % 100 AS class,
                    5 + pg_temp.h('pop' || n) % 41 AS pop,
                    1 + pg_temp.h('revs' || n) % 3 AS revs,
                    pg_temp.h('form' || n) % 10 AS form_pick,
                    CASE WHEN pg_temp.h('class' || n) % 100 BETWEEN 80 AND 84
                         THEN timestamptz '{ANCHOR}' - interval '500 days'
                              + (pg_temp.h('pub' || n) % (200 * 86400)) * interval '1 second'
                         ELSE timestamptz '{ANCHOR}' - interval '400 days'
                              + (pg_temp.h('pub' || n) % (399 * 86400)) * interval '1 second'
                    END AS pub_at
               FROM generate_series(1, {works}) AS n"
        ),
        "ALTER TABLE works DISABLE TRIGGER initialize_first_publication".to_owned(),
        "ALTER TABLE publications DISABLE TRIGGER record_first_publication".to_owned(),
        "INSERT INTO works (id, owner_id, created_at)
         SELECT work_id, owner_id, pub_at - interval '30 days' FROM fx_work"
            .to_owned(),
        // Revision i of revs; the last is the one the pointer binds.
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by, created_at)
         SELECT pg_temp.id('rev' || n || ':' || i), work_id, 'Tác phẩm ' || n || ' bản ' || i,
                '{\"format\":\"default\",\"source\":\"Một dòng.\"}'::jsonb,
                md5('h' || n || ':' || i) || md5('i' || n || ':' || i), owner_id,
                pub_at - (revs - i) * interval '5 days'
           FROM fx_work, generate_series(1, revs) AS i"
            .to_owned(),
        format!(
            "CREATE TEMP TABLE fx_meta ON COMMIT DROP AS
             SELECT n, work_id, pg_temp.id('snap' || n) AS snapshot,
                    (ARRAY[{forms}]::uuid[])[1 + form_pick / 3] AS form,
                    ARRAY(SELECT DISTINCT t FROM unnest(ARRAY[
                        (ARRAY[{roots}]::uuid[])[1 + pg_temp.h('t1' || n) % {root_count}],
                        (ARRAY[{roots}]::uuid[])[1 + pg_temp.h('t2' || n) % {root_count}]
                    ]::uuid[]) AS t
                    WHERE pg_temp.h('tn' || n) % 3 > 0 ORDER BY t) AS themes
               FROM fx_work WHERE class < 87 AND form_pick < 9"
        ),
        "INSERT INTO work_metadata_snapshots (id, work_id, metadata_version, digest)
         SELECT snapshot, work_id, 1, work_metadata_digest(form, themes) FROM fx_meta"
            .to_owned(),
        "INSERT INTO work_metadata_snapshot_tags (snapshot_id, slot, tag_id, facet)
         SELECT snapshot, 0, form, 'form' FROM fx_meta
         UNION ALL
         SELECT snapshot, t.slot::smallint, t.id, 'theme'
           FROM fx_meta, unnest(themes) WITH ORDINALITY AS t (id, slot)"
            .to_owned(),
        "INSERT INTO publications (work_id, revision_id, generation, published_at, metadata_snapshot_id)
         SELECT w.work_id, pg_temp.id('rev' || w.n || ':' || w.revs), 1, w.pub_at, m.snapshot
           FROM fx_work w LEFT JOIN fx_meta m USING (n) WHERE w.class < 87"
            .to_owned(),
        // The publication state the owner keeps beside the pointer (read by
        // `readable_work_publications`): public with the pointer; withdrawn after review (intent
        // kept, no pointer); class 89 removed by an admin (PUB-05 C); never public stays private.
        "INSERT INTO work_publications (work_id, audience, lifecycle, generation, intent_revision_id,
                                        intent_generation, pointer_revision_id, pointer_intent_generation,
                                        review_withdrawn_revision_id, review_withdrawn_intent_generation,
                                        ever_public, public_epoch, updated_at)
         SELECT work_id,
                CASE WHEN class < 89 THEN 'public' ELSE 'private' END,
                CASE WHEN class = 89 THEN 'removed' ELSE 'active' END,
                CASE WHEN class < 89 THEN 2 WHEN class = 89 THEN 3 ELSE 1 END,
                CASE WHEN class < 89 THEN pg_temp.id('rev' || n || ':' || revs) END,
                CASE WHEN class < 89 THEN 2 END,
                CASE WHEN class < 87 THEN pg_temp.id('rev' || n || ':' || revs) END,
                CASE WHEN class < 87 THEN 2 END,
                CASE WHEN class IN (87, 88) THEN pg_temp.id('rev' || n || ':' || revs) END,
                CASE WHEN class IN (87, 88) THEN 2 END,
                CASE WHEN class < 90 THEN ARRAY[pg_temp.id('rev' || n || ':' || revs)] ELSE '{}' END,
                CASE WHEN class < 90 THEN 1 ELSE 0 END,
                pub_at
           FROM fx_work"
            .to_owned(),
        "INSERT INTO work_first_publications (work_id, provenance, source, first_published_at,
                                              legacy_published_at)
         SELECT work_id,
                CASE WHEN class < 80 OR class BETWEEN 87 AND 89 THEN 'exact'
                     WHEN class < 85 THEN 'legacy' WHEN class < 87 THEN 'unknown'
                     ELSE 'never_public' END,
                CASE WHEN class < 80 OR class BETWEEN 87 AND 89 THEN 'pointer_insert'
                     WHEN class < 85 THEN 'existing_pointer' WHEN class < 87 THEN 'incomplete_history'
                     ELSE 'new_work' END,
                CASE WHEN class < 80 OR class BETWEEN 87 AND 89 THEN pub_at END,
                CASE WHEN class BETWEEN 80 AND 84 THEN pub_at END
           FROM fx_work"
            .to_owned(),
        "ALTER TABLE works ENABLE TRIGGER initialize_first_publication".to_owned(),
        "ALTER TABLE publications ENABLE TRIGGER record_first_publication".to_owned(),
        // Counting started at 15:17 Vietnam time 110 days before the anchor's day.
        format!(
            "INSERT INTO work_view_counting (singleton, started_at)
             VALUES (true, timestamptz '{ANCHOR}' - interval '110 days' + interval '3 hours 17 minutes')"
        ),
        // Views of works ever public, from the counting day (or first public day) to the
        // anchor's day; a withdrawn work stops 20 days after it went public.
        format!(
            "INSERT INTO work_view_days (work_id, day, views)
             SELECT w.work_id, d::date, 1 + pg_temp.h('vv' || w.n || ':' || d::date) % (1 + w.pop / 5)
               FROM fx_work w,
                    generate_series(
                        ((SELECT started_at FROM work_view_counting) AT TIME ZONE 'Asia/Ho_Chi_Minh')::date,
                        (timestamptz '{ANCHOR}' AT TIME ZONE 'Asia/Ho_Chi_Minh')::date,
                        interval '1 day') AS d
              WHERE w.class < 90
                AND d::date >= (w.pub_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date
                AND (w.class < 87 OR d::date <= (w.pub_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date + 20)
                AND pg_temp.h('vd' || w.n || ':' || d::date) % 100 < w.pop"
        ),
        format!(
            "INSERT INTO work_view_totals (work_id, views, updated_at)
             SELECT work_id, sum(views), timestamptz '{ANCHOR}' FROM work_view_days GROUP BY work_id"
        ),
        // Receipts of the last 24 hours: one `counted` per view of today, half of yesterday's,
        // plus `within_window` and `own_work` decisions. Each lies inside its day bucket.
        format!(
            "WITH today AS (SELECT (timestamptz '{ANCHOR}' AT TIME ZONE 'Asia/Ho_Chi_Minh')::date AS d),
             counted AS (
                SELECT v.work_id, v.day, i,
                       CASE WHEN v.day = today.d
                            THEN (v.day::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh')
                                 + (pg_temp.h('rt' || v.work_id || v.day || i) % (12 * 3600)) * interval '1 second'
                            ELSE timestamptz '{ANCHOR}' - interval '24 hours'
                                 + (pg_temp.h('rt' || v.work_id || v.day || i) % (12 * 3600)) * interval '1 second'
                       END AS decided_at
                  FROM work_view_days v, today, generate_series(1, v.views) AS i
                 WHERE v.day = today.d OR (v.day = today.d - 1 AND i % 2 = 0))
             INSERT INTO work_view_receipts (event_digest, work_id, verdict, basis_revision_id, decided_at)
             SELECT sha256(convert_to('{SEED}:evt:' || c.work_id || c.day || c.i || ':' || k, 'UTF8')),
                    c.work_id,
                    CASE WHEN k = 0 THEN 'counted' WHEN k = 1 THEN 'within_window' ELSE 'own_work' END,
                    p.revision_id, c.decided_at
               FROM counted c JOIN publications p USING (work_id),
                    generate_series(0, 2) AS k
              WHERE k = 0 OR (k = 1 AND c.i % 3 = 0)
                 OR (k = 2 AND pg_temp.h('ow' || c.work_id || c.day || c.i) % 17 = 0)"
        ),
        // A page opened while the work was not public: one `not_public` decision for a fifth of
        // the withdrawn and never-public works (no basis revision).
        format!(
            "INSERT INTO work_view_receipts (event_digest, work_id, verdict, basis_revision_id, decided_at)
             SELECT sha256(convert_to('{SEED}:np:' || n, 'UTF8')), work_id, 'not_public', NULL,
                    timestamptz '{ANCHOR}' - (pg_temp.h('np' || n) % 86400) * interval '1 second'
               FROM fx_work WHERE class >= 87 AND pg_temp.h('npw' || n) % 5 = 0"
        ),
        // Thấm: on the bound revision, and fewer on earlier ones; 15% withdrawn (odd version).
        format!(
            "INSERT INTO work_endorsements (work_id, revision_id, actor_id, selected, version,
                                            accepted_order, updated_at, cursor_key)
             SELECT w.work_id, pg_temp.id('rev' || w.n || ':' || i),
                    pg_temp.id('reader' || (1 + (w.n * 31 + j * 17) % {readers})),
                    s, CASE WHEN s THEN 2 ELSE 3 END, CASE WHEN s THEN 2 ELSE 3 END,
                    w.pub_at + (pg_temp.h('eu' || w.n || ':' || i || ':' || j) % 86400) * interval '1 second',
                    pg_temp.id('cursor' || w.n || ':' || i || ':' || j)
               FROM fx_work w, generate_series(1, w.revs) AS i,
                    generate_series(1, (pg_temp.h('en' || w.n || ':' || i) % (1 + w.pop / 3))::int
                                       / CASE WHEN i = w.revs THEN 1 ELSE 3 END) AS j,
                    LATERAL (SELECT pg_temp.h('es' || w.n || ':' || i || ':' || j) % 100 >= 15 AS s) AS sel
              WHERE w.class < 87
             ON CONFLICT DO NOTHING"
        ),
        "INSERT INTO discussion_threads (id, work_id, comments_open, settings_generation, created_at, updated_at)
         SELECT pg_temp.id('thread' || n), work_id, pg_temp.h('open' || n) % 10 > 0, 1, pub_at, pub_at
           FROM fx_work WHERE class < 90"
            .to_owned(),
        format!(
            "CREATE TEMP TABLE fx_root ON COMMIT DROP AS
             SELECT w.n, r, pg_temp.id('root' || w.n || ':' || r) AS id, pg_temp.id('thread' || w.n) AS thread,
                    w.pub_at + (pg_temp.h('rc' || w.n || ':' || r)
                               % greatest(1, extract(epoch FROM timestamptz '{ANCHOR}' - w.pub_at)::bigint))
                               * interval '1 second' AS created_at
               FROM fx_work w, generate_series(1, (pg_temp.h('cr' || w.n) % (1 + w.pop / 8))::int) AS r
              WHERE w.class < 90"
        ),
        format!(
            "INSERT INTO comments (id, thread_id, kind, root_id, root_kind, reply_to_id, replied_to_reply,
                                   author_id, body, review, removal, moderation_version, created_at,
                                   updated_at, admission_policy, admission_reason, body_format)
             SELECT id, thread, 'root', NULL::uuid, NULL::text, NULL::uuid, false,
                    pg_temp.id('reader' || (1 + pg_temp.h('ca' || id) % {readers})),
                    'Nhận xét FIXTURE.', 'pending', NULL, 1, created_at, created_at,
                    'premoderation.v1', 'policy_premoderation', 'plain'
               FROM fx_root
             UNION ALL
             SELECT pg_temp.id('reply' || n || ':' || r || ':' || q), thread, 'reply', id, 'root', NULL::uuid, false,
                    pg_temp.id('reader' || (1 + pg_temp.h('ca' || id || q) % {readers})),
                    'Phản hồi FIXTURE.', 'pending', NULL, 1,
                    created_at + q * interval '2 hours', created_at + q * interval '2 hours',
                    'premoderation.v1', 'policy_premoderation', 'plain'
               FROM fx_root, generate_series(1, (pg_temp.h('cq' || id) % 3)::int) AS q"
        ),
        // Review outcome by comment: 80% approved, 10% pending, 6% rejected, 2% removed by
        // moderation, 2% removed by the author.
        "UPDATE comments SET
             review = CASE WHEN pg_temp.h('cm' || id) % 100 BETWEEN 80 AND 89 THEN 'pending'
                           WHEN pg_temp.h('cm' || id) % 100 BETWEEN 90 AND 95 THEN 'rejected'
                           ELSE 'approved' END,
             removal = CASE WHEN pg_temp.h('cm' || id) % 100 IN (96, 97) THEN 'moderation'
                            WHEN pg_temp.h('cm' || id) % 100 IN (98, 99) THEN 'author' END,
             body = CASE WHEN pg_temp.h('cm' || id) % 100 IN (98, 99) THEN NULL ELSE body END,
             moderation_version = 2
         WHERE pg_temp.h('cm' || id) % 100 NOT BETWEEN 80 AND 89"
            .to_owned(),
    ]
}

/// Load one size in one transaction and analyze it.
/// The fixture's catalog alone (forms, roots and children), for tests that write rollup rows by
/// hand and need the tags' labels.
pub(super) async fn catalog(pool: &PgPool) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(AssertSqlSafe(catalog_sql()))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

pub(super) async fn load(pool: &PgPool, size: Size) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(AssertSqlSafe(catalog_sql()))
        .execute(&mut *tx)
        .await
        .unwrap();
    for statement in corpus_sql(size) {
        sqlx::raw_sql(AssertSqlSafe(statement.clone()))
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|e| panic!("{e}\n{statement}"));
    }
    tx.commit().await.unwrap();
    sqlx::query("ANALYZE").execute(pool).await.unwrap();
}

/// The canonical text of each analytics source, as `(table, rows, md5)`. Times are epoch seconds
/// so the server's time zone and version do not change the digest.
pub(super) const CHECKSUM_SQL: [(&str, &str); 11] = [
    ("works", "SELECT concat_ws(':', id, owner_id) FROM works"),
    (
        "publications",
        "SELECT concat_ws(':', work_id, revision_id, extract(epoch FROM published_at)::bigint,
                          coalesce(metadata_snapshot_id::text, '-'))
           FROM publications",
    ),
    (
        "work_publications",
        "SELECT concat_ws(':', work_id, audience, lifecycle, generation,
                          coalesce(pointer_revision_id::text, '-'))
           FROM work_publications",
    ),
    (
        "work_first_publications",
        "SELECT concat_ws(':', work_id, provenance,
                          coalesce(extract(epoch FROM first_published_at)::bigint, -1),
                          coalesce(extract(epoch FROM legacy_published_at)::bigint, -1))
           FROM work_first_publications",
    ),
    (
        "work_metadata_snapshot_tags",
        "SELECT concat_ws(':', snapshot_id, slot, tag_id, facet) FROM work_metadata_snapshot_tags",
    ),
    (
        "work_view_counting",
        "SELECT extract(epoch FROM started_at)::bigint::text FROM work_view_counting",
    ),
    (
        "work_view_days",
        "SELECT concat_ws(':', work_id, to_char(day, 'YYYY-MM-DD'), views) FROM work_view_days",
    ),
    (
        "work_view_totals",
        "SELECT concat_ws(':', work_id, views) FROM work_view_totals",
    ),
    (
        "work_view_receipts",
        "SELECT concat_ws(':', encode(event_digest, 'hex'), work_id, verdict,
                          extract(epoch FROM decided_at)::bigint)
           FROM work_view_receipts",
    ),
    (
        "work_endorsements",
        "SELECT concat_ws(':', work_id, revision_id, actor_id, selected, version)
           FROM work_endorsements",
    ),
    (
        "comments",
        "SELECT concat_ws(':', id, thread_id, kind, review, coalesce(removal, '-'),
                          extract(epoch FROM created_at)::bigint)
           FROM comments",
    ),
];

/// Rows and digest of every analytics source, then one digest over all of them.
pub(super) async fn checksum(pool: &PgPool) -> (Vec<(&'static str, i64, String)>, String) {
    let mut tables = Vec::new();
    for (table, select) in CHECKSUM_SQL {
        let (rows, digest): (i64, String) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT count(*), md5(coalesce(string_agg(r, '|' ORDER BY r COLLATE \"C\"), ''))
               FROM ({select}) AS t (r)"
        )))
        .fetch_one(pool)
        .await
        .unwrap();
        tables.push((table, rows, digest));
    }
    let all = tables
        .iter()
        .map(|(table, rows, digest)| format!("{table}:{rows}:{digest}"))
        .collect::<Vec<_>>()
        .join("\n");
    let total = format!("{:032x}", digest128(&all));
    (tables, total)
}

/// SHA-256 truncated to 128 bits: enough to name a corpus.
fn digest128(text: &str) -> u128 {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(text.as_bytes());
    u128::from_be_bytes(digest[..16].try_into().unwrap())
}

/// AC-01 of #1026: the small corpus loads to the same rows on every run. Rows per table are part
/// of the digest; a deliberate change to the fixture updates the constant.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn analytics_fixture_is_reproducible(pool: PgPool) {
    load(&pool, SMALL).await;
    let (tables, total) = checksum(&pool).await;
    for (table, rows, digest) in &tables {
        println!("{table}\t{rows}\t{digest}");
    }
    assert!(tables.iter().all(|(_, rows, _)| *rows > 0), "{tables:?}");
    assert_eq!(total, SMALL_CHECKSUM, "{tables:#?}");
}

/// Digest of [`SMALL`], printed by the test above.
const SMALL_CHECKSUM: &str = "640b1ce6bd616b7f49a0aec152f7ed20";

/// A real App principal with its required automation binding. No Identity credential.
pub(super) async fn bot(pool: &PgPool) -> uuid::Uuid {
    use vink_app::domain::principal::PenName;
    use vink_app::persistence::{PgStore, bot};
    bot::create(
        &PgStore::new(pool.clone()),
        uuid::Uuid::new_v4(),
        &PenName::parse("Bot thống kê").unwrap(),
    )
    .await
    .unwrap()
    .bound
    .principal
    .as_uuid()
}
