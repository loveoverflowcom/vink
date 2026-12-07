//! Provider-side Protobuf bindings (`cargo xtask proto generate`) and mapping to the
//! Notification Service's store and contract types.

use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::rollup::MAX_STALENESS_SECONDS;
use crate::store::{Count, GroupView, IngestStatus, Page};

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod notifications {
        pub mod common {
            pub mod v1 {
                include!("generated/vink.notifications.common.v1.rs");
            }
        }
        pub mod ingest {
            pub mod v1 {
                include!("generated/vink.notifications.ingest.v1.rs");
            }
        }
        pub mod inbox {
            pub mod v1 {
                include!("generated/vink.notifications.inbox.v1.rs");
            }
        }
    }
}

#[allow(dead_code)]
pub mod operations {
    include!("generated/operations.rs");
}

pub use vink::notifications::common::v1 as common_pb;
pub use vink::notifications::inbox::v1 as inbox_pb;
pub use vink::notifications::ingest::v1 as ingest_pb;

pub fn format_rfc3339(ts: OffsetDateTime) -> String {
    ts.format(&Rfc3339).expect("valid RFC 3339 timestamp")
}

pub fn error_envelope(code: &str, message: &str) -> common_pb::ErrorEnvelope {
    common_pb::ErrorEnvelope {
        error: Some(common_pb::ErrorBody {
            code: code.to_owned(),
            message: message.to_owned(),
        }),
    }
}

impl From<IngestStatus> for ingest_pb::IngestStatus {
    fn from(status: IngestStatus) -> Self {
        match status {
            IngestStatus::Applied => Self::Applied,
            IngestStatus::AlreadyApplied => Self::AlreadyApplied,
            IngestStatus::PayloadMismatch => Self::PayloadMismatch,
            IngestStatus::RejectedInvalid => Self::RejectedInvalid,
            IngestStatus::TransientUnavailable => Self::TransientUnavailable,
        }
    }
}

impl From<&Count> for inbox_pb::CountResponse {
    fn from(count: &Count) -> Self {
        Self {
            status: "fresh".to_owned(),
            unseen_group_count: count.unseen_group_count,
            as_of_snapshot: count.as_of.token(),
            max_staleness_seconds: u32::try_from(MAX_STALENESS_SECONDS).unwrap_or(60),
        }
    }
}

pub fn target_to_proto(target: &Value) -> Option<inbox_pb::NotificationTarget> {
    use inbox_pb::notification_target::Kind;
    let str_field = |k: &str| target.get(k)?.as_str().map(str::to_owned);
    let i64_field = |k: &str| target.get(k)?.as_i64();
    let kind = match target.get("kind")?.as_str()? {
        "work_comment_thread" => Kind::WorkCommentThread(inbox_pb::WorkCommentThreadTarget {
            work_id: str_field("work_id")?,
            comment_id: str_field("comment_id")?,
            moderation_version: i64_field("moderation_version")?,
        }),
        "work_comment_reply" => {
            let reply_context_kind = match str_field("reply_context_kind")?.as_str() {
                "root" => inbox_pb::ReplyContextKind::Root as i32,
                "reply" => inbox_pb::ReplyContextKind::Reply as i32,
                _ => return None,
            };
            let reply_target_id = match target.get("reply_target_id") {
                Some(Value::String(id)) => Some(id.clone()),
                Some(Value::Null) | None => None,
                Some(_) => return None,
            };
            Kind::WorkCommentReply(inbox_pb::WorkCommentReplyTarget {
                work_id: str_field("work_id")?,
                root_id: str_field("root_id")?,
                reply_context_kind,
                reply_target_id,
                comment_id: str_field("comment_id")?,
                moderation_version: i64_field("moderation_version")?,
            })
        }
        "work_endorsement" => Kind::WorkEndorsement(inbox_pb::WorkEndorsementTarget {
            work_id: str_field("work_id")?,
            revision_id: str_field("revision_id")?,
        }),
        "work_comment_endorsement" => {
            Kind::WorkCommentEndorsement(inbox_pb::WorkCommentEndorsementTarget {
                work_id: str_field("work_id")?,
                comment_id: str_field("comment_id")?,
            })
        }
        "work_moderation_decision" => {
            Kind::WorkModerationDecision(inbox_pb::WorkModerationDecisionTarget {
                work_id: str_field("work_id")?,
                revision_id: str_field("revision_id")?,
                decision_version: i64_field("decision_version")?,
            })
        }
        "comment_moderation_decision" => {
            Kind::CommentModerationDecision(inbox_pb::CommentModerationDecisionTarget {
                work_id: str_field("work_id")?,
                comment_id: str_field("comment_id")?,
                moderation_version: i64_field("moderation_version")?,
            })
        }
        _ => return None,
    };
    Some(inbox_pb::NotificationTarget { kind: Some(kind) })
}

pub fn group_to_proto(group: &GroupView) -> Option<inbox_pb::GroupView> {
    Some(inbox_pb::GroupView {
        group_id: group.group_id.to_string(),
        event_type: group.event_type.clone(),
        target: Some(target_to_proto(&group.target)?),
        group_version: group.group_version,
        signal_version: group.signal_version,
        unread: group.unread,
        unseen: group.unseen,
        actor_count: group.actor_count,
        item_count: group.item_count,
        actors_preview: group.actors_preview.iter().map(Uuid::to_string).collect(),
        contributions: group
            .contributions
            .as_ref()
            .map(|c| inbox_pb::Contributions {
                newest: c
                    .newest
                    .iter()
                    .map(|(comment_id, actor_id)| inbox_pb::Contribution {
                        comment_id: comment_id.to_string(),
                        actor_id: actor_id.to_string(),
                    })
                    .collect(),
                total: c.total,
            }),
        action_required: group.action_required,
        publication_epoch: group.publication_epoch,
        created_at_rfc3339: format_rfc3339(group.created_at),
        last_signal_at_rfc3339: format_rfc3339(group.last_signal_at),
        expires_at_rfc3339: format_rfc3339(group.expires_at),
    })
}

pub fn page_to_proto(page: &Page) -> Option<inbox_pb::GroupsResponse> {
    let groups = page
        .groups
        .iter()
        .map(group_to_proto)
        .collect::<Option<Vec<_>>>()?;
    Some(inbox_pb::GroupsResponse {
        inbox_snapshot: page.snapshot.token(),
        seen_snapshot: page.seen.token(),
        groups,
        next_cursor: page.next_cursor.clone(),
    })
}

pub fn seen_answer_to_proto(answer: &Value) -> Option<inbox_pb::SeenResponse> {
    Some(inbox_pb::SeenResponse {
        seen_snapshot: answer.get("seen_snapshot")?.as_str()?.to_owned(),
    })
}

pub fn read_answer_to_proto(answer: &Value) -> Option<inbox_pb::ReadResponse> {
    Some(inbox_pb::ReadResponse {
        group_id: answer.get("group_id")?.as_str()?.to_owned(),
        group_version: answer.get("group_version")?.as_i64()?,
        unread: answer.get("unread")?.as_bool()?,
    })
}

pub fn mark_all_read_answer_to_proto(answer: &Value) -> Option<inbox_pb::MarkAllReadResponse> {
    Some(inbox_pb::MarkAllReadResponse {
        up_to_snapshot: answer.get("up_to_snapshot")?.as_str()?.to_owned(),
        groups_marked: answer.get("groups_marked")?.as_u64()?,
    })
}
