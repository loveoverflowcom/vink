//! Consumer mappings of the Product profile, handle and follow operations (Epic #884 PR 03).
//! A missing required message, an `UNSPECIFIED` enum or an out-of-range number fails closed;
//! the typed client then treats the success as unreadable (reconcile, never resend).

use super::{common_pb, follow_pb, profile_pb};
use crate::contract::follow::{
    FollowDirection, FollowObserved, FollowReceipt, MembershipBatch, MembershipItem,
    OwnRelationshipList, OwnRelationshipPerson, OwnRelationshipsSummary, PublicRelationshipList,
    SetFollowRequest, SetFollowResponse, ViewerRelationship,
};
use crate::contract::profile::{
    AvatarChoice, AvatarPicker, OwnProfile, Policies, SaveProfile, Visibility,
};
use crate::contract::wire::{WireDecode, WireEncode};
use crate::contract::{
    AccountKind, AuthorProjection, AuthorResolution, ProfileWork, ProfileWorks, PublicTagDto,
};

type Refusal = &'static str;

pub(crate) fn visibility(raw: i32) -> Result<Visibility, Refusal> {
    match common_pb::Visibility::try_from(raw) {
        Ok(common_pb::Visibility::Everyone) => Ok(Visibility::Everyone),
        Ok(common_pb::Visibility::Self_) => Ok(Visibility::Owner),
        _ => Err("unknown or unspecified visibility"),
    }
}

fn visibility_pb(visibility: Visibility) -> i32 {
    match visibility {
        Visibility::Everyone => common_pb::Visibility::Everyone as i32,
        Visibility::Owner => common_pb::Visibility::Self_ as i32,
    }
}

impl From<common_pb::PublicWorkStats> for crate::contract::PublicWorkStatsDto {
    fn from(pb: common_pb::PublicWorkStats) -> Self {
        Self {
            tham: pb.tham,
            comments: pb.comments,
            views: pb.views.map(|views| crate::contract::PublicWorkViewsDto {
                count: views.count,
                counted_since: views.counted_since_date,
            }),
        }
    }
}

impl From<common_pb::PublicTag> for PublicTagDto {
    fn from(pb: common_pb::PublicTag) -> Self {
        Self {
            tag_id: pb.tag_id,
            facet: pb.facet,
            label: pb.label,
            slug: pb.slug,
        }
    }
}

impl From<common_pb::AuthorProjection> for AuthorProjection {
    /// An unknown attribution kind renders like JSON's `#[serde(other)]`, never as a person.
    fn from(pb: common_pb::AuthorProjection) -> Self {
        use common_pb::author_projection::Kind;
        match pb.kind {
            Some(Kind::Linked(author)) => Self::Linked(Box::new(author.into())),
            Some(Kind::Deleted(label)) => Self::Deleted { label: label.label },
            Some(Kind::Unavailable(label)) => Self::Unavailable {
                label: label.label,
                account_kind: AccountKind::from_wire(label.account_kind.as_deref()),
            },
            None => Self::Unsupported,
        }
    }
}

impl From<common_pb::FollowObserved> for FollowObserved {
    fn from(pb: common_pb::FollowObserved) -> Self {
        Self {
            target_handle: pb.target_handle,
            following: pb.following,
            mutual: pb.mutual,
            pair_version: pb.pair_version,
            accepted_order: pb.accepted_order,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Profile.

impl TryFrom<profile_pb::ProfilePolicies> for Policies {
    type Error = Refusal;
    fn try_from(pb: profile_pb::ProfilePolicies) -> Result<Self, Refusal> {
        Ok(Self {
            pen_name: visibility(pb.pen_name)?,
            avatar: visibility(pb.avatar)?,
            bio: visibility(pb.bio)?,
            date_of_birth: visibility(pb.date_of_birth)?,
            followers_list: visibility(pb.followers_list)?,
            followers_count: visibility(pb.followers_count)?,
            following_list: pb
                .following_list
                .map_or(Ok(Visibility::Owner), visibility)?,
            following_count: pb
                .following_count
                .map_or(Ok(Visibility::Owner), visibility)?,
        })
    }
}

impl From<&Policies> for profile_pb::ProfilePolicies {
    fn from(policies: &Policies) -> Self {
        Self {
            pen_name: visibility_pb(policies.pen_name),
            avatar: visibility_pb(policies.avatar),
            bio: visibility_pb(policies.bio),
            date_of_birth: visibility_pb(policies.date_of_birth),
            followers_list: visibility_pb(policies.followers_list),
            followers_count: visibility_pb(policies.followers_count),
            following_list: Some(visibility_pb(policies.following_list)),
            following_count: Some(visibility_pb(policies.following_count)),
        }
    }
}

impl TryFrom<profile_pb::AvatarChoice> for AvatarChoice {
    type Error = Refusal;
    fn try_from(pb: profile_pb::AvatarChoice) -> Result<Self, Refusal> {
        Ok(Self {
            image: pb.image.ok_or("missing avatar image")?.into(),
            name: pb.name,
            accessible_name: pb.accessible_name,
            collection: pb.collection,
            retired: pb.retired,
        })
    }
}

impl TryFrom<profile_pb::AvatarPicker> for AvatarPicker {
    type Error = Refusal;
    fn try_from(pb: profile_pb::AvatarPicker) -> Result<Self, Refusal> {
        Ok(Self {
            current: pb.current.map(TryInto::try_into).transpose()?,
            has_selection: pb.has_selection,
            legacy_notice: pb.legacy_notice,
        })
    }
}

impl TryFrom<profile_pb::OwnProfile> for OwnProfile {
    type Error = Refusal;
    fn try_from(pb: profile_pb::OwnProfile) -> Result<Self, Refusal> {
        Ok(Self {
            is_moderator: pb.is_moderator,
            principal_id: pb.principal_id,
            pen_name: pb.pen_name,
            handle: pb.handle,
            handle_setup_complete: pb.handle_setup_complete,
            remaining_handle_changes: i16::try_from(pb.remaining_handle_changes)
                .map_err(|_| "remaining_handle_changes out of range")?,
            profile_version: pb.profile_version,
            bio: pb.bio,
            policies: pb.policies.ok_or("missing policies")?.try_into()?,
            avatar_picker: pb.avatar_picker.map(TryInto::try_into).transpose()?,
        })
    }
}

impl WireDecode for OwnProfile {
    type Proto = profile_pb::OwnProfile;
}

impl WireEncode for SaveProfile {
    type Proto = profile_pb::SaveProfileRequest;
    fn to_proto(&self) -> Self::Proto {
        use profile_pb::save_profile_request::BioChange;
        profile_pb::SaveProfileRequest {
            principal_id: Some(self.principal_id.clone()),
            expected_version: Some(self.expected_version),
            pen_name: Some(self.pen_name.clone()),
            bio_change: Some(match &self.bio {
                Some(text) => BioChange::BioText(text.clone()),
                None => BioChange::BioClear(true),
            }),
            following_visibility: self.following_visibility.map(visibility_pb),
            confirmed_public_field: self.confirmed_public_field.clone(),
            policies: Some((&self.policies).into()),
        }
    }
}

/// `GET /me/profile/avatar/catalogue`: a JSON array, a repeated field in Protobuf.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct AvatarCatalogue(pub Vec<AvatarChoice>);

impl TryFrom<profile_pb::AvatarCatalogue> for AvatarCatalogue {
    type Error = Refusal;
    fn try_from(pb: profile_pb::AvatarCatalogue) -> Result<Self, Refusal> {
        pb.choices
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

impl WireDecode for AvatarCatalogue {
    type Proto = profile_pb::AvatarCatalogue;
}

#[cfg(any(test, feature = "browser"))]
mod avatar {
    use super::*;
    use crate::contract::profile::{AvatarReceipt, SaveAvatar};

    impl TryFrom<profile_pb::AvatarReceipt> for AvatarReceipt {
        type Error = Refusal;
        fn try_from(pb: profile_pb::AvatarReceipt) -> Result<Self, Refusal> {
            Ok(Self {
                command_id: pb.command_id,
                accepted_version: pb.accepted_version,
                profile: pb.profile.ok_or("missing receipt profile")?.try_into()?,
            })
        }
    }

    impl WireDecode for AvatarReceipt {
        type Proto = profile_pb::AvatarReceipt;
    }

    impl WireEncode for SaveAvatar {
        type Proto = profile_pb::SaveAvatarRequest;
        fn to_proto(&self) -> Self::Proto {
            use profile_pb::save_avatar_request::AvatarChange;
            profile_pb::SaveAvatarRequest {
                principal_id: Some(self.principal_id.clone()),
                expected_version: Some(self.expected_version),
                command_id: Some(self.command_id.clone()),
                avatar_change: Some(match &self.avatar_id {
                    Some(id) => AvatarChange::AvatarId(id.clone()),
                    None => AvatarChange::AvatarClear(true),
                }),
            }
        }
    }
}

#[cfg(any(test, feature = "browser"))]
mod handle {
    use super::*;
    use crate::contract::profile::{HandleCommand, HandleIntent, HandleReceipt, OwnHandle};

    fn changes(raw: i32) -> Result<i16, Refusal> {
        i16::try_from(raw).map_err(|_| "remaining_changes out of range")
    }

    impl TryFrom<profile_pb::OwnHandle> for OwnHandle {
        type Error = Refusal;
        fn try_from(pb: profile_pb::OwnHandle) -> Result<Self, Refusal> {
            Ok(Self {
                principal_id: pb.principal_id,
                handle: pb.handle,
                setup_complete: pb.setup_complete,
                remaining_changes: changes(pb.remaining_changes)?,
                version: pb.version,
                aliases: pb.aliases,
            })
        }
    }

    impl WireDecode for OwnHandle {
        type Proto = profile_pb::OwnHandle;
    }

    impl TryFrom<profile_pb::HandleReceipt> for HandleReceipt {
        type Error = Refusal;
        fn try_from(pb: profile_pb::HandleReceipt) -> Result<Self, Refusal> {
            changes(pb.remaining_changes)?;
            Ok(Self {
                command_id: pb.command_id,
                accepted_version: pb.accepted_version,
                handle: pb.handle,
            })
        }
    }

    impl WireDecode for HandleReceipt {
        type Proto = profile_pb::HandleReceipt;
    }

    impl WireEncode for HandleCommand {
        type Proto = profile_pb::HandleCommand;
        fn to_proto(&self) -> Self::Proto {
            let intent = match self.intent {
                HandleIntent::Setup => profile_pb::HandleIntent::Setup,
                HandleIntent::Rename => profile_pb::HandleIntent::Rename,
            };
            profile_pb::HandleCommand {
                principal_id: Some(self.principal_id.clone()),
                command_id: Some(self.command_id.clone()),
                expected_version: Some(self.expected_version),
                intent: intent as i32,
                handle: Some(self.handle.clone()),
            }
        }
    }
}

impl From<profile_pb::ProfileWork> for ProfileWork {
    fn from(pb: profile_pb::ProfileWork) -> Self {
        Self {
            work_id: pb.work_id,
            title: pb.title,
            excerpt: pb.excerpt,
            first_published_at: pb.first_published_at_rfc3339,
            tags: pb.tags.into_iter().map(Into::into).collect(),
            stats: pb.stats.map(Into::into),
        }
    }
}

impl TryFrom<profile_pb::ProfileWorks> for ProfileWorks {
    type Error = Refusal;
    fn try_from(pb: profile_pb::ProfileWorks) -> Result<Self, Refusal> {
        use profile_pb::profile_works::State;
        Ok(match pb.state.ok_or("missing profile works state")? {
            State::Page(page) => Self::Page {
                works: page.works.into_iter().map(Into::into).collect(),
                next_cursor: page.next_cursor,
            },
            State::Restart(_) => Self::Restart,
        })
    }
}

impl TryFrom<profile_pb::AuthorResolution> for AuthorResolution {
    type Error = Refusal;
    fn try_from(pb: profile_pb::AuthorResolution) -> Result<Self, Refusal> {
        use profile_pb::author_resolution::State;
        Ok(match pb.state.ok_or("missing author resolution state")? {
            State::Current(profile) => Self::Current {
                is_moderator: profile.is_moderator,
                author: Box::new(profile.author.ok_or("missing profile author")?.into()),
                has_public_works: profile.has_public_works,
                bio: profile.bio,
                publications: profile.publications.map(TryInto::try_into).transpose()?,
                relationships: Box::new(profile.relationships.map(Into::into).unwrap_or_default()),
            },
            State::Alias(alias) => Self::Alias { href: alias.href },
            State::Gone(_) => Self::Gone,
            State::Missing(_) => Self::Missing,
        })
    }
}

impl WireDecode for AuthorResolution {
    type Proto = profile_pb::AuthorResolution;
}

// ---------------------------------------------------------------------------------------------
// Follow.

impl WireDecode for PublicRelationshipList {
    type Proto = follow_pb::PublicRelationshipListResponse;
}

impl WireDecode for SetFollowResponse {
    type Proto = follow_pb::SetFollowResponse;
}

impl WireEncode for SetFollowRequest {
    type Proto = follow_pb::SetFollowRequest;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl TryFrom<follow_pb::ViewerRelationshipResponse> for ViewerRelationship {
    type Error = Refusal;
    fn try_from(pb: follow_pb::ViewerRelationshipResponse) -> Result<Self, Refusal> {
        use follow_pb::viewer_relationship_response::Kind;
        Ok(match pb.kind.ok_or("missing viewer relationship kind")? {
            Kind::SelfProfile(own) => {
                let summary = own
                    .own_relationships
                    .ok_or("missing own relationship summary")?;
                Self::SelfProfile {
                    target_handle: own.target_handle,
                    can_follow: own.can_follow,
                    own_relationships: OwnRelationshipsSummary {
                        followers_count: summary.followers_count,
                        following_count: summary.following_count,
                        following_visibility: visibility(summary.following_visibility).ok(),
                        followers_href: summary.followers_href,
                        following_href: summary.following_href,
                    },
                }
            }
            Kind::Other(other) => Self::Other {
                target_handle: other.target_handle,
                can_follow: other.can_follow,
                following: other.following,
                mutual: other.mutual,
                pair_version: other.pair_version,
                accepted_order: other.accepted_order,
            },
        })
    }
}

impl WireDecode for ViewerRelationship {
    type Proto = follow_pb::ViewerRelationshipResponse;
}

impl TryFrom<follow_pb::FollowReceipt> for FollowReceipt {
    type Error = Refusal;
    fn try_from(pb: follow_pb::FollowReceipt) -> Result<Self, Refusal> {
        Ok(Self {
            command_id: pb.command_id,
            target_handle: pb.target_handle,
            expected_order: pb.expected_order,
            desired_following: pb.desired_following,
            committed: pb.committed.ok_or("missing committed token")?.into(),
            observed: pb.observed.ok_or("missing observed state")?.into(),
        })
    }
}

impl WireDecode for FollowReceipt {
    type Proto = follow_pb::FollowReceipt;
}

impl From<follow_pb::MembershipBatch> for MembershipBatch {
    fn from(pb: follow_pb::MembershipBatch) -> Self {
        Self {
            items: pb
                .items
                .into_iter()
                .map(|item| MembershipItem {
                    handle: item.handle,
                    following: item.following,
                    mutual: item.mutual,
                    pair_version: item.pair_version,
                    accepted_order: item.accepted_order,
                })
                .collect(),
        }
    }
}

impl WireDecode for MembershipBatch {
    type Proto = follow_pb::MembershipBatch;
}

impl TryFrom<follow_pb::OwnRelationshipListResponse> for OwnRelationshipList {
    type Error = Refusal;
    fn try_from(pb: follow_pb::OwnRelationshipListResponse) -> Result<Self, Refusal> {
        use follow_pb::own_relationship_list_response::State;
        Ok(
            match pb.state.ok_or("missing own relationship list state")? {
                State::Page(page) => Self::Page {
                    author: page.author.ok_or("missing page author")?.into(),
                    direction: FollowDirection::try_from(page.direction)?,
                    count: page.count,
                    people: page
                        .people
                        .into_iter()
                        .map(|person| {
                            Ok(OwnRelationshipPerson {
                                author: person.author.ok_or("missing person")?.into(),
                                mutual: person.mutual,
                            })
                        })
                        .collect::<Result<_, Refusal>>()?,
                    next_cursor: page.next_cursor,
                },
                State::Restart(restart) => Self::Restart {
                    author: restart.author.ok_or("missing restart author")?.into(),
                    direction: FollowDirection::try_from(restart.direction)?,
                },
            },
        )
    }
}

impl WireDecode for OwnRelationshipList {
    type Proto = follow_pb::OwnRelationshipListResponse;
}
