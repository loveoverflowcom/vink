//! Taxonomy V2 catalog and per-revision overrides (#736) on real PostgreSQL. Catalog changes run
//! through `Vink::change_catalog` → `PgStore` → `decide_catalog_change`; overrides through
//! `Vink::override_revision_tag` → `decide_override`; reads through the production router or use
//! cases. Integrity negatives bypass Rust with direct SQL. Durable state is asserted with SQL.
//!
//! Races use real second connections. Waiting is OBSERVED with `pg_blocking_pids`
//! (`wait_blocked*`), never assumed from elapsed time. Publication pointer moves and withdrawals
//! are labelled FIXTURES (SQL), as in the #96 suite: they prove the storage boundary.

use std::collections::BTreeMap;
use std::process::{Command, Output};

use sqlx::migrate::Migrator;
use sqlx::{AssertSqlSafe, Connection};
use vink_app::application::catalog::{
    CatalogChanged, CatalogError, CatalogRejection, CatalogRequest, ChangeCatalog,
    CuratorAuthority, ListTags, SearchTags, TagResolution,
};
use vink_app::application::classification::{
    ClassificationAuthority, OverrideError, OverrideRejection, OverrideTag,
};
use vink_app::application::ports::CatalogReadStore;
use vink_app::domain::ids::{RevisionId, TagId};
use vink_app::domain::taxonomy::{
    CatalogScope, CatalogTag, CatalogTree, MergeRefusal, OverrideKind, OverrideWrite, Resolution,
    TagAlias, TagFacet, TagLabel, TagQuery, TagStatus, TreeNode, TreeRefusal, catalog_order,
    rank_matches,
};
use vink_app::persistence::MIGRATOR;

use super::*;

async fn catalog_version(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT version FROM tag_catalog")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn curate(
    vink: &Vink<PgStore>,
    request: CatalogRequest,
) -> Result<CatalogChanged, CatalogError> {
    let expected_version = catalog_version(vink.store().pool()).await;
    let command = ChangeCatalog {
        expected_version,
        request,
    }
    .validate()
    .unwrap();
    vink.change_catalog(CuratorAuthority::operator(), command)
        .await
}

pub(super) async fn create(vink: &Vink<PgStore>, facet: &str, label: &str) -> TagId {
    let changed = curate(
        vink,
        CatalogRequest::Create {
            facet: facet.into(),
            label: label.into(),
        },
    )
    .await
    .unwrap();
    changed.subject
}

pub(super) async fn create_child(vink: &Vink<PgStore>, parent: TagId, label: &str) -> TagId {
    curate(
        vink,
        CatalogRequest::CreateChild {
            parent: parent.to_string(),
            label: label.into(),
        },
    )
    .await
    .unwrap()
    .subject
}

pub(super) async fn merge(
    vink: &Vink<PgStore>,
    source: TagId,
    target: TagId,
) -> Result<CatalogChanged, CatalogError> {
    curate(
        vink,
        CatalogRequest::Merge {
            source: source.to_string(),
            target: target.to_string(),
        },
    )
    .await
}

pub(super) async fn retire(
    vink: &Vink<PgStore>,
    id: TagId,
    successor: Option<TagId>,
) -> Result<CatalogChanged, CatalogError> {
    curate(
        vink,
        CatalogRequest::Retire {
            tag: id.to_string(),
            successor: successor.map(|s| s.to_string()),
        },
    )
    .await
}

async fn rename(vink: &Vink<PgStore>, id: TagId, label: &str) {
    curate(
        vink,
        CatalogRequest::Rename {
            tag: id.to_string(),
            label: label.into(),
        },
    )
    .await
    .unwrap();
}

async fn alias(vink: &Vink<PgStore>, id: TagId, label: &str) {
    curate(
        vink,
        CatalogRequest::AddAlias {
            tag: id.to_string(),
            label: label.into(),
        },
    )
    .await
    .unwrap();
}

async fn rows(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[derive(Debug)]
struct Refusal {
    code: String,
    message: String,
    constraint: Option<String>,
}

/// Runs `statements` in one transaction and returns the error that stops it, at a statement or
/// at commit (deferred constraints). Panics if everything commits.
async fn refused(pool: &PgPool, statements: &[String]) -> Refusal {
    let describe = |error: sqlx::Error| {
        let db = error.as_database_error().expect("a database error");
        Refusal {
            code: db.code().unwrap_or_default().into_owned(),
            constraint: db.constraint().map(str::to_owned),
            message: db.message().to_owned(),
        }
    };
    let mut tx = pool.begin().await.unwrap();
    for statement in statements {
        if let Err(error) = sqlx::raw_sql(AssertSqlSafe(statement.clone()))
            .execute(&mut *tx)
            .await
        {
            return describe(error);
        }
    }
    match tx.commit().await {
        Ok(()) => panic!("committed although it should not: {statements:?}"),
        Err(error) => describe(error),
    }
}

async fn assert_refused(pool: &PgPool, statements: &[String], needle: &str) {
    let refusal = refused(pool, statements).await;
    assert!(
        refusal.message.contains(needle) || refusal.constraint.as_deref() == Some(needle),
        "expected a refusal naming {needle:?} for {statements:?}, got {refusal:?}"
    );
    assert!(refusal.code.starts_with("23"), "{refusal:?}");
}

/// The SQL a catalog writer runs to step the version with an audit row naming `tag`, as a
/// prefix for direct-SQL negatives that must get past the version guard. `columns` adds audit
/// columns (`slug`, `successor_id`, `parent_id`, `target_id`) as SQL literals.
fn step(version: i64, operation: &str, tag: TagId, columns: &[(&str, String)]) -> Vec<String> {
    let next = version + 1;
    let names: String = columns.iter().map(|(c, _)| format!(", {c}")).collect();
    let values: String = columns.iter().map(|(_, v)| format!(", {v}")).collect();
    vec![
        format!("UPDATE tag_catalog SET version = {next} WHERE version = {version}"),
        format!(
            "INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, changed, authority{names})
             VALUES ({next}, '{operation}', '{tag}', true, 'operator'{values})"
        ),
    ]
}

fn lit(id: impl std::fmt::Display) -> String {
    format!("'{id}'")
}

// ------------------------------------------------------------------------------------------
// AC-01: upgrade keeps V1 data byte for byte
// ------------------------------------------------------------------------------------------

/// Every V1 row the upgrade must keep, as text, ordered.
async fn v1_state(pool: &PgPool) -> BTreeMap<&'static str, Vec<String>> {
    let mut state = BTreeMap::new();
    for (name, sql) in [
        ("tag_catalog", "SELECT version::text FROM tag_catalog"),
        (
            "tags",
            "SELECT concat_ws('|', id, facet, label, slug, description, status, successor_id,
                              created_at, updated_at) FROM tags ORDER BY id",
        ),
        (
            "tag_names",
            "SELECT concat_ws('|', slug, tag_id, kind, alias_label, created_at, updated_at)
               FROM tag_names ORDER BY slug COLLATE \"C\"",
        ),
        (
            "tag_catalog_changes",
            "SELECT concat_ws('|', catalog_version, operation, tag_id, slug, successor_id,
                              changed, authority, database_role, recorded_at)
               FROM tag_catalog_changes ORDER BY catalog_version",
        ),
        (
            "work_draft_metadata",
            "SELECT concat_ws('|', work_id, version, updated_at) FROM work_draft_metadata
              ORDER BY work_id",
        ),
        (
            "work_draft_tags",
            "SELECT concat_ws('|', work_id, slot, tag_id, facet) FROM work_draft_tags
              ORDER BY work_id, slot",
        ),
        (
            "work_metadata_snapshots",
            "SELECT concat_ws('|', id, work_id, metadata_version, digest, created_at)
               FROM work_metadata_snapshots ORDER BY id",
        ),
        (
            "work_metadata_snapshot_tags",
            "SELECT concat_ws('|', snapshot_id, slot, tag_id, facet)
               FROM work_metadata_snapshot_tags ORDER BY snapshot_id, slot",
        ),
        (
            "bindings",
            "SELECT concat_ws('|', p.work_id, p.revision_id, p.metadata_snapshot_id,
                              r.metadata_snapshot_id, r.content_hash)
               FROM publications p JOIN revisions r ON r.id = p.revision_id ORDER BY p.work_id",
        ),
        (
            "digests",
            "SELECT concat_ws('|', s.id, s.digest = work_metadata_digest(
                    (SELECT t.tag_id FROM work_metadata_snapshot_tags t
                      WHERE t.snapshot_id = s.id AND t.slot = 0),
                    ARRAY(SELECT t.tag_id FROM work_metadata_snapshot_tags t
                           WHERE t.snapshot_id = s.id AND t.slot > 0 ORDER BY t.slot)))
               FROM work_metadata_snapshots s ORDER BY s.id",
        ),
    ] {
        let rows: Vec<String> = sqlx::query_scalar(sql).fetch_all(pool).await.unwrap();
        state.insert(name, rows);
    }
    state
}

fn tid(n: u128) -> Uuid {
    Uuid::from_u128(0xa000_0000_0000_4000_8000_0000_0000_0000 + n)
}

/// FIXTURE: a V1 catalog as the #96/#97 writers left it, written with V1-shaped SQL (the V2
/// binary cannot run V1 code): 2 forms and 248 themes (more than one 200-item page), an alias, a
/// former slug from a rename, a retired tag with a successor, draft tags (form + three themes in
/// order, one of them retired), a bound snapshot, an unbound snapshot, and the version/audit
/// pairing of #97.
async fn v1_fixture(pool: &PgPool) {
    let mut sql = String::from("BEGIN;\nUPDATE tag_catalog SET version = 7;\n");
    sql.push_str(&format!(
        "INSERT INTO tags (id, facet, label, slug, status) VALUES
           ('{}', 'form', 'Thơ', 'thơ', 'active'), ('{}', 'form', 'Tản văn', 'tản-văn', 'active');
         INSERT INTO tag_names (slug, tag_id, kind) VALUES
           ('thơ', '{}', 'canonical'), ('tản-văn', '{}', 'canonical');\n",
        tid(1),
        tid(2),
        tid(1),
        tid(2)
    ));
    for n in 0..248u128 {
        let (label, slug) = match n {
            0 => ("Ký ức".to_owned(), "ký-ức".to_owned()),
            1 => ("Gia đình".to_owned(), "gia-đình".to_owned()),
            2 => ("Đô thị".to_owned(), "đô-thị".to_owned()),
            3 => ("Mùa".to_owned(), "mùa".to_owned()),
            _ => (format!("Chủ đề {n:03}"), format!("chủ-đề-{n:03}")),
        };
        sql.push_str(&format!(
            "INSERT INTO tags (id, facet, label, slug, status)
             VALUES ('{id}', 'theme', '{label}', '{slug}', 'active');
             INSERT INTO tag_names (slug, tag_id, kind) VALUES ('{slug}', '{id}', 'canonical');\n",
            id = tid(10 + n),
        ));
    }
    // Đô thị was retired with the hint Mùa (after both rows and names exist).
    sql.push_str(&format!(
        "UPDATE tags SET status = 'retired', successor_id = '{}' WHERE id = '{}';\n",
        tid(13),
        tid(12)
    ));
    // Ký ức was renamed from Hồi tưởng (former slug) and has the alias Kỷ niệm.
    sql.push_str(&format!(
        "INSERT INTO tag_names (slug, tag_id, kind) VALUES ('hồi-tưởng', '{ky}', 'former');
         INSERT INTO tag_names (slug, tag_id, kind, alias_label) VALUES ('kỷ-niệm', '{ky}', 'alias', 'Kỷ niệm');
         INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, slug, changed, authority)
         VALUES (7, 'alias', '{ky}', 'kỷ-niệm', true, 'operator');\n",
        ky = tid(10)
    ));
    // Draft: form Thơ, themes Đô thị (retired, kept), Ký ức, Gia đình in this order.
    sql.push_str(&format!(
        "INSERT INTO work_draft_metadata (work_id, version) VALUES ('{w}', 5);
         INSERT INTO work_draft_tags (work_id, slot, tag_id, facet) VALUES
           ('{w}', 0, '{tho}', 'form'), ('{w}', 1, '{dt}', 'theme'),
           ('{w}', 2, '{ky}', 'theme'), ('{w}', 3, '{gd}', 'theme');\n",
        w = dev_seed::SAMPLE_WORK,
        tho = tid(1),
        dt = tid(12),
        ky = tid(10),
        gd = tid(11),
    ));
    // A bound snapshot of (Tản văn; Ký ức, Mùa) and an unbound one of (—; Gia đình).
    let bound = Uuid::from_u128(0xb0);
    let unbound = Uuid::from_u128(0xb1);
    sql.push_str(&format!(
        "INSERT INTO work_metadata_snapshots (id, work_id, metadata_version, digest)
         VALUES ('{bound}', '{w}', 3, work_metadata_digest('{tv}', ARRAY['{ky}', '{mua}']::uuid[])),
                ('{unbound}', '{w}', 4, work_metadata_digest(NULL, ARRAY['{gd}']::uuid[]));
         INSERT INTO work_metadata_snapshot_tags (snapshot_id, slot, tag_id, facet) VALUES
           ('{bound}', 0, '{tv}', 'form'), ('{bound}', 1, '{ky}', 'theme'),
           ('{bound}', 2, '{mua}', 'theme'), ('{unbound}', 1, '{gd}', 'theme');
         UPDATE publications SET metadata_snapshot_id = '{bound}' WHERE work_id = '{w}';\n",
        w = dev_seed::SAMPLE_WORK,
        tv = tid(2),
        ky = tid(10),
        mua = tid(13),
        gd = tid(11),
    ));
    sql.push_str("COMMIT;\n");
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn upgrading_a_v1_catalog_keeps_every_id_slug_slot_version_and_digest(pool: PgPool) {
    let previous = Migrator::with_migrations(
        MIGRATOR
            .migrations
            .iter()
            .filter(|m| m.version < TAXONOMY_V2_MIGRATION)
            .cloned()
            .collect(),
    );
    previous.run(&pool).await.unwrap();
    assert_eq!(
        vink_store_postgres::schema_state(&pool, &previous)
            .await
            .unwrap(),
        SchemaState::Current
    );
    seed(&pool).await;
    v1_fixture(&pool).await;
    let before = v1_state(&pool).await;
    assert_eq!(before["tags"].len(), 250);
    assert!(before["digests"].iter().all(|row| row.ends_with("|t")));

    MIGRATOR.run(&pool).await.unwrap();
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);
    // The old readiness probe uses this same comparison with its embedded V1 manifest.
    assert!(matches!(
        vink_store_postgres::schema_state(&pool, &previous)
            .await
            .unwrap(),
        SchemaState::Diverged(vink_store_postgres::Divergence::Unknown {
            version: TAXONOMY_V2_MIGRATION
        })
    ));
    let after = v1_state(&pool).await;
    assert_eq!(before, after, "the upgrade changes no V1 byte");
    // Forms stay forms, every theme is a root, nothing is merged, tagged or seeded.
    let (children, merged, overrides): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tags WHERE parent_id IS NOT NULL),
                (SELECT count(*) FROM tags WHERE status = 'merged'),
                (SELECT count(*) FROM revision_tag_override_heads)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((children, merged, overrides), (0, 0, 0));
    let keys_match: bool =
        sqlx::query_scalar("SELECT bool_and(search_key = tag_search_key(slug)) FROM tags")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(keys_match);

    // The V2 binary reads the upgraded catalog: more than one page, continued to the end.
    let vink = Vink::new(PgStore::new(pool.clone()));
    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let page = vink
            .catalog_tags(ListTags {
                cursor,
                ..ListTags::default()
            })
            .await
            .unwrap();
        assert!(page.tags.len() <= 200);
        seen.extend(page.tags.iter().map(CatalogTag::id));
        match page.next_cursor {
            Some(next) => {
                assert!(page.truncated);
                cursor = Some(next);
            }
            None => break,
        }
    }
    assert_eq!(
        seen.len(),
        249,
        "every active form and root once (Đô thị is retired)"
    );
    // Draft and public tags read exactly as before (V1 contract shapes, merged none).
    let draft = vink
        .work_tags(author(), WorkId::from_uuid(dev_seed::SAMPLE_WORK))
        .await
        .unwrap();
    assert_eq!(draft.version.get(), 5);
    assert_eq!(
        draft
            .shown
            .iter()
            .map(|t| t.id().as_uuid())
            .collect::<Vec<_>>(),
        [tid(1), tid(12), tid(10), tid(11)]
    );
    let public = vink
        .public_work_tags(WorkId::from_uuid(dev_seed::SAMPLE_WORK))
        .await
        .unwrap();
    assert_eq!(
        public
            .tags
            .iter()
            .map(|t| t.id().as_uuid())
            .collect::<Vec<_>>(),
        [tid(2), tid(10), tid(13)]
    );
    // Old slugs resolve as before.
    for (slug, expected) in [
        ("hồi-tưởng", "redirect"),
        ("kỷ-niệm", "redirect"),
        ("đô-thị", "retired"),
    ] {
        let resolved = vink.resolve_tag(slug).await.unwrap();
        let kind = match resolved.resolution {
            TagResolution::Canonical(_) => "canonical",
            TagResolution::Redirect(_) => "redirect",
            TagResolution::Retired { .. } => "retired",
        };
        assert_eq!(kind, expected, "{slug}");
    }
    // V2 writes work on the upgraded catalog and step the real version (7 → 8).
    let child = create_child(&vink, TagId::from_uuid(tid(11)), "Tình mẹ").await;
    assert_eq!(catalog_version(&pool).await, 8);
    let parent: Option<Uuid> = sqlx::query_scalar("SELECT parent_id FROM tags WHERE id = $1")
        .bind(child.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(parent, Some(tid(11)));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_empty_catalog_is_a_valid_state_for_every_read(pool: PgPool) {
    let vink = seeded(&pool).await;
    let page = vink.catalog_tags(ListTags::default()).await.unwrap();
    assert!(page.tags.is_empty() && !page.truncated && page.next_cursor.is_none());
    let found = vink
        .search_tags(SearchTags {
            query: Some("ký".into()),
            ..SearchTags::default()
        })
        .await
        .unwrap();
    assert!(found.is_empty());
    assert!(matches!(
        vink.resolve_tag("ký-ức").await,
        Err(vink_app::application::catalog::CatalogReadError::NotFound)
    ));
}

// ------------------------------------------------------------------------------------------
// AC-02: the tree, merges and retirements hold in SQL and through the CLI
// ------------------------------------------------------------------------------------------

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn tree_and_merge_rules_hold_in_sql_without_rust(pool: PgPool) {
    let vink = seeded(&pool).await;
    let tho = create(&vink, "form", "Thơ").await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let ky_uc = create(&vink, "theme", "Ký ức").await;
    let tinh_me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    let tinh_cha = create_child(&vink, gia_dinh, "Tình cha").await;
    let new = TagId::from_uuid(Uuid::now_v7());
    let v = catalog_version(&pool).await;
    // A direct-SQL create of `new` under `parent` with an honest audit row.
    let create_sql = |parent: String, facet: &str| {
        let mut statements = vec![
            format!(
                "INSERT INTO tags (id, facet, label, slug, status, parent_id)
                 VALUES ('{new}', '{facet}', 'Biển', 'biển', 'active', {parent})"
            ),
            format!(
                "INSERT INTO tag_names (slug, tag_id, kind) VALUES ('biển', '{new}', 'canonical')"
            ),
        ];
        statements.extend(step(
            v,
            "create",
            new,
            &[("slug", lit("biển")), ("parent_id", parent.clone())],
        ));
        statements
    };
    // Placement: no form parent, no form child, no third level, no self parent.
    for (parent, facet, needle) in [
        (lit(tho), "theme", "tags_parent_same_facet_fkey"),
        (lit(gia_dinh), "form", "tags_parent_is_theme"),
        (lit(tinh_me), "theme", "third level"),
        (lit(new), "theme", "tags_parent_not_self"),
    ] {
        assert_refused(&pool, &create_sql(parent, facet), needle).await;
    }
    // The lawful shape commits through direct SQL too (version step + audit + rows).
    let mut tx = pool.begin().await.unwrap();
    for statement in create_sql(lit(ky_uc), "theme") {
        sqlx::raw_sql(AssertSqlSafe(statement))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    let v = catalog_version(&pool).await;
    // A catalog row written without a version step, or without an audit row naming it.
    assert_refused(
        &pool,
        &[format!(
            "UPDATE tags SET description = 'Mô tả' WHERE id = '{ky_uc}'"
        )],
        "without a catalog version step",
    )
    .await;
    let mut other = step(v, "describe", gia_dinh, &[]);
    other.push(format!(
        "UPDATE tags SET description = 'Mô tả' WHERE id = '{ky_uc}'"
    ));
    assert_refused(&pool, &other, "has no audit row in its transaction").await;
    // Parent never changes.
    let mut reparent = step(v, "describe", tinh_me, &[]);
    reparent.push(format!(
        "UPDATE tags SET parent_id = '{ky_uc}' WHERE id = '{tinh_me}'"
    ));
    assert_refused(&pool, &reparent, "parent is immutable").await;
    // Merges across facets, levels or parents, from a root with children, into an inactive
    // tag; retiring a root with an active child. Each audited honestly.
    let merge_sql = |version: i64, source: TagId, target: TagId| {
        let mut statements = step(version, "merge", source, &[("target_id", lit(target))]);
        statements.push(format!(
            "UPDATE tags SET status = 'merged', merged_into = '{target}' WHERE id = '{source}'"
        ));
        statements
    };
    assert_refused(
        &pool,
        &merge_sql(v, ky_uc, tho),
        "tags_merged_same_facet_fkey",
    )
    .await;
    assert_refused(
        &pool,
        &merge_sql(v, tinh_me, ky_uc),
        "crosses levels or parents",
    )
    .await;
    assert_refused(
        &pool,
        &merge_sql(v, new, tinh_cha),
        "crosses levels or parents",
    )
    .await;
    assert_refused(
        &pool,
        &merge_sql(v, gia_dinh, tho),
        "tags_merged_same_facet_fkey",
    )
    .await;
    let empty = create(&vink, "theme", "Sông").await;
    // A root whose only child is retired still had a child: never a merge source.
    let nguon = create(&vink, "theme", "Nguồn").await;
    let suoi = create_child(&vink, nguon, "Suối").await;
    retire(&vink, suoi, None).await.unwrap();
    let v = catalog_version(&pool).await;
    assert_refused(
        &pool,
        &merge_sql(v, ky_uc, empty),
        "still has active children",
    )
    .await;
    assert_refused(
        &pool,
        &merge_sql(v, nguon, empty),
        "has children (history included)",
    )
    .await;
    retire(&vink, tinh_cha, None).await.unwrap();
    let v = catalog_version(&pool).await;
    assert_refused(
        &pool,
        &merge_sql(v, tinh_me, tinh_cha),
        "merged into inactive tag",
    )
    .await;
    let mut retire_root = step(v, "retire", gia_dinh, &[]);
    retire_root.push(format!(
        "UPDATE tags SET status = 'retired' WHERE id = '{gia_dinh}'"
    ));
    assert_refused(&pool, &retire_root, "still has active children").await;
    // An audit row that lies about its change.
    let mut lying = step(v, "retire", tinh_me, &[("successor_id", lit(ky_uc))]);
    lying.push(format!(
        "UPDATE tags SET status = 'retired' WHERE id = '{tinh_me}'"
    ));
    assert_refused(&pool, &lying, "does not describe its change").await;
    // Through the use case the same rules hold; a root with children is a lawful target.
    assert!(matches!(
        merge(&vink, new, ky_uc).await,
        Err(CatalogError::Rejected(CatalogRejection::Tree(
            TreeRefusal::Merge(MergeRefusal::OtherLevel)
        )))
    ));
    merge(&vink, empty, ky_uc).await.unwrap();
    // Merged is terminal and its names are frozen, also for direct SQL.
    let v = catalog_version(&pool).await;
    let mut renamed = step(v, "describe", empty, &[]);
    renamed.push(format!(
        "UPDATE tags SET description = 'x' WHERE id = '{empty}'"
    ));
    assert_refused(&pool, &renamed, "a merge is terminal").await;
    let mut named = step(v, "alias", empty, &[("slug", lit("sông-lớn"))]);
    named.push(format!(
        "INSERT INTO tag_names (slug, tag_id, kind, alias_label)
         VALUES ('sông-lớn', '{empty}', 'alias', 'Sông lớn')"
    ));
    assert_refused(&pool, &named, "are frozen").await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_operators_on_one_catalog_version_commit_once(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let expected = catalog_version(&pool).await;
    let audit_before = rows(&pool, "tag_catalog_changes").await;
    let mut tasks = Vec::new();
    for n in 0..6 {
        let vink = vink.clone();
        tasks.push(tokio::spawn(async move {
            let command = ChangeCatalog {
                expected_version: expected,
                request: CatalogRequest::CreateChild {
                    parent: gia_dinh.to_string(),
                    label: format!("Nhánh {n}"),
                },
            }
            .validate()
            .unwrap();
            vink.change_catalog(CuratorAuthority::operator(), command)
                .await
        }));
    }
    let mut accepted = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => accepted += 1,
            Err(CatalogError::Conflict { current }) => assert_eq!(current.get(), expected + 1),
            Err(other) => panic!("{other:?}"),
        }
    }
    assert_eq!(accepted, 1);
    assert_eq!(catalog_version(&pool).await, expected + 1);
    assert_eq!(rows(&pool, "tag_catalog_changes").await, audit_before + 1);
}

async fn resolution_of(vink: &Vink<PgStore>, slug: &str) -> (String, Uuid) {
    let resolved = vink.resolve_tag(slug).await.unwrap();
    match resolved.resolution {
        TagResolution::Canonical(tag) => ("canonical".into(), tag.id().as_uuid()),
        TagResolution::Redirect(tag) => ("redirect".into(), tag.id().as_uuid()),
        TagResolution::Retired { tag, .. } => ("retired".into(), tag.id().as_uuid()),
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn renamed_and_chained_merges_resolve_every_old_slug_even_after_the_end_retires(
    pool: PgPool,
) {
    let vink = seeded(&pool).await;
    let a = create(&vink, "theme", "Hồi tưởng").await;
    rename(&vink, a, "Ký ức").await;
    let b = create(&vink, "theme", "Kỷ niệm").await;
    alias(&vink, b, "Ký sự").await;
    let c = create(&vink, "theme", "Quá khứ").await;
    let d = create(&vink, "theme", "Ngày xưa").await;
    // An author snapshot names A; it is published.
    let names_before: Vec<(String, Uuid, String)> =
        sqlx::query_as("SELECT slug, tag_id, kind FROM tag_names ORDER BY slug COLLATE \"C\"")
            .fetch_all(&pool)
            .await
            .unwrap();
    let snapshot = Uuid::now_v7();
    let digest_sql = format!(
        "INSERT INTO work_metadata_snapshots (id, work_id, metadata_version, digest)
         VALUES ('{snapshot}', '{w}', 1, work_metadata_digest(NULL, ARRAY['{a}']::uuid[]));
         INSERT INTO work_metadata_snapshot_tags (snapshot_id, slot, tag_id, facet)
         VALUES ('{snapshot}', 1, '{a}', 'theme');
         UPDATE publications SET metadata_snapshot_id = '{snapshot}' WHERE work_id = '{w}';",
        w = dev_seed::SAMPLE_WORK
    );
    sqlx::raw_sql(AssertSqlSafe(digest_sql))
        .execute(&pool)
        .await
        .unwrap();
    merge(&vink, a, b).await.unwrap();
    merge(&vink, b, c).await.unwrap();
    for slug in ["ký-ức", "hồi-tưởng", "kỷ-niệm", "ký-sự"] {
        assert_eq!(
            resolution_of(&vink, slug).await,
            ("redirect".into(), c.as_uuid()),
            "{slug}"
        );
    }
    assert_eq!(
        resolution_of(&vink, "quá-khứ").await,
        ("canonical".into(), c.as_uuid())
    );
    let public = vink
        .public_work_tags(WorkId::from_uuid(dev_seed::SAMPLE_WORK))
        .await
        .unwrap();
    assert_eq!(public.tags.iter().map(|t| t.id()).collect::<Vec<_>>(), [c]);
    // Retiring the end makes every old path answer retired with the END's hint, never a
    // successor reached through the merge.
    retire(&vink, c, Some(d)).await.unwrap();
    for slug in ["ký-ức", "hồi-tưởng", "kỷ-niệm", "ký-sự", "quá-khứ"] {
        let resolved = vink.resolve_tag(slug).await.unwrap();
        let TagResolution::Retired { tag, successor } = resolved.resolution else {
            panic!("{slug}: {resolved:?}");
        };
        assert_eq!(
            (tag.id(), successor.map(|s| s.id())),
            (c, Some(d)),
            "{slug}"
        );
    }
    let public = vink
        .public_work_tags(WorkId::from_uuid(dev_seed::SAMPLE_WORK))
        .await
        .unwrap();
    assert!(public.tags.is_empty(), "a retired end hides the tag");
    // Nothing was rewritten: names keep their owners, the snapshot keeps A and its digest.
    let names_after: Vec<(String, Uuid, String)> =
        sqlx::query_as("SELECT slug, tag_id, kind FROM tag_names ORDER BY slug COLLATE \"C\"")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(names_before, names_after);
    let stored: Uuid =
        sqlx::query_scalar("SELECT tag_id FROM work_metadata_snapshot_tags WHERE snapshot_id = $1")
            .bind(snapshot)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, a.as_uuid());
    // A long chain (40 merges) still resolves to one identity, in SQL and in Rust.
    let mut previous = create(&vink, "theme", "Chuỗi 00").await;
    let first = previous;
    for n in 1..=40 {
        let next = create(&vink, "theme", &format!("Chuỗi {n:02}")).await;
        merge(&vink, previous, next).await.unwrap();
        previous = next;
    }
    let canonical: Uuid = sqlx::query_scalar("SELECT tag_canonical($1)")
        .bind(first.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(canonical, previous.as_uuid());
    assert_eq!(
        resolution_of(&vink, "chuỗi-00").await,
        ("redirect".into(), previous.as_uuid())
    );
}

/// Tricky labels: accents, NFD input, uppercase, digits, apostrophes, hyphens, đ, and names that
/// differ only by marks.
const LABELS: [&str; 24] = [
    "ma",
    "má",
    "mà",
    "mã",
    "mạ",
    "Mả",
    "Ký ức",
    "Kỷ niệm",
    "Gia đình",
    "ĐÔ THỊ",
    "Thơ lục bát",
    "Tản văn",
    "Truyện ngắn",
    "Biển 2",
    "Mùa thu",
    "Hà Nội 36",
    "A-lô",
    "Ngày 1",
    "Quê hương",
    "Tình mẹ",
    "Mẹ",
    "Mây",
    "Thu'Hà",
    "Gió mùa",
];

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn search_keys_and_rankings_match_the_rust_core(pool: PgPool) {
    let vink = seeded(&pool).await;
    let mut ids = Vec::new();
    for (n, label) in LABELS.iter().enumerate() {
        let facet = if n % 7 == 3 { "form" } else { "theme" };
        // Half of the labels arrive decomposed (NFD).
        let raw: String = if n % 2 == 0 {
            unicode_nfd(label)
        } else {
            (*label).to_owned()
        };
        ids.push(create(&vink, facet, &raw).await);
    }
    for (target, label) in [
        (6, "Hồi ức"),
        (7, "Ký sự"),
        (0, "Mạ già"),
        (14, "Thu"),
        (9, "Phố"),
    ] {
        alias(&vink, ids[target], label).await;
    }
    // One child, one retired root and one merged root must never appear in the default scope.
    create_child(&vink, ids[8], "Tình cha").await;
    retire(&vink, ids[21], None).await.unwrap();
    merge(&vink, ids[22], ids[23]).await.unwrap();

    // 1. Stored keys equal Rust's SearchKey of the slug and of the label.
    let stored: Vec<(String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT n.slug, n.search_key, n.alias_label, t.label
           FROM tag_names n JOIN tags t ON t.id = n.tag_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for (slug, key, alias_label, label) in &stored {
        let parsed = vink_app::domain::taxonomy::TagSlug::parse(slug).unwrap();
        assert_eq!(key, parsed.search_key().as_str(), "{slug}");
        let spelled = alias_label.as_deref().unwrap_or(label);
        if alias_label.is_some() || slug == TagLabel::parse(label).unwrap().slug().as_str() {
            assert_eq!(
                key,
                TagLabel::parse(spelled).unwrap().search_key().as_str(),
                "{slug}"
            );
        }
    }
    // 2. Rankings: SQL equals `rank_matches` over the whole active default scope.
    let all = vink.catalog_listing().await.unwrap();
    let tags: Vec<CatalogTag> = all
        .entries
        .iter()
        .map(|e| e.tag.clone())
        .filter(|t| t.status().is_active() && t.parent().is_none())
        .collect();
    let aliases: Vec<TagAlias> = all
        .entries
        .iter()
        .flat_map(|e| {
            e.names.iter().filter_map(move |name| {
                name.alias_label
                    .clone()
                    .and_then(|label| TagAlias::restore(label, name.slug.clone(), e.tag.id()))
            })
        })
        .collect();
    let store = vink.store();
    for q in [
        "ma",
        "MÁ",
        "ma\u{300}",
        "m",
        "k",
        "ky",
        "ký",
        "ức",
        "uc",
        "gia",
        "đô",
        "do",
        "thi",
        "thơ",
        "lục",
        "2",
        "36",
        "hà",
        "a-lô",
        "lo",
        "ngày 1",
        "thu",
        "mẹ",
        "me",
        "mua",
        "gió m",
        "hồi",
        "ký sự",
        "phố",
        "xyz",
    ] {
        let query = TagQuery::parse(q).unwrap();
        for facet in [None, Some(TagFacet::Form), Some(TagFacet::Theme)] {
            let scope = CatalogScope::Roots { facet };
            let scoped: Vec<CatalogTag> = tags
                .iter()
                .filter(|t| facet.is_none_or(|f| t.facet() == f))
                .cloned()
                .collect();
            let expected: Vec<(TagId, String, Option<String>)> =
                rank_matches(&query, &scoped, &aliases, 10)
                    .iter()
                    .map(|m| {
                        (
                            m.tag.id(),
                            format!("{:?}", m.tier),
                            m.via_alias.map(|a| a.label().as_str().to_owned()),
                        )
                    })
                    .collect();
            let got: Vec<(TagId, String, Option<String>)> = store
                .tag_suggestions(&query, scope, 10)
                .await
                .unwrap()
                .iter()
                .map(|s| {
                    (
                        s.tag.id(),
                        format!("{:?}", s.tier),
                        s.via_alias.as_ref().map(|l| l.as_str().to_owned()),
                    )
                })
                .collect();
            assert_eq!(got, expected, "q={q:?} facet={facet:?}");
        }
    }
    // 3. List order: SQL equals `catalog_order`.
    let mut expected = tags.clone();
    expected.sort_by_cached_key(catalog_order);
    let page = store
        .catalog_slice(CatalogScope::Roots { facet: None }, None, 200)
        .await
        .unwrap();
    assert_eq!(
        page.tags.iter().map(CatalogTag::id).collect::<Vec<_>>(),
        expected.iter().map(CatalogTag::id).collect::<Vec<_>>()
    );
    // 4. `tag_canonical` equals the Rust tree's resolution for every identity.
    let nodes: Vec<TreeNode> = all
        .entries
        .iter()
        .map(|e| {
            let mut facts = e.tag.facts();
            if let TagStatus::Retired { .. } = facts.status {
                facts.status = TagStatus::Retired { successor: None };
            }
            TreeNode::lift(facts)
        })
        .collect();
    let tree = CatalogTree::restore(nodes).unwrap();
    for entry in &all.entries {
        let sql: Option<Uuid> = sqlx::query_scalar("SELECT tag_canonical($1)")
            .bind(entry.tag.id().as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
        let rust = match tree.resolve(entry.tag.id()) {
            Resolution::Active(id) | Resolution::Retired(id) => Some(id.as_uuid()),
            Resolution::Unknown => None,
        };
        assert_eq!(sql, rust, "{}", entry.tag.slug().as_str());
    }
    // Names that differ only by marks stay six identities.
    let distinct: i64 =
        sqlx::query_scalar("SELECT count(DISTINCT id) FROM tags WHERE search_key = 'ma'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(distinct, 6);
}

fn unicode_nfd(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfd().collect()
}

// ------------------------------------------------------------------------------------------
// AC-03: overrides of one exact public revision
// ------------------------------------------------------------------------------------------

fn sample_revision() -> RevisionId {
    RevisionId::from_uuid(dev_seed::SAMPLE_REVISION)
}

async fn override_version(pool: &PgPool, revision: RevisionId) -> i64 {
    sqlx::query_scalar(
        "SELECT coalesce((SELECT version FROM revision_tag_override_heads WHERE revision_id = $1), 1)",
    )
    .bind(revision.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn command(
    vink: &Vink<PgStore>,
    revision: RevisionId,
    kind: OverrideKind,
    tag: TagId,
    expected: i64,
) -> Result<OverrideWrite, OverrideError> {
    let request = OverrideTag {
        expected_version: expected,
        work: dev_seed::SAMPLE_WORK.to_string(),
        revision: revision.to_string(),
        tag: tag.to_string(),
        kind,
        reason: "Sửa nhãn theo rà soát".into(),
    }
    .validate()
    .unwrap();
    vink.override_revision_tag(ClassificationAuthority::operator(), request)
        .await
}

pub(super) async fn act(
    vink: &Vink<PgStore>,
    kind: OverrideKind,
    tag: TagId,
) -> Result<OverrideWrite, OverrideError> {
    let expected = override_version(vink.store().pool(), sample_revision()).await;
    command(vink, sample_revision(), kind, tag, expected).await
}

async fn stored_overrides(pool: &PgPool) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT tag_id, action FROM revision_tag_overrides WHERE revision_id = $1 ORDER BY tag_id",
    )
    .bind(dev_seed::SAMPLE_REVISION)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// What the author owns and publication serves: never touched by an override.
async fn author_state(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', p.revision_id, p.metadata_snapshot_id, p.generation, p.published_at,
                          r.content_hash, r.metadata_snapshot_id,
                          (SELECT version FROM work_draft_metadata WHERE work_id = p.work_id),
                          (SELECT string_agg(slot || ':' || tag_id, ',' ORDER BY slot)
                             FROM work_draft_tags WHERE work_id = p.work_id),
                          (SELECT string_agg(id || ':' || digest, ',' ORDER BY id)
                             FROM work_metadata_snapshots WHERE work_id = p.work_id))
           FROM publications p JOIN revisions r ON r.id = p.revision_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn overrides_change_one_child_per_command_with_an_audit_and_touch_nothing_else(pool: PgPool) {
    let vink = seeded(&pool).await;
    let tho = create(&vink, "form", "Thơ").await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let mut children = Vec::new();
    for n in 0..7 {
        children.push(create_child(&vink, gia_dinh, &format!("Nhánh {n}")).await);
    }
    let before = author_state(&pool).await;
    // More than five Admin additions: the AI cap does not bind Admin (Q17).
    for (n, child) in children.iter().take(6).enumerate() {
        let write = act(&vink, OverrideKind::Add, *child).await.unwrap();
        assert_eq!(write.version().get(), n as i64 + 2);
        assert!(write.changed());
    }
    assert_eq!(stored_overrides(&pool).await.len(), 6);
    // Exclude one, then a same-state command still advances the version (changed: false).
    let write = act(&vink, OverrideKind::Exclude, children[0])
        .await
        .unwrap();
    assert_eq!(write.version().get(), 8);
    let again = act(&vink, OverrideKind::Exclude, children[0])
        .await
        .unwrap();
    assert!(!again.changed());
    assert_eq!(again.version().get(), 9);
    // Clear withdraws the group: back to "no override" for that child.
    act(&vink, OverrideKind::Clear, children[0]).await.unwrap();
    let stored = stored_overrides(&pool).await;
    assert_eq!(stored.len(), 5);
    assert!(stored.iter().all(|(_, action)| action == "add"));
    // Refusals write nothing (version, rows, history).
    let history = rows(&pool, "revision_tag_override_changes").await;
    let version = override_version(&pool, sample_revision()).await;
    for (tag, expected) in [
        (gia_dinh, OverrideRejection::NotChild(gia_dinh)),
        (tho, OverrideRejection::NotChild(tho)),
        (
            TagId::from_uuid(Uuid::now_v7()),
            OverrideRejection::UnknownTag(TagId::from_uuid(Uuid::nil())),
        ),
    ] {
        match act(&vink, OverrideKind::Add, tag).await {
            Err(OverrideError::Rejected(got)) => {
                assert_eq!(
                    std::mem::discriminant(&got),
                    std::mem::discriminant(&expected)
                );
            }
            other => panic!("{other:?}"),
        }
    }
    retire(&vink, children[6], None).await.unwrap();
    assert_eq!(
        act(&vink, OverrideKind::Add, children[6]).await,
        Err(OverrideError::Rejected(OverrideRejection::Retired(
            children[6]
        )))
    );
    // Excluding a retired child is lawful.
    act(&vink, OverrideKind::Exclude, children[6])
        .await
        .unwrap();
    let version = version + 1;
    assert_eq!(
        rows(&pool, "revision_tag_override_changes").await,
        history + 1
    );
    // A stale version conflicts.
    assert_eq!(
        command(
            &vink,
            sample_revision(),
            OverrideKind::Add,
            children[0],
            version - 1
        )
        .await,
        Err(OverrideError::Conflict {
            current: vink_app::domain::taxonomy::OverrideVersion::new(version).unwrap()
        })
    );
    assert_eq!(override_version(&pool, sample_revision()).await, version);
    // Audit: one row per version, the credential that ran it, the reason; no manuscript.
    let audit: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT version, kind, database_role, reason FROM revision_tag_override_changes
          WHERE revision_id = $1 ORDER BY version",
    )
    .bind(dev_seed::SAMPLE_REVISION)
    .fetch_all(&pool)
    .await
    .unwrap();
    let role: String = sqlx::query_scalar("SELECT session_user::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audit.len() as i64, version - 1);
    assert!(audit.iter().enumerate().all(|(i, (v, _, r, why))| {
        *v == i as i64 + 2 && *r == role && why == "Sửa nhãn theo rà soát"
    }));
    // The author's tags, snapshot, digest, content hash and pointer did not move.
    assert_eq!(author_state(&pool).await, before);
    // The operator read shows identities and their canonical groups.
    let read = vink
        .revision_overrides(
            &dev_seed::SAMPLE_WORK.to_string(),
            &dev_seed::SAMPLE_REVISION.to_string(),
        )
        .await
        .unwrap();
    assert!(read.readable);
    assert_eq!(read.version.get(), version);
    assert_eq!(read.history.len() as i64, version - 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_merge_collision_keeps_both_rows_until_a_new_command_decides_the_group(pool: PgPool) {
    use vink_app::domain::taxonomy::{
        AiVisibility, EnrichmentGeneration, Override, RevisionClassification, WorkTags, classify,
    };
    let vink = seeded(&pool).await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    let mau_tu = create_child(&vink, gia_dinh, "Mẫu tử").await;
    act(&vink, OverrideKind::Add, me).await.unwrap();
    act(&vink, OverrideKind::Exclude, mau_tu).await.unwrap();
    // Mẫu tử is merged into Tình mẹ: one canonical group now holds an add and an exclusion.
    merge(&vink, mau_tu, me).await.unwrap();
    assert_eq!(
        stored_overrides(&pool).await.len(),
        2,
        "a merge rewrites no override row"
    );
    let read = vink
        .revision_overrides(
            &dev_seed::SAMPLE_WORK.to_string(),
            &dev_seed::SAMPLE_REVISION.to_string(),
        )
        .await
        .unwrap();
    assert!(read.overrides.iter().all(|o| o.group == Some(me)));
    // The projection's rule on exactly these rows: the exclusion wins.
    let overrides = read
        .overrides
        .iter()
        .map(|o| Override {
            tag: o.tag,
            action: o.action,
        })
        .collect::<Vec<_>>();
    let state = RevisionClassification::restore(
        sample_revision(),
        EnrichmentGeneration::FIRST,
        Vec::new(),
        None,
        overrides,
        read.version,
    )
    .unwrap();
    let all = vink.catalog_listing().await.unwrap();
    let tree = CatalogTree::restore(
        all.entries
            .iter()
            .map(|e| TreeNode::lift(e.tag.facts()))
            .collect(),
    )
    .unwrap();
    let shown = classify(&WorkTags::EMPTY, &state, &tree, AiVisibility::Shown).unwrap();
    assert!(
        shown.children().is_empty(),
        "exclude wins in the merged group"
    );
    // A new command on either identity decides the whole group; `clear` empties it.
    let write = act(&vink, OverrideKind::Clear, mau_tu).await.unwrap();
    assert_eq!(write.group(), me);
    assert!(stored_overrides(&pool).await.is_empty());
    let (kind, tag, group): (String, Uuid, Uuid) = sqlx::query_as(
        "SELECT kind, tag_id, group_id FROM revision_tag_override_changes
          WHERE revision_id = $1 ORDER BY version DESC LIMIT 1",
    )
    .bind(dev_seed::SAMPLE_REVISION)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (kind.as_str(), tag, group),
        ("clear", mau_tu.as_uuid(), me.as_uuid())
    );
}

/// The test database's URL for a child process.
fn database_url(pool: &PgPool) -> String {
    let base = std::env::var("DATABASE_URL").expect("the postgres lane sets DATABASE_URL");
    let database = pool.connect_options().get_database().unwrap().to_owned();
    let (prefix, _) = base.rsplit_once('/').unwrap();
    format!("{prefix}/{database}")
}

fn vink_tag(database_url: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vink-app"))
        .env_clear()
        .env("DATABASE_URL", database_url)
        .env("VINK_PROFILE", "local")
        .env("RUST_LOG", "warn")
        .arg("tag")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_retry_after_a_lost_acknowledgement_conflicts_and_never_audits_twice(pool: PgPool) {
    let vink = seeded(&pool).await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    let url = database_url(&pool);
    let args = [
        "override",
        "add",
        "1",
        &dev_seed::SAMPLE_WORK.to_string(),
        &dev_seed::SAMPLE_REVISION.to_string(),
        &me.to_string(),
        "bổ",
        "sung",
    ]
    .map(|s| s.to_string());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // The command commits; its answer is lost (the operator never saw it). The retry carries the
    // same version: a conflict that writes nothing, so the audit has exactly one row.
    let first = vink_tag(&url, &args);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    assert!(
        text(&first.stdout).starts_with("override version 2: add "),
        "{}",
        text(&first.stdout)
    );
    let retry = vink_tag(&url, &args);
    assert_eq!(retry.status.code(), Some(2), "{}", text(&retry.stdout));
    assert!(
        text(&retry.stderr).contains("at version 2; nothing was written"),
        "{}",
        text(&retry.stderr)
    );
    assert_eq!(rows(&pool, "revision_tag_override_changes").await, 1);
    assert_eq!(
        stored_overrides(&pool).await,
        [(me.as_uuid(), "add".to_owned())]
    );
    // Reconciliation: the operator reads the revision and finds the desired state.
    let read = vink_tag(
        &url,
        &[
            "overrides",
            &dev_seed::SAMPLE_WORK.to_string(),
            &dev_seed::SAMPLE_REVISION.to_string(),
        ],
    );
    let stdout = text(&read.stdout);
    assert!(stdout.contains("\treadable\n"), "{stdout}");
    assert!(stdout.contains("override version\t2\n"), "{stdout}");
    assert!(
        stdout.contains(&format!("override\t{me}\tadd\t2\t{me}")),
        "{stdout}"
    );
    assert!(!stdout.contains("<"), "identities only");
    // The catalog CLI: create-child and merge, refusals exit 2.
    let created = vink_tag(
        &url,
        &[
            "create-child",
            &catalog_version(&pool).await.to_string(),
            &gia_dinh.to_string(),
            "Tình",
            "cha",
        ],
    );
    assert_eq!(created.status.code(), Some(0), "{}", text(&created.stderr));
    assert!(
        text(&created.stdout).contains(&format!(
            "\ttheme\tactive\ttình-cha\tTình cha\t-\t-\t{gia_dinh}\t-"
        )),
        "{}",
        text(&created.stdout)
    );
    let refused = vink_tag(
        &url,
        &[
            "merge",
            &catalog_version(&pool).await.to_string(),
            &gia_dinh.to_string(),
            &me.to_string(),
        ],
    );
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        text(&refused.stderr).contains("a root and a child never merge"),
        "{}",
        text(&refused.stderr)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn pointer_and_readability_changes_before_commit_write_nothing(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    // FIXTURE: a publication transaction holds the pointer and republishes another revision.
    let replacement = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         SELECT $1, work_id, title, document, content_hash, created_by FROM revisions WHERE id = $2",
    )
    .bind(replacement)
    .bind(dev_seed::SAMPLE_REVISION)
    .execute(&pool)
    .await
    .unwrap();
    let mut publisher = PgConnection::connect(&database_url(&pool)).await.unwrap();
    let mut tx = publisher.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM publications WHERE work_id = $1 FOR UPDATE")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&mut *tx)
        .await
        .unwrap();
    let pid = backend_pid(&mut tx).await;
    let pending = {
        let vink = vink.clone();
        tokio::spawn(async move { act(&vink, OverrideKind::Add, me).await })
    };
    wait_blocked_by(&pool, pid).await;
    sqlx::query(
        "UPDATE publications SET revision_id = $2, generation = generation + 1 WHERE work_id = $1",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .bind(replacement)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        pending.await.unwrap(),
        Err(OverrideError::Rejected(OverrideRejection::NotReadable))
    );
    assert_eq!(rows(&pool, "revision_tag_override_changes").await, 0);
    assert_eq!(rows(&pool, "revision_tag_override_heads").await, 0);
    // The new revision starts with no override (another RevisionId, same content hash).
    let replacement = RevisionId::from_uuid(replacement);
    command(&vink, replacement, OverrideKind::Add, me, 1)
        .await
        .unwrap();
    assert_eq!(override_version(&pool, sample_revision()).await, 1);
    // The override holds the publication prefix while it waits for the catalog: a concurrent
    // pointer move waits behind it, then commits; no deadlock, one order.
    let mut curator = PgConnection::connect(&database_url(&pool)).await.unwrap();
    let mut catalog = curator.begin().await.unwrap();
    sqlx::query("SELECT version FROM tag_catalog FOR UPDATE")
        .execute(&mut *catalog)
        .await
        .unwrap();
    let curator_pid = backend_pid(&mut catalog).await;
    let pending = {
        let vink = vink.clone();
        tokio::spawn(async move { command(&vink, replacement, OverrideKind::Exclude, me, 2).await })
    };
    wait_blocked_by(&pool, curator_pid).await;
    let mover = {
        let pool = pool.clone();
        tokio::spawn(async move {
            sqlx::query("UPDATE publications SET generation = generation + 1 WHERE work_id = $1")
                .bind(dev_seed::SAMPLE_WORK)
                .execute(&pool)
                .await
                .unwrap()
                .rows_affected()
        })
    };
    wait_blocked(&pool, 2).await;
    catalog.rollback().await.unwrap();
    assert!(pending.await.unwrap().is_ok());
    assert_eq!(mover.await.unwrap(), 1);
    // Withdrawal (FIXTURE) and author deletion revoke readability: refused, nothing written.
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    let history = rows(&pool, "revision_tag_override_changes").await;
    assert_eq!(
        command(&vink, replacement, OverrideKind::Clear, me, 3).await,
        Err(OverrideError::Rejected(OverrideRejection::NotReadable))
    );
    assert_eq!(rows(&pool, "revision_tag_override_changes").await, history);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn catalog_changes_overrides_and_pointer_moves_interleave_without_deadlock(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let mut children = Vec::new();
    for n in 0..8 {
        children.push(create_child(&vink, gia_dinh, &format!("Nhánh {n}")).await);
    }
    let mut tasks = Vec::new();
    for round in 0..8usize {
        let (vink_a, vink_b, pool_c) = (vink.clone(), vink.clone(), pool.clone());
        let (child, next) = (children[round], children[(round + 1) % 8]);
        tasks.push(tokio::spawn(async move {
            // An override and a catalog change on the same group, plus a pointer touch.
            let a = act(&vink_a, OverrideKind::Add, child).await;
            matches!(a, Ok(_) | Err(OverrideError::Conflict { .. }))
        }));
        tasks.push(tokio::spawn(async move {
            let b = curate(
                &vink_b,
                CatalogRequest::Describe {
                    tag: next.to_string(),
                    description: Some(format!("Vòng {round}")),
                },
            )
            .await;
            matches!(b, Ok(_) | Err(CatalogError::Conflict { .. }))
        }));
        tasks.push(tokio::spawn(async move {
            let mut tx = pool_c.begin().await.unwrap();
            sqlx::query("SELECT 1 FROM publications WHERE work_id = $1 FOR UPDATE")
                .bind(dev_seed::SAMPLE_WORK)
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("UPDATE publications SET generation = generation + 1 WHERE work_id = $1")
                .bind(dev_seed::SAMPLE_WORK)
                .execute(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.is_ok()
        }));
    }
    for task in tasks {
        assert!(
            task.await.unwrap(),
            "every writer finishes with a known outcome"
        );
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn overrides_cannot_be_written_or_rewritten_by_direct_sql(pool: PgPool) {
    let vink = seeded(&pool).await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    let cha = create_child(&vink, gia_dinh, "Tình cha").await;
    act(&vink, OverrideKind::Add, me).await.unwrap();
    let (w, r) = (dev_seed::SAMPLE_WORK, dev_seed::SAMPLE_REVISION);
    let step = |kind: &str, tag: TagId| {
        vec![
            format!("UPDATE revision_tag_override_heads SET version = 3 WHERE revision_id = '{r}'"),
            format!(
                "INSERT INTO revision_tag_override_changes
                   (revision_id, version, work_id, kind, tag_id, group_id, changed, authority, reason)
                 VALUES ('{r}', 3, '{w}', '{kind}', '{tag}', '{tag}', true, 'operator', 'sql')"
            ),
        ]
    };
    for (statements, needle) in [
        (
            vec![format!(
                "INSERT INTO revision_tag_overrides (revision_id, tag_id, action, version)
                 VALUES ('{r}', '{cha}', 'add', 2)"
            )],
            "without an audited version step",
        ),
        (
            vec![format!(
                "DELETE FROM revision_tag_overrides WHERE revision_id = '{r}'"
            )],
            "without an audited version step",
        ),
        (
            [
                step("add", cha),
                vec![format!(
                    "INSERT INTO revision_tag_overrides (revision_id, tag_id, action, version)
                 VALUES ('{r}', '{gia_dinh}', 'add', 3)"
                )],
            ]
            .concat(),
            "attach children only",
        ),
        (
            // The audit says `add Tình cha`, the rows say nothing changed.
            step("add", cha),
            "does not describe group",
        ),
        (
            vec![format!(
                "UPDATE revision_tag_override_changes SET reason = 'khác' WHERE revision_id = '{r}'"
            )],
            "rows are immutable",
        ),
        (
            vec![format!(
                "DELETE FROM revision_tag_override_heads WHERE revision_id = '{r}'"
            )],
            "rows are retained",
        ),
        (
            vec![format!(
                "UPDATE revision_tag_override_heads SET version = 3 WHERE revision_id = '{r}'"
            )],
            "has no audit row",
        ),
    ] {
        assert_refused(&pool, &statements, needle).await;
    }
    retire(&vink, cha, None).await.unwrap();
    assert_refused(
        &pool,
        &[
            step("add", cha),
            vec![format!(
                "INSERT INTO revision_tag_overrides (revision_id, tag_id, action, version)
             VALUES ('{r}', '{cha}', 'add', 3)"
            )],
        ]
        .concat(),
        "adds inactive tag",
    )
    .await;
    assert_eq!(
        stored_overrides(&pool).await,
        [(me.as_uuid(), "add".to_owned())]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn erasing_a_work_removes_its_overrides_and_reasons_and_refuses_new_ones(pool: PgPool) {
    let vink = seeded(&pool).await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    act(&vink, OverrideKind::Add, me).await.unwrap();
    // The author deletes the work through the real route; its retirement erases overrides.
    let app = app_router(&pool);
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/works/{}/delete", dev_seed::SAMPLE_WORK),
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(serde_json::json!({"command_key": "delete-736", "expected_generation": 2})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(stored_overrides(&pool).await.is_empty());
    let (heads, reasons): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM revision_tag_override_heads),
                (SELECT count(reason) FROM revision_tag_override_changes)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (heads, reasons),
        (1, 0),
        "the version fence stays, reasons go"
    );
    assert_eq!(
        act(&vink, OverrideKind::Add, me).await,
        Err(OverrideError::Rejected(OverrideRejection::NotReadable))
    );
}

// ------------------------------------------------------------------------------------------
// AC-04: V1 clients keep working; V2 clients reach every child; failures roll back
// ------------------------------------------------------------------------------------------

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn v1_routes_never_offer_a_child_as_a_root_and_v2_reaches_every_child(pool: PgPool) {
    let app = app(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    alias(&vink, gia_dinh, "Nhà").await;
    let ky_uc = create(&vink, "theme", "Ký ức").await;
    let mut children = Vec::new();
    for n in 0..205 {
        children.push(create_child(&vink, gia_dinh, &format!("Nhánh {n:03}")).await);
    }
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    // V1: the default list, the desk's `facet=theme` list and suggestions are roots only.
    for path in [
        "/api/v1/tags",
        "/api/v1/tags?facet=theme",
        "/api/v1/tags/suggestions?q=nh%C3%A1nh",
        "/api/v1/tags/suggestions?q=t%C3%ACnh",
    ] {
        let (status, cache, body) = call(&app, "GET", path, None, None, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        let body = json(&body);
        let tags = body
            .get("tags")
            .or_else(|| body.get("suggestions"))
            .unwrap();
        for item in tags.as_array().unwrap() {
            let tag = item.get("tag").unwrap_or(item);
            assert!(tag["parent"].is_null(), "{path}: {tag}");
        }
    }
    let (_, _, body) = call(&app, "GET", "/api/v1/tags?facet=theme", None, None, None).await;
    assert_eq!(json(&body)["tags"].as_array().unwrap().len(), 2);
    // A child sent as an author theme is refused at the server; the draft is unchanged.
    let path = format!("/api/v1/drafts/{}/tags", dev_seed::SAMPLE_WORK);
    let (status, _, body) = call(
        &app,
        "PUT",
        &path,
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(serde_json::json!({"expected_version": 1, "form": null, "themes": [ky_uc.to_string(), me.to_string()]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(json(&body)["error"]["code"], "wrong_facet");
    assert_eq!(rows(&pool, "work_draft_tags").await, 0);
    // … and by the schema for any writer (an older binary or direct SQL).
    assert_refused(
        &pool,
        &[
            format!("INSERT INTO work_draft_metadata (work_id) VALUES ('{}') ON CONFLICT DO NOTHING", dev_seed::SAMPLE_WORK),
            format!(
                "INSERT INTO work_draft_tags (work_id, slot, tag_id, facet) VALUES ('{}', 1, '{me}', 'theme')",
                dev_seed::SAMPLE_WORK
            ),
        ],
        "authors choose root themes only",
    )
    .await;
    // V2: a branch by its root's slug (here an alias), every child over pages, in order.
    let mut seen = Vec::new();
    let mut next: Option<String> = None;
    loop {
        let path = match &next {
            None => "/api/v1/tags?parent=nh%C3%A0".to_owned(),
            Some(cursor) => format!("/api/v1/tags?parent=nh%C3%A0&cursor={cursor}"),
        };
        let (status, _, body) = call(&app, "GET", &path, None, None, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let body = json(&body);
        assert_eq!(body["parent"]["tag_id"], gia_dinh.to_string());
        for tag in body["tags"].as_array().unwrap() {
            assert_eq!(tag["parent"]["slug"], "gia-đình");
            seen.push(tag["tag_id"].as_str().unwrap().to_owned());
        }
        match body["next_cursor"].as_str() {
            Some(cursor) => {
                assert_eq!(body["truncated"], true);
                next = Some(cursor.to_owned());
            }
            None => break,
        }
    }
    assert_eq!(seen.len(), 206);
    let mut distinct = seen.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 206);
    // A child found beyond the first page by a branch lookup; a deep link names its root.
    let (_, _, body) = call(
        &app,
        "GET",
        "/api/v1/tags/suggestions?q=nh%C3%A1nh%20204&parent=gia-%C4%91%C3%ACnh",
        None,
        None,
        None,
    )
    .await;
    assert_eq!(
        json(&body)["suggestions"][0]["tag"]["tag_id"],
        children[204].to_string()
    );
    let (_, _, body) = call(
        &app,
        "GET",
        "/api/v1/tags/slugs/t%C3%ACnh-m%E1%BA%B9",
        None,
        None,
        None,
    )
    .await;
    let body = json(&body);
    assert_eq!(
        (
            body["resolution"].as_str(),
            body["tag"]["parent"]["tag_id"].as_str()
        ),
        (Some("canonical"), Some(gia_dinh.to_string().as_str()))
    );
    // Unknown or non-root parents are 404; a foreign or malformed cursor is 422.
    for path in [
        "/api/v1/tags?parent=bi%E1%BB%83n",
        "/api/v1/tags?parent=t%C3%ACnh-m%E1%BA%B9",
    ] {
        let (status, _, _) = call(&app, "GET", path, None, None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, _, body) = call(&app, "GET", "/api/v1/tags?cursor=zz", None, None, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json(&body)["error"]["field"], "cursor");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_failure_inside_a_change_rolls_back_rows_audit_and_version(pool: PgPool) {
    let vink = seeded(&pool).await;
    let a = create(&vink, "theme", "Ký ức").await;
    let b = create(&vink, "theme", "Kỷ niệm").await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    // Fault injection after the rows and before the audit commit.
    sqlx::raw_sql(
        "CREATE FUNCTION fail_audit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'injected failure'; END; $$;
         CREATE TRIGGER inject_catalog BEFORE INSERT ON tag_catalog_changes
             FOR EACH ROW WHEN (NEW.operation = 'merge') EXECUTE FUNCTION fail_audit();
         CREATE TRIGGER inject_override BEFORE INSERT ON revision_tag_override_changes
             FOR EACH ROW EXECUTE FUNCTION fail_audit();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let version = catalog_version(&pool).await;
    assert_eq!(
        merge(&vink, a, b).await.unwrap_err(),
        CatalogError::Internal
    );
    let status: String = sqlx::query_scalar("SELECT status FROM tags WHERE id = $1")
        .bind(a.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        (status.as_str(), catalog_version(&pool).await),
        ("active", version)
    );
    assert_eq!(
        act(&vink, OverrideKind::Add, me).await.unwrap_err(),
        OverrideError::Internal
    );
    assert_eq!(rows(&pool, "revision_tag_override_heads").await, 0);
    assert!(stored_overrides(&pool).await.is_empty());
}

// ------------------------------------------------------------------------------------------
// AC-05: a logical backup restores the canonical map and the overrides
// ------------------------------------------------------------------------------------------

fn pg_tool(name: &str) -> Command {
    match std::env::var_os("VINK_PG_BIN") {
        Some(dir) => Command::new(std::path::Path::new(&dir).join(name)),
        None => Command::new(name),
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_dump_restores_the_canonical_map_and_overrides_and_keeps_erasures(pool: PgPool) {
    let vink = seeded(&pool).await;
    let a = create(&vink, "theme", "Ký ức").await;
    let b = create(&vink, "theme", "Kỷ niệm").await;
    let gia_dinh = create(&vink, "theme", "Gia đình").await;
    let me = create_child(&vink, gia_dinh, "Tình mẹ").await;
    let cha = create_child(&vink, gia_dinh, "Tình cha").await;
    merge(&vink, a, b).await.unwrap();
    act(&vink, OverrideKind::Add, me).await.unwrap();
    act(&vink, OverrideKind::Exclude, cha).await.unwrap();
    let state = |pool: PgPool| async move {
        let map: Vec<(Uuid, Option<Uuid>)> =
            sqlx::query_as("SELECT id, tag_canonical(id) FROM tags ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        let overrides: Vec<(Uuid, Uuid, String, i64)> = sqlx::query_as(
            "SELECT revision_id, tag_id, action, version FROM revision_tag_overrides ORDER BY 1, 2",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let history: Vec<(Uuid, i64, Option<String>)> = sqlx::query_as(
            "SELECT revision_id, version, reason FROM revision_tag_override_changes ORDER BY 1, 2",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        (map, overrides, history, catalog_version(&pool).await)
    };
    let before = state(pool.clone()).await;
    let url = database_url(&pool);
    let dump = std::env::temp_dir().join(format!("vink-736-{}.dump", Uuid::now_v7()));
    let out = pg_tool("pg_dump")
        .args(["--format=custom", "--file"])
        .arg(&dump)
        .args(["--dbname", &url])
        .output()
        .expect("pg_dump from VINK_PG_BIN or PATH");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let target = format!("vink_736_restore_{}", Uuid::now_v7().simple());
    sqlx::query(AssertSqlSafe(format!(
        "CREATE DATABASE {target} WITH TEMPLATE template0 ENCODING 'UTF8'"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let target_url = format!("{prefix}/{target}");
    let out = pg_tool("pg_restore")
        .args(["--exit-on-error", "--no-owner", "--dbname", &target_url])
        .arg(&dump)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&dump);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let restored = PgPoolOptions::new()
        .max_connections(2)
        .connect(&target_url)
        .await
        .unwrap();
    assert_eq!(state(restored.clone()).await, before);
    // The restored schema still guards: a write without a version step is refused there too.
    let refused = sqlx::query("UPDATE tags SET description = 'x' WHERE id = $1")
        .bind(b.as_uuid())
        .execute(&restored)
        .await;
    assert!(refused.is_err());
    restored.close().await;
    sqlx::query(AssertSqlSafe(format!("DROP DATABASE {target}")))
        .execute(&pool)
        .await
        .unwrap();
}
