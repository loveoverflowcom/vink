//! Consumer-owned Protobuf wire bindings (`cargo xtask proto generate`) and fail-closed
//! mappings into `vink-web`'s local contract DTOs.

use super::follow::{
    FollowDirection, FollowObserved, FollowToken, PublicRelationshipList, PublicRelationships,
    SetFollowRequest, SetFollowResponse,
};
use super::profile::AvatarRef;
use super::{AccountKind, ErrorBody, ErrorEnvelope, PublicAuthorRef, SubmissionIssueDto};

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod product {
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

#[cfg(any(test, feature = "browser"))]
mod auth;
mod community;
#[cfg(test)]
mod community_tests;

#[cfg(test)]
mod sketches_tests {
    use super::vink::product::sketches::v1::{Detail, List};
    use prost::Message;

    #[test]
    fn sketches_consumer_decodes_provider_fixtures() {
        let list = List::decode(
            include_bytes!(
                "../../../../../services/vink-app/contracts/http/v1/fixtures/sketches.list.pb"
            )
            .as_slice(),
        )
        .unwrap();
        let detail = Detail::decode(
            include_bytes!(
                "../../../../../services/vink-app/contracts/http/v1/fixtures/sketches.detail.pb"
            )
            .as_slice(),
        )
        .unwrap();
        assert_eq!(list.sketches.len(), 1);
        assert_eq!(list.sketches.first(), detail.summary.as_ref());
        assert_eq!(list.sketches[0].tags[0].slug, "thẻ-thử");
        assert_eq!(
            detail.frames[0].blocks[0].text,
            "Do\u{300}ng thử\n  02\n\n03"
        );
        assert_eq!(
            detail.frames[0].blocks[0].source.as_deref(),
            Some(detail.sources[0].id.as_str())
        );
        assert_eq!(detail.ending.unwrap().kind, "write_prompt");
        assert!(detail.corrected_on.is_none());
    }
}

mod desk;
mod product;
#[cfg(any(test, feature = "browser"))]
mod work_cases;
#[cfg(any(test, feature = "browser"))]
pub(crate) use product::AvatarCatalogue;
#[cfg(test)]
mod desk_tests;
#[cfg(test)]
mod tests;

impl From<common_pb::AvatarRef> for AvatarRef {
    fn from(pb: common_pb::AvatarRef) -> Self {
        Self {
            id: pb.id,
            url_128: pb.url_128,
            url_256: pb.url_256,
        }
    }
}

impl From<common_pb::PublicAuthorRef> for PublicAuthorRef {
    fn from(pb: common_pb::PublicAuthorRef) -> Self {
        Self {
            pen_name: pb.pen_name,
            handle: pb.handle,
            href: pb.href,
            avatar: pb.avatar.map(Into::into),
            is_moderator: pb.is_moderator,
            account_kind: AccountKind::from_wire(pb.account_kind.as_deref()),
        }
    }
}

impl TryFrom<i32> for FollowDirection {
    type Error = &'static str;

    fn try_from(raw: i32) -> Result<Self, Self::Error> {
        match follow_pb::FollowDirection::try_from(raw) {
            Ok(follow_pb::FollowDirection::Followers) => Ok(Self::Followers),
            Ok(follow_pb::FollowDirection::Following) => Ok(Self::Following),
            _ => Err("unknown or unspecified follow direction"),
        }
    }
}

impl From<follow_pb::PublicRelationships> for PublicRelationships {
    fn from(pb: follow_pb::PublicRelationships) -> Self {
        Self {
            followers_count: pb.followers_count,
            following_count: pb.following_count,
            followers_href: pb.followers_href,
            following_href: pb.following_href,
        }
    }
}

impl From<follow_pb::FollowToken> for FollowToken {
    fn from(pb: follow_pb::FollowToken) -> Self {
        Self {
            following: pb.following,
            pair_version: pb.pair_version,
            accepted_order: pb.accepted_order,
        }
    }
}

impl From<&SetFollowRequest> for follow_pb::SetFollowRequest {
    fn from(req: &SetFollowRequest) -> Self {
        Self {
            command_id: Some(req.command_id.clone()),
            expected_order: Some(req.expected_order),
            following: Some(req.following),
        }
    }
}

impl TryFrom<follow_pb::PublicRelationshipListResponse> for PublicRelationshipList {
    type Error = &'static str;

    fn try_from(pb: follow_pb::PublicRelationshipListResponse) -> Result<Self, Self::Error> {
        use follow_pb::public_relationship_list_response::State;
        match pb.state.ok_or("missing relationship list state")? {
            State::Page(page) => Ok(Self::Page {
                author: page.author.ok_or("missing page author")?.into(),
                direction: FollowDirection::try_from(page.direction)?,
                count: page.count,
                people: page.people.into_iter().map(Into::into).collect(),
                next_cursor: page.next_cursor,
            }),
            State::Restart(restart) => Ok(Self::Restart {
                author: restart.author.ok_or("missing restart author")?.into(),
                direction: FollowDirection::try_from(restart.direction)?,
            }),
            State::Alias(alias) => Ok(Self::Alias { href: alias.href }),
        }
    }
}

impl TryFrom<follow_pb::SetFollowResponse> for SetFollowResponse {
    type Error = &'static str;

    fn try_from(pb: follow_pb::SetFollowResponse) -> Result<Self, Self::Error> {
        let outcome = match follow_pb::SetFollowOutcome::try_from(pb.outcome) {
            Ok(follow_pb::SetFollowOutcome::Accepted) => "accepted",
            Ok(follow_pb::SetFollowOutcome::Replayed) => "replayed",
            _ => return Err("unknown or unspecified set_follow outcome"),
        };
        Ok(Self {
            target_handle: pb.target_handle,
            outcome: outcome.to_owned(),
            following: pb.following,
            mutual: pb.mutual,
            pair_version: pb.pair_version,
            accepted_order: pb.accepted_order,
            committed: pb.committed.map(Into::into),
            relationships: pb.relationships.map(Into::into).unwrap_or_default(),
        })
    }
}

impl TryFrom<common_pb::ErrorEnvelope> for ErrorEnvelope {
    type Error = &'static str;

    fn try_from(pb: common_pb::ErrorEnvelope) -> Result<Self, Self::Error> {
        let body = pb.error.ok_or("missing error body")?;
        Ok(Self {
            error: ErrorBody {
                issues: body
                    .issues
                    .into_iter()
                    .map(|issue| SubmissionIssueDto {
                        field: issue.field,
                        code: issue.code,
                    })
                    .collect(),
                code: body.code,
                message: body.message,
                current_version: body.current_version,
                field: body.field,
                current_revision_id: body.current_revision_id,
                endorsement: body.endorsement.map(|e| super::EndorsementToken {
                    selected: e.selected,
                    version: e.version,
                    order: e.order,
                }),
                tags: body.tags.map(|tags| super::StoredTags {
                    form: tags.form,
                    themes: tags.themes,
                }),
                tag_id: body.tag_id,
                successor_id: body.successor_id,
                asset_ids: body.asset_ids,
                follow: body.follow.map(|f| FollowObserved {
                    target_handle: f.target_handle,
                    following: f.following,
                    mutual: f.mutual,
                    pair_version: f.pair_version,
                    accepted_order: f.accepted_order,
                }),
            },
        })
    }
}
