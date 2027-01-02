//! Browser representations of the Notifications Gateway contract.
use serde::Deserialize;
#[cfg(any(test, feature = "browser"))]
use serde::Serialize;

use crate::contract::proto::notifications_pb as pb;
use crate::contract::wire::WireDecode;
#[cfg(any(test, feature = "browser"))]
use crate::contract::wire::WireEncode;

#[cfg(feature = "browser")]
pub(super) const INBOX: &str = "/api/v1/me/notifications";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Count {
    pub freshness: Freshness,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Freshness {
    Fresh {
        unseen_group_count: u32,
        count_is_lower_bound: bool,
    },
    Stale {
        last_known_count: u32,
        count_is_lower_bound: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(super) struct Page {
    pub inbox_snapshot: String,
    pub items: Vec<Item>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Item {
    pub group_id: String,
    pub group_version: i64,
    pub is_read: bool,
    pub actor_count: usize,
    pub actors_preview: Vec<Author>,
    pub target: Target,
    pub summary: Summary,
    pub excerpt: Option<Excerpt>,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Author {
    Linked {
        pen_name: String,
        handle: String,
        #[serde(default)]
        avatar: Option<crate::contract::profile::AvatarRef>,
    },
    Deleted {
        label: String,
    },
    Unavailable {
        label: String,
    },
}

impl Author {
    pub fn image(&self) -> vink_ui::ImageState {
        match self {
            Self::Linked {
                avatar: Some(avatar),
                ..
            } => avatar.image(false),
            _ => vink_ui::ImageState::Absent,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Linked { pen_name, .. } => pen_name,
            Self::Deleted { label } | Self::Unavailable { label } => label,
        }
    }

    pub fn handle(&self) -> Option<&str> {
        match self {
            Self::Linked { handle, .. } => Some(handle),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Summary {
    pub kind: String,
    pub action_required: bool,
    pub reply_to_viewer: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Excerpt {
    pub text: String,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Target {
    WorkEndorsement {
        work_id: String,
        revision_id: String,
        work_title: String,
    },
    WorkCommentThread {
        work_id: String,
        comment_id: String,
        work_title: String,
    },
    WorkCommentReply {
        work_id: String,
        comment_id: String,
        work_title: String,
    },
    WorkCommentEndorsement {
        work_id: String,
        comment_id: String,
        work_title: String,
    },
    WorkModerationDecision {
        work_id: String,
        revision_id: String,
        decision_version: i64,
        work_title: String,
        revision_created_at: Option<String>,
    },
    CommentModerationDecision {
        comment_id: String,
        moderation_version: i64,
        work_title: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

pub(super) fn segment(value: &str) -> String {
    const ID: percent_encoding::AsciiSet =
        percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_');
    percent_encoding::utf8_percent_encode(value, &ID).to_string()
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Reason {
    pub code: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct CommentDecision {
    pub work_title: Option<String>,
    pub outcome: String,
    pub reason: Reason,
    pub is_current: bool,
    pub decided_at: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Endorsers {
    pub items: Vec<Endorser>,
    pub next_cursor: Option<String>,
    pub total_count: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Endorser {
    pub author: Author,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Clone, Debug, Serialize)]
pub(super) struct SnapshotCommand {
    pub command_key: String,
    pub up_to_snapshot: String,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Serialize)]
pub(super) struct ReadCommand {
    pub command_key: String,
    pub group_id: String,
    pub observed_group_version: i64,
}

// ---------------------------------------------------------------------------------------------
// Protobuf bindings (Epic #884 PR 03). Each mapping refuses what the JSON reading refuses: a
// missing required message, an unknown author kind, a missing work title or an out-of-range count.

type Refusal = &'static str;

/// `POST …/seen`: only the outcome matters to the inbox owner.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct SeenAck {
    pub seen_snapshot: String,
}

/// `POST …/read`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct ReadAck {
    pub group_id: String,
    pub group_version: i64,
    pub is_read: bool,
}

/// `POST …/mark-all-read`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct MarkAllAck {
    pub up_to_snapshot: String,
    pub groups_marked: i64,
}

impl From<pb::SeenResponse> for SeenAck {
    fn from(pb: pb::SeenResponse) -> Self {
        Self {
            seen_snapshot: pb.seen_snapshot,
        }
    }
}

impl From<pb::ReadResponse> for ReadAck {
    fn from(pb: pb::ReadResponse) -> Self {
        Self {
            group_id: pb.group_id,
            group_version: pb.group_version,
            is_read: pb.is_read,
        }
    }
}

impl From<pb::MarkAllReadResponse> for MarkAllAck {
    fn from(pb: pb::MarkAllReadResponse) -> Self {
        Self {
            up_to_snapshot: pb.up_to_snapshot,
            groups_marked: pb.groups_marked,
        }
    }
}

fn count(raw: i64) -> Result<u32, Refusal> {
    u32::try_from(raw).map_err(|_| "count out of range")
}

impl TryFrom<pb::NotificationCount> for Count {
    type Error = Refusal;
    fn try_from(pb: pb::NotificationCount) -> Result<Self, Refusal> {
        use pb::notification_count::Freshness as F;
        Ok(Self {
            freshness: match pb.freshness.ok_or("missing count freshness")? {
                F::Fresh(fresh) => Freshness::Fresh {
                    unseen_group_count: count(fresh.unseen_group_count)?,
                    count_is_lower_bound: fresh.count_is_lower_bound,
                },
                F::Stale(stale) => Freshness::Stale {
                    last_known_count: count(stale.last_known_count)?,
                    count_is_lower_bound: stale.count_is_lower_bound,
                },
            },
        })
    }
}

impl TryFrom<crate::contract::proto::common_pb::AuthorProjection> for Author {
    type Error = Refusal;
    fn try_from(pb: crate::contract::proto::common_pb::AuthorProjection) -> Result<Self, Refusal> {
        use crate::contract::proto::common_pb::author_projection::Kind;
        Ok(match pb.kind.ok_or("unknown author kind")? {
            Kind::Linked(author) => Self::Linked {
                pen_name: author.pen_name,
                handle: author.handle,
                avatar: author.avatar.map(Into::into),
            },
            Kind::Deleted(label) => Self::Deleted { label: label.label },
            Kind::Unavailable(label) => Self::Unavailable { label: label.label },
        })
    }
}

fn title(raw: Option<String>) -> Result<String, Refusal> {
    raw.ok_or("missing work title")
}

impl TryFrom<pb::InboxTarget> for Target {
    type Error = Refusal;
    fn try_from(pb: pb::InboxTarget) -> Result<Self, Refusal> {
        use pb::inbox_target::Kind;
        Ok(match pb.kind {
            None => Self::Unknown,
            Some(Kind::WorkEndorsement(t)) => Self::WorkEndorsement {
                work_id: t.work_id,
                revision_id: t.revision_id,
                work_title: title(t.work_title)?,
            },
            Some(Kind::WorkCommentThread(t)) => Self::WorkCommentThread {
                work_id: t.work_id,
                comment_id: t.comment_id,
                work_title: title(t.work_title)?,
            },
            Some(Kind::WorkCommentReply(t)) => Self::WorkCommentReply {
                work_id: t.work_id,
                comment_id: t.comment_id,
                work_title: title(t.work_title)?,
            },
            Some(Kind::WorkCommentEndorsement(t)) => Self::WorkCommentEndorsement {
                work_id: t.work_id,
                comment_id: t.comment_id,
                work_title: title(t.work_title)?,
            },
            Some(Kind::WorkModerationDecision(t)) => Self::WorkModerationDecision {
                work_id: t.work_id,
                revision_id: t.revision_id,
                decision_version: t.decision_version,
                work_title: title(t.work_title)?,
                revision_created_at: t.revision_created_at_rfc3339,
            },
            Some(Kind::CommentModerationDecision(t)) => Self::CommentModerationDecision {
                comment_id: t.comment_id,
                moderation_version: t.moderation_version,
                work_title: t.work_title,
            },
        })
    }
}

impl TryFrom<pb::InboxItem> for Item {
    type Error = Refusal;
    fn try_from(pb: pb::InboxItem) -> Result<Self, Refusal> {
        let summary = pb.summary.ok_or("missing summary")?;
        Ok(Self {
            group_id: pb.group_id,
            group_version: pb.group_version,
            is_read: pb.is_read,
            actor_count: usize::try_from(pb.actor_count).map_err(|_| "actor_count out of range")?,
            actors_preview: pb
                .actors_preview
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            target: pb.target.ok_or("missing target")?.try_into()?,
            summary: Summary {
                kind: summary.kind,
                action_required: summary.action_required,
                reply_to_viewer: summary.reply_to_viewer,
            },
            excerpt: pb.excerpt.map(|e| Excerpt {
                text: e.text,
                truncated: e.truncated,
            }),
            updated_at: pb.updated_at_rfc3339,
        })
    }
}

impl TryFrom<pb::InboxPage> for Page {
    type Error = Refusal;
    fn try_from(pb: pb::InboxPage) -> Result<Self, Refusal> {
        Ok(Self {
            inbox_snapshot: pb.inbox_snapshot,
            items: pb
                .items
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl TryFrom<pb::CommentDecisionDetail> for CommentDecision {
    type Error = Refusal;
    fn try_from(pb: pb::CommentDecisionDetail) -> Result<Self, Refusal> {
        let reason = pb.reason.ok_or("missing reason")?;
        Ok(Self {
            work_title: pb.work_title,
            outcome: pb.outcome,
            reason: Reason {
                code: reason.code,
                message: reason.message,
            },
            is_current: pb.is_current,
            decided_at: pb.decided_at_rfc3339,
        })
    }
}

impl TryFrom<pb::EndorserList> for Endorsers {
    type Error = Refusal;
    fn try_from(pb: pb::EndorserList) -> Result<Self, Refusal> {
        Ok(Self {
            items: pb
                .items
                .into_iter()
                .map(|item| {
                    Ok(Endorser {
                        author: item.author.ok_or("missing endorser")?.try_into()?,
                    })
                })
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
            total_count: u64::try_from(pb.total_count).map_err(|_| "total_count out of range")?,
        })
    }
}

macro_rules! decodes {
    ($($ty:ty => $proto:ty),+ $(,)?) => {$(
        impl WireDecode for $ty {
            type Proto = $proto;
        }
    )+};
}

decodes!(
    Count => pb::NotificationCount,
    Page => pb::InboxPage,
    CommentDecision => pb::CommentDecisionDetail,
    Endorsers => pb::EndorserList,
    SeenAck => pb::SeenResponse,
    ReadAck => pb::ReadResponse,
    MarkAllAck => pb::MarkAllReadResponse,
);

#[cfg(any(test, feature = "browser"))]
impl WireEncode for SnapshotCommand {
    type Proto = pb::SnapshotCommandRequest;
    fn to_proto(&self) -> Self::Proto {
        pb::SnapshotCommandRequest {
            command_key: Some(self.command_key.clone()),
            up_to_snapshot: Some(self.up_to_snapshot.clone()),
        }
    }
}

#[cfg(any(test, feature = "browser"))]
impl WireEncode for ReadCommand {
    type Proto = pb::ReadCommandRequest;
    fn to_proto(&self) -> Self::Proto {
        pb::ReadCommandRequest {
            command_key: Some(self.command_key.clone()),
            group_id: Some(self.group_id.clone()),
            observed_group_version: Some(self.observed_group_version),
        }
    }
}

#[cfg(test)]
mod tests {
    use prost::Message;

    use super::*;
    use crate::contract::wire::{MEDIA_TYPE_PROTOBUF, WireCodec, decode_response};

    fn bytes(name: &str) -> Vec<u8> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../services/vink-app/contracts/http/v1/fixtures");
        std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn pb<T: WireDecode>(name: &str) -> T {
        decode_response::<T, T::Proto>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &bytes(name),
        )
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    /// Epic #884 PR 03: the inbox reads the same page from either codec, and its ACK commands
    /// encode the provider's request bytes.
    #[test]
    fn inbox_bindings_read_and_write_the_gateway_fixtures() {
        let fixture: serde_json::Value =
            serde_json::from_slice(&bytes("notifications-gateway.json")).unwrap();
        let json_page: Page = serde_json::from_value(fixture["response"].clone()).unwrap();
        assert_eq!(pb::<Page>("notifications.inbox.page.pb"), json_page);
        assert!(matches!(
            pb::<Count>("notifications.count.fresh.pb").freshness,
            Freshness::Fresh {
                unseen_group_count: 3,
                count_is_lower_bound: false
            }
        ));
        assert!(matches!(
            pb::<Count>("notifications.count.stale.pb").freshness,
            Freshness::Stale {
                last_known_count: 3,
                count_is_lower_bound: true
            }
        ));
        let decision = pb::<CommentDecision>("notifications.comment_decision.pb");
        assert_eq!(
            (decision.outcome.as_str(), decision.reason.code),
            ("removed", None)
        );
        let endorsers = pb::<Endorsers>("notifications.endorsers.pb");
        assert_eq!((endorsers.total_count, endorsers.items.len()), (2, 1));
        assert_eq!(
            pb::<SeenAck>("notifications.seen.response.pb").seen_snapshot,
            json_page.inbox_snapshot
        );
        assert!(pb::<ReadAck>("notifications.read.response.pb").is_read);
        assert_eq!(
            pb::<MarkAllAck>("notifications.mark_all_read.response.pb").groups_marked,
            4
        );

        let requests = &fixture["requests"];
        let seen = SnapshotCommand {
            command_key: requests["seen"]["command_key"].as_str().unwrap().into(),
            up_to_snapshot: requests["seen"]["up_to_snapshot"].as_str().unwrap().into(),
        };
        assert_eq!(
            seen.to_proto().encode_to_vec(),
            bytes("notifications.seen.request.pb")
        );
        let read = ReadCommand {
            command_key: requests["read"]["command_key"].as_str().unwrap().into(),
            group_id: requests["read"]["group_id"].as_str().unwrap().into(),
            observed_group_version: requests["read"]["observed_group_version"].as_i64().unwrap(),
        };
        assert_eq!(
            read.to_proto().encode_to_vec(),
            bytes("notifications.read.request.pb")
        );
    }

    /// A target without its work title or an author of an unknown kind is unreadable in both
    /// codecs; a target of an unknown kind stays `Unknown` like JSON's `#[serde(other)]`.
    #[test]
    fn inbox_bindings_refuse_what_json_refuses() {
        assert!(
            Target::try_from(pb::InboxTarget {
                kind: Some(pb::inbox_target::Kind::WorkEndorsement(
                    pb::WorkEndorsementTarget {
                        work_id: "w".into(),
                        revision_id: "r".into(),
                        work_title: None,
                    }
                )),
            })
            .is_err()
        );
        assert_eq!(
            Target::try_from(pb::InboxTarget { kind: None }).unwrap(),
            Target::Unknown
        );
        assert!(
            Author::try_from(crate::contract::proto::common_pb::AuthorProjection { kind: None })
                .is_err()
        );
    }
}
