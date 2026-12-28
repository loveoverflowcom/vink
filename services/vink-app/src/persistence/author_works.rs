//! At most three bounded SELECTs in one repeatable-read snapshot: the page, then two batch
//! statements over the page's IDs (Thấm/Nhận xét of public anchors; work views of every row).
//! Each batch statement runs in its own savepoint: a failure rolls back to it, so known
//! titles/state and the other counters remain usable, and only the failed counters are
//! unavailable.
use super::{
    PgStore,
    discussion::read_snapshot,
    postgres::{classify, integrity, label, title},
};
use crate::application::{
    author_works::{AuthorTabCounts, AuthorWorkSummary, CurrentPublicSummary, PublicationSummary},
    ports::{AuthorWorkStore, StoreError},
};
use crate::domain::{
    document::{DocumentData, public_excerpt},
    draft::DraftVersion,
    draft_query::{AuthorWorkStatus, DeskTab, DraftPosition, DraftSearch, DraftSort},
    ids::{PrincipalId, RevisionId, WorkId},
    moderation::ReviewLevel,
    principal::PrincipalKind,
    work_view::count::{FirstPublic, ViewCount, ViewCountFacts, read_view_count},
};
use sqlx::{Acquire, AssertSqlSafe, PgPool, types::Json};
use time::OffsetDateTime;
use uuid::Uuid;

// Used for both the card and the optional pre-page predicate. Unknown metadata stays NULL.
const DRAFT_CHANGES: &str = r#"CASE WHEN d.work_id IS NULL OR pr.id IS NULL THEN NULL ELSE
           d.title IS DISTINCT FROM pr.title OR d.document IS DISTINCT FROM pr.document OR
           CASE WHEN pr.metadata_snapshot_id IS NULL THEN NULL ELSE
             ARRAY(SELECT slot::text || ':' || tag_id::text FROM work_draft_tags WHERE work_id = d.work_id ORDER BY slot)
             IS DISTINCT FROM
             ARRAY(SELECT slot::text || ':' || tag_id::text FROM work_metadata_snapshot_tags WHERE snapshot_id = pr.metadata_snapshot_id ORDER BY slot)
           END END"#;

/// VDR-DESK-TABS@r1: a work belongs to “Đã đăng” when it is public now, moderation hid it, or
/// its first-publication history proves it was ever public (`exact`/`legacy`, or a withdrawal
/// recorded without its time). Everything else that is active is “Bản nháp”. `unknown` with
/// `incomplete_history` proves no public life, so it stays a draft.
pub(super) const PUBLIC_LINEAGE: &str = "(EXISTS (SELECT 1 FROM publications lp WHERE lp.work_id = w.id)
    OR EXISTS (SELECT 1 FROM work_publications lw WHERE lw.work_id = w.id
               AND lw.review_withdrawn_revision_id IS NOT NULL)
    OR EXISTS (SELECT 1 FROM work_first_publications lf WHERE lf.work_id = w.id
               AND (lf.provenance IN ('exact', 'legacy') OR lf.source = 'withdrawn_without_time')))";

/// The active-corpus predicate shared by the page and the tab counts.
const ACTIVE_WORK: &str = "NOT EXISTS (SELECT 1 FROM work_publications p WHERE p.work_id = w.id AND p.lifecycle <> 'active')
       AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)";

fn tab_filter(tab: Option<DeskTab>) -> String {
    match tab {
        None => String::new(),
        Some(DeskTab::Published) => format!("AND {PUBLIC_LINEAGE}"),
        Some(DeskTab::Drafts) => format!("AND NOT {PUBLIC_LINEAGE}"),
    }
}

/// Only filtered reads need publication facts before LIMIT. All SQL fragments are
/// closed choices, never the original query text.
fn status_filter(status: Option<AuthorWorkStatus>) -> (&'static str, String) {
    use AuthorWorkStatus::*;
    let Some(status) = status else {
        return ("", String::new());
    };
    let joins = "LEFT JOIN work_publications wp ON wp.work_id = w.id
                 LEFT JOIN publications p ON p.work_id = w.id";
    // Match Row::summary's consistency check, including the legacy private default.
    let consistent = "wp.pointer_revision_id IS NOT DISTINCT FROM p.revision_id
        AND (p.revision_id IS NULL OR wp.audience = 'public')";
    let predicate = match status {
        Published => "p.revision_id IS NOT NULL".into(),
        Hidden => "p.revision_id IS NULL AND wp.review_withdrawn_revision_id IS NOT NULL".into(),
        Private => "coalesce(wp.audience, 'private') = 'private' AND wp.review_withdrawn_revision_id IS NULL".into(),
        Unpublished => "wp.audience = 'public' AND p.revision_id IS NULL AND wp.review_withdrawn_revision_id IS NULL".into(),
        Changed => format!("EXISTS (SELECT 1 FROM revisions pr
            WHERE pr.work_id = w.id AND pr.id = p.revision_id AND ({DRAFT_CHANGES}))"),
        Pending | NeedsAdmin | Rejected => {
            // An author waits on both an evaluator and a reviewer: `pending` covers both.
            let decision = match status {
                Pending => "('pending', 'needs_admin')",
                NeedsAdmin => "('needs_admin')",
                _ => "('rejected')",
            };
            format!("EXISTS (SELECT 1 FROM work_revision_moderation m
                WHERE m.work_id = w.id AND m.moderation IN {decision}
                  AND m.revision_id IS DISTINCT FROM p.revision_id
                  AND m.revision_id = coalesce(wp.intent_revision_id,
                      (SELECT id FROM revisions WHERE work_id = w.id ORDER BY created_at DESC, id DESC LIMIT 1)))")
        }
    };
    (joins, format!("AND {consistent} AND {predicate}"))
}

/// Exactly the production page SQL, exposed for reproducible EXPLAIN evidence.
pub fn author_page_sql(
    sort: DraftSort,
    status: Option<AuthorWorkStatus>,
    tab: Option<DeskTab>,
) -> String {
    let (joins, filter) = status_filter(status);
    let tab = tab_filter(tab);
    let (after, order) = match sort {
        DraftSort::Recent => (
            "($3::timestamptz IS NULL OR updated_at < $3 OR (updated_at = $3 AND work_id > $4::uuid))",
            "updated_at DESC, work_id",
        ),
        DraftSort::Title => (
            "($3::text IS NULL OR (title_key COLLATE \"C\", work_id) > ($3 COLLATE \"C\", $4::uuid))",
            "title_key COLLATE \"C\", work_id",
        ),
    };
    format!(
        r#"
WITH candidates AS NOT MATERIALIZED (
    SELECT w.id AS work_id, d.version, coalesce(d.title, fallback.title, '') AS title, d.label,
           coalesce(d.updated_at, w.created_at) AS updated_at, w.created_at,
           coalesce(d.desk_title_key, vink_desk_key(coalesce(fallback.title, 'Bản nháp mới'))) AS title_key
      FROM works w LEFT JOIN working_drafts d ON d.work_id = w.id
      LEFT JOIN LATERAL (SELECT r.title FROM revisions r WHERE r.work_id = w.id AND d.work_id IS NULL
                         ORDER BY r.created_at DESC, r.id DESC LIMIT 1) fallback ON true
      {joins}
     WHERE w.owner_id = $1
       {filter}
       {tab}
       AND {ACTIVE_WORK}
), page AS MATERIALIZED (
    SELECT * FROM candidates WHERE ($2 = '' OR strpos(title_key, $2) > 0) AND {after}
     ORDER BY {order} LIMIT $5
)
SELECT page.work_id, page.version, page.title, page.label, page.updated_at, page.created_at,
       -- #1421: the recorded first publication, the instant Khám phá dates the work by (`exact`
       -- only). Unknown and legacy history stays NULL: no later revision or edit stands in.
       (SELECT f.first_published_at FROM work_first_publications f
         WHERE f.work_id = page.work_id AND f.provenance = 'exact') AS first_published_at,
       owner.kind AS owner_kind, wp.min_review_level,
       wp.audience, wp.lifecycle, wp.generation, wp.pointer_revision_id,
       wp.intent_revision_id, im.moderation AS intent_moderation,
       latest.id AS latest_revision_id, lm.moderation AS latest_moderation,
       wp.review_withdrawn_revision_id IS NOT NULL AS review_withdrawn,
       (wp.intent_revision_id IS NOT NULL OR wp.review_withdrawn_revision_id IS NOT NULL
        OR p.revision_id IS NOT NULL OR EXISTS (
           SELECT 1 FROM work_revision_moderation m WHERE m.work_id = page.work_id
        )) AS has_review_context,
       p.revision_id AS public_revision_id, pr.title AS public_title,
       {DRAFT_CHANGES} AS has_draft_changes,
       d.document AS draft_document
  FROM page
  JOIN principals owner ON owner.id = $1
  LEFT JOIN working_drafts d ON d.work_id = page.work_id
  LEFT JOIN work_publications wp ON wp.work_id = page.work_id
  LEFT JOIN publications p ON p.work_id = page.work_id
  LEFT JOIN revisions pr ON pr.work_id = page.work_id AND pr.id = p.revision_id
  LEFT JOIN work_revision_moderation im ON im.work_id = page.work_id AND im.revision_id = wp.intent_revision_id
  LEFT JOIN LATERAL (SELECT id FROM revisions r WHERE r.work_id = page.work_id ORDER BY created_at DESC, id DESC LIMIT 1) latest ON true
  LEFT JOIN work_revision_moderation lm ON lm.work_id = page.work_id AND lm.revision_id = latest.id
 ORDER BY {order}
"#
    )
}

/// Page IDs + exact public revision anchors only. Aggregates are independent: no fan-out.
/// The comment predicate is the actor-free public projection (approved, no removal),
/// including replies whose root is only an anchor; comments_open does not change visibility.
pub const AUTHOR_METRICS_SQL: &str = r#"
WITH anchors AS (SELECT * FROM unnest($1::uuid[], $2::uuid[]) AS a(work_id, revision_id)),
tham AS (
    SELECT a.work_id, count(e.actor_id) AS n FROM anchors a
      LEFT JOIN work_endorsements e ON e.work_id = a.work_id AND e.revision_id = a.revision_id AND e.selected
     GROUP BY a.work_id
), discussion AS (
    SELECT a.work_id, count(c.id) AS n FROM anchors a
      LEFT JOIN discussion_threads t ON t.work_id = a.work_id
      LEFT JOIN comments c ON c.thread_id = t.id AND c.review = 'approved' AND c.removal IS NULL
     GROUP BY a.work_id
)
SELECT a.work_id, tham.n AS tham, discussion.n AS comments FROM anchors a
 JOIN tham USING(work_id) JOIN discussion USING(work_id)
"#;

/// Work views of the page (#342): the stored total, the first publication and the counting
/// start of each page ID, in the page's snapshot. One statement whatever the page size (the IDs
/// are at most one page); the owner predicate repeats the page's scope so the statement can
/// never read another owner's work, whatever IDs it is given. No full text, no reader data:
/// the read rule (`domain::work_view::count`) turns these facts into the author's number.
pub const AUTHOR_VIEWS_SQL: &str = r#"
SELECT w.id AS work_id, t.views, f.provenance, f.first_published_at, c.started_at
  FROM unnest($1::uuid[]) AS page(work_id)
  JOIN works w ON w.id = page.work_id AND w.owner_id = $2
  LEFT JOIN work_view_totals t ON t.work_id = w.id
  LEFT JOIN work_first_publications f ON f.work_id = w.id
  LEFT JOIN work_view_counting c ON true
"#;

pub(super) type ViewRow = (
    Uuid,
    Option<i64>,
    Option<String>,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
);

/// The read rule's facts from one row, or `None` when the stored history is not one the schema
/// allows (the work's number is then unavailable, never guessed).
pub(super) fn view_count(
    (_, total, provenance, first_published_at, started_at): &ViewRow,
) -> Option<ViewCount> {
    let first_public = match (provenance.as_deref(), first_published_at) {
        (Some("never_public"), None) => FirstPublic::Never,
        (Some("exact"), Some(at)) => FirstPublic::At(*at),
        (Some("legacy"), None) => FirstPublic::Legacy,
        (Some("unknown"), None) => FirstPublic::Unknown,
        _ => return None,
    };
    read_view_count(ViewCountFacts {
        total: *total,
        first_public,
        counting_started_at: *started_at,
    })
    .ok()
}

#[derive(sqlx::FromRow)]
struct Row {
    work_id: Uuid,
    version: Option<i64>,
    title: String,
    label: Option<String>,
    updated_at: OffsetDateTime,
    created_at: OffsetDateTime,
    first_published_at: Option<OffsetDateTime>,
    audience: Option<String>,
    owner_kind: String,
    min_review_level: Option<String>,
    lifecycle: Option<String>,
    generation: Option<i64>,
    pointer_revision_id: Option<Uuid>,
    intent_revision_id: Option<Uuid>,
    intent_moderation: Option<String>,
    latest_revision_id: Option<Uuid>,
    latest_moderation: Option<String>,
    review_withdrawn: bool,
    has_review_context: bool,
    public_revision_id: Option<Uuid>,
    public_title: Option<String>,
    has_draft_changes: Option<bool>,
    draft_document: Option<Json<DocumentData>>,
}
impl Row {
    fn summary(self) -> Result<AuthorWorkSummary, StoreError> {
        // The excerpt is decoration for the owner: a draft that cannot be read loses only it,
        // never the card (the editor reports the stored problem when opened).
        let excerpt = self
            .draft_document
            .clone()
            .and_then(|document| super::postgres::content(document, &self.title).ok())
            .and_then(|content| public_excerpt(&content));
        let consistent = self.pointer_revision_id == self.public_revision_id
            && (self.public_revision_id.is_none()
                || (self.audience.as_deref() == Some("public")
                    && self.lifecycle.as_deref() == Some("active")));
        let kind = PrincipalKind::parse(&self.owner_kind)
            .ok_or_else(|| integrity("stored principal kind", &self.owner_kind))?;
        // No work_publications row yet on a new draft, just as in load_paired_facts.
        let minimum = self.min_review_level.as_deref().unwrap_or("automatic");
        let review_level = ReviewLevel::parse(minimum)
            .ok_or_else(|| integrity("work min_review_level invalid", minimum))?
            .author_review_level(kind);
        let publication = consistent.then(|| PublicationSummary {
            review_level,
            audience: self.audience.unwrap_or_else(|| "private".into()),
            lifecycle: self.lifecycle.unwrap_or_else(|| "active".into()),
            generation: self.generation.unwrap_or(1),
            intent_revision_id: self.intent_revision_id.map(RevisionId::from_uuid),
            intent_moderation: self.intent_moderation,
            latest_revision_id: self.latest_revision_id.map(RevisionId::from_uuid),
            latest_moderation: self.latest_moderation,
            review_withdrawn: self.review_withdrawn,
            has_review_context: self.has_review_context,
            has_draft_changes: self.has_draft_changes,
            current_public: self
                .public_revision_id
                .zip(self.public_title)
                .map(|(id, title)| CurrentPublicSummary {
                    revision_id: RevisionId::from_uuid(id),
                    title,
                    tham: None,
                    comments: None,
                }),
        });
        Ok(AuthorWorkSummary {
            work_id: WorkId::from_uuid(self.work_id),
            title: title(&self.title)?,
            label: label(self.label.as_deref())?,
            draft_version: self
                .version
                .map(|v| DraftVersion::new(v).ok_or_else(|| integrity("stored draft version", v)))
                .transpose()?,
            updated_at: self.updated_at,
            created_at: self.created_at,
            first_published_at: self.first_published_at,
            publication,
            views: None,
            excerpt,
        })
    }
}

impl AuthorWorkStore for PgStore {
    async fn search_author_works(
        &self,
        owner: PrincipalId,
        query: &DraftSearch,
    ) -> Result<Vec<AuthorWorkSummary>, StoreError> {
        search(self.pool(), owner, query).await
    }

    async fn count_author_tabs(&self, owner: PrincipalId) -> Result<AuthorTabCounts, StoreError> {
        let sql = format!(
            "SELECT count(*) FILTER (WHERE lineage), count(*) FILTER (WHERE NOT lineage)
               FROM (SELECT {PUBLIC_LINEAGE} AS lineage FROM works w
                      WHERE w.owner_id = $1 AND {ACTIVE_WORK}) counted"
        );
        let (published, drafts) = sqlx::query_as::<_, (i64, i64)>(AssertSqlSafe(sql))
            .bind(owner.as_uuid())
            .fetch_one(self.pool())
            .await
            .map_err(classify)?;
        let count = |n: i64| u64::try_from(n).map_err(|_| integrity("author tab count", n));
        Ok(AuthorTabCounts {
            published: count(published)?,
            drafts: count(drafts)?,
        })
    }
}
async fn search(
    pool: &PgPool,
    owner: PrincipalId,
    search: &DraftSearch,
) -> Result<Vec<AuthorWorkSummary>, StoreError> {
    let mut tx = read_snapshot(pool).await?;
    let query = sqlx::query_as::<_, Row>(AssertSqlSafe(author_page_sql(
        search.sort(),
        search.status(),
        search.tab(),
    )))
    .bind(owner.as_uuid())
    .bind(search.query_key());
    let query = match search.after() {
        Some(DraftPosition::Recent {
            updated_at,
            work_id,
        }) => query.bind(Some(*updated_at)).bind(Some(work_id.as_uuid())),
        Some(DraftPosition::Title { key, work_id }) => {
            query.bind(Some(key)).bind(Some(work_id.as_uuid()))
        }
        None => match search.sort() {
            DraftSort::Recent => query.bind(None::<OffsetDateTime>).bind(None::<Uuid>),
            DraftSort::Title => query.bind(None::<&str>).bind(None::<Uuid>),
        },
    };
    let mut rows = query
        .bind(search.fetch())
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?
        .into_iter()
        .map(Row::summary)
        .collect::<Result<Vec<_>, _>>()?;
    let anchors: Vec<_> = rows
        .iter()
        .take(search.size())
        .filter_map(|w| {
            w.publication
                .as_ref()?
                .current_public
                .as_ref()
                .map(|p| (w.work_id.as_uuid(), p.revision_id.as_uuid()))
        })
        .collect();
    if !anchors.is_empty() {
        let mut metrics = tx.begin().await.map_err(classify)?;
        let counts = sqlx::query_as::<_, (Uuid, i64, i64)>(AUTHOR_METRICS_SQL)
            .bind(anchors.iter().map(|a| a.0).collect::<Vec<_>>())
            .bind(anchors.iter().map(|a| a.1).collect::<Vec<_>>())
            .fetch_all(&mut *metrics)
            .await;
        match counts {
            Ok(counts) => {
                metrics.commit().await.map_err(classify)?;
                for w in &mut rows {
                    if let Some(p) = w
                        .publication
                        .as_mut()
                        .and_then(|p| p.current_public.as_mut())
                        && let Some((_, tham, comments)) =
                            counts.iter().find(|c| c.0 == w.work_id.as_uuid())
                    {
                        p.tham = Some(*tham);
                        p.comments = Some(*comments);
                    }
                }
            }
            Err(_) => {
                tracing::warn!("author work metrics unavailable");
                metrics.rollback().await.map_err(classify)?;
            }
        }
    }
    let page: Vec<Uuid> = rows
        .iter()
        .take(search.size())
        .map(|w| w.work_id.as_uuid())
        .collect();
    if !page.is_empty() {
        let mut views = tx.begin().await.map_err(classify)?;
        let counts = sqlx::query_as::<_, ViewRow>(AUTHOR_VIEWS_SQL)
            .bind(&page)
            .bind(owner.as_uuid())
            .fetch_all(&mut *views)
            .await;
        match counts {
            Ok(counts) => {
                views.commit().await.map_err(classify)?;
                let mut anomalies = 0_usize;
                for w in rows.iter_mut().take(search.size()) {
                    let found = counts.iter().find(|c| c.0 == w.work_id.as_uuid());
                    w.views = found.and_then(view_count);
                    anomalies += usize::from(w.views.is_none());
                }
                if anomalies > 0 {
                    tracing::warn!(anomalies, "author work views inconsistent");
                }
            }
            Err(_) => {
                tracing::warn!("author work views unavailable");
                views.rollback().await.map_err(classify)?;
            }
        }
    }
    tx.commit().await.map_err(classify)?;
    Ok(rows)
}
