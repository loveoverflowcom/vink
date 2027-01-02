//! Provider-side Protobuf wire bindings (`cargo xtask proto generate`) and explicit mapping
//! to application/HTTP contract types.

use uuid::Uuid;

use super::ApiError;
use super::contract::ErrorEnvelope;
use crate::application::follow::{
    FollowToken, PublicRelationshipList, PublicRelationships, SetFollowInput, SetFollowResponse,
};
use crate::application::handle::AuthorRef;
use crate::application::profile::AvatarRef;
use crate::domain::follow::FollowDirection;

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod staff {
        pub mod factor {
            pub mod v1 {
                include!("generated/vink.staff.factor.v1.rs");
            }
        }
        pub mod analytics {
            pub mod v1 {
                include!("generated/vink.staff.analytics.v1.rs");
            }
        }
        pub mod reports {
            pub mod v1 {
                include!("generated/vink.staff.reports.v1.rs");
            }
        }
        pub mod moderation {
            pub mod v1 {
                include!("generated/vink.staff.moderation.v1.rs");
            }
        }
        pub mod auth {
            pub mod v1 {
                include!("generated/vink.staff.auth.v1.rs");
            }
        }
        pub mod common {
            pub mod v1 {
                include!("generated/vink.staff.common.v1.rs");
            }
        }
    }
    pub mod product {
        pub mod factor {
            pub mod v1 {
                include!("generated/vink.product.factor.v1.rs");
            }
        }
        pub mod common {
            pub mod v1 {
                include!("generated/vink.product.common.v1.rs");
            }
        }
        pub mod follow {
            pub mod v1 {
                include!("generated/vink.product.follow.v1.rs");
            }
        }
        pub mod auth {
            pub mod v1 {
                include!("generated/vink.product.auth.v1.rs");
            }
        }
        pub mod profile {
            pub mod v1 {
                include!("generated/vink.product.profile.v1.rs");
            }
        }
        pub mod notifications {
            pub mod v1 {
                include!("generated/vink.product.notifications.v1.rs");
            }
        }
        pub mod writing {
            pub mod v1 {
                include!("generated/vink.product.writing.v1.rs");
            }
        }
        pub mod sketches {
            pub mod v1 {
                include!("generated/vink.product.sketches.v1.rs");
            }
        }
        pub mod tags {
            pub mod v1 {
                include!("generated/vink.product.tags.v1.rs");
            }
        }
        pub mod publication {
            pub mod v1 {
                include!("generated/vink.product.publication.v1.rs");
            }
        }
        pub mod saved_works {
            pub mod v1 {
                include!("generated/vink.product.saved_works.v1.rs");
            }
        }
        pub mod collections {
            pub mod v1 {
                include!("generated/vink.product.collections.v1.rs");
            }
        }
        pub mod discovery {
            pub mod v1 {
                include!("generated/vink.product.discovery.v1.rs");
            }
        }
        pub mod reputation {
            pub mod v1 {
                include!("generated/vink.product.reputation.v1.rs");
            }
        }
        pub mod discussion {
            pub mod v1 {
                include!("generated/vink.product.discussion.v1.rs");
            }
        }
        pub mod endorsement {
            pub mod v1 {
                include!("generated/vink.product.endorsement.v1.rs");
            }
        }
        pub mod moderation {
            pub mod v1 {
                include!("generated/vink.product.moderation.v1.rs");
            }
        }
        pub mod reports {
            pub mod v1 {
                include!("generated/vink.product.reports.v1.rs");
            }
        }
    }
}

#[allow(dead_code)]
pub mod operations {
    include!("generated/operations.rs");
}

pub use vink::product::auth::v1 as auth_pb;
pub use vink::product::collections::v1 as collections_pb;
pub use vink::product::common::v1 as common_pb;
pub use vink::product::discovery::v1 as discovery_pb;
pub use vink::product::discussion::v1 as discussion_pb;
pub use vink::product::endorsement::v1 as endorsement_pb;
pub use vink::product::follow::v1 as follow_pb;
pub use vink::product::moderation::v1 as moderation_pb;
pub use vink::product::notifications::v1 as notifications_pb;
pub use vink::product::profile::v1 as profile_pb;
pub use vink::product::publication::v1 as publication_pb;
pub use vink::product::reports::v1 as reports_pb;
pub use vink::product::reputation::v1 as reputation_pb;
pub use vink::product::saved_works::v1 as saved_works_pb;
pub use vink::product::tags::v1 as tags_pb;
pub use vink::product::writing::v1 as writing_pb;

mod community;
mod product;
mod staff_analytics;
mod staff_moderation;
mod writing;
pub(in crate::http) use community::WorkModerationQueue;
pub use product::AvatarCatalogue;
pub(crate) use product::rfc3339;
pub(in crate::http) use writing::OwnAppeals;
pub use writing::ReadingContextAnswer;

impl From<&AvatarRef> for common_pb::AvatarRef {
    fn from(avatar: &AvatarRef) -> Self {
        Self {
            id: avatar.id.clone(),
            url_128: avatar.url_128.clone(),
            url_256: avatar.url_256.clone(),
        }
    }
}

impl From<&AuthorRef> for common_pb::PublicAuthorRef {
    fn from(author: &AuthorRef) -> Self {
        Self {
            pen_name: author.pen_name.clone(),
            handle: author.handle.clone(),
            href: author.href.clone(),
            avatar: author.avatar.as_deref().map(Into::into),
            is_moderator: author.is_moderator,
            account_kind: author.account_kind.map(|kind| kind.as_str().to_owned()),
        }
    }
}

impl From<FollowDirection> for follow_pb::FollowDirection {
    fn from(dir: FollowDirection) -> Self {
        match dir {
            FollowDirection::Followers => Self::Followers,
            FollowDirection::Following => Self::Following,
        }
    }
}

impl From<&PublicRelationships> for follow_pb::PublicRelationships {
    fn from(rel: &PublicRelationships) -> Self {
        Self {
            followers_count: rel.followers_count,
            following_count: rel.following_count,
            followers_href: rel.followers_href.clone(),
            following_href: rel.following_href.clone(),
        }
    }
}

impl From<FollowToken> for follow_pb::FollowToken {
    fn from(token: FollowToken) -> Self {
        Self {
            following: token.following,
            pair_version: token.pair_version,
            accepted_order: token.accepted_order,
        }
    }
}

impl From<&PublicRelationshipList> for follow_pb::PublicRelationshipListResponse {
    fn from(list: &PublicRelationshipList) -> Self {
        use follow_pb::public_relationship_list_response::State;
        let state = match list {
            PublicRelationshipList::Page {
                author,
                direction,
                count,
                people,
                next_cursor,
            } => State::Page(follow_pb::PublicRelationshipPage {
                author: Some(author.into()),
                direction: follow_pb::FollowDirection::from(*direction) as i32,
                count: *count,
                people: people.iter().map(Into::into).collect(),
                next_cursor: next_cursor.clone(),
            }),
            PublicRelationshipList::Restart { author, direction } => {
                State::Restart(follow_pb::PublicRelationshipRestart {
                    author: Some(author.into()),
                    direction: follow_pb::FollowDirection::from(*direction) as i32,
                })
            }
            PublicRelationshipList::Alias { href } => {
                State::Alias(follow_pb::PublicRelationshipAlias { href: href.clone() })
            }
        };
        Self { state: Some(state) }
    }
}

impl From<&SetFollowResponse> for follow_pb::SetFollowResponse {
    fn from(res: &SetFollowResponse) -> Self {
        let outcome = match res.outcome {
            "accepted" => follow_pb::SetFollowOutcome::Accepted,
            "replayed" => follow_pb::SetFollowOutcome::Replayed,
            _ => follow_pb::SetFollowOutcome::Unspecified,
        };
        Self {
            target_handle: res.target_handle.clone(),
            outcome: outcome as i32,
            following: res.following,
            mutual: res.mutual,
            pair_version: res.pair_version,
            accepted_order: res.accepted_order,
            committed: res.committed.map(Into::into),
            relationships: (!res.relationships.is_empty()).then(|| (&res.relationships).into()),
        }
    }
}

/// Validates explicit presence and UUID format on a decoded `SetFollowRequest`.
pub fn set_follow_input_from_proto(
    req: follow_pb::SetFollowRequest,
) -> Result<SetFollowInput, ApiError> {
    let raw_command_id = req.command_id.ok_or_else(|| ApiError::Validation {
        field: "command_id",
        message: "missing command_id".into(),
    })?;
    let command_id = Uuid::parse_str(&raw_command_id).map_err(|_| ApiError::Validation {
        field: "command_id",
        message: "invalid command_id UUID".into(),
    })?;
    let expected_order = req.expected_order.ok_or_else(|| ApiError::Validation {
        field: "expected_order",
        message: "missing expected_order".into(),
    })?;
    let following = req.following.ok_or_else(|| ApiError::Validation {
        field: "following",
        message: "missing following".into(),
    })?;
    Ok(SetFollowInput {
        command_id,
        expected_order,
        following,
    })
}

impl From<&ErrorEnvelope> for common_pb::ErrorEnvelope {
    fn from(env: &ErrorEnvelope) -> Self {
        let b = &env.error;
        Self {
            error: Some(common_pb::ErrorBody {
                retry_at_rfc3339: b.retry_at.clone(),
                code: b.code.to_owned(),
                message: b.message.clone(),
                current_version: b.current_version,
                field: b.field.map(str::to_owned),
                issues: b
                    .issues
                    .iter()
                    .map(|issue| common_pb::SubmissionIssue {
                        field: issue.field.to_owned(),
                        code: issue.code.to_owned(),
                    })
                    .collect(),
                current_revision_id: b.current_revision_id.clone(),
                follow: b.follow.as_ref().map(|f| common_pb::FollowObserved {
                    target_handle: f.target_handle.clone(),
                    following: f.following,
                    mutual: f.mutual,
                    pair_version: f.pair_version,
                    accepted_order: f.accepted_order,
                }),
                tag_id: b.tag_id.clone(),
                successor_id: b.successor_id.clone(),
                tags: b.tags.as_ref().map(|tags| common_pb::StoredTags {
                    form: tags.form.clone(),
                    themes: tags.themes.clone(),
                }),
                endorsement: b.endorsement.map(|e| common_pb::EndorsementObserved {
                    selected: e.selected,
                    version: e.version,
                    order: e.order,
                }),
                asset_ids: b.asset_ids.clone(),
            }),
        }
    }
}
