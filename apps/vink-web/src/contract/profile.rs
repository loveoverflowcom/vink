use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AvatarRef {
    pub id: String,
    pub url_128: String,
    pub url_256: String,
}

impl AvatarRef {
    pub(crate) fn image(&self, large: bool) -> vink_ui::ImageState {
        let (url, size) = if large {
            (&self.url_256, 256)
        } else {
            (&self.url_128, 128)
        };
        let Some((hash, file)) = url
            .strip_prefix("/_h/")
            .and_then(|path| path.split_once("/avatars/"))
        else {
            return vink_ui::ImageState::Failed;
        };
        let valid_id = self.id.len() <= 64
            && self.id.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            });
        if valid_id
            && hash.len() == 64
            && hash
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            && file == format!("{}-{size}.webp", self.id)
        {
            vink_ui::ImageState::ready(url)
        } else {
            vink_ui::ImageState::Failed
        }
    }
}

/// The preset standing for Vink's moderation bot on a work decision (#1372): Robot Mắt Kính. The
/// API names no avatar for a bot, and the files are content-addressed, so the build pins them.
const VINK_BOT_PRESET: &str = "robot-mat-kinh";
const VINK_BOT_128: &str = "401d3c6f03b99e421765b5361338c0292329b18f8646778346cd17c7959d8f28";
const VINK_BOT_256: &str = "9d47ffbb2dc67a6b4f027a16ca65a71d39d9c5e5b9cbfeded27022b1280a8424";

/// The bot's picture. A missing file falls back to the initials, like any avatar.
pub(crate) fn vink_bot_avatar() -> AvatarRef {
    let url = |digest: &str, size: &str| {
        [
            "/_h/",
            digest,
            "/avatars/",
            VINK_BOT_PRESET,
            "-",
            size,
            ".webp",
        ]
        .concat()
    };
    AvatarRef {
        id: VINK_BOT_PRESET.into(),
        url_128: url(VINK_BOT_128, "128"),
        url_256: url(VINK_BOT_256, "256"),
    }
}

#[cfg(test)]
#[test]
fn the_bot_picture_is_the_catalogue_file() {
    let catalogue: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../infra/cloudflare/production/avatar-catalogue/catalogue-r2.json"
    ))
    .unwrap();
    let preset = catalogue["avatars"]
        .as_array()
        .unwrap()
        .iter()
        .find(|preset| preset["id"] == VINK_BOT_PRESET)
        .unwrap();
    let digest = |width: u64| {
        preset["variants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|variant| variant["width"] == width)
            .unwrap()["sha256"]
            .clone()
    };
    assert_eq!(digest(128), VINK_BOT_128);
    assert_eq!(digest(256), VINK_BOT_256);
    for large in [false, true] {
        assert_ne!(vink_bot_avatar().image(large), vink_ui::ImageState::Failed);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarChoice {
    #[serde(flatten)]
    pub image: AvatarRef,
    pub name: String,
    pub accessible_name: String,
    pub collection: String,
    pub retired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarPicker {
    pub current: Option<AvatarChoice>,
    pub has_selection: bool,
    pub legacy_notice: bool,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Clone, Serialize)]
pub(crate) struct SaveAvatar {
    pub principal_id: String,
    pub expected_version: i64,
    pub command_id: String,
    pub avatar_id: Option<String>,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct AvatarReceipt {
    pub command_id: String,
    pub accepted_version: i64,
    pub profile: OwnProfile,
}

#[cfg(any(test, feature = "browser"))]
impl AvatarReceipt {
    pub(crate) fn confirms(&self, sent: &SaveAvatar) -> bool {
        self.command_id == sent.command_id
            && self.profile.principal_id == sent.principal_id
            && sent.expected_version.checked_add(1) == Some(self.accepted_version)
            && self.profile.profile_version >= self.accepted_version
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Everyone,
    #[serde(rename = "self")]
    Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policies {
    pub pen_name: Visibility,
    pub avatar: Visibility,
    pub bio: Visibility,
    pub date_of_birth: Visibility,
    pub followers_list: Visibility,
    pub followers_count: Visibility,
    pub following_list: Visibility,
    pub following_count: Visibility,
}

impl Policies {
    pub fn following_visibility(self) -> Visibility {
        if self.following_list == Visibility::Everyone
            && self.following_count == Visibility::Everyone
        {
            Visibility::Everyone
        } else {
            Visibility::Owner
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnProfile {
    #[serde(default)]
    pub is_moderator: bool,
    pub principal_id: String,
    pub pen_name: String,
    pub handle: String,
    pub handle_setup_complete: bool,
    pub remaining_handle_changes: i16,
    pub profile_version: i64,
    pub bio: Option<String>,
    pub policies: Policies,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_picker: Option<AvatarPicker>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveProfile {
    pub principal_id: String,
    pub expected_version: i64,
    pub pen_name: String,
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub following_visibility: Option<Visibility>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmed_public_field: Option<String>,
    pub policies: Policies,
}

impl SaveProfile {
    /// Check the write response. A GET with this shape cannot prove this request committed.
    pub fn matches_successor(&self, stored: &OwnProfile) -> bool {
        self.principal_id == stored.principal_id
            && self.expected_version.checked_add(1) == Some(stored.profile_version)
            && self.pen_name == stored.pen_name
            && self.bio == stored.bio
            && self.policies == stored.policies
    }
}

/// Private Handle projection. Its version and quota belong to a different command from SaveProfile.
#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
pub(crate) struct OwnHandle {
    pub principal_id: String,
    pub handle: String,
    pub setup_complete: bool,
    pub remaining_changes: i16,
    pub version: i64,
    pub aliases: Vec<String>,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HandleIntent {
    Setup,
    Rename,
}

/// This wire shape also reads commands left in sessionStorage by the former Handle page.
#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct HandleCommand {
    pub principal_id: String,
    pub command_id: String,
    pub expected_version: i64,
    pub intent: HandleIntent,
    pub handle: String,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Deserialize)]
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
pub(crate) struct HandleReceipt {
    pub command_id: String,
    pub accepted_version: i64,
    pub handle: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleRefusal {
    Taken,
    OwnAlias,
    Exhausted,
    KeyReused,
}
