//! Owner and public reads use separate queries under REPEATABLE READ. Public filtering precedes
//! pagination and stamp generation, including when a selected reading context no longer exists.
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::{PgStore, classify, invalid_row, owned_row, owner_eligible};
use crate::{
    application::{collections::*, ports::StoreError},
    domain::{
        collections::{Error, PublicView},
        ids::{CollectionId, PrincipalId, RevisionId, WorkId},
        publication::Audience,
    },
    persistence::{discussion::read_snapshot, postgres::title},
};

#[derive(sqlx::FromRow)]
struct MemberRow {
    work_id: Uuid,
    available: bool,
    title: Option<String>,
    readable: bool,
    hidden: bool,
    is_public: bool,
    moderation: Option<String>,
}

impl MemberRow {
    fn member(self) -> Result<OwnerMember, StoreError> {
        let status = self.available.then(|| {
            MemberFacts {
                readable: self.readable,
                hidden: self.hidden,
                audience: if self.is_public {
                    Audience::Public
                } else {
                    Audience::Private
                },
                moderation: self.moderation.as_deref(),
            }
            .status()
        });
        Ok(OwnerMember {
            work: WorkId::from_uuid(self.work_id),
            available: self.available,
            title: self.title.as_deref().map(title).transpose()?,
            status,
        })
    }
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    cursor_key: Uuid,
}

impl SummaryRow {
    fn summary(self) -> Result<CollectionSummary, CollectionError> {
        let meta = metadata(self.name, self.description).map_err(|_| invalid_row())?;
        Ok(CollectionSummary {
            id: CollectionId::from_uuid(self.id),
            metadata: meta,
        })
    }
}

pub(super) async fn owner_collection(
    store: &PgStore,
    owner: PrincipalId,
    id: CollectionId,
) -> Result<OwnerCollection, CollectionError> {
    let mut tx = read_snapshot(store.pool()).await?;
    if !owner_eligible(&mut tx, owner).await? {
        return Err(CollectionError::Unauthenticated);
    }
    let row = owned_row(&mut tx, id, owner, false).await?;
    // The same owner title precedence as Bàn viết. Both title joins are fenced by
    // owner and live-work availability. Neither reads document text. `readable` asks the same
    // projection the public pages read, so the owner's status cannot disagree with them.
    let members = sqlx::query_as::<_, MemberRow>(
        "SELECT m.work_id, live.id IS NOT NULL AS available,
                coalesce(d.title, fallback.title) AS title,
                EXISTS (SELECT 1 FROM readable_collection_works b WHERE b.work_id = live.id) AS readable,
                (wp.hidden_revision_id IS NOT NULL
                 OR wp.review_withdrawn_revision_id IS NOT NULL) AS hidden,
                coalesce(wp.audience = 'public', false) AS is_public,
                review.moderation
           FROM personal_collection_members m
           LEFT JOIN LATERAL (
               SELECT w.id FROM works w LEFT JOIN work_publications p ON p.work_id = w.id
                WHERE w.id = m.work_id AND w.owner_id = $2
                  AND (p.work_id IS NULL OR p.lifecycle = 'active') LIMIT 1
           ) live ON true
           LEFT JOIN working_drafts d ON d.work_id = live.id
           LEFT JOIN LATERAL (
               SELECT r.title FROM revisions r
                WHERE r.work_id = live.id AND d.work_id IS NULL
                ORDER BY r.created_at DESC, r.id DESC LIMIT 1
           ) fallback ON true
           LEFT JOIN work_publications wp ON wp.work_id = live.id
           LEFT JOIN work_revision_moderation review ON review.work_id = live.id
                AND review.revision_id = coalesce(wp.intent_revision_id, (
                    SELECT r.id FROM revisions r WHERE r.work_id = live.id
                     ORDER BY r.created_at DESC, r.id DESC LIMIT 1))
          WHERE m.collection_id = $1 ORDER BY m.position LIMIT $3",
    )
    .bind(id.as_uuid())
    .bind(owner.as_uuid())
    .bind(MAX_MEMBERS as i64 + 1)
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?
    .into_iter()
    .map(MemberRow::member)
    .collect::<Result<Vec<_>, StoreError>>()?;
    let member_ids = members.iter().map(|member| member.work).collect();
    let collection = row.restore(member_ids)?;
    let view = collection.owner_view(owner)?;
    tx.commit().await.map_err(classify)?;
    Ok(OwnerCollection {
        summary: CollectionSummary {
            id,
            metadata: view.metadata.clone(),
        },
        metadata_version: view.metadata_version,
        order_version: view.order_version,
        audience: view.audience,
        members,
    })
}

fn mac(key: Uuid, fields: &[&[u8]]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC accepts a UUID key");
    for field in fields {
        mac.update(field);
    }
    mac
}

fn tag(mac: Hmac<Sha256>) -> Uuid {
    Uuid::from_slice(&mac.finalize().into_bytes()[..16]).expect("16-byte HMAC tag")
}

fn member_mac(key: Uuid, id: CollectionId, stamp: &[u8; 32], start: usize) -> Hmac<Sha256> {
    mac(
        key,
        &[
            b"vink:collection:member:v1",
            id.as_uuid().as_bytes(),
            stamp,
            &(start as u64).to_be_bytes(),
        ],
    )
}

fn member_offset(
    cursor: Option<&str>,
    key: Uuid,
    id: CollectionId,
    sequence: &[WorkId],
) -> Result<usize, CollectionError> {
    let Some(raw) = cursor else {
        return Ok(0);
    };
    let (value, tag) = parse_cursor(raw, "cm1.")?;
    let start = value
        .parse::<usize>()
        .ok()
        .filter(|offset| *offset > 0 && *offset < sequence.len())
        .ok_or(CollectionError::InvalidCursor)?;
    let stamp = projection_stamp(sequence);
    member_mac(key, id, &stamp, start)
        .verify_truncated_left(tag.as_bytes())
        .map_err(|_| CollectionError::InvalidCursor)?;
    Ok(start)
}

fn parse_cursor<'a>(raw: &'a str, prefix: &str) -> Result<(&'a str, Uuid), CollectionError> {
    let (value, signature) = raw
        .strip_prefix(prefix)
        .and_then(|raw| raw.split_once('.'))
        .ok_or(CollectionError::InvalidCursor)?;
    if raw.len() > 100 {
        return Err(CollectionError::InvalidCursor);
    }
    let signature = Uuid::try_parse(signature).map_err(|_| CollectionError::InvalidCursor)?;
    Ok((value, signature))
}

// Drive Publication lookups from the bounded membership side. LIMIT in each lateral lookup
// preserves the index probe when PostgreSQL inlines the Publication view.
const PUBLIC_MEMBERS_SQL: &str = "SELECT b.work_id, b.revision_id, b.title
       FROM personal_collection_members m
      CROSS JOIN LATERAL (
          SELECT work_id, revision_id, title FROM readable_collection_works
           WHERE work_id = m.work_id AND owner_id = $2 LIMIT 1
      ) b
      WHERE m.collection_id = $1 ORDER BY m.position LIMIT $3";

const PUBLIC_COUNTS_SQL: &str = "WITH page_members AS MATERIALIZED (
        SELECT m.collection_id, m.work_id
          FROM personal_collection_members m
         WHERE m.collection_id = ANY($1)
    ), readable AS MATERIALIZED (
        SELECT candidate.work_id
          FROM (SELECT DISTINCT work_id FROM page_members) candidate
         CROSS JOIN LATERAL (
             SELECT 1 FROM readable_collection_works b
              WHERE b.work_id = candidate.work_id AND b.owner_id = $2 LIMIT 1
         ) body
    )
    SELECT m.collection_id, count(*) FROM page_members m
      JOIN readable b USING (work_id)
     GROUP BY m.collection_id";

async fn public_members(
    conn: &mut PgConnection,
    id: CollectionId,
    scope_owner: Uuid,
) -> Result<Vec<PublicMember>, StoreError> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(PUBLIC_MEMBERS_SQL)
        .bind(id.as_uuid())
        .bind(scope_owner)
        .bind(MAX_MEMBERS as i64)
        .fetch_all(conn)
        .await
        .map_err(classify)?;
    Ok(rows
        .into_iter()
        .map(|(work, revision, title)| PublicMember {
            work: WorkId::from_uuid(work),
            revision: RevisionId::from_uuid(revision),
            title,
        })
        .collect())
}

async fn public_row(
    conn: &mut PgConnection,
    id: CollectionId,
) -> Result<Option<(SummaryRow, Uuid)>, StoreError> {
    sqlx::query_as::<_, PublicSummaryRow>(
        "SELECT id, name, description, cursor_key, owner_id
           FROM public_personal_collections WHERE id = $1",
    )
    .bind(id.as_uuid())
    .fetch_optional(conn)
    .await
    .map_err(classify)
    .map(|row| row.map(|r| (r.summary, r.owner_id)))
}

#[derive(sqlx::FromRow)]
struct PublicSummaryRow {
    #[sqlx(flatten)]
    summary: SummaryRow,
    owner_id: Uuid,
}

pub(super) async fn public_collection(
    store: &PgStore,
    id: CollectionId,
    cursor: Option<&str>,
) -> Result<PublicCollection, CollectionError> {
    let mut tx = read_snapshot(store.pool()).await?;
    let (row, owner) = public_row(&mut tx, id).await?.ok_or(Error::NotFound)?;
    let key = row.cursor_key;
    let summary = row.summary()?;
    let items = public_members(&mut tx, id, owner).await?;
    tx.commit().await.map_err(classify)?;
    let sequence: Vec<_> = items.iter().map(|m| m.work).collect();
    let start = member_offset(cursor, key, id, &sequence)?;
    let end = start.saturating_add(PAGE_SIZE);
    let next_cursor = (end < sequence.len()).then(|| {
        let stamp = projection_stamp(&sequence);
        let digest = tag(member_mac(key, id, &stamp, end));
        format!("cm1.{end}.{}", digest.simple())
    });
    Ok(PublicCollection {
        listing: PublicListing {
            summary,
            readable_count: sequence.len(),
        },
        members: Page {
            items: items.into_iter().skip(start).take(PAGE_SIZE).collect(),
            next_cursor,
        },
    })
}

pub(super) async fn context(
    store: &PgStore,
    id: CollectionId,
    work: WorkId,
) -> Result<Option<PublicContext>, CollectionError> {
    let mut tx = read_snapshot(store.pool()).await?;
    let Some((row, owner)) = public_row(&mut tx, id).await? else {
        return Ok(None);
    };
    let summary = row.summary()?;
    let members = public_members(&mut tx, id, owner)
        .await?
        .into_iter()
        .map(|member| member.work)
        .collect();
    tx.commit().await.map_err(classify)?;
    let view = PublicView {
        id,
        metadata: &summary.metadata,
        members,
    };
    Ok(view
        .context(work)
        .map(|context| PublicContext { summary, context }))
}

// The cursor's anchor is verified inside the same filtered scope as the response. No public
// cursor is minted from a private row. Owner cursors additionally require the original session.
enum Scope {
    Owner(PrincipalId, [u8; 32]),
    Author(PrincipalId),
    Work(WorkId),
}

impl Scope {
    fn table(&self) -> &'static str {
        match self {
            Self::Owner(..) => "personal_collections c",
            Self::Author(_) => "public_personal_collections c",
            Self::Work(_) => {
                "personal_collection_members m
              CROSS JOIN LATERAL (
                  SELECT p.* FROM public_personal_collections p
                   WHERE p.id = m.collection_id
                     AND p.owner_id = (SELECT owner_id FROM readable_collection_works WHERE work_id = $1)
                   LIMIT 1
              ) c"
            }
        }
    }

    fn scope(&self) -> (&'static str, Uuid) {
        match self {
            Self::Owner(owner, _) | Self::Author(owner) => ("c.owner_id", owner.as_uuid()),
            Self::Work(work) => ("m.work_id", work.as_uuid()),
        }
    }

    fn signature(&self, row: &SummaryRow) -> Hmac<Sha256> {
        let (_, scope) = self.scope();
        let (kind, session): (&[u8], &[u8]) = match self {
            Self::Owner(_, session) => (b"owner", session),
            Self::Author(_) => (b"author", &[]),
            Self::Work(_) => (b"work", &[]),
        };
        mac(
            row.cursor_key,
            &[
                b"vink:collection:list:v1",
                kind,
                scope.as_bytes(),
                session,
                row.id.as_bytes(),
            ],
        )
    }
}

async fn summaries(
    conn: &mut PgConnection,
    scope: Scope,
    cursor: Option<&str>,
) -> Result<Page<CollectionSummary>, CollectionError> {
    // The identifiers below are closed constants from Scope. Values always bind separately.
    let (column, value) = scope.scope();
    let table = scope.table();
    let fields = "c.id, c.name, c.description, c.cursor_key";
    let start = if let Some(raw) = cursor {
        let (raw_id, signature) = parse_cursor(raw, "cl1.")?;
        let id = Uuid::try_parse(raw_id).map_err(|_| CollectionError::InvalidCursor)?;
        let sql = format!("SELECT {fields} FROM {table} WHERE {column} = $1 AND c.id = $2");
        let row: SummaryRow = sqlx::query_as(AssertSqlSafe(sql))
            .bind(value)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(classify)?
            .ok_or(CollectionError::InvalidCursor)?;
        scope
            .signature(&row)
            .verify_truncated_left(signature.as_bytes())
            .map_err(|_| CollectionError::InvalidCursor)?;
        Some(id)
    } else {
        None
    };
    let sql = format!(
        "SELECT {fields} FROM {table}
          WHERE {column} = $1 AND c.id > $2 ORDER BY c.id LIMIT $3",
    );
    let mut rows: Vec<SummaryRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(value)
        .bind(start.unwrap_or(Uuid::nil()))
        .bind(PAGE_SIZE as i64 + 1)
        .fetch_all(conn)
        .await
        .map_err(classify)?;
    let next_cursor = if rows.len() > PAGE_SIZE {
        rows.pop();
        rows.last().map(|row| {
            format!(
                "cl1.{}.{}",
                row.id.simple(),
                tag(scope.signature(row)).simple()
            )
        })
    } else {
        None
    };
    let items = rows
        .into_iter()
        .map(SummaryRow::summary)
        .collect::<Result<_, _>>()?;
    Ok(Page { items, next_cursor })
}

pub(super) async fn owner_collections(
    store: &PgStore,
    owner: PrincipalId,
    session: [u8; 32],
    cursor: Option<&str>,
) -> Result<Page<OwnerListing>, CollectionError> {
    let mut tx = read_snapshot(store.pool()).await?;
    if !owner_eligible(&mut tx, owner).await? {
        return Err(CollectionError::Unauthenticated);
    }
    let page = summaries(&mut tx, Scope::Owner(owner, session), cursor).await?;
    // Match the owner detail (including unavailable members), in the same snapshot.
    let ids: Vec<_> = page.items.iter().map(|item| item.id.as_uuid()).collect();
    let counts = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT collection_id, count(*) FROM personal_collection_members
          WHERE collection_id = ANY($1) GROUP BY collection_id",
    )
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?
    .into_iter()
    .collect::<std::collections::HashMap<_, _>>();
    let items = page
        .items
        .into_iter()
        .map(|summary| {
            let total = counts.get(&summary.id.as_uuid()).copied().unwrap_or(0);
            Ok(OwnerListing {
                summary,
                member_count: usize::try_from(total).map_err(|_| invalid_row())?,
            })
        })
        .collect::<Result<Vec<_>, StoreError>>()?;
    tx.commit().await.map_err(classify)?;
    Ok(Page {
        items,
        next_cursor: page.next_cursor,
    })
}

pub(super) async fn public_collections(
    store: &PgStore,
    scope: PublicScope<'_>,
    cursor: Option<&str>,
) -> Result<Page<PublicListing>, CollectionError> {
    let mut tx = read_snapshot(store.pool()).await?;
    // Both list scopes have a single canonical author. The batch never needs to scan
    // collection owners outside the page to check the publication owner.
    let (scope, owner) = match scope {
        PublicScope::Author(handle) => {
            let owner: Uuid = sqlx::query_scalar(
                "SELECT a.id FROM author_handle_names n
                 JOIN public_author_attribution a ON n.principal_id = a.id AND a.handle IS NOT NULL
                 WHERE n.handle = $1 AND NOT a.retired",
            )
            .bind(handle)
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?
            .ok_or(Error::NotFound)?;
            (Scope::Author(PrincipalId::from_uuid(owner)), owner)
        }
        PublicScope::Work(work) => {
            let owner: Uuid = sqlx::query_scalar(
                "SELECT owner_id FROM readable_collection_works WHERE work_id = $1",
            )
            .bind(work.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?
            .ok_or(Error::NotFound)?;
            (Scope::Work(work), owner)
        }
    };
    let page = summaries(&mut tx, scope, cursor).await?;
    let ids: Vec<_> = page.items.iter().map(|item| item.id.as_uuid()).collect();
    let counts: std::collections::BTreeMap<Uuid, i64> =
        sqlx::query_as::<_, (Uuid, i64)>(PUBLIC_COUNTS_SQL)
            .bind(&ids)
            .bind(owner)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?
            .into_iter()
            .collect();
    tx.commit().await.map_err(classify)?;
    let items = page
        .items
        .into_iter()
        .map(|summary| PublicListing {
            readable_count: counts.get(&summary.id.as_uuid()).copied().unwrap_or(0) as usize,
            summary,
        })
        .collect();
    Ok(Page {
        items,
        next_cursor: page.next_cursor,
    })
}
