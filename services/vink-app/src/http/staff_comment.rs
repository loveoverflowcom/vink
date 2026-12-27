//! Staff-only read of one comment that is public or hidden after publication. The routes shared
//! with Product (`moderation.rs`) keep answering with the version alone.
use axum::{
    Router,
    extract::{Path, State},
    routing::get,
};
use serde::Serialize;
use time::OffsetDateTime;

use super::api::comment_id;
use super::auth::staff::StaffAdmin;
use super::proto::{rfc3339, vink::staff::moderation::v1 as pb};
use super::wire::{ToProto, Wired};
use super::{ApiError, AppState};
use crate::application::moderation::{ModerationActionError, StaffPerson};
use crate::domain::discussion::body::CommentFormat;
use crate::persistence::moderation::comment::{self, StaffComment};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/moderation/comments/{comment_id}", get(read))
}

#[derive(Serialize)]
struct StaffCommentDto {
    comment_id: String,
    work_id: String,
    work_title: String,
    work_author: StaffPerson,
    kind: &'static str,
    author: StaffPerson,
    body_format: CommentFormat,
    body: String,
    state: &'static str,
    /// Send back as `expected_version` with the decision.
    version: i64,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<StaffComment> for StaffCommentDto {
    fn from(comment: StaffComment) -> Self {
        Self {
            comment_id: comment.comment.to_string(),
            work_id: comment.work.to_string(),
            work_title: comment.work_title,
            work_author: comment.work_author,
            kind: if comment.is_root { "root" } else { "reply" },
            author: comment.author,
            body_format: comment.body_format,
            body: comment.body,
            state: if comment.visible { "visible" } else { "hidden" },
            version: comment.version,
            created_at: comment.created_at,
        }
    }
}

async fn read(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<StaffCommentDto>, ApiError> {
    let pool = state.vink.store().pool();
    let comment = comment::staff_comment(pool, admin.principal, comment_id(&raw)?)
        .await
        .map_err(|error| match error {
            ModerationActionError::Forbidden("staff_ineligible") => ApiError::StaffIneligible,
            ModerationActionError::Forbidden("moderator_recused") => ApiError::ModeratorRecused,
            other => other.into(),
        })?;
    Ok(Wired(comment.into()))
}

impl ToProto for StaffCommentDto {
    type Proto = pb::StaffComment;

    fn to_proto(&self) -> Self::Proto {
        pb::StaffComment {
            comment_id: self.comment_id.clone(),
            work_id: self.work_id.clone(),
            work_title: self.work_title.clone(),
            work_author: Some((&self.work_author).into()),
            kind: self.kind.into(),
            author: Some((&self.author).into()),
            body_format: self.body_format.as_str().into(),
            body: self.body.clone(),
            state: self.state.into(),
            version: self.version,
            created_at_rfc3339: rfc3339(self.created_at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ids::{CommentId, WorkId};
    use crate::http::proto_fixtures::{assert_pair, avatar, person};

    #[test]
    fn one_staff_comment_has_the_same_text_in_both_codecs() {
        // A decomposed letter (NFD), a blank line and Markdown marks must survive unchanged.
        let hidden = StaffComment {
            comment: CommentId::parse("0192f3a1-0000-7000-8000-000000000010").unwrap(),
            work: WorkId::parse("33333333-3333-4333-8333-333333333333").unwrap(),
            work_title: "[Mẫu] Mưa trên phố cũ".into(),
            work_author: person(
                "0192f400-0000-7000-8000-000000000021",
                "Nhật Ánh",
                "nhat-anh",
                Some(avatar()),
            ),
            is_root: true,
            author: person("0192f400-0000-7000-8000-000000000023", "Minh", "minh", None),
            body_format: CommentFormat::Markdown,
            body: "Kho\u{302}\u{309} cuối **rất** đẹp.\n\nMình đọc lại hai lần.".into(),
            visible: false,
            version: 3,
            created_at: time::macros::datetime!(2026-11-03 08:00 UTC),
        };
        assert_pair(
            "staff.moderation.comment.hidden.json",
            "staff.moderation.comment.hidden.pb",
            &StaffCommentDto::from(hidden),
        );
        let visible = StaffComment {
            comment: CommentId::parse("0192f3a1-0000-7000-8000-000000000011").unwrap(),
            work: WorkId::parse("33333333-3333-4333-8333-333333333333").unwrap(),
            work_title: "[Mẫu] Mưa trên phố cũ".into(),
            work_author: person(
                "0192f400-0000-7000-8000-000000000021",
                "Nhật Ánh",
                "nhat-anh",
                Some(avatar()),
            ),
            is_root: false,
            author: person("0192f400-0000-7000-8000-000000000024", "Lan", "lan", None),
            body_format: CommentFormat::Plain,
            body: "Mình cũng thấy vậy.".into(),
            visible: true,
            version: 2,
            created_at: time::macros::datetime!(2026-11-03 08:05 UTC),
        };
        assert_pair(
            "staff.moderation.comment.visible.json",
            "staff.moderation.comment.visible.pb",
            &StaffCommentDto::from(visible),
        );
    }
}
