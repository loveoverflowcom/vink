//! Catalog lookup cost before/after #736 on one fixture and one configuration. Not a pass/fail
//! test: run by hand and keep the printed table as evidence.
//!
//! ```bash
//! cargo test -p vink-app --test postgres -- --ignored --nocapture taxonomy_bench
//! ```
//!
//! "Before" is the #97 path, rebuilt here exactly: one read-only snapshot loading every active tag
//! and every alias of an active tag, then the Rust ranking/sort (`rank_matches`, catalog order)
//! and a 200-item cut. "After" is the production store (`CatalogReadStore`): one bounded statement
//! filtered, ranked and limited in PostgreSQL. The fixture grows in place (200 → 2 000 → 20 000
//! tags) with the same shape: 2 forms, ~10% roots, children spread unevenly over the roots (the
//! first root holds a third of them), and an alias for every third tag.

use std::time::Instant;

use sqlx::{AssertSqlSafe, Row};
use vink_app::application::ports::CatalogReadStore;
use vink_app::domain::ids::TagId;
use vink_app::domain::taxonomy::{
    CatalogScope, CatalogTag, TagAlias, TagDescription, TagFacet, TagLabel, TagQuery, TagSlug,
    TagStatus, catalog_order, rank_matches,
};

use super::*;

const SYLLABLES: [&str; 24] = [
    "an", "bình", "ca", "dao", "đêm", "gia", "hoa", "hương", "kỷ", "lam", "mây", "mẹ", "nhà",
    "phố", "quê", "sông", "thu", "tình", "trăng", "uyên", "vọng", "xa", "yên", "ước",
];

fn label_of(n: usize) -> String {
    // Distinct, pronounceable labels: three syllables plus a number keep slugs unique.
    let a = SYLLABLES[n % SYLLABLES.len()];
    let b = SYLLABLES[(n / SYLLABLES.len()) % SYLLABLES.len()];
    let c = SYLLABLES[(n / (SYLLABLES.len() * SYLLABLES.len())) % SYLLABLES.len()];
    let mut text = format!("{a} {b} {c} {n}");
    if let Some(first) = text.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// Grows the catalog to `total` tags in one transaction, one audited version step per tag (the
/// schema requires an audit row naming every written tag).
async fn grow(pool: &PgPool, from: usize, total: usize) {
    let mut sql = String::from("BEGIN;\n");
    let id_of = |n: usize| Uuid::from_u128(0x7000_0000_0000_4000_8000_0000_0000_0000 + n as u128);
    for n in from..total {
        let label = TagLabel::parse(&label_of(n)).unwrap();
        let slug = label.slug();
        let id = id_of(n);
        // Fixed roles whatever the size: two forms, a root every tenth index (10k + 2), and
        // children: a third under the first root, the rest under the latest root before them.
        let (facet, parent) = match n {
            0 | 1 => ("form", None),
            _ if n % 10 == 2 => ("theme", None),
            _ if n % 3 == 0 => ("theme", Some(id_of(2))),
            _ => ("theme", Some(id_of((n - 3) / 10 * 10 + 2))),
        };
        let parent_sql = parent.map_or("NULL".to_owned(), |p: Uuid| format!("'{p}'"));
        sql.push_str(&format!(
            "INSERT INTO tags (id, facet, label, slug, status, parent_id)
             VALUES ('{id}', '{facet}', '{}', '{}', 'active', {parent_sql});
             INSERT INTO tag_names (slug, tag_id, kind) VALUES ('{}', '{id}', 'canonical');
             UPDATE tag_catalog SET version = version + 1;
             INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, slug, changed,
                                              authority, parent_id)
             SELECT version, 'create', '{id}', '{}', true, 'operator', {parent_sql} FROM tag_catalog;\n",
            label.as_str(),
            slug.as_str(),
            slug.as_str(),
            slug.as_str(),
        ));
        if n % 3 == 1 {
            let alias = TagLabel::parse(&format!("Bí danh {n}")).unwrap();
            sql.push_str(&format!(
                "INSERT INTO tag_names (slug, tag_id, kind, alias_label)
                 VALUES ('{}', '{id}', 'alias', '{}');
                 UPDATE tag_catalog SET version = version + 1;
                 INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, slug, changed,
                                                  authority)
                 SELECT version, 'alias', '{id}', '{}', true, 'operator' FROM tag_catalog;\n",
                alias.slug().as_str(),
                alias.as_str(),
                alias.slug().as_str(),
            ));
        }
    }
    sql.push_str("COMMIT;\n");
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

/// The #97 read, verbatim in effect: every active tag and every alias of an active tag.
async fn before_load(pool: &PgPool) -> (Vec<CatalogTag>, Vec<TagAlias>, usize) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .unwrap();
    let rows = sqlx::query(
        "SELECT id, facet, label, slug, description FROM tags WHERE status = 'active' ORDER BY id",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let names = sqlx::query(
        "SELECT n.slug, n.tag_id, n.alias_label FROM tag_names n JOIN tags t ON t.id = n.tag_id
          WHERE n.kind = 'alias' AND t.status = 'active' ORDER BY n.slug",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let transferred = rows.len() + names.len();
    let tags = rows
        .iter()
        .map(|row| {
            let label = TagLabel::parse(row.get::<&str, _>("label")).unwrap();
            let facet = match row.get::<&str, _>("facet") {
                "form" => TagFacet::Form,
                _ => TagFacet::Theme,
            };
            let description = row
                .get::<Option<&str>, _>("description")
                .map(|d| TagDescription::parse(d).unwrap());
            CatalogTag::restore(
                TagId::from_uuid(row.get("id")),
                facet,
                label.clone(),
                TagSlug::parse(row.get::<&str, _>("slug")).unwrap(),
                description,
                TagStatus::Active,
            )
            .unwrap()
        })
        .collect();
    let aliases = names
        .iter()
        .map(|row| {
            let label = TagLabel::parse(row.get::<&str, _>("alias_label")).unwrap();
            TagAlias::restore(
                label,
                TagSlug::parse(row.get::<&str, _>("slug")).unwrap(),
                TagId::from_uuid(row.get("tag_id")),
            )
            .unwrap()
        })
        .collect();
    (tags, aliases, transferred)
}

fn summary(mut samples: Vec<f64>) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    let median = samples[samples.len() / 2];
    let p95 = samples[(samples.len() * 95 / 100).min(samples.len() - 1)];
    (median, p95)
}

async fn explain_rows(pool: &PgPool, sql: &str) -> (i64, i64) {
    // Rows read by scans and shared buffers touched, from EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON).
    let plan: serde_json::Value = sqlx::query_scalar(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {sql}"
    )))
    .fetch_one(pool)
    .await
    .unwrap();
    fn walk(node: &serde_json::Value, rows: &mut i64, buffers: &mut i64) {
        let kind = node["Node Type"].as_str().unwrap_or_default();
        if kind.contains("Scan") {
            let loops = node["Actual Loops"].as_i64().unwrap_or(1);
            *rows += node["Actual Rows"].as_i64().unwrap_or(0) * loops
                + node["Rows Removed by Filter"].as_i64().unwrap_or(0);
        }
        if let Some(children) = node["Plans"].as_array() {
            for child in children {
                walk(child, rows, buffers);
            }
        }
        let _ = buffers;
    }
    let root = &plan[0]["Plan"];
    let mut rows = 0;
    let mut buffers = 0;
    walk(root, &mut rows, &mut buffers);
    let hit = root["Shared Hit Blocks"].as_i64().unwrap_or(0)
        + root["Shared Read Blocks"].as_i64().unwrap_or(0);
    (rows, hit)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "benchmark: run by hand with --ignored --nocapture"]
async fn taxonomy_bench_catalog_list_and_suggest_before_and_after(pool: PgPool) {
    seed(&pool).await;
    let store = PgStore::new(pool.clone());
    const RUNS: usize = 30;
    let queries = ["t", "an", "tình mẹ", "bí danh 4", "sông"];
    println!(
        "| tags | names | operation | before median/p95 ms | before rows moved | after median/p95 ms | after rows read (scan) | after buffers |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut from = 0;
    for total in [200usize, 2_000, 20_000] {
        grow(&pool, from, total).await;
        from = total;
        sqlx::raw_sql("ANALYZE tags; ANALYZE tag_names;")
            .execute(&pool)
            .await
            .unwrap();
        let names: i64 = sqlx::query_scalar("SELECT count(*) FROM tag_names")
            .fetch_one(&pool)
            .await
            .unwrap();
        // List: the desk's `facet=theme` (before: every active theme; after: roots only).
        let mut before = Vec::new();
        let mut moved = 0;
        for _ in 0..RUNS {
            let start = Instant::now();
            let (tags, _, transferred) = before_load(&pool).await;
            let mut tags: Vec<CatalogTag> = tags
                .into_iter()
                .filter(|t| t.facet() == TagFacet::Theme)
                .collect();
            tags.sort_by_cached_key(catalog_order);
            tags.truncate(200);
            before.push(start.elapsed().as_secs_f64() * 1000.0);
            moved = transferred;
        }
        let mut after = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            let slice = store
                .catalog_slice(
                    CatalogScope::Roots {
                        facet: Some(TagFacet::Theme),
                    },
                    None,
                    200,
                )
                .await
                .unwrap();
            assert!(slice.tags.len() <= 200);
            after.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let (rows, buffers) = explain_rows(
            &pool,
            "SELECT id FROM tags WHERE status = 'active' AND parent_id IS NULL
               AND ('theme'::text IS NULL OR facet = 'theme')
             ORDER BY facet, search_key COLLATE \"C\", slug COLLATE \"C\", id LIMIT 201",
        )
        .await;
        let (bm, bp) = summary(before);
        let (am, ap) = summary(after);
        println!(
            "| {total} | {names} | list theme | {bm:.2}/{bp:.2} | {moved} | {am:.2}/{ap:.2} | {rows} | {buffers} |"
        );
        for q in queries {
            let query = TagQuery::parse(q).unwrap();
            let mut before = Vec::new();
            for _ in 0..RUNS {
                let start = Instant::now();
                let (tags, aliases, _) = before_load(&pool).await;
                let found = rank_matches(&query, &tags, &aliases, 10);
                assert!(found.len() <= 10);
                before.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            let mut after = Vec::new();
            for _ in 0..RUNS {
                let start = Instant::now();
                let found = store
                    .tag_suggestions(&query, CatalogScope::Roots { facet: None }, 10)
                    .await
                    .unwrap();
                assert!(found.len() <= 10);
                after.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            let key = query.key().as_str().to_owned();
            let exact = query
                .exact()
                .map_or("NULL".to_owned(), |s| format!("'{}'", s.as_str()));
            let (rows, buffers) = explain_rows(
                &pool,
                &format!(
                    "SELECT DISTINCT ON (n.tag_id) n.tag_id FROM tag_names n JOIN tags t ON t.id = n.tag_id
                      WHERE n.kind IN ('canonical', 'alias') AND t.status = 'active'
                        AND t.parent_id IS NULL
                        AND (n.slug = {exact} OR (' ' || n.search_key) LIKE ('% {key}%'))
                      ORDER BY n.tag_id LIMIT 10"
                ),
            )
            .await;
            let (bm, bp) = summary(before);
            let (am, ap) = summary(after);
            println!(
                "| {total} | {names} | suggest `{q}` | {bm:.2}/{bp:.2} | {moved} | {am:.2}/{ap:.2} | {rows} | {buffers} |"
            );
        }
    }
}
