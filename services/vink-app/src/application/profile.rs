//! Own profile commands and actor-free projections belong to Profile.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

use super::PublicWorkSummary;
use super::catalog::PublicTag;
use super::ports::StoreError;
use crate::domain::{
    avatar,
    principal::PrincipalKind,
    profile::{ProfilePolicies, Visibility},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeratorCapabilities {
    pub works: bool,
    pub comments: bool,
}

pub struct BotSubmissionCounts {
    pub new_works_remaining_today: u32,
    pub pending_reviews: u32,
    pub max_pending_reviews: u32,
}

pub struct AccountIdentity {
    /// Present only for bots. A failed count fails the whole read.
    pub bot_submissions: Option<BotSubmissionCounts>,
    pub display_name: String,
    pub avatar: Option<AvatarRef>,
    pub moderation: Option<ModeratorCapabilities>,
}

#[derive(Debug, Serialize)]
pub struct OwnProfile {
    pub is_moderator: bool,
    pub principal_id: Uuid,
    pub pen_name: String,
    pub handle: String,
    pub handle_setup_complete: bool,
    pub remaining_handle_changes: i16,
    pub profile_version: i64,
    pub bio: Option<String>,
    pub policies: ProfilePolicies,
    pub avatar_picker: AvatarPicker,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarRef {
    pub id: String,
    pub url_128: String,
    pub url_256: String,
}

impl AvatarRef {
    pub(crate) fn resolve(id: Option<&str>) -> Option<Self> {
        Self::from_preset(avatar::find(id?)?)
    }

    fn from_preset(preset: &avatar::Preset) -> Option<Self> {
        Some(Self {
            id: preset.id.clone(),
            url_128: preset.url(128)?,
            url_256: preset.url(256)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AvatarChoice {
    #[serde(flatten)]
    pub image: AvatarRef,
    pub name: String,
    pub accessible_name: String,
    pub collection: String,
    pub retired: bool,
}

impl AvatarChoice {
    pub(crate) fn resolve(id: Option<&str>) -> Option<Self> {
        Self::from_preset(avatar::find(id?)?)
    }

    fn from_preset(preset: &avatar::Preset) -> Option<Self> {
        Some(Self {
            image: AvatarRef::from_preset(preset)?,
            name: preset.name.clone(),
            accessible_name: preset.accessible_name.clone(),
            collection: preset.collection.clone(),
            retired: preset.retired,
        })
    }
}

pub fn avatar_choices() -> Vec<AvatarChoice> {
    avatar::catalogue()
        .iter()
        .filter(|preset| preset.selectable)
        .filter_map(AvatarChoice::from_preset)
        .collect()
}

#[derive(Debug, Default, Serialize)]
pub struct AvatarPicker {
    pub current: Option<AvatarChoice>,
    pub has_selection: bool,
    pub legacy_notice: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveAvatar {
    pub principal_id: Uuid,
    pub expected_version: i64,
    pub command_id: Uuid,
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar_id: Option<String>,
}

impl SaveAvatar {
    pub fn validate(&self, actor: Uuid) -> Result<[u8; 32], ProfileError> {
        if self.principal_id != actor {
            return Err(ProfileError::WrongOwner);
        }
        if self.command_id.is_nil() {
            return Err(ProfileError::Invalid("command_id"));
        }
        if self.expected_version < 0 {
            return Err(ProfileError::Invalid("expected_version"));
        }
        if self
            .avatar_id
            .as_deref()
            .is_some_and(|id| !avatar::valid_id(id))
        {
            return Err(ProfileError::Invalid("avatar_id"));
        }
        let mut hash = Sha256::new();
        hash.update(b"vink-profile-avatar-command-v1");
        hash.update(self.command_id.as_bytes());
        hash.update(self.expected_version.to_be_bytes());
        if let Some(id) = &self.avatar_id {
            hash.update(id.as_bytes());
        }
        Ok(hash.finalize().into())
    }

    pub fn require_selectable(&self) -> Result<(), ProfileError> {
        if let Some(id) = &self.avatar_id
            && !avatar::find(id).is_some_and(|preset| preset.selectable)
        {
            return Err(ProfileError::Invalid("avatar_id"));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct AvatarReceipt {
    pub command_id: Uuid,
    pub accepted_version: i64,
    pub profile: OwnProfile,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveProfile {
    /// The principal of the originating form. The authenticated actor supplies authority.
    pub principal_id: Uuid,
    pub expected_version: i64,
    pub pen_name: String,
    /// Required key: `null` clears the Bio, an omitted key is invalid input rather than a
    /// silent deletion.
    #[serde(deserialize_with = "Option::deserialize")]
    pub bio: Option<String>,
    /// Required when changing the effective pair. Only opening it needs a dialog.
    #[serde(default)]
    pub following_visibility: Option<Visibility>,
    #[serde(default)]
    pub confirmed_public_field: Option<String>,
    pub policies: ProfilePolicies,
}

/// One currently public work on an author's own profile (#587). The page names its author, so
/// no byline is repeated; no counter or private view count is projected. Optional facts are
/// omitted when the publication cannot establish them: a title-only reader keeps working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileWork {
    pub work_id: Uuid,
    pub title: String,
    /// Projected from the published revision only, as on a discovery card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Present only for an exact first-publication fact (never a legacy pointer time).
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub first_published_at: Option<OffsetDateTime>,
    /// Active public tags of the bound metadata snapshot: form first, then themes.
    pub tags: Vec<PublicTag>,
    /// The same public numbers as the discovery card (DISC-CARD-01); absent when unavailable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<super::PublicWorkStats>,
}

impl From<PublicWorkSummary> for ProfileWork {
    /// Drops the author attribution and the pointer time: neither is part of the profile item.
    fn from(work: PublicWorkSummary) -> Self {
        Self {
            work_id: work.work_id.as_uuid(),
            title: work.title.as_str().to_owned(),
            excerpt: work.excerpt,
            first_published_at: work.first_published_at,
            tags: work.tags.iter().map(PublicTag::from).collect(),
            stats: work.stats,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProfileWorks {
    Page {
        works: Vec<ProfileWork>,
        #[serde(skip_serializing_if = "Option::is_none")]
        next_cursor: Option<String>,
    },
    Restart,
}

#[derive(Debug)]
pub enum ProfileError {
    Store(StoreError),
    Missing,
    WrongOwner,
    Invalid(&'static str),
    DisclosurePending,
    Stale(i64),
    KeyReused,
}

impl From<StoreError> for ProfileError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

pub const DELETED_AUTHOR_LABEL: &str = "Tài khoản đã xóa";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorAttribution {
    Linked(super::handle::AuthorRef),
    Deleted,
    Unavailable {
        label: String,
        account_kind: Option<PrincipalKind>,
    },
}

impl AuthorAttribution {
    pub fn project(name: String, handle: Option<String>, retired: bool) -> Self {
        Self::project_with_avatar_and_kind(name, handle, retired, None, None)
    }

    pub(crate) fn project_with_avatar(
        name: String,
        handle: Option<String>,
        retired: bool,
        avatar_id: Option<&str>,
    ) -> Self {
        Self::project_with_avatar_and_kind(name, handle, retired, avatar_id, None)
    }

    pub(crate) fn project_with_avatar_and_kind(
        name: String,
        handle: Option<String>,
        retired: bool,
        avatar_id: Option<&str>,
        account_kind: Option<PrincipalKind>,
    ) -> Self {
        if retired {
            return Self::Deleted;
        }
        match handle {
            Some(handle) => Self::Linked(
                super::handle::AuthorRef::new(name, handle)
                    .with_avatar(avatar_id)
                    .with_account_kind(account_kind),
            ),
            None => Self::Unavailable {
                label: name,
                account_kind: account_kind.filter(|kind| *kind == PrincipalKind::Bot),
            },
        }
    }

    pub fn with_moderator_badge(mut self, is_moderator: bool) -> Self {
        if let Self::Linked(author) = &mut self {
            author.is_moderator = is_moderator.then_some(true);
        }
        self
    }

    pub fn account_kind(&self) -> Option<PrincipalKind> {
        match self {
            Self::Linked(author) => author.account_kind,
            Self::Deleted => None,
            Self::Unavailable { account_kind, .. } => *account_kind,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Linked(author) => &author.pen_name,
            Self::Deleted => DELETED_AUTHOR_LABEL,
            Self::Unavailable { label, .. } => label,
        }
    }
}

impl From<String> for AuthorAttribution {
    fn from(label: String) -> Self {
        Self::Unavailable {
            label,
            account_kind: None,
        }
    }
}

impl From<&str> for AuthorAttribution {
    fn from(label: &str) -> Self {
        Self::Unavailable {
            label: label.to_owned(),
            account_kind: None,
        }
    }
}
