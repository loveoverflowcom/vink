//! Who someone is, the same way everywhere (#1353): avatar, display name and `@địa chỉ`. The
//! avatar comes from Vink's own catalogue, packaged with this app; anything else is not loaded.

use leptos::prelude::*;
use vink_ui::{Avatar, AvatarKind, AvatarSize, Icon, IconName, ImageState};

use crate::api::{self, AvatarRef, MemberEmailStatus};
use crate::session::{AdminSession, Gate};

/// Unified short identifier across Vink Admin (#1445): takes the trailing random characters
/// of a UUID so two UUIDv7 records created in the same millisecond stay distinguishable.
pub fn short_id(raw: &str) -> String {
    let count = raw.chars().count();
    if count <= 8 {
        return raw.to_owned();
    }
    let tail: String = raw.chars().skip(count - 8).collect();
    format!("…{tail}")
}

/// Distinct verified-email display states for Staff Admin (#1445). Never substitutes a UUID.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EmailDisplay<'a> {
    Verified(&'a str),
    NoEmail,
    Deleted,
    Unavailable,
}

impl std::fmt::Debug for EmailDisplay<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.state_attr())
    }
}

impl<'a> EmailDisplay<'a> {
    pub fn state_attr(self) -> &'static str {
        match self {
            Self::Verified(_) => "verified",
            Self::NoEmail => "absent",
            Self::Deleted => "deleted",
            Self::Unavailable => "unavailable",
        }
    }

    pub fn text(self) -> &'a str {
        match self {
            Self::Verified(addr) => addr,
            Self::NoEmail => "Chưa có email",
            Self::Deleted => "Đã xóa (không còn email)",
            Self::Unavailable => "Chưa đọc được email",
        }
    }

    pub fn verified(self) -> Option<&'a str> {
        match self {
            Self::Verified(addr) => Some(addr),
            _ => None,
        }
    }
}

pub fn email_display<'a>(
    standing: &str,
    status: Option<MemberEmailStatus>,
    email: Option<&'a str>,
) -> EmailDisplay<'a> {
    if standing == "deleted" || status == Some(MemberEmailStatus::Deleted) {
        return EmailDisplay::Deleted;
    }
    match status {
        Some(MemberEmailStatus::Verified) => match email.map(str::trim).filter(|s| !s.is_empty()) {
            Some(addr) => EmailDisplay::Verified(addr),
            None => EmailDisplay::Unavailable,
        },
        Some(MemberEmailStatus::Absent) => EmailDisplay::NoEmail,
        Some(MemberEmailStatus::Unavailable | MemberEmailStatus::Unknown) | None => {
            EmailDisplay::Unavailable
        }
        Some(MemberEmailStatus::Deleted) => EmailDisplay::Deleted,
    }
}

const fn copy_status(ok: bool) -> &'static str {
    if ok {
        "Đã sao chép"
    } else {
        "Không thể tự động sao chép"
    }
}

/// Writes `value` to the clipboard and reports whether the browser accepted it.
fn copy_action(value: String, done: impl Fn(bool) + Copy + Send + Sync + 'static) -> Callback<()> {
    Callback::new(move |()| {
        #[cfg(target_arch = "wasm32")]
        {
            let promise = web_sys::window()
                .map(|window| window.navigator().clipboard())
                .filter(|clipboard| !clipboard.is_undefined() && !clipboard.is_null())
                .map(|clipboard| clipboard.write_text(&value));
            leptos::task::spawn_local(async move {
                done(match promise {
                    Some(promise) => wasm_bindgen_futures::JsFuture::from(promise).await.is_ok(),
                    None => false,
                });
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = &value;
            done(true);
        }
    })
}

/// One-click copy button with polite status feedback that never steals focus.
#[component]
pub fn CopyButton(
    #[prop(optional, into)] id: Option<String>,
    value: String,
    #[prop(into)] label: String,
    #[prop(into)] accessible_label: String,
) -> impl IntoView {
    let status = RwSignal::new(None::<&'static str>);
    let on_press = copy_action(value, move |ok| {
        let _ = status.try_set(Some(copy_status(ok)));
    });
    view! {
        <span class="vk-admin-copy">
            <span class="vk-admin-copy-btn">
                {match id {
                    Some(id) => view! {
                        <vink_ui::Button
                            id=id
                            variant=vink_ui::ButtonVariant::Text
                            leading=IconName::ContentCopy
                            accessible_label=Signal::stored(accessible_label)
                            on_press
                        >{label}</vink_ui::Button>
                    }.into_any(),
                    None => view! {
                        <vink_ui::Button
                            variant=vink_ui::ButtonVariant::Text
                            leading=IconName::ContentCopy
                            accessible_label=Signal::stored(accessible_label)
                            on_press
                        >{label}</vink_ui::Button>
                    }.into_any(),
                }}
            </span>
            <span class="vk-admin-copy-status" role="status" aria-live="polite">
                {move || status.get().unwrap_or_default()}
            </span>
        </span>
    }
}

/// A shortened identifier on one line with an icon-only copy button. The icon answers a successful
/// copy; only a failure needs words on screen.
#[component]
pub fn CopyableId(
    id: &'static str,
    /// The full identifier: it is copied, and shown through [`short_id`].
    value: String,
    /// What is copied, e.g. “mã bản công khai”.
    what: &'static str,
) -> impl IntoView {
    let short = short_id(&value);
    let status = RwSignal::new(None::<bool>);
    let copy = copy_action(value, move |ok| {
        let _ = status.try_set(Some(ok));
    });
    view! {
        <span class="vk-admin-code" id=id>{short}</span>
        <span class="vk-admin-copy-icon">
            <vink_ui::IconButton
                id=Signal::stored(format!("{id}-copy"))
                icon=Signal::derive(move || {
                    if status.get() == Some(true) { IconName::Check } else { IconName::ContentCopy }
                })
                label=Signal::stored(format!("Sao chép {what}"))
                on_press=copy
            />
        </span>
        <span
            class="vk-admin-copy-status"
            class:vk-ui-visually-hidden=move || status.get() != Some(false)
            role="status"
        >
            {move || status.get().map(copy_status)}
        </span>
    }
}

/// Collapsed reference-identifier block (“Thông tin đối chiếu”) keeping UUIDs off the main surface.
#[component]
pub fn ReferenceBlock(
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] list_id: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <details id=id class="vk-admin-ref">
            <summary class="vk-admin-ref__summary">
                <span>"Thông tin đối chiếu"</span>
                <Icon name=IconName::ExpandMore />
            </summary>
            <dl id=list_id class="vk-admin-facts vk-admin-ref__list">
                {children()}
            </dl>
        </details>
    }
}

/// One labeled identifier row with a full value and one-click copy button inside [`ReferenceBlock`].
#[component]
pub fn ReferenceRow(
    #[prop(into)] term: String,
    #[prop(optional, into)] value_id: Option<String>,
    #[prop(optional, into)] copy_id: Option<String>,
    value: String,
) -> impl IntoView {
    let copy_value = value.clone();
    let accessible = format!("Sao chép {term}");
    view! {
        <dt>{term}</dt>
        <dd class="vk-admin-ref__value">
            <span class="vk-admin-copy-row">
                <span id=value_id class="vk-admin-code">{value}</span>
                {match copy_id {
                    Some(copy_id) => view! {
                        <CopyButton id=copy_id value=copy_value label="Sao chép" accessible_label=accessible />
                    }.into_any(),
                    None => view! {
                        <CopyButton value=copy_value label="Sao chép" accessible_label=accessible />
                    }.into_any(),
                }}
            </span>
        </dd>
    }
}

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

// Keep only the public fields used in the shell, never the directory's private email.
struct OwnBadge {
    avatar: Option<AvatarRef>,
    handle: Option<String>,
}

/// The signed-in Admin as the member directory knows them. The session names the account; the
/// avatar and address need this one extra read, shared by every place that shows them.
#[derive(Clone, Copy)]
pub struct OwnProfile {
    session: AdminSession,
    member: RwSignal<Option<OwnBadge>>,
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
                self.member.set(Some(OwnBadge {
                    avatar: member.avatar,
                    handle: member.handle,
                }));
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

    #[test]
    fn same_millisecond_uuidv7s_have_distinct_short_ids() {
        let a = "0194b1a2-7c00-7abc-8def-11223344a001";
        let b = "0194b1a2-7c00-7abc-8def-11223344b002";
        assert_eq!(short_id(a), "…3344a001");
        assert_eq!(short_id(b), "…3344b002");
        assert_ne!(short_id(a), short_id(b));
        assert_eq!(short_id("12345678"), "12345678");
        assert_eq!(short_id("short"), "short");
    }

    #[test]
    fn email_display_debug_only_reports_the_status() {
        let state = EmailDisplay::Verified("member@example.test");
        assert_eq!(format!("{state:?}"), "verified");
        assert_eq!(format!("{state:#?}"), "verified");
    }

    #[test]
    fn email_display_keeps_missing_deleted_and_unavailable_distinct_without_uuid() {
        let uuid = "11111111-1111-4111-8111-111111111111";
        assert_eq!(
            email_display(
                "active",
                Some(MemberEmailStatus::Verified),
                Some("member@example.test")
            ),
            EmailDisplay::Verified("member@example.test")
        );
        assert_eq!(
            email_display("active", Some(MemberEmailStatus::Absent), None),
            EmailDisplay::NoEmail
        );
        assert_eq!(
            email_display("active", Some(MemberEmailStatus::Absent), None).text(),
            "Chưa có email"
        );
        assert_eq!(
            email_display(
                "deleted",
                Some(MemberEmailStatus::Verified),
                Some("old@example.test")
            ),
            EmailDisplay::Deleted
        );
        assert_eq!(
            email_display("active", Some(MemberEmailStatus::Deleted), None),
            EmailDisplay::Deleted
        );
        assert_eq!(
            email_display("active", Some(MemberEmailStatus::Unavailable), None),
            EmailDisplay::Unavailable
        );
        assert_eq!(
            email_display("active", Some(MemberEmailStatus::Verified), Some("   ")),
            EmailDisplay::Unavailable
        );
        assert_eq!(
            email_display("active", None, None),
            EmailDisplay::Unavailable
        );
        for state in [
            EmailDisplay::NoEmail,
            EmailDisplay::Deleted,
            EmailDisplay::Unavailable,
        ] {
            assert!(!state.text().contains(uuid));
        }
    }
}
