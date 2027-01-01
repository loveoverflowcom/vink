//! Vink Admin (#747 Q01/Q13/Q14): platform administration at `admin.vink.forum`, a CSR app on
//! the App's Staff entrance. It owns its routes, navigation, Staff projection, Staff client,
//! stylesheet and artifact; it shares only the UI System and the headless session mechanics.
//!
//! The browser decides nothing: Identity verifies the Staff session (two factors, eight hours),
//! the App re-reads binding, standing and the admin seat on every request and asks for a recent
//! sign-in before sensitive operations. Cloudflare Access in front of the host (prepared, not
//! active in this slice) is an extra edge check, never a substitute for those.

#![recursion_limit = "512"]

use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::hooks::use_location;
use leptos_router::path;
use vink_ui::{
    AdaptiveScaffold, BottomNavigation, Button, ButtonVariant, IconName, LinkButton, LoadingView,
    NavDestination, NavigationRail, Stack, Text, TopBar, TypeRole, UiRoot,
};

pub mod api;
mod ask;
mod ask_dialog;
mod drafts;
mod feedback;
mod identity;
mod members;
mod moderation;
mod pages;
mod reauth;
pub mod session;
mod sign_in;
mod subject;
mod system;

use pages::GROUPS;
use reauth::{Reauth, ReauthDialog};
use session::{AdminSession, Gate};
use sign_in::TwoStepSignIn;

/// Where someone without a seat goes back to: the public product, never a Staff page.
pub(crate) const PRODUCT_ORIGIN: &str = "https://vink.forum";

/// The list region has no rows yet and waits for its first read.
fn awaiting_rows(region: Signal<vink_ui::RegionState>) -> bool {
    region
        .get()
        .layout()
        .is_ok_and(|layout| layout.body == vink_ui::Body::Skeleton)
}

/// ContentRegion already announces loading, empty and failed panels. Only the row
/// count belongs to the summary. Audit uses PageState instead and keeps its own status.
fn has_list_rows(region: Signal<vink_ui::RegionState>) -> bool {
    region
        .get()
        .layout()
        .is_ok_and(|layout| layout.body == vink_ui::Body::Content)
}

/// When a list region may paint its waiting rows: the same delay and minimum as Product.
fn waiting_rows_visible(region: Signal<vink_ui::RegionState>) -> Signal<bool> {
    let waiting = Signal::derive(move || awaiting_rows(region));
    vink_ui::use_loading_gate(waiting, vink_ui::Clock::Browser).visible
}

/// The next page of a list did not come. It stands over “Tải thêm”, which asks again and keeps
/// the focus it had.
#[component]
fn MoreFailed(#[prop(into)] failed: Signal<bool>) -> impl IntoView {
    // The line pushes the button down; keep it on screen for a person who is still on it.
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if failed.get() {
            request_animation_frame(|| {
                if let Some(button) = document().active_element()
                    && matches!(button.closest(".vk-admin-more"), Ok(Some(_)))
                {
                    let options = web_sys::ScrollIntoViewOptions::new();
                    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    button.scroll_into_view_with_scroll_into_view_options(&options);
                }
            });
        }
    });
    const MESSAGE: &str = "Chưa tải thêm được. Bấm “Tải thêm” để thử lại.";
    view! {
        // Always mounted: a status that arrives together with its text may not be read.
        <p class="vk-ui-visually-hidden" role="status">{move || failed.get().then_some(MESSAGE)}</p>
        <Show when=move || failed.get()>
            <vink_ui::InlineNotice
                tone=vink_ui::Tone::Error
                message=MESSAGE
                announce=vink_ui::Announce::Off
            />
        </Show>
    }
}

/// The shared back link to a list. A plain click runs `on_back`, which can restore the row and
/// filters the person left; a modified click keeps the browser's own link behaviour.
#[component]
fn BackToList(
    id: &'static str,
    href: &'static str,
    label: &'static str,
    #[prop(into)] on_back: Callback<()>,
) -> impl IntoView {
    view! {
        <vink_ui::BackLink href label attr:id=id
            on:click=move |ev: leptos::ev::MouseEvent| {
                if ev.button() == 0 && !(ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key()) {
                    ev.prevent_default();
                    on_back.run(());
                }
            } />
    }
}

/// The rail choice a person already made in this document (`:root[data-rail]`). CSS honors it
/// over the window class, and it outlives a Shell remounted for another principal.
fn rail_choice() -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
            .and_then(|root| root.get_attribute("data-rail"))
            .map(|value| value == "expanded")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// The rail as CSS lays it out without a choice: expanded only in an expanded window (UI System bounds).
fn rail_starts_expanded() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|width| width.as_f64())
            .is_none_or(|width| {
                vink_ui::WindowClass::from_css_px(width) == vink_ui::WindowClass::Expanded
            })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

/// The person's rail choice for this document (`:root[data-rail]`, read by the UI System CSS).
/// It is not stored: Vink Admin keeps no browser storage.
fn set_rail(expanded: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(root) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
    {
        let _ = root.set_attribute("data-rail", if expanded { "expanded" } else { "compact" });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = expanded;
}

/// The route a destination is current for: the group root and everything under it.
fn current(path: &str, href: &str) -> bool {
    path == href
        || path
            .strip_prefix(href)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[component]
pub fn App() -> impl IntoView {
    let session = AdminSession::provide();
    drafts::Drafts::provide();
    let gate_key = Memo::new(move |_| {
        session.gate.with(|gate| match gate {
            Gate::Active { staff, .. } => (gate.id(), Some(staff.principal_id.clone())),
            Gate::Expired => match session.waiting.get() {
                Some(owner) => ("active", Some(owner)),
                None => (gate.id(), None),
            },
            _ => (gate.id(), None),
        })
    });
    vink_patterns::provide_display_clock(vink_ui::document_visibility());
    // A tab coming back reads the session again: an expired or revoked one shows at once.
    let visible = vink_ui::document_visibility();
    Effect::new(move |was: Option<bool>| {
        let now = visible.get();
        if was == Some(false) && now {
            session.refresh();
        }
        now
    });
    observe_expiry(session);
    observe_connection(session);
    view! {
        <UiRoot preferences=Signal::stored(vink_ui::theme::Preferences::default()) label="Vink Admin">
            <div
                id="admin-session"
                class="vk-admin"
                data-state=move || session.state()
                data-reads=move || session.reads.get()
                on:click:capture=move |event: leptos::ev::MouseEvent| {
                    // Leave the focused field mounted. Prevent activation of a
                    // command during revalidation, including keyboard clicks.
                    if session.commands_held()
                        && event_target::<web_sys::Element>(&event).closest("button:not(#staff-read)").ok().flatten().is_some()
                    {
                        event.prevent_default();
                        event.stop_propagation();
                    }
                }
                on:submit:capture=move |event: leptos::ev::SubmitEvent| {
                    if session.commands_held() {
                        event.prevent_default();
                        event.stop_propagation();
                    }
                }
            >
                <Router>
                    // Reauth for the same principal keeps the current page. A change of
                    // principal replaces the whole private subtree, including its dialogs.
                    {move || {
                        let (state, _principal) = gate_key.get();
                        match state {
                            "checking" => view! { <Checking /> }.into_any(),
                            "anonymous" => view! { <SignInPage /> }.into_any(),
                            "expired" => view! { <SessionEnded /> }.into_any(),
                            "ineligible" => view! { <Ineligible /> }.into_any(),
                            "unavailable" => view! { <Unavailable /> }.into_any(),
                            _ => view! { <Shell /> }.into_any(),
                        }
                    }}
                </Router>
            </div>
        </UiRoot>
    }
}

fn observe_expiry(session: AdminSession) {
    #[cfg(target_arch = "wasm32")]
    {
        let expiry = Memo::new(move |_| {
            session.gate.with(|gate| match gate {
                Gate::Active { times, .. } => Some(times.expires_at.clone()),
                _ => None,
            })
        });
        Effect::new(move |previous: Option<Option<TimeoutHandle>>| {
            if let Some(previous) = previous.flatten() {
                previous.clear();
            }
            let deadline = js_sys::Date::parse(&expiry.get()?);
            if !deadline.is_finite() {
                return None;
            }
            let delay = (deadline - js_sys::Date::now()).clamp(0.0, f64::from(i32::MAX));
            set_timeout_with_handle(
                move || session.refresh(),
                std::time::Duration::from_millis(delay.ceil() as u64),
            )
            .ok()
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = session;
}

/// Losing or regaining the network reads the session again, so the shell says at once that it
/// shows older data, and stops saying so once an answer arrives.
fn observe_connection(session: AdminSession) {
    #[cfg(target_arch = "wasm32")]
    {
        let offline = window_event_listener(leptos::ev::offline, move |_| session.refresh());
        let online = window_event_listener(leptos::ev::online, move |_| session.refresh());
        on_cleanup(move || {
            offline.remove();
            online.remove();
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = session;
}

/// “Mất kết nối. Đang xem bản lúc 14:20.”, in the browser's time zone.
fn connection_lost(last_answer: Option<&str>) -> String {
    match last_answer.and_then(vink_patterns::viewer_clock_time) {
        Some(clock) => format!("Mất kết nối. Đang xem bản lúc {clock}."),
        None => "Mất kết nối.".into(),
    }
}

pub(crate) fn focus_target(id: impl Into<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        let id = id.into();
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            if let Some(html) = document()
                .get_element_by_id(&id)
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = html.focus();
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id.into();
}

fn focus_first_target_or_main(ids: &[&str]) {
    #[cfg(target_arch = "wasm32")]
    {
        let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            let target = ids
                .iter()
                .find_map(|id| document().get_element_by_id(id))
                // An unknown path may still share the prefix of a known route.
                .or_else(|| {
                    document()
                        .query_selector("#not-found-page h1")
                        .ok()
                        .flatten()
                })
                .or_else(|| document().get_element_by_id("main"));
            if let Some(html) = target.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = html.focus();
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = ids;
}

fn focus_target_or_main(id: &str) {
    focus_first_target_or_main(&[id]);
}

#[component]
fn Centered(
    #[prop(optional)] sign_in: bool,
    #[prop(optional)] recovery: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <main id=if recovery { "staff-recovery" } else { "main" } class="vk-admin-centered" data-sign-in=sign_in.then_some("true") tabindex="-1">
            <div class="vk-admin-auth-panel">
                <Stack gap=vink_ui::Space::S6>
                    <div class="vk-admin-auth-brand">
                        <picture>
                            <source media="(prefers-color-scheme: dark)" srcset="/vink-admin-web-brand-dark.svg" />
                            <img src="/vink-admin-web-brand-light.svg" alt="" />
                        </picture>
                        <span class="vk-admin-auth-brand__name">"Vink"</span>
                        <span class="vk-admin-auth-brand__chip">"Admin"</span>
                    </div>
                    {children()}
                </Stack>
            </div>
        </main>
    }
}

#[component]
fn Checking() -> impl IntoView {
    view! {
        <Centered>
            <div class="vk-admin-checking" role="status">
                <LoadingView />
                <Text role=TypeRole::Body>"Đang kiểm tra phiên quản trị…"</Text>
            </div>
        </Centered>
    }
}

#[component]
fn SignInPage() -> impl IntoView {
    view! {
        <Centered sign_in=true>
            <TwoStepSignIn id="staff-sign-in" on_signed_in=|_| {} />
        </Centered>
    }
}

/// The session ended while the Admin worked. The private subtree is already gone; what they
/// typed waits in [`drafts::Drafts`] for the same account.
#[component]
fn SessionEnded() -> impl IntoView {
    let unsent = drafts::Drafts::get().any();
    let signing_in = RwSignal::new(false);
    focus_target("main");
    move || {
        if signing_in.get() {
            view! { <SignInPage /> }.into_any()
        } else {
            view! {
                <Centered>
                    <pages::PageState icon=IconName::Lock title="Phiên quản trị đã hết" title_id="staff-expired-title">
                    {unsent.then(|| view! {
                        <div id="staff-expired-unsent">
                            <Text role=TypeRole::Body>"Chữ đang viết chưa được gửi."</Text>
                        </div>
                    })}
                    <Button id="staff-sign-in-again" variant=ButtonVariant::Filled
                        on_press=move |_| {
                            signing_in.set(true);
                            focus_target("staff-sign-in-email");
                        }>"Đăng nhập lại"</Button>
                    </pages::PageState>
                </Centered>
            }
            .into_any()
        }
    }
}

#[component]
fn Ineligible() -> impl IntoView {
    let session = AdminSession::get();
    focus_target("main");
    view! {
        <Centered>
            <pages::PageState icon=IconName::Block title="Ghế Admin của bạn đã bị thu hồi" title_id="staff-ineligible-title">
            {move || session.last_seat_revoked.get().then(|| view! {
                <div id="last-seat-revoked-notice">
                    <vink_ui::InlineNotice
                        tone=vink_ui::Tone::Info
                        title="Đã thu hồi ghế Admin cuối cùng"
                        message="Hệ thống hiện còn 0 ghế Admin và phiên này đã mất quyền quản trị. Để phục hồi, người vận hành có quyền cơ sở dữ liệu chạy: vink-app admin add"
                    />
                </div>
            })}
            <LinkButton attr:id="staff-to-product" variant=ButtonVariant::Tonal href=PRODUCT_ORIGIN>
                "Về vink.forum"
            </LinkButton>
            <Button id="staff-ineligible-logout" variant=ButtonVariant::Text leading=IconName::Logout
                on_press=move |_| {
                    leptos::task::spawn_local(async move {
                        let _ = session.sign_out().await;
                    });
                }>"Đăng xuất"</Button>
            </pages::PageState>
        </Centered>
    }
}

#[component]
fn Unavailable() -> impl IntoView {
    let session = AdminSession::get();
    focus_target("main");
    view! {
        <Centered>
            <pages::PageState icon=IconName::Warning failed=true title="Chưa kiểm tra được phiên" title_id="staff-unavailable-title">
                <Button id="staff-read" variant=ButtonVariant::Tonal leading=IconName::Refresh
                    on_press=move |_| session.refresh()>"Thử lại"</Button>
            </pages::PageState>
        </Centered>
    }
}

/// The adaptive shell: rail on medium and expanded windows, top bar and a four-item bottom bar
/// on compact ones. Destinations are real links; the router keeps history.
#[component]
fn Shell() -> impl IntoView {
    let session = AdminSession::get();
    let reauth = Reauth::provide();
    let interrupted = Memo::new(move |_| session.expired());
    on_cleanup(move || {
        let _ = session.waiting.try_set(None);
    });
    identity::OwnProfile::provide();
    let store = members::MembersStore::provide();
    let mod_store = moderation::ModerationStore::provide();
    let fb_store = feedback::FeedbackStore::provide();
    system::AuditStore::provide();
    let location = use_location();
    let path = Memo::new(move |_| location.pathname.get());
    Effect::new(move |previous: Option<String>| {
        let next = path.get();
        if previous.as_ref().is_some_and(|old| *old != next) {
            reauth.close();
        }
        if previous
            .as_ref()
            .is_some_and(|old| old.ends_with("/last-seat"))
            && !next.ends_with("/last-seat")
        {
            store.close_last_seat_flow();
        }
        if next == "/members" {
            mod_store.clear_return_restore();
            fb_store.clear_return_restore();
            if let Some((scroll_y, focus_pid)) = store.consume_return_restore() {
                members::restore_members_scroll_and_focus(scroll_y, focus_pid);
            } else {
                members::scroll_window_to_top();
                focus_target("main");
            }
        } else if next.starts_with("/members/") && next.ends_with("/last-seat") {
            mod_store.clear_return_restore();
            store.mark_entered_subpage();
            members::scroll_window_to_top();
            focus_target_or_main("last-seat-heading");
        } else if next.starts_with("/members/") {
            mod_store.clear_return_restore();
            members::scroll_window_to_top();
            if previous
                .as_ref()
                .is_some_and(|old| old.ends_with("/last-seat"))
            {
                focus_first_target_or_main(&[
                    "action-last-seat",
                    "action-remove-seat",
                    "profile-heading",
                ]);
            } else {
                focus_target_or_main("profile-heading");
            }
        } else if next == "/moderation" {
            store.clear_return_restore();
            fb_store.clear_return_restore();
            if let Some((scroll_y, focus_id)) = mod_store.consume_return_restore() {
                moderation::restore_hub_scroll_and_focus(scroll_y, focus_id);
            } else {
                members::scroll_window_to_top();
                focus_target("main");
            }
        } else if next.starts_with("/moderation/cases/") {
            store.clear_return_restore();
            members::scroll_window_to_top();
            focus_target_or_main("work-heading");
        } else if next.starts_with("/moderation/works/") {
            store.clear_return_restore();
            members::scroll_window_to_top();
            focus_target_or_main("work-page-heading");
        } else if next.starts_with("/moderation/appeals/") {
            store.clear_return_restore();
            members::scroll_window_to_top();
            focus_target_or_main("appeal-heading");
        } else if next.starts_with("/moderation/comments/") {
            store.clear_return_restore();
            members::scroll_window_to_top();
            focus_target_or_main("comment-heading");
        } else if next == "/feedback" {
            store.clear_return_restore();
            mod_store.clear_return_restore();
            if let Some((scroll_y, focus_id)) = fb_store.consume_return_restore() {
                feedback::restore_inbox_scroll_and_focus(scroll_y, focus_id);
            } else {
                members::scroll_window_to_top();
                focus_target("main");
            }
        } else if next.starts_with("/feedback/") {
            store.clear_return_restore();
            mod_store.clear_return_restore();
            members::scroll_window_to_top();
            if !fb_store.is_returning_to_conclusion() {
                focus_target_or_main("feedback-detail-heading");
            }
        } else {
            store.clear_return_restore();
            mod_store.clear_return_restore();
            fb_store.clear_return_restore();
            members::scroll_window_to_top();
            match next.as_str() {
                "/system/audit-log" => focus_target_or_main("audit-heading"),
                "/system" if previous.as_deref() == Some("/system/audit-log") => {
                    focus_target_or_main("system-audit-link");
                }
                _ => focus_first_target_or_main(&[]),
            }
        }
        next
    });
    // `aria-expanded` follows what CSS shows: the window class until the person toggles.
    let chosen = rail_choice();
    let expanded = RwSignal::new(chosen.unwrap_or_else(rail_starts_expanded));
    let user_toggled_rail = StoredValue::new(chosen.is_some());
    #[cfg(target_arch = "wasm32")]
    {
        let resize = window_event_listener(leptos::ev::resize, move |_| {
            if !user_toggled_rail.get_value() {
                expanded.set(rail_starts_expanded());
            }
        });
        on_cleanup(move || resize.remove());
    }
    let destinations = move || {
        GROUPS
            .iter()
            .map(|group| {
                let href = group.href;
                (
                    NavDestination::new(group.key, group.label, group.icon, href),
                    Signal::derive(move || current(&path.get(), href)),
                )
            })
            .collect::<Vec<_>>()
    };
    let name = move || match session.gate.get() {
        Gate::Active { staff, .. } => staff.display_name,
        _ => String::new(),
    };
    view! {
        <div hidden=move || interrupted.get() inert=move || interrupted.get().then_some("")>
        <AdaptiveScaffold
            id="admin-shell"
            main_id="main"
            skip_label="Bỏ qua điều hướng"
            rail=move || view! {
                <NavigationRail
                    id="admin-rail"
                    label="Vink Admin"
                    nav_label="Nhóm quản trị"
                    expanded=expanded
                    expand_label="Mở rộng thanh điều hướng"
                    collapse_label="Thu gọn thanh điều hướng"
                    on_toggle=Callback::new(move |_| {
                        let next = !expanded.get_untracked();
                        user_toggled_rail.set_value(true);
                        expanded.set(next);
                        set_rail(next);
                    })
                    destinations=destinations()
                    brand=move || view! { <a class="vk-admin-brand" href="/">"Vink Admin"</a> }
                    account=move || view! {
                        <a class="vk-admin-account" href="/system" id="admin-account">
                            <vink_ui::Icon name=IconName::Person />
                            <span class="vk-admin-account__name">{name}</span>
                        </a>
                    }
                />
            }
            top_bar=move || view! {
                <TopBar
                    brand=move || view! { <a class="vk-admin-brand" href="/">"Vink Admin"</a> }
                    actions=move || view! {
                        <a class="vk-admin-account" href="/system" aria-label="Phiên quản trị">
                            <vink_ui::Icon name=IconName::Person />
                        </a>
                    }
                />
            }
            bar=move || view! {
                <BottomNavigation id="admin-bottom-nav" label="Nhóm quản trị" destinations=destinations() />
            }
            overlays=|| view! { <ReauthDialog /> }
        >
            {move || session.degraded.get().then(|| view! {
                <vink_ui::Banner tone=vink_ui::Tone::Warning
                    message=connection_lost(api::last_answer_at().as_deref()) />
                <Button id="staff-read" variant=ButtonVariant::Tonal leading=IconName::Refresh
                    on_press=move |_| if !session.checking.get_untracked() { session.refresh() }>"Thử lại"</Button>
            })}
            <main id="main" class="vk-admin-main" tabindex="-1">
                <Routes fallback=pages::NotFound>
                    <Route path=path!("/") view=pages::Overview />
                    <Route path=path!("/members") view=members::MembersPage />
                    <Route path=path!("/members/:principal_id") view=members::ProfilePage />
                    <Route path=path!("/members/:principal_id/last-seat") view=members::LastSeatPage />
                    <Route path=path!("/moderation") view=moderation::ModerationHubPage />
                    <Route path=path!("/moderation/cases/:case_id") view=moderation::WorkCasePage />
                    <Route path=path!("/moderation/works/:work_id") view=moderation::WorkPage />
                    <Route path=path!("/moderation/appeals/:appeal_id") view=moderation::AppealPage />
                    <Route path=path!("/moderation/comments/:comment_id") view=moderation::CommentPage />
                    <Route path=path!("/feedback") view=feedback::FeedbackInboxPage />
                    <Route path=path!("/feedback/:lane/:report_id") view=feedback::ReportDetailPage />
                    <Route path=path!("/system") view=system::SystemPage />
                    <Route path=path!("/system/audit-log") view=system::AuditLogPage />
                    <Route path=path!("/system/analytics") view=system::AnalyticsPage />
                </Routes>
            </main>
        </AdaptiveScaffold>
        </div>
        {move || interrupted.get().then(|| {
            focus_target("staff-sign-in-email");
            view! {
                <Centered sign_in=true recovery=true>
                    <TwoStepSignIn id="staff-sign-in" on_signed_in=move |_| reauth.finish() />
                </Centered>
            }
        })}
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn mount() {
    leptos::mount::mount_to_body(App);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_destination_is_current_for_its_subtree_only() {
        assert!(current("/system", "/system"));
        assert!(current("/system/audit-log", "/system"));
        assert!(current("/system/analytics", "/system"));
        assert!(!current("/system-khac", "/system"));
        assert!(!current("/", "/system"));
    }

    #[test]
    fn a_lost_connection_never_invents_the_age_of_the_data() {
        assert_eq!(connection_lost(None), "Mất kết nối.");
        assert_eq!(
            connection_lost(Some("không phải thời điểm")),
            "Mất kết nối."
        );
    }

    /// Q13: exactly four groups, each a route the router serves.
    #[test]
    fn the_four_groups_are_the_routed_destinations() {
        let source = include_str!("lib.rs");
        let labels: Vec<_> = GROUPS.iter().map(|group| group.label).collect();
        assert_eq!(
            labels,
            ["Kiểm duyệt & AI", "Thành viên", "Phản hồi", "Hệ thống"]
        );
        for group in &GROUPS {
            assert!(
                source.contains(&format!("path!(\"{}\")", group.href)),
                "{}",
                group.href
            );
        }
    }
}
