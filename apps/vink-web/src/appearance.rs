//! Device-local appearance preferences and the Web account badge projection.

use leptos::prelude::*;
use vink_ui::{Icon, IconName, Menu, MenuItem};

use crate::account::Session;

/// Stored and root (\`data-text\`) value of Lớn. Mặc định is the absent value.
const LARGE_TEXT: &str = "125";

// Runs before CSS in both builds. The document uses system defaults until the tab confirms an
// active account. Observe the root so member choices and OS changes also update the head links.
#[cfg(not(feature = "csr"))]
pub(crate) const BOOTSTRAP: &str = include_str!("../appearance.js");

/// The browser bar colour for one theme. Before `BOOTSTRAP` runs, the OS picks between the two.
#[cfg(not(feature = "csr"))]
pub(crate) fn browser_bar(theme: &'static str, tone: String) -> impl IntoView {
    leptos::html::meta()
        .id(format!("vink-bar-{theme}"))
        .name("theme-color")
        .attr("media", format!("(prefers-color-scheme: {theme})"))
        .content(tone)
}

// This parser-time script updates only the toggle's attributes. The two icon shapes already
// exist in the SSR markup and CSS selects the visible one from aria-expanded.
pub(crate) fn rail_bootstrap(context: vink_ui::NavContext) -> String {
    let (medium, desktop) = vink_ui::WindowClass::CSS_PX;
    let expanded =
        vink_ui::NavLayout::resolve(vink_ui::WindowClass::Expanded, context, None).rail_expanded();
    format!(
        r#"(()=>{{
        const toggle=document.getElementById('navigation-toggle');
        if(!toggle) return;
        const desktop=matchMedia('(min-width: {desktop}px)').matches;
        const medium=!desktop&&matchMedia('(min-width: {medium}px)').matches;
        const expanded=desktop&&{expanded};
        toggle.setAttribute('aria-expanded',String(expanded));
        toggle.setAttribute('aria-label',expanded?toggle.dataset.collapseLabel:toggle.dataset.expandLabel);
        if(medium){{
            toggle.setAttribute('aria-controls','navigation-modal');
            toggle.setAttribute('aria-haspopup','dialog');
        }}
    }})()"#
    )
}

pub(crate) use vink_ui::{RailPreference as Rail, ThemePreference as Theme};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Preferences {
    theme: Theme,
    rail: Option<Rail>,
    large_text: bool,
}

impl Preferences {
    #[cfg(any(test, feature = "browser"))]
    fn read(mut get: impl FnMut(&str) -> Option<String>) -> Self {
        Self {
            theme: Theme::parse(get("theme").as_deref().unwrap_or_default()),
            rail: Rail::parse(get("rail").as_deref().unwrap_or_default()),
            large_text: matches!(get("text").as_deref(), Some(LARGE_TEXT | "150" | "200")),
        }
    }
}

#[derive(Default)]
struct MemberPreferences {
    principal: Option<String>,
    #[cfg(feature = "browser")]
    digest: String,
    values: Preferences,
}

/// Device-local keys are derived from an already verified opaque principal. The hash keeps
/// the raw principal out of storage; a key, even when present, never establishes authority.
#[cfg(any(test, feature = "browser"))]
fn principal_digest(principal: &str) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;

    let bytes = Sha256::digest(principal.as_bytes());
    let mut digest = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut digest, "{byte:02x}");
    }
    digest
}

#[cfg(any(test, feature = "browser"))]
fn member_key_from_digest(digest: &str, preference: &str) -> String {
    format!("vink.ui.member.{digest}.{preference}")
}

/// #1012: the member's last choice for the Editor's “Tùy chọn bài viết” disclosure while it is
/// docked. Only a display flag lives here, never draft data. Absent, unreadable or blocked
/// storage means the docked default (open); a stored value never establishes authority.
#[cfg(any(test, feature = "browser"))]
pub(crate) mod editor_options {
    const PREFERENCE: &str = "editor-options";
    const COLLAPSED: &str = "collapsed";
    const OPEN: &str = "open";
    const SESSION_PANEL: &str = "editor-panel-state";
    #[cfg(feature = "browser")]
    const SESSION_TAB: &str = "editor-panel-tab";
    const ANON_SESSION_PANEL: &str = "vink.ui.editor.panel.state";
    #[cfg(feature = "browser")]
    const ANON_SESSION_TAB: &str = "vink.ui.editor.panel.tab";

    fn key(principal: &str) -> String {
        super::member_key_from_digest(&super::principal_digest(principal), PREFERENCE)
    }

    fn session_key(principal: Option<&str>, name: &str, fallback: &str) -> String {
        match principal {
            Some(p) => super::member_key_from_digest(&super::principal_digest(p), name),
            None => fallback.to_owned(),
        }
    }

    fn parse(value: Option<&str>) -> bool {
        value == Some(COLLAPSED)
    }

    fn parse_session_collapsed(value: Option<&str>) -> Option<bool> {
        match value {
            Some(COLLAPSED) => Some(true),
            Some(OPEN) => Some(false),
            _ => None,
        }
    }

    fn parse_session_tab(value: Option<&str>) -> Option<&'static str> {
        match value {
            Some("options") => Some("options"),
            Some("outline") => Some("outline"),
            _ => None,
        }
    }

    #[cfg(feature = "browser")]
    pub(crate) fn collapsed(principal: &str) -> bool {
        leptos::prelude::window()
            .local_storage()
            .ok()
            .flatten()
            .and_then(|storage| storage.get_item(&key(principal)).ok().flatten())
            .is_some_and(|value| parse(Some(&value)))
    }

    /// Open is the default, so it removes the key instead of storing a second value.
    #[cfg(feature = "browser")]
    pub(crate) fn remember(principal: &str, collapsed: bool) {
        if let Ok(Some(storage)) = leptos::prelude::window().local_storage() {
            let key = key(principal);
            let _ = if collapsed {
                storage.set_item(&key, COLLAPSED)
            } else {
                storage.remove_item(&key)
            };
        }
    }

    #[cfg(feature = "browser")]
    pub(crate) fn session_collapsed(principal: Option<&str>) -> Option<bool> {
        leptos::prelude::window()
            .session_storage()
            .ok()
            .flatten()
            .and_then(|storage| {
                storage
                    .get_item(&session_key(principal, SESSION_PANEL, ANON_SESSION_PANEL))
                    .ok()
                    .flatten()
            })
            .and_then(|value| parse_session_collapsed(Some(&value)))
    }

    #[cfg(feature = "browser")]
    pub(crate) fn remember_session_collapsed(principal: Option<&str>, collapsed: bool) {
        if let Ok(Some(storage)) = leptos::prelude::window().session_storage() {
            let key = session_key(principal, SESSION_PANEL, ANON_SESSION_PANEL);
            let _ = storage.set_item(&key, if collapsed { COLLAPSED } else { OPEN });
        }
    }

    #[cfg(feature = "browser")]
    pub(crate) fn session_tab(principal: Option<&str>) -> Option<&'static str> {
        leptos::prelude::window()
            .session_storage()
            .ok()
            .flatten()
            .and_then(|storage| {
                storage
                    .get_item(&session_key(principal, SESSION_TAB, ANON_SESSION_TAB))
                    .ok()
                    .flatten()
            })
            .and_then(|value| parse_session_tab(Some(&value)))
    }

    #[cfg(feature = "browser")]
    pub(crate) fn remember_session_tab(principal: Option<&str>, tab: &str) {
        let Some(tab) = parse_session_tab(Some(tab)) else {
            return;
        };
        if let Ok(Some(storage)) = leptos::prelude::window().session_storage() {
            let key = session_key(principal, SESSION_TAB, ANON_SESSION_TAB);
            let _ = storage.set_item(&key, tab);
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn flag_is_member_scoped_and_only_collapsed_collapses() {
            assert_eq!(
                super::key("account-a"),
                super::super::member_key("account-a", "editor-options")
            );
            assert!(!super::key("account-a").contains("account-a"));
            assert_ne!(super::key("account-a"), super::key("account-b"));
            assert!(super::parse(Some("collapsed")));
            for value in [
                None,
                Some(""),
                Some("open"),
                Some("true"),
                Some("Collapsed"),
            ] {
                assert!(!super::parse(value), "{value:?}");
            }
        }

        #[test]
        fn session_panel_state_and_tab_parsers_reject_unknown_values() {
            assert_eq!(
                super::parse_session_collapsed(Some("collapsed")),
                Some(true)
            );
            assert_eq!(super::parse_session_collapsed(Some("open")), Some(false));
            assert_eq!(super::parse_session_collapsed(Some("other")), None);
            assert_eq!(super::parse_session_collapsed(None), None);

            assert_eq!(super::parse_session_tab(Some("options")), Some("options"));
            assert_eq!(super::parse_session_tab(Some("outline")), Some("outline"));
            assert_eq!(super::parse_session_tab(Some("invalid")), None);
            assert_eq!(super::parse_session_tab(None), None);

            assert_ne!(
                super::session_key(
                    Some("account-a"),
                    super::SESSION_PANEL,
                    super::ANON_SESSION_PANEL
                ),
                super::session_key(
                    Some("account-b"),
                    super::SESSION_PANEL,
                    super::ANON_SESSION_PANEL
                )
            );
            assert_eq!(
                super::session_key(None, super::SESSION_PANEL, super::ANON_SESSION_PANEL),
                super::ANON_SESSION_PANEL
            );
        }
    }
}

#[cfg(test)]
fn member_key(principal: &str, preference: &str) -> String {
    member_key_from_digest(&principal_digest(principal), preference)
}

#[derive(Clone, Copy)]
pub(crate) struct Appearance {
    session: Session,
    stored: RwSignal<MemberPreferences>,
    preferences: Memo<Preferences>,
    navigation_rail: RwSignal<Option<Rail>>,
    pub rail: Memo<Option<Rail>>,
}

impl Appearance {
    pub fn provide(session: Session) -> Self {
        let stored = RwSignal::new(MemberPreferences::default());
        let preferences = Memo::new(move |_| {
            session.appearance_principal.with(|principal| {
                stored.with(|stored| {
                    if principal.is_some() && stored.principal == *principal {
                        stored.values
                    } else {
                        Preferences::default()
                    }
                })
            })
        });
        let navigation_rail = RwSignal::<Option<Rail>>::new(None);
        let rail = Memo::new(move |_| navigation_rail.get().or_else(|| preferences.get().rail));

        #[cfg(feature = "browser")]
        {
            Effect::new(move |_| {
                let principal = session.appearance_principal.get();
                if stored.with_untracked(|current| current.principal == principal) {
                    return;
                }
                // Never read the old device-wide keys: they cannot be attributed to a member.
                let (digest, values) = principal
                    .as_deref()
                    .map(|principal| {
                        let digest = principal_digest(principal);
                        let values = window()
                            .local_storage()
                            .ok()
                            .flatten()
                            .map(|storage| {
                                Preferences::read(|name| {
                                    storage
                                        .get_item(&member_key_from_digest(&digest, name))
                                        .ok()
                                        .flatten()
                                })
                            })
                            .unwrap_or_default();
                        (digest, values)
                    })
                    .unwrap_or_default();
                if navigation_rail.get_untracked().is_some() {
                    navigation_rail.set(None);
                }
                stored.set(MemberPreferences {
                    principal,
                    digest,
                    values,
                });
            });
            Effect::new(move |_| {
                let values = preferences.get();
                let rail = rail.get();
                if let Some(root) = document().document_element() {
                    let theme = (values.theme != Theme::System).then_some(values.theme.value());
                    for (attribute, value) in [
                        ("data-theme", theme),
                        ("data-rail", rail.map(Rail::value)),
                        ("data-text", values.large_text.then_some(LARGE_TEXT)),
                    ] {
                        if root.get_attribute(attribute).as_deref() == value {
                            continue;
                        }
                        if let Some(value) = value {
                            let _ = root.set_attribute(attribute, value);
                        } else {
                            let _ = root.remove_attribute(attribute);
                        }
                    }
                }
            });
        }

        let state = Self {
            session,
            stored,
            preferences,
            navigation_rail,
            rail,
        };
        provide_context(state);
        state
    }

    fn set_theme(self, theme: Theme) {
        let value = (theme != Theme::System).then_some(theme.value());
        self.update("theme", value, |prefs| prefs.theme = theme);
    }

    fn set_rail(self, rail: Option<Rail>) {
        if self.update("rail", rail.map(Rail::value), |prefs| prefs.rail = rail) {
            self.navigation_rail.set(None);
        }
    }

    /// The desktop rail button is a navigation affordance. Only the choices in Tôi persist.
    pub fn set_navigation_rail(self, rail: Rail) {
        self.navigation_rail.set(Some(rail));
    }

    fn set_large_text(self, large: bool) {
        self.update("text", large.then_some(LARGE_TEXT), |prefs| {
            prefs.large_text = large
        });
    }

    fn update(
        self,
        name: &str,
        value: Option<&str>,
        change: impl FnOnce(&mut Preferences),
    ) -> bool {
        let Some(principal) = self.session.appearance_principal.get_untracked() else {
            return false;
        };
        #[cfg(feature = "browser")]
        let Some(digest) = self.stored.with_untracked(|stored| {
            (stored.principal.as_deref() == Some(&principal)).then(|| stored.digest.clone())
        }) else {
            return false;
        };
        #[cfg(not(feature = "browser"))]
        if !self
            .stored
            .with_untracked(|stored| stored.principal.as_deref() == Some(&principal))
        {
            return false;
        }

        self.stored.update(|stored| change(&mut stored.values));
        #[cfg(feature = "browser")]
        if let Ok(Some(storage)) = window().local_storage() {
            let key = member_key_from_digest(&digest, name);
            let _ = match value {
                Some(value) => storage.set_item(&key, value),
                None => storage.remove_item(&key),
            };
        }
        #[cfg(not(feature = "browser"))]
        let _ = (name, value);
        true
    }
}

/// Delegates to the UI system's `avatar-identity-v1` rule (first and last word, NFC, Vietnamese
/// uppercase). Callers without a real display name get the app's neutral mark; fixture names
/// never establish identity.
pub fn initials(display_name: Option<&str>) -> String {
    vink_ui::identity::initials(display_name).unwrap_or_else(|| "•".into())
}

#[component]
pub(crate) fn AccountAvatar(#[prop(optional)] navigation: bool) -> impl IntoView {
    // Account data stays out of SSR and browser storage; the tab's session owner supplies it.
    let session = crate::account::Session::current();
    let size = if navigation {
        vink_ui::AvatarSize::Small
    } else {
        vink_ui::AvatarSize::Medium
    };
    view! {
        <span class=if navigation { "vk-ui-icon vk-nav-account-avatar" } else { "vk-account-avatar" } aria-hidden="true">
            {move || {
                let (name, key, image) = match session.standing.get() {
                    crate::session::Standing::Active(profile) if session.profile_scope.get().is_some() => {
                        let image = profile.avatar.map_or_else(Default::default, |ref_| ref_.image(false));
                        (profile.display_name, profile.principal_id, image)
                    }
                    _ => Default::default(),
                };
                view! { <vink_ui::Avatar name identity_key=key size=size kind=vink_ui::AvatarKind::Account
                    image=Signal::stored(image) decorative=true fallback_text="—" /> }
            }}
        </span>
    }
}

/// The device preferences of Cài đặt: one row each, with the current value at the trailing edge.
#[component]
pub(crate) fn AppearanceChoices(prefix: &'static str) -> impl IntoView {
    let appearance = expect_context::<Appearance>();
    let preferences = appearance.preferences;
    let theme_icon = Signal::derive(move || match preferences.get().theme {
        Theme::Dark => IconName::DarkModeOutline,
        _ => IconName::LightModeOutline,
    });
    view! {
        <AppearanceRow prefix preference="theme" label="Chế độ màu" icon=theme_icon
            options=&[("system", "Hệ thống"), ("light", "Sáng"), ("dark", "Tối")]
            value=Signal::derive(move || preferences.get().theme.value())
            on_change=Callback::new(move |value: &'static str| appearance.set_theme(Theme::parse(value))) />
        <AppearanceRow prefix preference="text" label="Cỡ chữ" icon=IconName::FormatSize
            options=&[("100", "Mặc định"), (LARGE_TEXT, "Lớn")]
            value=Signal::derive(move || if preferences.get().large_text { LARGE_TEXT } else { "100" })
            on_change=Callback::new(move |value: &'static str| appearance.set_large_text(value == LARGE_TEXT)) />
        // Phones have no rail; CSS hides this row there and keeps the stored choice.
        <AppearanceRow prefix preference="rail" label="Thanh điều hướng" icon=IconName::MenuOpen
            options=&[("auto", "Tự động"), ("expanded", "Mở rộng"), ("compact", "Thu gọn")]
            value=Signal::derive(move || preferences.get().rail.map_or("auto", Rail::value))
            on_change=Callback::new(move |value: &'static str| appearance.set_rail(Rail::parse(value))) />
    }
}

/// `Menu` owns the name (“Chế độ màu: Hệ thống”), keyboard and checked state. Its trigger
/// stretches over the row, so the visible label is decoration for assistive technology.
#[component]
fn AppearanceRow(
    prefix: &'static str,
    preference: &'static str,
    label: &'static str,
    #[prop(into)] icon: Signal<IconName>,
    options: &'static [(&'static str, &'static str)],
    value: Signal<&'static str>,
    on_change: Callback<&'static str>,
) -> impl IntoView {
    let items = options
        .iter()
        .map(|&(value, label)| MenuItem::new(value, label, value))
        .collect::<Vec<_>>();
    let text = Signal::derive(move || {
        let current = value.get();
        options
            .iter()
            .find(|(value, _)| *value == current)
            .map_or_else(String::new, |(_, label)| (*label).to_owned())
    });
    view! {
        <div class="vk-account-setting-row vk-appearance-row" data-preference=preference>
            {move || view! { <Icon name=icon.get() /> }}
            <span class="vk-account-setting-label" aria-hidden="true">{label}</span>
            <Menu id=format!("{prefix}-{preference}") label=label.to_owned() text
                selected=Signal::derive(move || value.get().to_owned())
                items=Signal::stored(items) on_select=on_change />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "csr"))]
    #[test]
    fn browser_bar_follows_the_os_until_the_bootstrap_runs() {
        let html = browser_bar("dark", "#17121d".into()).to_html();
        for part in [
            r#"id="vink-bar-dark""#,
            r#"name="theme-color""#,
            r#"media="(prefers-color-scheme: dark)""#,
            r##"content="#17121d""##,
        ] {
            assert!(html.contains(part), "{html}");
        }
    }

    #[test]
    fn vietnamese_initials_use_first_and_last_words() {
        for (name, expected) in [
            (Some("An Nhiên"), "AN"),
            (Some("  đặng   thị Hồng  "), "ĐH"),
            (Some("Nguyễn"), "N"),
            (Some("a\u{0301}nh thu"), "ÁT"),
            (Some("\n\t"), "•"),
            (Some("🌸🌸"), "•"),
            (None, "•"),
        ] {
            assert_eq!(initials(name), expected);
        }
    }

    #[test]
    fn absent_or_invalid_member_preferences_use_system_defaults() {
        assert_eq!(Preferences::read(|_| None), Preferences::default());
        assert_eq!(
            Preferences::read(|_| Some("invalid".into())),
            Preferences::default()
        );
    }

    #[test]
    fn member_storage_isolated_from_other_members_and_unowned_legacy() {
        use std::collections::HashMap;

        let storage = HashMap::from([
            (member_key("account-a", "theme"), "dark"),
            (member_key("account-a", "rail"), "compact"),
            (member_key("account-a", "text"), "200"),
            ("vink.ui.text".into(), "200"),
        ]);
        let read = |id| {
            Preferences::read(|name| storage.get(&member_key(id, name)).map(|v| v.to_string()))
        };
        assert_eq!(
            read("account-a"),
            Preferences {
                theme: Theme::Dark,
                rail: Some(Rail::Compact),
                large_text: true,
            }
        );
        assert_eq!(read("account-b"), Preferences::default());
        assert!(!member_key("account-a", "theme").contains("account-a"));
    }

    #[test]
    fn earlier_large_text_values_still_read_as_large() {
        for stored in [LARGE_TEXT, "150", "200"] {
            assert!(Preferences::read(|name| (name == "text").then(|| stored.into())).large_text);
        }
        for stored in ["100", "175", ""] {
            assert!(!Preferences::read(|name| (name == "text").then(|| stored.into())).large_text);
        }
    }
}
