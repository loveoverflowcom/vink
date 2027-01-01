//! PostgreSQL adapter of public reads: discovery (TAG-PR-04 #98, Taxonomy V2 #737) and the single
//! publication.
//!
//! Every read is ONE read-only snapshot (`REPEATABLE READ, READ ONLY`, taken at its first
//! statement): filter slugs, their canonical groups and children, matching works, the metadata
//! snapshots bound in their publication rows, the Admin overrides of exactly the pointed
//! revisions and the catalog rows that resolve them belong to one database state. A withdrawal,
//! republish, pointer move, override, rename, merge or retirement committed before that statement
//! is seen whole; one committed later is not seen at all, and the response's validator is
//! computed from exactly what was read.
//!
//! Visibility is the join itself: a work is public only through `readable_work_publications`
//! (pointer → revision of the same work → owner principal, minus hidden, removed, deleted works
//! and deleted accounts). `working_drafts`, `work_draft_metadata` and `work_draft_tags` are never
//! named here, so a private title, private tags or an unpublished work cannot match, be counted
//! or change a page. Overrides are read by the pointed `revision_id` only: those of a pending or
//! rejected revision R2 never reach R1's card, list or Reader (Q19), and a pointer move switches
//! both together.
//!
//! The text match folds both sides with the SQL `vink_search_key` (migration
//! `20261110000000_public_discovery`), mirroring `SearchKey::of`: the stored side through the
//! generated columns `title_search_key`/`display_name_search_key`, the query in its own statement.
//! Cursor scope uses that same query key. The word-prefix test (`strpos` of `' ' || key`) treats
//! the reader's text as a literal.
//!
//! Tag filters (Q12) are canonical identities decided by `filter_tags` from the same snapshot's
//! slug rows; a filter that can match nothing is answered without searching. [`filter_slots`]
//! expands each into the identities that stand for it (its merge group, and for a root the merge
//! groups of its active children), so the search itself is plain joins over indexes: a form or a
//! root matches an author slot of the bound snapshot, a root or a child matches an Admin `add` of
//! the pointed revision that no `exclude` of the same canonical child cancels (`add` EXCEPT
//! `exclude` over `(revision, canonical child)` pairs). Conditions are in
//! the WHERE clause, never a join, so a work matching through several paths is still one row and
//! is counted once before LIMIT. Pages are keyset (newest first, then work id), read with one row
//! more than a page; there is no OFFSET and no count.

use std::collections::{HashMap, HashSet};

use sqlx::postgres::PgConnection;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::PgStore;
use super::author_works::{AUTHOR_METRICS_SQL, ViewRow, view_count};
use super::error::{classify, integrity};
use super::postgres::{content, parse_account_kind};
use super::snapshot::read_snapshot;
use super::taxonomy::{
    SlotRow, public_overrides, resolution_catalog, slug_facts_of, tags_from_slots,
};
use crate::application::ports::{
    DiscoveryFacts, DiscoveryRequest, PublicCardFacts, PublicationFacts, PublicationStore,
    ReaderWorkFacts, StoreError,
};
use crate::application::profile::AuthorAttribution;
use crate::application::{PublicViews, PublicWorkStats};
use crate::domain::discovery::{MAX_FILTER_TAGS, filter_tags};
use crate::domain::document::{DocumentData, public_excerpt};
use crate::domain::ids::{RevisionId, TagId, WorkId};
use crate::domain::taxonomy::{
    CatalogTag, MetadataSnapshot, Override, resolve_slug, through_merges,
};
use crate::domain::work_view::count::ViewCount;

/// One filter condition (Q12) as the search binds it, five parameters:
///
/// - `$a`: identities an author slot of the bound snapshot may hold for it (its merge group;
///   empty for a child, which no author slot holds);
/// - `$r`: the filter itself when it is a root (NULL otherwise): its active children that are the
///   only identity of their merge group are found here, through `tags.parent_id`, without
///   shipping the branch to Rust;
/// - `$s`: a child filter that is the only identity of its group;
/// - `$c`/`$k`: members of merge groups with more than one identity, each with its canonical
///   child.
///
/// A single-identity child is effective when added, as it is: `(revision_id, tag_id)` is the
/// override key, so no `exclude` of the same revision can name its group. In a larger group an
/// `exclude` of one member cancels an `add` of another (the exclusion wins a merge collision), so
/// effective pairs are `(revision, canonical)` of `add` EXCEPT `exclude`. A slot whose `$a` is
/// NULL is unused and, planned with its actual parameters, folds to TRUE; a branch whose
/// parameter is NULL folds to FALSE and is never executed. Every subquery is
/// uncorrelated: computed once per statement (index scans and hash joins), then probed per
/// candidate row of the order index, never once per work or per override row. When the AI set
/// arrives (#739) in its own table, an Admin `exclude` can name the same identity as an AI result,
/// so single-identity children need the exclusion check there too.
macro_rules! filter_slot {
    ($a:literal, $r:literal, $s:literal, $c:literal, $k:literal) => {
        concat!(
            "
       AND (",
            $a,
            "::uuid[] IS NULL
            OR p.metadata_snapshot_id IN (
                SELECT t.snapshot_id FROM work_metadata_snapshot_tags t
                 WHERE t.tag_id = ANY(",
            $a,
            "::uuid[]))
            OR (",
            $r,
            "::uuid IS NOT NULL AND p.revision_id IN (
                SELECT o.revision_id
                  FROM revision_tag_overrides o
                  JOIN tags c ON c.id = o.tag_id
                 WHERE o.action = 'add' AND c.parent_id = ",
            $r,
            "::uuid AND c.status = 'active'
                   AND NOT EXISTS (SELECT 1 FROM tags g WHERE g.merged_into = c.id)))
            OR (",
            $s,
            "::uuid[] IS NOT NULL AND p.revision_id IN (
                SELECT o.revision_id FROM revision_tag_overrides o
                 WHERE o.action = 'add' AND o.tag_id = ANY(",
            $s,
            "::uuid[])))
            OR (",
            $c,
            "::uuid[] IS NOT NULL AND p.revision_id IN (
                SELECT effective.revision_id FROM (
                    SELECT o.revision_id, m.canonical
                      FROM unnest(",
            $c,
            "::uuid[], ",
            $k,
            "::uuid[]) AS m (id, canonical)
                      JOIN revision_tag_overrides o ON o.tag_id = m.id AND o.action = 'add'
                    EXCEPT
                    SELECT x.revision_id, e.canonical
                      FROM unnest(",
            $c,
            "::uuid[], ",
            $k,
            "::uuid[]) AS e (id, canonical)
                      JOIN revision_tag_overrides x ON x.tag_id = e.id AND x.action = 'exclude'
                ) AS effective)))"
        )
    };
}

/// The search. `$1` is the folded query key (or NULL), `$2`/`$3` the position to start after (or
/// NULL), `$4` the rows to read, then one [`FilterSlot`] per filter tag in `$5..=$24` (four
/// slots: [`MAX_FILTER_TAGS`]). `published_at <= $2` lets the order index start at the cursor.
/// Public only so that the measurement test can `EXPLAIN` exactly this statement.
pub const DISCOVERY_SEARCH_SQL: &str = concat!(
    "
    SELECT p.work_id, p.revision_id, r.title, r.document, a.display_name, a.handle, a.retired, a.avatar_id,
           a.account_kind,
           public_moderator_badge(a.id) AS is_moderator,
           p.published_at, p.metadata_snapshot_id, s.digest, f.first_published_at
      FROM readable_work_publications p
      JOIN revisions r ON r.work_id = p.work_id AND r.id = p.revision_id
      JOIN works w ON w.id = p.work_id
      JOIN public_author_attribution a ON a.id = w.owner_id
      LEFT JOIN work_first_publications f ON f.work_id = p.work_id AND f.provenance = 'exact'
      LEFT JOIN work_metadata_snapshots s
             ON s.work_id = p.work_id AND s.id = p.metadata_snapshot_id
     WHERE ($1::text IS NULL
            OR strpos(' ' || r.title_search_key, ' ' || $1) > 0
            OR strpos(' ' || a.display_name_search_key, ' ' || $1) > 0)",
    filter_slot!("$5", "$6", "$7", "$8", "$9"),
    filter_slot!("$10", "$11", "$12", "$13", "$14"),
    filter_slot!("$15", "$16", "$17", "$18", "$19"),
    filter_slot!("$20", "$21", "$22", "$23", "$24"),
    "
       AND ($2::timestamptz IS NULL
            OR (p.published_at <= $2 AND (p.published_at < $2 OR p.work_id > $3::uuid)))
     ORDER BY p.published_at DESC, p.work_id
     LIMIT $4"
);

/// The identities a filter tag's slot names, read from the catalog in the search's snapshot: the
/// tag itself, its active children that are the target of a merge when it is a root (seeds; the
/// other children are found by the search through `parent_id`), and everything merged into a
/// seed, transitively (merges stay inside one facet and one parent, and only target active tags).
/// A retired child, and anything merged into one, is no seed: it never makes a work match (Q22).
const FILTER_MEMBERS_SQL: &str = "
    WITH RECURSIVE members (id, filter, canonical) AS (
        SELECT f.id, f.id, f.id FROM tags f WHERE f.id = ANY($1::uuid[])
        UNION ALL
        SELECT c.id, c.parent_id, c.id FROM tags c
         WHERE c.parent_id = ANY($1::uuid[]) AND c.status = 'active'
           AND EXISTS (SELECT 1 FROM tags g WHERE g.merged_into = c.id)
        UNION ALL
        SELECT t.id, m.filter, m.canonical FROM members m JOIN tags t ON t.merged_into = m.id
    )
    SELECT m.id, m.filter, m.canonical, f.parent_id IS NOT NULL AS child_filter,
           f.facet = 'theme' AND f.parent_id IS NULL AS root_filter
      FROM members m JOIN tags f ON f.id = m.filter";

/// One filter tag's condition, as [`DISCOVERY_SEARCH_SQL`] binds it (see `filter_slot!`). An
/// absent part is bound as NULL, so a plan with the actual parameters drops its subquery.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterSlot {
    pub authors: Vec<Uuid>,
    pub root: Option<Uuid>,
    pub singles: Option<Vec<Uuid>>,
    pub merged: Option<Vec<Uuid>>,
    pub canonical: Option<Vec<Uuid>>,
}

/// The slots of canonical filter `tags` (from `filter_tags`), in their order, in one statement on
/// the caller's snapshot. A tag without a catalog row is corruption, not an empty match.
/// Public only so that the measurement test can bind what production binds.
pub async fn filter_slots(
    conn: &mut PgConnection,
    tags: &[TagId],
) -> Result<Vec<FilterSlot>, StoreError> {
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    if tags.len() > MAX_FILTER_TAGS {
        return Err(integrity("filter tags", tags.len()));
    }
    let ids: Vec<Uuid> = tags.iter().map(TagId::as_uuid).collect();
    type Member = (Uuid, Uuid, Uuid, bool, bool);
    let rows: Vec<Member> = sqlx::query_as(FILTER_MEMBERS_SQL)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(classify)?;
    ids.iter()
        .map(|filter| {
            let mine: Vec<&Member> = rows.iter().filter(|row| row.1 == *filter).collect();
            let Some(&&(_, _, _, child, root)) = mine.first() else {
                return Err(integrity("filter tag row", filter));
            };
            let mut slot = FilterSlot::default();
            let mut merged = Vec::new();
            let mut canonical = Vec::new();
            if child {
                // The child's own merge group: one identity, or a group whose exclusions count.
                if mine.len() == 1 {
                    slot.singles = Some(vec![*filter]);
                } else {
                    merged = mine.iter().map(|row| row.0).collect();
                    canonical = vec![*filter; mine.len()];
                }
            } else {
                slot.root = root.then_some(*filter);
                for &&(id, _, group, _, _) in &mine {
                    if group == *filter {
                        slot.authors.push(id);
                    } else {
                        merged.push(id);
                        canonical.push(group);
                    }
                }
            }
            if !merged.is_empty() {
                slot.merged = Some(merged);
                slot.canonical = Some(canonical);
            }
            Ok(slot)
        })
        .collect()
}

#[derive(sqlx::FromRow)]
pub(super) struct CardRow {
    pub(super) work_id: Uuid,
    /// The pointed revision: the only one whose overrides this card reads.
    pub(super) revision_id: Uuid,
    title: String,
    document: Json<DocumentData>,
    display_name: String,
    handle: Option<String>,
    retired: bool,
    avatar_id: Option<String>,
    account_kind: Option<String>,
    is_moderator: bool,
    pub(super) published_at: OffsetDateTime,
    first_published_at: Option<OffsetDateTime>,
    metadata_snapshot_id: Option<Uuid>,
    digest: Option<String>,
}

/// A bound snapshot: its id and stored digest, read from the publication row's join.
pub(super) fn bound(
    id: Option<Uuid>,
    digest: Option<String>,
    work: Uuid,
) -> Result<Option<(Uuid, String)>, StoreError> {
    match (id, digest) {
        (None, _) => Ok(None),
        (Some(id), Some(digest)) => Ok(Some((id, digest))),
        (Some(id), None) => Err(integrity(
            "bound metadata snapshot is missing",
            format!("{work}/{id}"),
        )),
    }
}

/// The digest-verified snapshots `bound`, keyed by id. A snapshot without slots is a valid empty
/// one; a slot set that does not match its digest is corruption.
pub(super) async fn snapshots(
    conn: &mut PgConnection,
    bound: &[(Uuid, String)],
) -> Result<HashMap<Uuid, MetadataSnapshot>, StoreError> {
    if bound.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<Uuid> = bound.iter().map(|(id, _)| *id).collect();
    let rows: Vec<(Uuid, i16, Uuid, String)> = sqlx::query_as(
        "SELECT snapshot_id, slot, tag_id, facet FROM work_metadata_snapshot_tags
          WHERE snapshot_id = ANY($1::uuid[]) ORDER BY snapshot_id, slot",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    let mut slots: HashMap<Uuid, Vec<SlotRow>> = HashMap::new();
    for (snapshot, slot, tag, facet) in rows {
        slots.entry(snapshot).or_default().push((slot, tag, facet));
    }
    bound
        .iter()
        .map(|(id, digest)| {
            let tags = tags_from_slots(slots.get(id).map_or(&[][..], Vec::as_slice), *id)?;
            let snapshot = MetadataSnapshot::restore(tags, digest)
                .ok_or_else(|| integrity("metadata snapshot digest", id))?;
            Ok((*id, snapshot))
        })
        .collect()
}

/// Catalog rows that resolve every tag on `snapshots` and every override in `overrides`: merge
/// chains and the parents of children, in one statement.
pub(super) async fn public_catalog<'a>(
    conn: &mut PgConnection,
    snapshots: impl Iterator<Item = &'a MetadataSnapshot>,
    overrides: impl Iterator<Item = &'a Vec<Override>>,
) -> Result<Vec<CatalogTag>, StoreError> {
    let mut seen = HashSet::new();
    let ids: Vec<Uuid> = snapshots
        .flat_map(|snapshot| snapshot.tags().ids())
        .chain(overrides.flatten().map(|o| o.tag))
        .map(|id| id.as_uuid())
        .filter(|id| seen.insert(*id))
        .collect();
    resolution_catalog(conn, &ids).await
}

/// Facts of the public views of the given works (DISC-CARD-01): the per-`WorkId` total, the
/// first publication and the counting start. The caller passes only works its own statement
/// found readable in this snapshot; the read rule (`domain::work_view::count`) decides the number.
const PUBLIC_VIEWS_SQL: &str = r#"
SELECT page.work_id, t.views, f.provenance, f.first_published_at, c.started_at
  FROM unnest($1::uuid[]) AS page(work_id)
  LEFT JOIN work_view_totals t ON t.work_id = page.work_id
  LEFT JOIN work_first_publications f ON f.work_id = page.work_id
  LEFT JOIN work_view_counting c ON true
"#;

/// Vietnam has kept UTC+7 without daylight saving since 1975: the public “Tính từ” day.
const HO_CHI_MINH: time::UtcOffset = time::macros::offset!(+7);

/// Thấm, Nhận xét and Lượt xem of the cards' pointed revisions, in two batches inside a savepoint.
/// A failed read loses only the numbers (logged), never the cards: a card without them shows
/// none, never zeros. Views never take part in the order or the filter of any list.
async fn public_stats(
    conn: &mut PgConnection,
    anchors: &[(Uuid, Uuid)],
) -> Result<HashMap<Uuid, PublicWorkStats>, StoreError> {
    if anchors.is_empty() {
        return Ok(HashMap::new());
    }
    let works: Vec<Uuid> = anchors.iter().map(|a| a.0).collect();
    let revisions: Vec<Uuid> = anchors.iter().map(|a| a.1).collect();
    let mut savepoint = sqlx::Connection::begin(&mut *conn)
        .await
        .map_err(classify)?;
    let counts = sqlx::query_as::<_, (Uuid, i64, i64)>(AUTHOR_METRICS_SQL)
        .bind(&works)
        .bind(&revisions)
        .fetch_all(&mut *savepoint)
        .await;
    let views = match &counts {
        Ok(_) => Some(
            sqlx::query_as::<_, ViewRow>(PUBLIC_VIEWS_SQL)
                .bind(&works)
                .fetch_all(&mut *savepoint)
                .await,
        ),
        Err(_) => None,
    };
    let (Ok(counts), Some(Ok(views))) = (counts, views) else {
        tracing::warn!("public card stats unavailable");
        savepoint.rollback().await.map_err(classify)?;
        return Ok(HashMap::new());
    };
    savepoint.commit().await.map_err(classify)?;
    let views: HashMap<Uuid, Option<PublicViews>> = views
        .iter()
        .map(|row| {
            let shown = match view_count(row) {
                Some(ViewCount::Counted { views, since }) => Some(PublicViews {
                    count: views,
                    counted_since: since.map(|at| at.to_offset(HO_CHI_MINH).date()),
                }),
                _ => None,
            };
            (row.0, shown)
        })
        .collect();
    Ok(counts
        .into_iter()
        .map(|(work, tham, comments)| {
            let stats = PublicWorkStats {
                tham: tham.unsigned_abs(),
                comments: comments.unsigned_abs(),
                views: views.get(&work).copied().flatten(),
            };
            (work, stats)
        })
        .collect())
}

/// Resolve bound public tags and the pointed revisions' overrides in three batches (snapshot
/// slots, overrides, catalog rows), whatever the number of rows: no statement per card.
pub(super) async fn project_cards(
    conn: &mut PgConnection,
    rows: Vec<CardRow>,
) -> Result<(Vec<PublicCardFacts>, Vec<CatalogTag>), StoreError> {
    let bound_rows = rows
        .iter()
        .filter_map(|row| {
            bound(row.metadata_snapshot_id, row.digest.clone(), row.work_id).transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let snapshots = snapshots(conn, &bound_rows).await?;
    let revisions: Vec<Uuid> = rows.iter().map(|row| row.revision_id).collect();
    let mut overrides = public_overrides(conn, &revisions).await?;
    let catalog = public_catalog(conn, snapshots.values(), overrides.values()).await?;
    let anchors: Vec<(Uuid, Uuid)> = rows
        .iter()
        .map(|row| (row.work_id, row.revision_id))
        .collect();
    let stats = public_stats(conn, &anchors).await?;
    let works = rows
        .into_iter()
        .map(|row| {
            let published = content(row.document, &row.title)?;
            Ok(PublicCardFacts {
                work_id: WorkId::from_uuid(row.work_id),
                title: published.title().clone(),
                excerpt: public_excerpt(&published),
                author: AuthorAttribution::project_with_avatar_and_kind(
                    row.display_name,
                    row.handle,
                    row.retired,
                    row.avatar_id.as_deref(),
                    parse_account_kind(row.account_kind)?,
                )
                .with_moderator_badge(row.is_moderator),
                published_at: row.published_at,
                first_published_at: row.first_published_at,
                snapshot: row
                    .metadata_snapshot_id
                    .and_then(|id| snapshots.get(&id).cloned()),
                overrides: overrides.remove(&row.revision_id).unwrap_or_default(),
                stats: stats.get(&row.work_id).copied(),
            })
        })
        .collect::<Result<Vec<_>, StoreError>>()?;
    Ok((works, catalog))
}

impl PublicationStore for PgStore {
    async fn discover_works(
        &self,
        request: &DiscoveryRequest<'_>,
    ) -> Result<DiscoveryFacts, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let slugs = request.filter.slugs();
        let filters = slug_facts_of(&mut tx, slugs).await?;
        let constraint = {
            let resolutions = slugs
                .iter()
                .zip(&filters)
                .map(|(slug, facts)| {
                    resolve_slug(slug, facts.holder, facts.tag.as_ref())
                        .ok()
                        .and_then(|resolution| through_merges(resolution, facts.end.as_ref()))
                        .ok_or_else(|| integrity("tag slug resolution", slug.as_str()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            filter_tags(&resolutions)
        };
        let nothing = |filters, query_key| DiscoveryFacts {
            query_key,
            filters,
            works: Vec::new(),
            catalog: Vec::new(),
        };
        // An unknown or retired filter tag: no public work can match, so none is searched.
        let Some(tags) = constraint else {
            tx.commit().await.map_err(classify)?;
            return Ok(nothing(filters, None));
        };
        let key: Option<String> = match request.query {
            None => None,
            Some(query) => Some(
                sqlx::query_scalar("SELECT vink_search_key($1)")
                    .bind(query.text())
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(classify)?,
            ),
        };
        // The domain refused queries without a letter or digit; the SQL key can still be empty
        // for characters the two foldings classify differently (outside Vietnamese/Latin). An
        // empty key would match every title, so it matches none.
        if key.as_deref() == Some("") {
            tx.commit().await.map_err(classify)?;
            return Ok(nothing(filters, key));
        }
        let slots = filter_slots(&mut tx, &tags).await?;
        let (after_at, after_work) = match request.after {
            Some(position) => (
                Some(position.published_at),
                Some(position.work_id.as_uuid()),
            ),
            None => (None, None),
        };
        let fetch = i64::try_from(request.size.fetch())
            .map_err(|_| integrity("page size", request.size.fetch()))?;
        // Plan with the actual parameters each time: a generic plan cannot know which optional
        // parts are absent and was measured far slower for some shapes (docs, measurements).
        sqlx::query("SET LOCAL plan_cache_mode = force_custom_plan")
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        let mut search = sqlx::query_as::<_, CardRow>(DISCOVERY_SEARCH_SQL)
            .bind(key.as_deref())
            .bind(after_at)
            .bind(after_work)
            .bind(fetch);
        for index in 0..MAX_FILTER_TAGS {
            search = match slots.get(index) {
                Some(slot) => search
                    .bind(&slot.authors)
                    .bind(slot.root)
                    .bind(&slot.singles)
                    .bind(&slot.merged)
                    .bind(&slot.canonical),
                None => search
                    .bind(None::<Vec<Uuid>>)
                    .bind(None::<Uuid>)
                    .bind(None::<Vec<Uuid>>)
                    .bind(None::<Vec<Uuid>>)
                    .bind(None::<Vec<Uuid>>),
            };
        }
        let rows = search.fetch_all(&mut *tx).await.map_err(classify)?;
        let (works, catalog) = project_cards(&mut tx, rows).await?;
        tx.commit().await.map_err(classify)?;
        Ok(DiscoveryFacts {
            query_key: key,
            filters,
            works,
            catalog,
        })
    }

    async fn publication(&self, work_id: WorkId) -> Result<Option<PublicationFacts>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        // Reads the pointed revision only, and the overrides of exactly that revision;
        // working_drafts is never joined on a public path.
        #[allow(clippy::type_complexity)]
        let row: Option<(
            Uuid,
            Uuid,
            String,
            String,
            Option<String>,
            bool,
            Option<String>,
            Option<String>,
            bool,
            OffsetDateTime,
            Json<DocumentData>,
            Option<Uuid>,
            Option<String>,
            String,
        )> = sqlx::query_as(
            "SELECT p.work_id, r.id, r.title, a.display_name, a.handle, a.retired, a.avatar_id,
                    a.account_kind, public_moderator_badge(a.id), p.published_at, r.document,
                    p.metadata_snapshot_id, s.digest, r.content_hash
               FROM readable_work_publications p
               JOIN revisions r ON r.work_id = p.work_id AND r.id = p.revision_id
               JOIN works w ON w.id = p.work_id
               JOIN public_author_attribution a ON a.id = w.owner_id
               LEFT JOIN work_metadata_snapshots s
                      ON s.work_id = p.work_id AND s.id = p.metadata_snapshot_id
              WHERE p.work_id = $1",
        )
        .bind(work_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let Some((
            work,
            revision,
            raw_title,
            author,
            handle,
            retired,
            avatar_id,
            account_kind,
            is_moderator,
            published_at,
            raw_document,
            id,
            digest,
            content_hash,
        )) = row
        else {
            tx.commit().await.map_err(classify)?;
            return Ok(None);
        };
        let bound_snapshot = bound(id, digest, work)?;
        let mut snapshots = snapshots(&mut tx, bound_snapshot.as_slice()).await?;
        let mut overrides = public_overrides(&mut tx, &[revision]).await?;
        let catalog = public_catalog(&mut tx, snapshots.values(), overrides.values()).await?;
        // Same repeatable-read snapshot as the readable pointer. Historical text
        // can name an asset without ever having been linked to it.
        // Avoid opening the image store's tables on a text-only installation.
        // All Markdown image forms (including references) begin with ![.
        let images = if self.image_review && raw_document.source.contains("![") {
            super::work_images::revision_images(&mut tx, work, revision)
                .await?
                .links()
                .copied()
                .collect()
        } else {
            Vec::new()
        };
        tx.commit().await.map_err(classify)?;
        let content = content(raw_document, &raw_title)?;
        if crate::domain::revision::ContentHash::of(&content).as_str() != content_hash {
            return Err(integrity("public revision content hash mismatch", revision));
        }
        Ok(Some(PublicationFacts {
            images,
            work_id: WorkId::from_uuid(work),
            revision_id: RevisionId::from_uuid(revision),
            content,
            author: AuthorAttribution::project_with_avatar_and_kind(
                author,
                handle,
                retired,
                avatar_id.as_deref(),
                parse_account_kind(account_kind)?,
            )
            .with_moderator_badge(is_moderator),
            published_at,
            snapshot: id.and_then(|id| snapshots.remove(&id)),
            overrides: overrides.remove(&revision).unwrap_or_default(),
            catalog,
        }))
    }

    fn reader_work(
        &self,
        work_id: WorkId,
    ) -> impl Future<Output = Result<Option<ReaderWorkFacts>, StoreError>> + Send {
        PgStore::reader_work(self, work_id)
    }
}

impl PgStore {
    pub async fn reader_work(
        &self,
        work_id: WorkId,
    ) -> Result<Option<ReaderWorkFacts>, StoreError> {
        if let Some(pub_facts) = self.publication(work_id).await? {
            return Ok(Some(ReaderWorkFacts::Published(pub_facts)));
        }

        self.reader_replacement(work_id).await
    }

    pub async fn reader_replacement(
        &self,
        work_id: WorkId,
    ) -> Result<Option<ReaderWorkFacts>, StoreError> {
        #[derive(sqlx::FromRow)]
        struct WithdrawnRow {
            display_name: String,
            handle: Option<String>,
            retired: bool,
            avatar_id: Option<String>,
            account_kind: Option<String>,
            hidden: bool,
            deleted: bool,
        }

        let row: Option<WithdrawnRow> = sqlx::query_as(
            "SELECT a.display_name, a.handle, a.retired, a.avatar_id, a.account_kind,
                    (wp.hidden_revision_id IS NOT NULL) AS hidden,
                    (wp.lifecycle = 'author_deleted') AS deleted
               FROM work_publications wp
               JOIN works w ON w.id = wp.work_id
               JOIN public_author_attribution a ON a.id = w.owner_id
              WHERE wp.work_id = $1 AND
                    ((wp.lifecycle = 'active' AND (wp.hidden_revision_id IS NOT NULL
                       OR (wp.audience = 'public' AND wp.review_withdrawn_revision_id IS NOT NULL)))
                    OR (wp.lifecycle = 'author_deleted' AND wp.deletion_provenance = 'tombstone'))",
        )
        .bind(work_id.as_uuid())
        .fetch_optional(self.pool())
        .await
        .map_err(classify)?;

        if let Some(r) = row {
            if r.deleted {
                return Ok(Some(ReaderWorkFacts::AuthorDeleted { work_id }));
            }
            if r.hidden {
                return Ok(Some(ReaderWorkFacts::Hidden { work_id }));
            }
            return Ok(Some(ReaderWorkFacts::ReviewWithdrawn {
                work_id,
                author: AuthorAttribution::project_with_avatar_and_kind(
                    r.display_name,
                    r.handle,
                    r.retired,
                    r.avatar_id.as_deref(),
                    parse_account_kind(r.account_kind)?,
                ),
            }));
        }

        Ok(None)
    }
}
