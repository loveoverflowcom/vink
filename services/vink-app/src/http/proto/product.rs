//! Provider mappings of the Product profile, handle and follow reads (Epic #884 PR 03) between
//! application DTOs and their Protobuf messages. The JSON representation stays the DTO's serde
//! form; these mappings carry the same facts field by field.

use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{common_pb, follow_pb, profile_pb};
use crate::application::catalog::PublicTag;
use crate::application::follow::{
    FollowObserved, FollowReceiptView, MembershipBatch, OwnRelationshipList,
    OwnRelationshipsSummary, PublicRelationshipList, SetFollowResponse, ViewerRelationship,
};
use crate::application::handle::{HandleCommand, HandleReceipt, OwnHandle, Resolution};
use crate::application::profile::{
    AvatarChoice, AvatarPicker, AvatarReceipt, OwnProfile, ProfileWork, ProfileWorks, SaveAvatar,
    SaveProfile,
};
use crate::domain::handle::Intent;
use crate::domain::profile::{ProfilePolicies, Visibility};
use crate::http::ApiError;
use crate::http::contract::AuthorProjection;
use crate::http::wire::{FromProto, ToProto, required, required_uuid};

pub(crate) fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Shared.

impl From<Visibility> for common_pb::Visibility {
    fn from(visibility: Visibility) -> Self {
        match visibility {
            Visibility::Everyone => Self::Everyone,
            Visibility::Owner => Self::Self_,
        }
    }
}

/// `UNSPECIFIED` and unknown values are refused (fail-closed, `422`).
fn visibility(raw: i32, field: &'static str) -> Result<Visibility, ApiError> {
    match common_pb::Visibility::try_from(raw) {
        Ok(common_pb::Visibility::Everyone) => Ok(Visibility::Everyone),
        Ok(common_pb::Visibility::Self_) => Ok(Visibility::Owner),
        _ => Err(ApiError::Validation {
            field,
            message: format!("invalid {field} visibility"),
        }),
    }
}

impl From<&crate::application::PublicWorkStats> for common_pb::PublicWorkStats {
    fn from(stats: &crate::application::PublicWorkStats) -> Self {
        let count = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
        Self {
            tham: count(stats.tham),
            comments: count(stats.comments),
            views: stats.views.map(|views| common_pb::PublicWorkViews {
                count: count(views.count),
                counted_since_date: views.counted_since_day(),
            }),
        }
    }
}

impl From<&PublicTag> for common_pb::PublicTag {
    fn from(tag: &PublicTag) -> Self {
        Self {
            tag_id: tag.tag_id.clone(),
            facet: tag.facet.to_owned(),
            label: tag.label.clone(),
            slug: tag.slug.clone(),
        }
    }
}

impl From<&AuthorProjection> for common_pb::AuthorProjection {
    fn from(author: &AuthorProjection) -> Self {
        use common_pb::author_projection::Kind;
        let kind = match author {
            AuthorProjection::Linked(author) => Kind::Linked(author.into()),
            AuthorProjection::Deleted { label } => Kind::Deleted(common_pb::AuthorLabel {
                label: (*label).to_owned(),
                account_kind: None,
            }),
            AuthorProjection::Unavailable {
                label,
                account_kind,
            } => Kind::Unavailable(common_pb::AuthorLabel {
                label: label.clone(),
                account_kind: account_kind.map(|kind| kind.as_str().to_owned()),
            }),
        };
        Self { kind: Some(kind) }
    }
}

impl From<&FollowObserved> for common_pb::FollowObserved {
    fn from(observed: &FollowObserved) -> Self {
        Self {
            target_handle: observed.target_handle.clone(),
            following: observed.following,
            mutual: observed.mutual,
            pair_version: observed.pair_version,
            accepted_order: observed.accepted_order,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Profile.

impl From<&ProfilePolicies> for profile_pb::ProfilePolicies {
    fn from(policies: &ProfilePolicies) -> Self {
        let v = |visibility: Visibility| common_pb::Visibility::from(visibility) as i32;
        Self {
            pen_name: v(policies.pen_name),
            avatar: v(policies.avatar),
            bio: v(policies.bio),
            date_of_birth: v(policies.date_of_birth),
            followers_list: v(policies.followers_list),
            followers_count: v(policies.followers_count),
            following_list: Some(v(policies.following_list)),
            following_count: Some(v(policies.following_count)),
        }
    }
}

fn policies_from_proto(pb: profile_pb::ProfilePolicies) -> Result<ProfilePolicies, ApiError> {
    let field = "policies";
    Ok(ProfilePolicies {
        pen_name: visibility(pb.pen_name, field)?,
        avatar: visibility(pb.avatar, field)?,
        bio: visibility(pb.bio, field)?,
        date_of_birth: visibility(pb.date_of_birth, field)?,
        followers_list: visibility(pb.followers_list, field)?,
        followers_count: visibility(pb.followers_count, field)?,
        following_list: pb
            .following_list
            .map_or(Ok(Visibility::Owner), |raw| visibility(raw, field))?,
        following_count: pb
            .following_count
            .map_or(Ok(Visibility::Owner), |raw| visibility(raw, field))?,
    })
}

impl From<&AvatarChoice> for profile_pb::AvatarChoice {
    fn from(choice: &AvatarChoice) -> Self {
        Self {
            image: Some((&choice.image).into()),
            name: choice.name.clone(),
            accessible_name: choice.accessible_name.clone(),
            collection: choice.collection.clone(),
            retired: choice.retired,
        }
    }
}

impl From<&AvatarPicker> for profile_pb::AvatarPicker {
    fn from(picker: &AvatarPicker) -> Self {
        Self {
            current: picker.current.as_ref().map(Into::into),
            has_selection: picker.has_selection,
            legacy_notice: picker.legacy_notice,
        }
    }
}

impl From<&OwnProfile> for profile_pb::OwnProfile {
    fn from(profile: &OwnProfile) -> Self {
        Self {
            is_moderator: profile.is_moderator,
            principal_id: profile.principal_id.to_string(),
            pen_name: profile.pen_name.clone(),
            handle: profile.handle.clone(),
            handle_setup_complete: profile.handle_setup_complete,
            remaining_handle_changes: i32::from(profile.remaining_handle_changes),
            profile_version: profile.profile_version,
            bio: profile.bio.clone(),
            policies: Some((&profile.policies).into()),
            avatar_picker: Some((&profile.avatar_picker).into()),
        }
    }
}

impl ToProto for OwnProfile {
    type Proto = profile_pb::OwnProfile;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl ToProto for AvatarReceipt {
    type Proto = profile_pb::AvatarReceipt;
    fn to_proto(&self) -> Self::Proto {
        profile_pb::AvatarReceipt {
            command_id: self.command_id.to_string(),
            accepted_version: self.accepted_version,
            profile: Some((&self.profile).into()),
        }
    }
}

/// `GET /me/profile/avatar/catalogue`: a JSON array, a repeated field in Protobuf.
#[derive(Serialize)]
#[serde(transparent)]
pub struct AvatarCatalogue(pub Vec<AvatarChoice>);

impl ToProto for AvatarCatalogue {
    type Proto = profile_pb::AvatarCatalogue;
    fn to_proto(&self) -> Self::Proto {
        profile_pb::AvatarCatalogue {
            choices: self.0.iter().map(Into::into).collect(),
        }
    }
}

impl FromProto for SaveProfile {
    type Proto = profile_pb::SaveProfileRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        use profile_pb::save_profile_request::BioChange;
        let bio = match required(pb.bio_change, "bio")? {
            BioChange::BioText(text) => Some(text),
            BioChange::BioClear(true) => None,
            BioChange::BioClear(false) => {
                return Err(ApiError::Validation {
                    field: "bio",
                    message: "bio_clear must be true to clear the bio".into(),
                });
            }
        };
        Ok(Self {
            principal_id: required_uuid(pb.principal_id, "principal_id")?,
            expected_version: required(pb.expected_version, "expected_version")?,
            pen_name: required(pb.pen_name, "pen_name")?,
            bio,
            confirmed_public_field: pb.confirmed_public_field,
            following_visibility: pb
                .following_visibility
                .map(|raw| visibility(raw, "following_visibility"))
                .transpose()?,
            policies: policies_from_proto(required(pb.policies, "policies")?)?,
        })
    }
}

impl FromProto for SaveAvatar {
    type Proto = profile_pb::SaveAvatarRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        use profile_pb::save_avatar_request::AvatarChange;
        let avatar_id = match required(pb.avatar_change, "avatar_id")? {
            AvatarChange::AvatarId(id) => Some(id),
            AvatarChange::AvatarClear(true) => None,
            AvatarChange::AvatarClear(false) => {
                return Err(ApiError::Validation {
                    field: "avatar_id",
                    message: "avatar_clear must be true to remove the avatar".into(),
                });
            }
        };
        Ok(Self {
            principal_id: required_uuid(pb.principal_id, "principal_id")?,
            expected_version: required(pb.expected_version, "expected_version")?,
            command_id: required_uuid(pb.command_id, "command_id")?,
            avatar_id,
        })
    }
}

impl From<&ProfileWork> for profile_pb::ProfileWork {
    fn from(work: &ProfileWork) -> Self {
        Self {
            work_id: work.work_id.to_string(),
            title: work.title.clone(),
            excerpt: work.excerpt.clone(),
            first_published_at_rfc3339: work.first_published_at.map(rfc3339),
            tags: work.tags.iter().map(Into::into).collect(),
            stats: work.stats.as_ref().map(Into::into),
        }
    }
}

impl From<&ProfileWorks> for profile_pb::ProfileWorks {
    fn from(works: &ProfileWorks) -> Self {
        use profile_pb::profile_works::State;
        let state = match works {
            ProfileWorks::Page { works, next_cursor } => {
                State::Page(profile_pb::ProfileWorksPage {
                    works: works.iter().map(Into::into).collect(),
                    next_cursor: next_cursor.clone(),
                })
            }
            ProfileWorks::Restart => State::Restart(profile_pb::ProfileWorksRestart {}),
        };
        Self { state: Some(state) }
    }
}

impl ToProto for Resolution {
    type Proto = profile_pb::AuthorResolution;
    fn to_proto(&self) -> Self::Proto {
        use profile_pb::author_resolution::State;
        let state = match self {
            Resolution::Current {
                is_moderator,
                author,
                bio,
                publications,
                has_public_works,
                relationships,
            } => State::Current(profile_pb::AuthorProfile {
                is_moderator: *is_moderator,
                author: Some(author.into()),
                bio: bio.clone(),
                publications: Some(publications.into()),
                has_public_works: *has_public_works,
                relationships: (!relationships.is_empty()).then(|| relationships.as_ref().into()),
            }),
            Resolution::Alias { href } => {
                State::Alias(profile_pb::AuthorAlias { href: href.clone() })
            }
            Resolution::Gone => State::Gone(profile_pb::AuthorGone {}),
            Resolution::Missing => State::Missing(profile_pb::AuthorMissing {}),
        };
        profile_pb::AuthorResolution { state: Some(state) }
    }
}

// ---------------------------------------------------------------------------------------------
// Handle.

impl ToProto for OwnHandle {
    type Proto = profile_pb::OwnHandle;
    fn to_proto(&self) -> Self::Proto {
        profile_pb::OwnHandle {
            principal_id: self.principal_id.to_string(),
            pen_name: self.pen_name.clone(),
            handle: self.handle.clone(),
            setup_complete: self.setup_complete,
            remaining_changes: i32::from(self.remaining_changes),
            version: self.version,
            aliases: self.aliases.clone(),
            has_public_works: self.has_public_works,
        }
    }
}

impl ToProto for HandleReceipt {
    type Proto = profile_pb::HandleReceipt;
    fn to_proto(&self) -> Self::Proto {
        profile_pb::HandleReceipt {
            command_id: self.command_id.to_string(),
            accepted_version: self.accepted_version,
            handle: self.handle.clone(),
            remaining_changes: i32::from(self.remaining_changes),
        }
    }
}

impl FromProto for HandleCommand {
    type Proto = profile_pb::HandleCommand;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        let intent = match profile_pb::HandleIntent::try_from(pb.intent) {
            Ok(profile_pb::HandleIntent::Setup) => Intent::Setup,
            Ok(profile_pb::HandleIntent::Rename) => Intent::Rename,
            _ => {
                return Err(ApiError::Validation {
                    field: "intent",
                    message: "intent must be setup or rename".into(),
                });
            }
        };
        Ok(Self {
            principal_id: required_uuid(pb.principal_id, "principal_id")?,
            command_id: required_uuid(pb.command_id, "command_id")?,
            expected_version: required(pb.expected_version, "expected_version")?,
            intent,
            handle: required(pb.handle, "handle")?,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Follow.

impl ToProto for PublicRelationshipList {
    type Proto = follow_pb::PublicRelationshipListResponse;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl ToProto for SetFollowResponse {
    type Proto = follow_pb::SetFollowResponse;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl From<&OwnRelationshipsSummary> for follow_pb::OwnRelationshipsSummary {
    fn from(summary: &OwnRelationshipsSummary) -> Self {
        Self {
            followers_count: summary.followers_count,
            following_count: summary.following_count,
            following_visibility: common_pb::Visibility::from(summary.following_visibility) as i32,
            followers_href: summary.followers_href.clone(),
            following_href: summary.following_href.clone(),
        }
    }
}

impl ToProto for ViewerRelationship {
    type Proto = follow_pb::ViewerRelationshipResponse;
    fn to_proto(&self) -> Self::Proto {
        use follow_pb::viewer_relationship_response::Kind;
        let kind = match self {
            ViewerRelationship::SelfProfile {
                target_handle,
                can_follow,
                own_relationships,
            } => Kind::SelfProfile(follow_pb::SelfRelationship {
                target_handle: target_handle.clone(),
                can_follow: *can_follow,
                own_relationships: Some(own_relationships.into()),
            }),
            ViewerRelationship::Other {
                target_handle,
                can_follow,
                following,
                mutual,
                pair_version,
                accepted_order,
            } => Kind::Other(follow_pb::OtherRelationship {
                target_handle: target_handle.clone(),
                can_follow: *can_follow,
                following: *following,
                mutual: *mutual,
                pair_version: *pair_version,
                accepted_order: *accepted_order,
            }),
        };
        follow_pb::ViewerRelationshipResponse { kind: Some(kind) }
    }
}

impl ToProto for FollowReceiptView {
    type Proto = follow_pb::FollowReceipt;
    fn to_proto(&self) -> Self::Proto {
        follow_pb::FollowReceipt {
            command_id: self.command_id.to_string(),
            target_handle: self.target_handle.clone(),
            expected_order: self.expected_order,
            desired_following: self.desired_following,
            committed: Some(self.committed.into()),
            observed: Some((&self.observed).into()),
        }
    }
}

impl ToProto for MembershipBatch {
    type Proto = follow_pb::MembershipBatch;
    fn to_proto(&self) -> Self::Proto {
        follow_pb::MembershipBatch {
            items: self
                .items
                .iter()
                .map(|item| follow_pb::MembershipItem {
                    handle: item.handle.clone(),
                    following: item.following,
                    mutual: item.mutual,
                    pair_version: item.pair_version,
                    accepted_order: item.accepted_order,
                })
                .collect(),
        }
    }
}

impl ToProto for OwnRelationshipList {
    type Proto = follow_pb::OwnRelationshipListResponse;
    fn to_proto(&self) -> Self::Proto {
        use follow_pb::own_relationship_list_response::State;
        let state = match self {
            OwnRelationshipList::Page {
                author,
                direction,
                count,
                people,
                next_cursor,
            } => State::Page(follow_pb::OwnRelationshipPage {
                author: Some(author.into()),
                direction: follow_pb::FollowDirection::from(*direction) as i32,
                count: *count,
                people: people
                    .iter()
                    .map(|person| follow_pb::OwnRelationshipPerson {
                        author: Some((&person.author).into()),
                        mutual: person.mutual,
                    })
                    .collect(),
                next_cursor: next_cursor.clone(),
            }),
            OwnRelationshipList::Restart { author, direction } => {
                State::Restart(follow_pb::OwnRelationshipRestart {
                    author: Some(author.into()),
                    direction: follow_pb::FollowDirection::from(*direction) as i32,
                })
            }
        };
        follow_pb::OwnRelationshipListResponse { state: Some(state) }
    }
}
