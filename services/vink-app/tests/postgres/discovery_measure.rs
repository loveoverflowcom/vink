//! Discovery cost on one corpus, before/after Taxonomy V2 filtering (#737). Not a pass/fail test:
//! run by hand on a scratch PostgreSQL and keep the printed tables as evidence (PR description).
//!
//! ```bash
//! cargo test --release -p vink-app --test postgres discovery_measurement -- --ignored --nocapture
//! ```
//!
//! FIXTURE corpus, built by SQL in a few transactions (`VINK_DISCOVERY_ROWS`, default 20 000):
//! 200 authors; every work has a form and one or two of three root themes on its bound snapshot;
//! `gia-đình` has 2 000 children (a wide parent in a large catalog), `ký-ức` one child on every
//! eighth revision, `mùa` one rare child on 40 revisions; Admin adds a `gia-đình` child to every
//! fourth revision and excludes another child on every twelfth (the anti-join path). Overrides
//! are bulk-inserted with one audited version step per revision (the schema's own guards run at
//! commit). Each shape reports p50/p95 over 30 HTTP requests through the production router, the
//! statements one request sends (pg_stat_statements, when the server preloads it) and the plan of
//! the search statement.

use std::time::Instant;

use sqlx::AssertSqlSafe;
use time::OffsetDateTime;
use vink_app::domain::ids::TagId;
use vink_app::domain::taxonomy::{SearchKey, TagLabel};

use super::discovery::{DO_THI, GIA_DINH, KY_UC, MUA, THO, get, search, setup, tag};
use super::*;

/// The `i`-th child of `gia-đình` (`nhánh-i`).
fn branch(i: u128) -> TagId {
    tag(1000 + i)
}
const BRANCHES: u128 = 2000;
/// `mưa-phùn` under `mùa`: on 40 revisions of 20 000.
const MUA_PHUN: TagId = tag(3001);
/// `tuổi-thơ` under `ký-ức`: on every eighth revision.
const TUOI_THO: TagId = tag(3002);

fn create_sql(id: TagId, text: &str, parent: TagId) -> String {
    let label = TagLabel::parse(text).unwrap();
    let slug = label.slug();
    format!(
        "INSERT INTO tags (id, facet, label, slug, status, parent_id)
         VALUES ('{id}', 'theme', '{label}', '{slug}', 'active', '{parent}');
         INSERT INTO tag_names (slug, tag_id, kind) VALUES ('{slug}', '{id}', 'canonical');
         UPDATE tag_catalog SET version = version + 1;
         INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, slug, changed,
                                          authority, parent_id)
         SELECT version, 'create', '{id}', '{slug}', true, 'operator', '{parent}' FROM tag_catalog;\n",
        label = label.as_str(),
        slug = slug.as_str(),
    )
}

async fn corpus(pool: &PgPool, rows: i64) {
    let mut tx = pool.begin().await.unwrap();
    for statement in [
        "INSERT INTO principals (id, display_name)
         SELECT md5('author' || a)::uuid,
                (ARRAY['Lê','Trần','Nguyễn','Phạm','Đặng'])[1 + a % 5] || ' ' ||
                (ARRAY['Thu','Bình','An','Hà','Thùy','Minh'])[1 + a % 6] || ' ' || a
           FROM generate_series(1, 200) AS a",
        "INSERT INTO works (id, owner_id)
         SELECT md5('work' || n)::uuid, md5('author' || (1 + n % 200))::uuid
           FROM generate_series(1, $1::bigint) AS n",
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         SELECT md5('rev' || n)::uuid, md5('work' || n)::uuid,
                (ARRAY['Mưa','Nắng','Phố','Đường về','Hồi ức','Mùa thu','Gió','Biển'])[1 + n % 8]
                    || ' số ' || n,
                '{\"format\":\"default\",\"source\":\"Một dòng.\"}'::jsonb,
                md5('h' || n) || md5('i' || n), md5('author' || (1 + n % 200))::uuid
           FROM generate_series(1, $1::bigint) AS n",
        "CREATE TEMP TABLE picked ON COMMIT DROP AS
         SELECT n, md5('snap' || n)::uuid AS snapshot,
                (ARRAY['a0000000-0000-4000-8000-000000000001',
                       'a0000000-0000-4000-8000-000000000002'])[1 + n % 2]::uuid AS form,
                (ARRAY(SELECT DISTINCT t FROM unnest(ARRAY[
                    (ARRAY['a0000000-0000-4000-8000-00000000000b',
                           'a0000000-0000-4000-8000-00000000000c',
                           'a0000000-0000-4000-8000-00000000000e'])[1 + n % 3],
                    (ARRAY['a0000000-0000-4000-8000-00000000000c',
                           'a0000000-0000-4000-8000-00000000000e',
                           'a0000000-0000-4000-8000-00000000000b'])[1 + (n / 3) % 3]
                ]::uuid[]) AS t ORDER BY t)) AS themes
           FROM generate_series(1, $1::bigint) AS n",
        "INSERT INTO work_metadata_snapshots (id, work_id, metadata_version, digest)
         SELECT snapshot, md5('work' || n)::uuid, 1, work_metadata_digest(form, themes) FROM picked",
        "INSERT INTO work_metadata_snapshot_tags (snapshot_id, slot, tag_id, facet)
         SELECT snapshot, 0, form, 'form' FROM picked
         UNION ALL
         SELECT snapshot, t.slot::smallint, t.id, 'theme'
           FROM picked, unnest(themes) WITH ORDINALITY AS t (id, slot)",
        "INSERT INTO publications (work_id, revision_id, generation, published_at, metadata_snapshot_id)
         SELECT md5('work' || n)::uuid, md5('rev' || n)::uuid, 1,
                timestamptz '2026-01-01' + n * interval '7 minutes', md5('snap' || n)::uuid
           FROM generate_series(1, $1::bigint) AS n",
    ] {
        let query = sqlx::query(AssertSqlSafe(statement));
        let query = if statement.contains("$1") {
            query.bind(rows)
        } else {
            query
        };
        query.execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();

    // The catalog: one audited version step per child, as `vink-app tag create-child` writes.
    let mut sql = String::from("BEGIN;\n");
    for i in 0..BRANCHES {
        sql.push_str(&create_sql(branch(i), &format!("Nhánh {i}"), GIA_DINH));
    }
    sql.push_str(&create_sql(MUA_PHUN, "Mưa phùn", MUA));
    sql.push_str(&create_sql(TUOI_THO, "Tuổi thơ", KY_UC));
    sql.push_str("COMMIT;\n");
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();

    // Admin overrides of the bound revisions, one audited version step per revision.
    let child = |offset: &str| {
        format!(
            "('a0000000-0000-4000-8000-' || lpad(to_hex(1000 + ({offset}) % {BRANCHES}), 12, '0'))::uuid"
        )
    };
    let mut tx = pool.begin().await.unwrap();
    for statement in [
        format!(
            "CREATE TEMP TABLE wanted ON COMMIT DROP AS
             SELECT md5('rev' || n)::uuid AS revision, md5('work' || n)::uuid AS work,
                    {} AS tag, 'add' AS action
               FROM generate_series(4, $1::bigint, 4) AS n
             UNION ALL
             SELECT md5('rev' || n)::uuid, md5('work' || n)::uuid, '{TUOI_THO}'::uuid, 'add'
               FROM generate_series(8, $1::bigint, 8) AS n
             UNION ALL
             SELECT md5('rev' || n)::uuid, md5('work' || n)::uuid, '{MUA_PHUN}'::uuid, 'add'
               FROM generate_series(7, $1::bigint, 500) AS n
             UNION ALL
             SELECT md5('rev' || n)::uuid, md5('work' || n)::uuid, {}, 'exclude'
               FROM generate_series(12, $1::bigint, 12) AS n",
            child("n / 4"),
            child("n / 4 + 1"),
        ),
        "INSERT INTO revision_tag_override_heads (revision_id, work_id, version)
         SELECT DISTINCT revision, work, 2 FROM wanted"
            .to_owned(),
        "INSERT INTO revision_tag_override_changes
             (revision_id, version, work_id, kind, tag_id, group_id, changed, authority, reason)
         SELECT DISTINCT ON (revision) revision, 2, work, action, tag, tag, true, 'operator',
                'FIXTURE đo hiệu năng'
           FROM wanted ORDER BY revision, tag"
            .to_owned(),
        "INSERT INTO revision_tag_overrides (revision_id, tag_id, action, version)
         SELECT revision, tag, action, 2 FROM wanted"
            .to_owned(),
    ] {
        let query = sqlx::query(AssertSqlSafe(statement.clone()));
        let query = if statement.contains("$1") {
            query.bind(rows)
        } else {
            query
        };
        query.execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    sqlx::query("ANALYZE").execute(pool).await.unwrap();
}

/// Statements one request sends, counted by `pg_stat_statements` (BEGIN/SET/COMMIT included),
/// with each statement's execution time; `None` when the server does not preload the extension.
async fn statements(pool: &PgPool, app: &Router, path: &str) -> Option<(i64, String)> {
    sqlx::query("CREATE EXTENSION IF NOT EXISTS pg_stat_statements")
        .execute(pool)
        .await
        .ok()?;
    sqlx::query_scalar::<_, Option<OffsetDateTime>>("SELECT pg_stat_statements_reset()")
        .fetch_one(pool)
        .await
        .ok()?;
    let reply = get(app, path, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    // The reset and this count are statements of their own; neither is the request's.
    let rows: Vec<(String, i64, f64)> = sqlx::query_as(
        "SELECT regexp_replace(left(query, 48), '\\s+', ' ', 'g'), calls, total_exec_time
           FROM pg_stat_statements
          WHERE dbid = (SELECT oid FROM pg_database WHERE datname = current_database())
            AND query NOT LIKE '%pg_stat_statements%'
          ORDER BY total_exec_time DESC",
    )
    .fetch_all(pool)
    .await
    .ok()?;
    let count = rows.iter().map(|row| row.1).sum();
    let detail = rows
        .iter()
        .filter(|row| row.2 >= 0.5)
        .map(|(query, _, ms)| format!("{:.1} ms `{}`", ms, query.trim()))
        .collect::<Vec<_>>()
        .join("; ");
    Some((count, detail))
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "measurement; run explicitly"]
async fn discovery_measurement(pool: PgPool) {
    let rows: i64 = std::env::var("VINK_DISCOVERY_ROWS")
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(20_000);
    let app = setup(&pool).await;
    let started = Instant::now();
    corpus(&pool, rows).await;
    let version: String = sqlx::query_scalar("SELECT version()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (tags, overrides): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tags), (SELECT count(*) FROM revision_tag_overrides)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    println!(
        "rows={rows} tags={tags} overrides={overrides} load={:?} {version}",
        started.elapsed()
    );

    let deep: (OffsetDateTime, Uuid) = sqlx::query_as(
        "SELECT published_at, work_id FROM publications ORDER BY published_at DESC, work_id OFFSET $1 LIMIT 1",
    )
    .bind(rows / 2)
    .fetch_one(&pool)
    .await
    .unwrap();
    let deep_cursor = vink_app::domain::discovery::DiscoveryCursor::new(
        vink_app::domain::discovery::PagePosition {
            published_at: deep.0,
            work_id: vink_app::domain::ids::WorkId::from_uuid(deep.1),
        },
        vink_app::domain::discovery::SearchScope::of(None, &[]),
    )
    .encode();
    let shapes: Vec<(&str, String)> = vec![
        ("first page (12)", search(None, &[], None, None)),
        ("first page (24)", search(None, &[], Some(24), None)),
        ("middle cursor", search(None, &[], None, Some(&deep_cursor))),
        ("q=mua", search(Some("mua"), &[], None, None)),
        (
            "q=khong co (no match)",
            search(Some("khong co"), &[], None, None),
        ),
        ("tag=thơ+mùa", search(None, &["thơ", "mùa"], None, None)),
        (
            "tag=gia-đình (wide parent)",
            search(None, &["gia-đình"], None, None),
        ),
        (
            "tag=gia-đình (24)",
            search(None, &["gia-đình"], Some(24), None),
        ),
        ("tag=mùa (rare child)", search(None, &["mùa"], None, None)),
        (
            "tag=mưa-phùn (rare child)",
            search(None, &["mưa-phùn"], None, None),
        ),
        (
            "tag=nhánh-7 (one child of 2 000)",
            search(None, &["nhánh-7"], None, None),
        ),
        (
            "tag=đô-thị (no work)",
            search(None, &["đô-thị"], None, None),
        ),
        (
            "q=hoi uc tag=ký-ức",
            search(Some("hoi uc"), &["ký-ức"], None, None),
        ),
        (
            "tag=thơ+gia-đình+tuổi-thơ",
            search(None, &["thơ", "gia-đình", "tuổi-thơ"], None, None),
        ),
    ];
    println!("| Shape | p50 ms | p95 ms | works | statements | statements ≥ 0.5 ms |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for (name, path) in &shapes {
        let warm = get(&app, path, None).await;
        assert_eq!(warm.status, StatusCode::OK, "{name}: {}", warm.text());
        let works = warm.json()["works"].as_array().unwrap().len();
        let mut times = Vec::new();
        for _ in 0..30 {
            let started = Instant::now();
            let reply = get(&app, path, None).await;
            times.push(started.elapsed());
            assert_eq!(reply.status, StatusCode::OK);
        }
        times.sort();
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
        let (count, detail) = statements(&pool, &app, path)
            .await
            .map_or(("n/a".to_owned(), String::new()), |(n, d)| {
                (n.to_string(), d)
            });
        println!(
            "| {name} | {:.2} | {:.2} | {works} | {count} | {detail} |",
            ms(times[14]),
            ms(times[28]),
        );
    }

    // The plan of the search statement with the parameters production binds (`filter_slots`
    // expands each canonical filter tag in the same way).
    type Shape<'a> = (
        &'a str,
        Option<&'a str>,
        Vec<TagId>,
        Option<(OffsetDateTime, Uuid)>,
    );
    let plans: [Shape<'_>; 10] = [
        ("first page", None, vec![], None),
        ("q=mua", Some("mua"), vec![], None),
        ("tag=gia-đình", None, vec![GIA_DINH], None),
        ("tag=mưa-phùn", None, vec![MUA_PHUN], None),
        ("tag=nhánh-7", None, vec![branch(7)], None),
        ("tag=đô-thị", None, vec![DO_THI], None),
        ("q=hoi uc tag=ký-ức", Some("hoi uc"), vec![KY_UC], None),
        ("tag=thơ+mùa", None, vec![THO, MUA], None),
        (
            "tag=thơ+gia-đình+tuổi-thơ",
            None,
            vec![THO, GIA_DINH, TUOI_THO],
            None,
        ),
        ("middle cursor", None, vec![], Some(deep)),
    ];
    for (name, q, tags, after) in &plans {
        let mut conn = pool.acquire().await.unwrap();
        let slots = vink_app::persistence::filter_slots(&mut conn, tags)
            .await
            .unwrap();
        let mut explain = sqlx::query_scalar::<_, String>(AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {}",
            vink_app::persistence::DISCOVERY_SEARCH_SQL
        )))
        .bind(q.map(|q| SearchKey::of(q).as_str().to_owned()))
        .bind(after.map(|a| a.0))
        .bind(after.map(|a| a.1))
        .bind(13_i64);
        for index in 0..4 {
            explain = match slots.get(index) {
                Some(slot) => explain
                    .bind(slot.authors.clone())
                    .bind(slot.root)
                    .bind(slot.singles.clone())
                    .bind(slot.merged.clone())
                    .bind(slot.canonical.clone()),
                None => explain
                    .bind(None::<Vec<Uuid>>)
                    .bind(None::<Uuid>)
                    .bind(None::<Vec<Uuid>>)
                    .bind(None::<Vec<Uuid>>)
                    .bind(None::<Vec<Uuid>>),
            };
        }
        let plan: Vec<String> = explain.fetch_all(&mut *conn).await.unwrap();
        println!("--- {name}\n{}", plan.join("\n"));
    }
}
