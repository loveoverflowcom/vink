//! SKT-02/07. A single low-volume operator serialisation point for imports,
//! tag edits and pointer changes. No Work locks. Readers use one statement
//! snapshot and do not wait on the SHARE ROW EXCLUSIVE lock.
use sqlx::{PgConnection, Row, types::Json};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    PgStore,
    error::{classify, integrity},
    moderation_directory::lock_actor_authority,
    principal::require_active,
};
use crate::application::ports::StoreError;
use crate::application::sketches::{
    Change, Detail, Editor, Error, Receipt, Related, SketchStore, Status, Summary, Tag,
};
use crate::domain::moderation::authority::{ReviewActor, ReviewCapability};
use crate::domain::sketches::{Approval, Decision, Document, PUBLIC_LIMIT, Pointer, Revision};
use crate::domain::taxonomy::TagLabel;

use Error::Refused;

fn summary(row: &sqlx::postgres::PgRow) -> Result<Summary, sqlx::Error> {
    Ok(Summary {
        id: row.try_get("id")?,
        slug: row.try_get("slug")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        lang: row.try_get("lang")?,
        opening: row.try_get("opening")?,
        frame_count: row.try_get("frame_count")?,
        tags: row.try_get::<Json<Vec<Tag>>, _>("tags")?.0,
    })
}

impl SketchStore for PgStore {
    async fn public_sketches(&self) -> Result<Vec<Summary>, StoreError> {
        sqlx::query(
            "SELECT id,slug,title,description,lang,opening,frame_count,tags
               FROM sketch_cards ORDER BY first_published_at DESC,id LIMIT $1",
        )
        .bind(PUBLIC_LIMIT)
        .fetch_all(self.pool())
        .await
        .map_err(classify)?
        .iter()
        .map(summary)
        .collect::<Result<_, _>>()
        .map_err(classify)
    }

    async fn public_sketch(
        &self,
        id: Uuid,
        related: bool,
    ) -> Result<Option<(Detail, Vec<Related>)>, StoreError> {
        let Some(row) = sqlx::query(
            "SELECT c.*, r.document,
                    CASE WHEN $2 THEN (
                        SELECT jsonb_agg(other ORDER BY other.first_published_at DESC,other.id)
                        FROM (
                            SELECT id,slug,title, first_published_at
                            FROM sketch_cards WHERE id <> $1 ORDER BY first_published_at DESC,id LIMIT 2
                        ) other
                    ) END AS related,
                    to_char(c.first_published_at AT TIME ZONE 'Asia/Ho_Chi_Minh','YYYY-MM-DD') AS published_on,
                    CASE WHEN c.published_at <> c.first_published_at THEN
                        to_char(c.published_at AT TIME ZONE 'Asia/Ho_Chi_Minh','YYYY-MM-DD')
                    END AS corrected_on
               FROM sketch_cards c JOIN sketch_revisions r
                 ON (r.sketch_id,r.revision) = (c.id,c.revision) WHERE c.id=$1",
        )
        .bind(id)
        .bind(related)
        .fetch_optional(self.pool())
        .await
        .map_err(classify)? else {
            return Ok(None);
        };
        let document = row
            .try_get::<Json<Document>, _>("document")
            .map_err(classify)?
            .0;
        document
            .validate()
            .map_err(|e| integrity("invalid sketch", e))?;
        let others = row
            .try_get::<Option<Json<Vec<Related>>>, _>("related")
            .map_err(classify)?
            .map(|v| v.0)
            .unwrap_or_default();
        Ok(Some((
            Detail {
                summary: summary(&row).map_err(classify)?,
                document,
                revision: row.try_get("revision").map_err(classify)?,
                published_on: row.try_get("published_on").map_err(classify)?,
                corrected_on: row.try_get("corrected_on").map_err(classify)?,
            },
            others,
        )))
    }

    async fn sketch_status(&self) -> Result<Vec<Status>, StoreError> {
        let rows = sqlx::query_as::<_, (Uuid, i32, String, Option<i32>, bool)>(
            "SELECT DISTINCT ON (r.sketch_id)
                    r.sketch_id,r.revision,r.digest,p.revision,p.withdrawn_at IS NOT NULL
               FROM sketch_revisions r LEFT JOIN sketch_publications p USING (sketch_id)
              ORDER BY r.sketch_id,r.revision DESC",
        )
        .fetch_all(self.pool())
        .await
        .map_err(classify)?;
        Ok(rows
            .into_iter()
            .map(|(id, revision, digest, published, withdrawn)| Status {
                id,
                revision,
                digest,
                published,
                withdrawn,
            })
            .collect())
    }

    async fn sketch_tags(&self) -> Result<Vec<(Tag, bool)>, StoreError> {
        let rows = sqlx::query_as::<_, (Uuid, String, String, bool)>(
            "SELECT id,slug,label,retired_at IS NOT NULL FROM sketch_tags ORDER BY label,id",
        )
        .fetch_all(self.pool())
        .await
        .map_err(classify)?;
        Ok(rows
            .into_iter()
            .map(|(id, slug, label, retired)| (Tag { id, slug, label }, retired))
            .collect())
    }

    async fn commit_sketch(&self, actor: Editor, change: Change) -> Result<Receipt, Error> {
        let (reviewer, role) = match actor {
            Editor::Admin(id) => (ReviewActor::Admin(id), "admin"),
            Editor::Moderator(id)
                if matches!(change, Change::Import(_) | Change::Withdraw { .. }) =>
            {
                (ReviewActor::Moderator(id), "moderator")
            }
            _ => return Err(Refused("admin required")),
        };
        let mut tx = self.pool().begin().await.map_err(classify)?;
        sqlx::query("LOCK TABLE sketch_publications IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        let directory = lock_actor_authority(&mut tx, reviewer).await?;
        let principal = reviewer.principal();
        require_active(&mut tx, principal).await?;
        // The directory contains only the claimed role's locked rows.
        let authorize = || {
            let now = OffsetDateTime::now_utc();
            let allowed = match reviewer {
                ReviewActor::Admin(_) => directory.require_admin(principal, now).is_ok(),
                ReviewActor::Moderator(_) => {
                    directory.has_any_capability(principal, ReviewCapability::Moderator, now)
                }
            };
            if allowed {
                Ok(())
            } else {
                Err(Refused("editor role missing or expired"))
            }
        };
        authorize()?;
        let (action, receipt, reason) = match change {
            Change::Import(rev) => ("import", import(&mut tx, rev).await?, None),
            Change::Publish(approval) => ("publish", publish(&mut tx, approval).await?, None),
            Change::Withdraw {
                id,
                current,
                reason,
            } => {
                let changed = sqlx::query(
                    "UPDATE sketch_publications SET withdrawn_at=clock_timestamp()
                      WHERE sketch_id=$1 AND revision=$2 AND withdrawn_at IS NULL",
                )
                .bind(id)
                .bind(current)
                .execute(&mut *tx)
                .await
                .map_err(classify)?
                .rows_affected();
                if changed != 1 {
                    return Err(Refused("expected a current publication"));
                }
                (
                    "withdraw",
                    Receipt {
                        id,
                        revision: Some(current),
                        digest: None,
                        unchanged: false,
                        similar_label: false,
                    },
                    Some(reason),
                )
            }
            Change::CreateTag(label) => {
                ("tag_create", label_tag(&mut tx, None, label).await?, None)
            }
            Change::RenameTag(id, label) => (
                "tag_rename",
                label_tag(&mut tx, Some(id), label).await?,
                None,
            ),
            Change::RetireTag(id) => {
                let changed = sqlx::query(
                    "UPDATE sketch_tags SET retired_at=clock_timestamp()
                      WHERE id=$1 AND retired_at IS NULL",
                )
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(classify)?
                .rows_affected();
                if changed != 1 {
                    return Err(Refused("expected an active tag"));
                }
                ("tag_retire", tag_receipt(id, false), None)
            }
        };
        if !receipt.unchanged {
            let (sketch, tag) = if receipt.revision.is_some() {
                (Some(receipt.id), None)
            } else {
                (None, Some(receipt.id))
            };
            sqlx::query(
                "INSERT INTO sketch_events
                     (id,sketch_id,revision,tag_id,action,actor_id,actor_role,reason)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(Uuid::now_v7())
            .bind(sketch)
            .bind(receipt.revision)
            .bind(tag)
            .bind(action)
            .bind(principal.as_uuid())
            .bind(role)
            .bind(reason)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        }
        // Expiry can pass even while the grant is locked.
        authorize()?;
        tx.commit().await.map_err(classify)?;
        Ok(receipt)
    }
}

async fn import(conn: &mut PgConnection, revision: Revision) -> Result<Receipt, Error> {
    let r = revision.input();
    let digest = revision.digest();
    let mut result = Receipt {
        id: r.id,
        revision: Some(r.revision),
        digest: Some(digest.clone()),
        unchanged: false,
        similar_label: false,
    };
    if let Some(stored) = sqlx::query_scalar::<_, String>(
        "SELECT digest FROM sketch_revisions WHERE sketch_id=$1 AND revision=$2",
    )
    .bind(r.id)
    .bind(r.revision)
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?
    {
        if stored != digest {
            return Err(Refused("revision already has other content"));
        }
        result.unchanged = true;
        return Ok(result);
    }
    let latest: i32 = sqlx::query_scalar(
        "SELECT coalesce(max(revision),0) FROM sketch_revisions WHERE sketch_id=$1",
    )
    .bind(r.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(classify)?;
    if latest >= r.revision {
        return Err(Refused("obsolete revision"));
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sketch_tags WHERE id=ANY($1) AND retired_at IS NULL",
    )
    .bind(&r.tags)
    .fetch_one(&mut *conn)
    .await
    .map_err(classify)?;
    if count != r.tags.len() as i64 {
        return Err(Refused("unknown or retired tag"));
    }
    sqlx::query("INSERT INTO sketches(id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(r.id)
        .execute(&mut *conn)
        .await
        .map_err(classify)?;
    sqlx::query(
        "INSERT INTO sketch_revisions
             (sketch_id,revision,title,description,lang,slug,opening,
              frame_count,tag_count,document,digest)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
    )
    .bind(r.id)
    .bind(r.revision)
    .bind(&r.title)
    .bind(&r.description)
    .bind(&r.lang)
    .bind(&r.slug)
    .bind(revision.opening())
    .bind(r.document.frames.len() as i16)
    .bind(r.tags.len() as i16)
    .bind(Json(&r.document))
    .bind(&digest)
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    sqlx::query(
        "INSERT INTO sketch_revision_tags(sketch_id,revision,position,tag_id)
                 SELECT $1,$2,ord,id FROM unnest($3::uuid[]) WITH ORDINALITY t(id,ord)",
    )
    .bind(r.id)
    .bind(r.revision)
    .bind(&r.tags)
    .execute(conn)
    .await
    .map_err(classify)?;
    Ok(result)
}

async fn publish(conn: &mut PgConnection, a: Approval) -> Result<Receipt, Error> {
    let (latest, digest) = sqlx::query_as::<_, (i32, String)>(
        "SELECT revision,digest FROM sketch_revisions
          WHERE sketch_id=$1 ORDER BY revision DESC LIMIT 1",
    )
    .bind(a.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?
    .ok_or(Refused("no submission"))?;
    let pointer = match sqlx::query_as::<_, (i32, bool)>(
        "SELECT revision,withdrawn_at IS NOT NULL FROM sketch_publications WHERE sketch_id=$1",
    )
    .bind(a.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?
    {
        None => Pointer::Never,
        Some((n, false)) => Pointer::Public(n),
        Some((n, true)) => Pointer::Withdrawn(n),
    };
    let count =
        sqlx::query_scalar("SELECT count(*) FROM sketch_publications WHERE withdrawn_at IS NULL")
            .fetch_one(&mut *conn)
            .await
            .map_err(classify)?;
    let decision = a.decide(latest, &digest, pointer, count).map_err(Refused)?;
    if decision == Decision::Publish {
        sqlx::query(
            "INSERT INTO sketch_publications
                 (sketch_id,revision,first_published_at,published_at)
             VALUES ($1,$2,statement_timestamp(),statement_timestamp())
             ON CONFLICT (sketch_id) DO UPDATE
             SET revision=excluded.revision, published_at=excluded.published_at, withdrawn_at=NULL",
        )
        .bind(a.id)
        .bind(a.revision)
        .execute(conn)
        .await
        .map_err(classify)?;
    }
    Ok(Receipt {
        id: a.id,
        revision: Some(a.revision),
        digest: Some(digest),
        unchanged: decision == Decision::AlreadyPublic,
        similar_label: false,
    })
}

fn tag_receipt(id: Uuid, similar_label: bool) -> Receipt {
    Receipt {
        id,
        revision: None,
        digest: None,
        unchanged: false,
        similar_label,
    }
}

async fn label_tag(
    conn: &mut PgConnection,
    target: Option<Uuid>,
    label: TagLabel,
) -> Result<Receipt, Error> {
    let id = target.unwrap_or_else(Uuid::now_v7);
    let key = label.slug();
    let search = label.search_key();
    let similar = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sketch_tags WHERE id<>$1 AND search_key=$2)",
    )
    .bind(id)
    .bind(search.as_str())
    .fetch_one(&mut *conn)
    .await
    .map_err(classify)?;
    let changed = if target.is_some() {
        sqlx::query(
            "UPDATE sketch_tags SET label=$2,label_key=$3,search_key=$4
              WHERE id=$1 AND retired_at IS NULL",
        )
    } else {
        sqlx::query(
            "INSERT INTO sketch_tags(id,label,label_key,search_key,slug)
             VALUES ($1,$2,$3,$4,$3)",
        )
    }
    .bind(id)
    .bind(label.as_str())
    .bind(key.as_str())
    .bind(search.as_str())
    .execute(conn)
    .await
    .map_err(|err| {
        if err
            .as_database_error()
            .is_some_and(|db| db.is_unique_violation())
        {
            Refused("duplicate label or slug")
        } else {
            Error::Storage(classify(err))
        }
    })?;
    if changed.rows_affected() != 1 {
        return Err(Refused("expected an active tag"));
    }
    Ok(tag_receipt(id, similar))
}
