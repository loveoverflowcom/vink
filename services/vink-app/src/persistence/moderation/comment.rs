//! The comment a reviewer may act on after publication, and the Admin read of its text.
use sqlx::{PgPool, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::post_review_denied;
use crate::application::moderation::{ModerationActionError as Error, StaffPerson};
use crate::domain::discussion::body::CommentFormat;
use crate::domain::ids::{CommentId, PrincipalId, WorkId};
use crate::domain::moderation::authority::{ReviewActor, ReviewTarget};
use crate::persistence::discussion::stored_format;
use crate::persistence::error::{classify, integrity};
use crate::persistence::moderation_directory::review_directory;
use crate::persistence::people;
use crate::persistence::snapshot::read_snapshot;

/// Comment `$1` while it is public or hidden after publication, under a readable work. Pending,
/// rejected and removed comments never match. `post_review_version` and the Staff read share it,
/// so the version an Admin decides on always belongs to text they were allowed to read.
macro_rules! post_reviewable_comment_sql {
    ($columns:literal) => {
        concat!(
            "SELECT ",
            $columns,
            " FROM comments c
              JOIN discussion_threads t ON t.id=c.thread_id
              JOIN works w ON w.id=t.work_id
              JOIN readable_work_publications p ON p.work_id=t.work_id
              WHERE c.id=$1 AND c.removal IS NULL AND (c.review='approved' OR EXISTS
                (SELECT FROM comment_moderation_decisions d WHERE d.comment_id=c.id
                 AND d.version=c.moderation_version AND d.action='hide'))"
        )
    };
}
pub(super) use post_reviewable_comment_sql;

/// Carries the text of a comment that may no longer be public, so it has no `Debug`: nothing can
/// print it into a log by accident.
pub struct StaffComment {
    pub comment: CommentId,
    pub work: WorkId,
    pub work_title: String,
    pub work_author: StaffPerson,
    pub is_root: bool,
    pub author: StaffPerson,
    pub body_format: CommentFormat,
    pub body: String,
    pub visible: bool,
    pub version: i64,
    pub created_at: OffsetDateTime,
}

#[derive(sqlx::FromRow)]
struct Row {
    work_id: Uuid,
    owner_id: Uuid,
    author_id: Uuid,
    title: Option<String>,
    is_root: bool,
    body_format: String,
    body: Option<String>,
    visible: bool,
    moderation_version: i64,
    created_at: OffsetDateTime,
}

/// `VDR-MODERATION-HIDDEN-COMMENT-READ@r1`: seat, recusal, visibility, text and version come from
/// one snapshot. Every ineligible comment is the same `NotFound`, as if the ID never existed.
pub async fn staff_comment(
    pool: &PgPool,
    actor: PrincipalId,
    comment: CommentId,
) -> Result<StaffComment, Error> {
    let mut tx = read_snapshot(pool).await?;
    let directory = review_directory(&mut tx, ReviewActor::Admin(actor)).await?;
    let now = query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    directory
        .require_admin(actor, now)
        .map_err(|_| Error::Forbidden("staff_ineligible"))?;
    let row: Row = query_as(post_reviewable_comment_sql!(
        "t.work_id, w.owner_id, c.author_id, c.kind='root' AS is_root, c.body_format, c.body,
         c.review='approved' AS visible, c.moderation_version, c.created_at,
         (SELECT r.title FROM revisions r WHERE r.id=p.revision_id) AS title"
    ))
    .bind(comment.as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?
    .ok_or(Error::NotFound)?;
    let people = people::load(&mut tx, [Some(row.owner_id), Some(row.author_id)]).await?;
    let present = |id| {
        let person = people
            .get(Some(id))
            .ok_or_else(|| integrity("comment principal missing", id))?;
        if person.standing == "deleted" {
            return Err(Error::NotFound);
        }
        Ok(person)
    };
    let (work_author, author) = (present(row.owner_id)?, present(row.author_id)?);
    let (Some(work_title), Some(body)) = (row.title, row.body) else {
        return Err(Error::NotFound);
    };
    let work = WorkId::from_uuid(row.work_id);
    let target = ReviewTarget::comment(
        work,
        PrincipalId::from_uuid(row.author_id),
        PrincipalId::from_uuid(row.owner_id),
    );
    directory
        .resolve(actor, &target, now)
        .map_err(post_review_denied)?;
    tx.commit().await.map_err(classify)?;
    Ok(StaffComment {
        comment,
        work,
        work_title,
        work_author,
        is_root: row.is_root,
        author,
        body_format: stored_format(&row.body_format)?,
        body,
        visible: row.visible,
        version: row.moderation_version,
        created_at: row.created_at,
    })
}
