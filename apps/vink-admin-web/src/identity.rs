//! Who someone is, the same way everywhere (#1353): avatar, display name and `@địa chỉ`. The
//! avatar comes from Vink's own catalogue, packaged with this app; anything else is not loaded.

use leptos::prelude::*;
use vink_ui::{Avatar, AvatarKind, AvatarSize, Icon, IconName, ImageState};

use crate::api::{self, AvatarRef};
use crate::session::{AdminSession, Gate};

pub fn avatar_image(avatar: Option<&AvatarRef>) -> ImageState {
    match avatar.map(AvatarRef::catalogue_path) {
        None => ImageState::Absent,
        Some(Some(path)) => ImageState::ready(path),
        Some(None) => ImageState::Failed,
    }
}

/// The account is a bot (D1 of `bot-label-design.md`): static text right after the name, with a
/// decorative robot. Rendered only for a declared bot; `profile` is the size beside an H1.
#[component]
pub fn BotLabel(#[prop(optional)] profile: bool) -> impl IntoView {
    view! {
        <span class="vk-admin-bot-label" data-profile=profile.then_some("true") id=profile.then_some("profile-bot-label")>
            <Icon name=IconName::SmartToy />
            <span>"Bot"</span>
        </span>
    }
}

/// The signed-in Admin as the member directory knows them. The session names the account; the
/// avatar and address need this one extra read, shared by every place that shows them.
#[derive(Clone, Copy)]
pub struct OwnProfile {
    session: AdminSession,
    member: RwSignal<Option<api::Member>>,
    reading: StoredValue<bool>,
}

impl OwnProfile {
    pub fn provide() -> Self {
        let own = Self {
            session: AdminSession::get(),
            member: RwSignal::new(None),
            reading: StoredValue::new(false),
        };
        provide_context(own);
        own
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    fn ensure(self) {
        if self.reading.get_value() || self.member.with_untracked(Option::is_some) {
            return;
        }
        let Some(principal) = self.session.principal() else {
            return;
        };
        self.reading.set_value(true);
        leptos::task::spawn_local(async move {
            let reply = api::find_member_by_id(&principal).await;
            if self.member.is_disposed() {
                return;
            }
            self.reading.set_value(false);
            // Without an answer the name and initials stay; no address is invented.
            if self.session.principal().as_deref() == Some(principal.as_str())
                && let Ok(Some(member)) = reply
                && member.principal_id == principal
            {
                self.member.set(Some(member));
            }
        });
    }
}

/// A password-manager hint only: no name, no serialization and no private email read.
#[component]
pub fn PasswordHint() -> impl IntoView {
    let own = OwnProfile::get();
    let handle = move || {
        own.member
            .with(|m| m.as_ref()?.handle.as_ref().map(|h| format!("@{h}")))
            .unwrap_or_default()
    };
    view! { <vink_ui::HiddenField autocomplete="username" value=Signal::derive(handle) /> }
}

/// The signed-in Admin: avatar, name and, once read, `@địa chỉ`.
#[component]
pub fn OwnIdentity(name_id: &'static str) -> impl IntoView {
    let session = AdminSession::get();
    let own = OwnProfile::get();
    own.ensure();
    let image = Signal::derive(move || {
        own.member
            .with(|m| avatar_image(m.as_ref().and_then(|m| m.avatar.as_ref())))
    });
    let staff = Memo::new(move |_| {
        session.gate.with(|gate| match gate {
            Gate::Active { staff, .. } => Some(staff.clone()),
            _ => None,
        })
    });
    move || {
        staff.get().map(|staff| view! {
            <div class="vk-admin-person">
                <Avatar
                    name=staff.display_name.clone()
                    identity_key=staff.principal_id
                    image=image
                    size=AvatarSize::Medium
                    kind=AvatarKind::Account
                    decorative=true
                />
                <span class="vk-admin-person__text">
                    <span class="vk-admin-person__name" id=name_id>{staff.display_name}</span>
                    {move || own.member.with(|m| m.as_ref()?.handle.clone()).map(|handle| view! {
                        <span class="vk-admin-person__handle">{format!("@{handle}")}</span>
                    })}
                </span>
            </div>
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_catalogue_avatar_is_loaded() {
        let avatar = |url: &str| AvatarRef {
            url_128: url.into(),
            url_256: url.into(),
        };
        assert_eq!(avatar_image(None), ImageState::Absent);
        assert_eq!(
            avatar_image(Some(&avatar("/_h/0a/avatars/mau-128.webp"))),
            ImageState::ready("/_h/0a/avatars/mau-128.webp")
        );
        for foreign in [
            "https://example.com/a.webp",
            "/api/v1/anh",
            "/_h/0a/../../api/avatars/a.webp",
            "",
        ] {
            assert_eq!(avatar_image(Some(&avatar(foreign))), ImageState::Failed);
        }
    }
}
