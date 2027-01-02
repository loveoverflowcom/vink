//! Vink's adaptive shell: its destinations, overlays and responsive policy,
//! rendered with the UI system's navigation primitives (shared/navigation.md). Independent of the
//! route's lifetime and of draft/save state: changing the frame never remounts `#noi-dung`.

#[cfg(feature = "csr")]
mod language;

pub(crate) fn language_trigger(id: &'static str) -> impl IntoView {
    #[cfg(feature = "csr")]
    {
        language::trigger(id)
    }
    #[cfg(not(feature = "csr"))]
    {
        let _ = id;
    }
}

use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::use_location;
use vink_ui::{
    AdaptiveScaffold, BottomNavigation, CloseReason, IconName, NavContext, NavDestination, NavItem,
    NavLayout, NavigationRail, NotificationBadge, OverlayLayer, WindowClass,
};

use crate::appearance::{AccountAvatar, Appearance, rail_bootstrap};
use crate::navigation::use_navigation_guard;
use crate::notifications::{BELL, INBOX_PATH, InboxPopover, Notifications, POPOVER, RailBell};
use crate::reading_language::{self, CopyKey};
use crate::routes::{DESK_PATH, ME_PATH, MODERATION_PATH};

// Giao diện lives only under Settings (`/settings`); the rail carries no appearance utility (#413).
const RAIL_MODAL: &str = "navigation-modal";

/// Set only while the follow region has confirmed the active viewer owns this profile.
#[cfg(feature = "browser")]
#[derive(Clone, Copy)]
pub(crate) struct OwnProfileNav(pub RwSignal<Option<String>>);

/// Vink's destinations. Reader pages belong to Khám phá, the editor to Bàn viết. Order is a
/// navigation policy: it never changes the launch route `/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    Explore,
    Desk,
    Moderation,
    Notifications,
    Me,
}

impl Destination {
    /// The destination a routed path belongs to, matched by whole segments like the router's
    /// routes in `lib.rs`; anything the router renders as NotFound marks none.
    pub fn for_path(path: &str) -> Option<Self> {
        match segments(path)[..] {
            []
            | ["w" | "collections", _]
            | ["w" | "collections" | "tags", _, _]
            | ["tac-pham", _]
            | ["bo-suu-tap", _]
            | ["the", _] => Some(Self::Explore),
            ["desk"] | ["desk", _] | ["desk", _, "read"] | ["desk", _, "revisions", _] => {
                Some(Self::Desk)
            }
            ["moderation"] | ["moderation", "cases", _] => Some(Self::Moderation),
            ["notifications"]
            | ["notifications", "comments", _, _]
            | ["notifications", "works", _, "endorsers", _] => Some(Self::Notifications),
            ["me"]
            | ["me", "saved" | "edit"]
            | ["settings"]
            | ["settings", "account" | "privacy"]
            | ["settings", "account", "delete"] => Some(Self::Me),
            [name] if name.starts_with('@') => Some(Self::Explore),
            [
                name,
                "followers" | "following" | "nguoi-theo-doi" | "dang-theo-doi",
            ] if name.starts_with('@') => Some(Self::Explore),
            _ => None,
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::Desk => "desk",
            Self::Moderation => "moderation",
            Self::Notifications => "notifications",
            Self::Me => "me",
        }
    }

    fn nav(self) -> NavDestination {
        let (label, icon, href) = match self {
            Self::Explore => ("Khám phá", IconName::Explore, "/"),
            Self::Desk => ("Bàn viết", IconName::Edit, DESK_PATH),
            Self::Moderation => ("Kiểm duyệt", IconName::VerifiedUserOutline, MODERATION_PATH),
            Self::Notifications => ("Thông báo", IconName::NotificationsNone, INBOX_PATH),
            Self::Me => ("Tài khoản", IconName::Person, ME_PATH),
        };
        NavDestination::new(self.key(), label, icon, href)
    }
}

fn segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// Only the inbox list page itself activates inbox loading and disables the bell popover.
/// Sub-routes such as comment decisions or endorsers keep Notifications active without loading
/// the inbox in the background (#1123).
fn is_inbox_page(path: &str) -> bool {
    matches!(segments(path)[..], ["notifications"])
}

/// Draft editing and continuous Nét reading use the compact rail and hide the bottom bar.
fn editor_context(path: &str) -> NavContext {
    let editor = matches!(segments(path)[..], ["desk", id] if id != "collections");
    let reading = matches!(segments(path)[..], ["sketches", _] | ["sketches", _, _]);
    NavContext {
        compact_rail: editor || reading,
        hide_bar: editor || reading,
    }
}

#[component]
pub(crate) fn AdaptiveShell(children: Children) -> impl IntoView {
    let session = crate::account::Session::provide();
    crate::pages::DeskReturn::provide();
    let appearance = Appearance::provide(session);
    #[cfg(feature = "browser")]
    {
        crate::pages::profile::observe_changes(move || {
            crate::public_reads::invalidate_author_attribution();
            if session.profile_scope.get_untracked().is_some() {
                session.refresh();
            }
        });
        crate::pages::profile::browser::provide_profile(session);
    }
    // SSR and the first browser render use the same anonymous-safe account link.
    // The guest label follows sign-in capability until the session standing is known.
    let guest = Memo::new(move |_| {
        use crate::session::Standing;
        matches!(
            session.standing.get(),
            Standing::Unknown | Standing::Anonymous | Standing::Unavailable
        )
    });
    let location = use_location();
    #[cfg(feature = "browser")]
    let own = {
        let nav = OwnProfileNav(RwSignal::new(None));
        provide_context(nav);
        nav.0
    };
    let current = Memo::new(move |_| {
        location.pathname.with(|path| {
            #[cfg(feature = "browser")]
            if own.with(|owner| owner.as_deref() == Some(path.trim_end_matches('/'))) {
                return Some(Destination::Me);
            }
            Destination::for_path(path)
        })
    });
    let context = Memo::new(move |_| location.pathname.with(|path| editor_context(path)));
    let window_class = RwSignal::new(current_window_class());
    let layout = Memo::new(move |_| {
        NavLayout::resolve(window_class.get(), context.get(), appearance.rail.get())
    });
    let overlays = RwSignal::new(OverlayLayer::default());
    let rail_open = Memo::new(move |_| overlays.with(|layer| layer.is_open(RAIL_MODAL)));
    let rail_modal = NodeRef::<html::Dialog>::new();
    let notifications_active =
        Memo::new(move |_| current.get() == Some(Destination::Notifications));
    let inbox_route = Memo::new(move |_| location.pathname.with(|path| is_inbox_page(path)));
    let popover = NodeRef::<html::Dialog>::new();
    let popover_open = Memo::new(move |_| overlays.with(|layer| layer.is_open(POPOVER)));
    let large_text = RwSignal::new(false);
    let notifications = Notifications::provide(
        session,
        Signal::derive(move || inbox_route.get() || popover_open.get()),
    );
    let badge = notifications.badge_state();
    let text_probe = NodeRef::<html::Span>::new();
    let page_scroll = StoredValue::new(0.0);
    let close_notifications = move |reason| {
        // Resize is an exit from the overlay layout, including its keyboard target.
        let trigger = if reason == CloseReason::Resize {
            "noi-dung"
        } else {
            BELL
        };
        close_dialog(POPOVER, reason, overlays, popover, trigger, page_scroll)
    };
    let close_rail = move |reason| {
        close_dialog(
            RAIL_MODAL,
            reason,
            overlays,
            rail_modal,
            "navigation-toggle",
            page_scroll,
        )
    };
    let navigation = use_navigation_guard();
    // Back/forward and real navigations close the overlay before the editor's check runs.
    let overlay_closer =
        navigation.set_overlay(move |reason| close_notifications(reason) || close_rail(reason));
    on_cleanup(move || navigation.clear_overlay(overlay_closer));

    #[cfg(feature = "csr")]
    let language_dialog = language::provide(overlays, page_scroll, close_rail);
    #[cfg(not(feature = "csr"))]
    let language_dialog = ViewFn::default();

    let open_notifications = Callback::new(move |()| {
        #[cfg(feature = "browser")]
        {
            if place_notifications(popover) && show_dialog(POPOVER, overlays, popover, page_scroll)
            {
                focus_without_scroll(document().get_element_by_id("notification-popover-title"));
                restore_scroll(page_scroll);
            }
        }
    });
    let page_only = Signal::derive(move || large_text.get() || inbox_route.get());

    #[cfg(feature = "browser")]
    {
        let listener = window_event_listener(leptos::ev::resize, move |_| {
            let class = current_window_class();
            window_class.set(class);
            if class != WindowClass::Medium {
                close_rail(CloseReason::Resize);
            }
            if class == WindowClass::Compact {
                close_notifications(CloseReason::Resize);
            } else if popover_open.get_untracked() {
                place_notifications(popover);
            }
        });
        on_cleanup(move || listener.remove());
        observe_notification_text(text_probe, large_text, close_notifications);
        Effect::new(move |_| {
            if session.notification_scope.get().is_none() {
                close_notifications(CloseReason::Dismiss);
            }
        });
        Effect::new(move |was_inbox: Option<bool>| {
            let is_inbox = inbox_route.get();
            if was_inbox == Some(true)
                && !is_inbox
                && location
                    .pathname
                    .with_untracked(|path| matches!(segments(path)[..], [] | ["desk"] | ["me"]))
            {
                request_animation_frame(restore_inbox_focus);
            }
            is_inbox
        });
    }

    let active =
        move |destination: Destination| Signal::derive(move || current.get() == Some(destination));
    let notification_name = Signal::derive(move || badge.get().trigger_name("Thông báo"));
    let primary = move |modal: bool| {
        [Destination::Explore, Destination::Desk]
            .into_iter()
            .map(|destination| {
                let selected = Signal::derive(move || {
                    (!modal || rail_open.get()) && current.get() == Some(destination)
                });
                (destination.nav(), selected)
            })
            .collect::<Vec<_>>()
    };
    // #1298: only a live Moderator of works has this item. It follows Bàn viết in the rail; the
    // four tabs of the mobile bar stay as they are and Tài khoản stands for its pages there.
    let reviews = Memo::new(move |_| session.standing.with(crate::pages::moderation::can_review));
    let review_item = move |modal: bool| {
        let selected = Signal::derive(move || {
            (!modal || rail_open.get()) && current.get() == Some(Destination::Moderation)
        });
        view! {
            <Show when=move || reviews.get()>
                <NavItem destination=Destination::Moderation.nav() active=selected />
            </Show>
        }
    };
    let toggle = Callback::new(move |()| {
        // Match CSS at the time of activation, including clicks between resize and its event.
        match current_window_class() {
            WindowClass::Compact => {}
            WindowClass::Medium => {
                if show_dialog(RAIL_MODAL, overlays, rail_modal, page_scroll) {
                    #[cfg(feature = "browser")]
                    {
                        focus_without_scroll(
                            document().get_element_by_id("navigation-expanded-toggle"),
                        );
                        restore_scroll(page_scroll);
                    }
                }
            }
            WindowClass::Expanded => {
                let shown = NavLayout::resolve(
                    WindowClass::Expanded,
                    context.get_untracked(),
                    appearance.rail.get_untracked(),
                );
                if let Some(next) = shown.next_preference() {
                    appearance.set_navigation_rail(next);
                }
            }
        }
    });

    let ui_lang = Signal::derive(reading_language::current_code);
    let skip_label = TextProp::from(move || reading_language::copy(CopyKey::NavSkip).to_owned());
    let nav_label = || reading_language::copy(CopyKey::NavMain);
    let item_label = Callback::new(move |key: String| match key.as_str() {
        "explore" => reading_language::copy(CopyKey::NavExplore).to_owned(),
        "desk" => "Bàn viết".to_owned(),
        "notifications" => "Thông báo".to_owned(),
        _ => "Tài khoản".to_owned(),
    });
    let item_lang = Callback::new(move |key: String| match key.as_str() {
        "explore" => Some(reading_language::current_code()),
        _ => Some("vi"),
    });

    view! {
        <AdaptiveScaffold
            id="shell"
            main_id="noi-dung"
            skip_label=skip_label
            skip_lang=ui_lang
            context=context
            rail=move || view! {
                <div class="contents" data-nosnippet="">
                    <NavigationRail
                        id="navigation"
                        label="Không gian Vink"
                        nav_label=nav_label
                        nav_lang=ui_lang
                        expanded=Signal::derive(move || match window_class.get() {
                            WindowClass::Medium => rail_open.get(),
                            _ => layout.get().rail_expanded(),
                        })
                        modal_controls=Signal::derive(move || (window_class.get() == WindowClass::Medium).then_some(RAIL_MODAL))
                        expand_label="Mở rộng điều hướng"
                        collapse_label="Thu gọn điều hướng"
                        on_toggle=toggle
                        destinations=primary(false)
                        item_label=item_label
                        item_lang=item_lang
                        utility=move || view! { {review_item(false)} <RailBell current=notifications_active.into() open=popover_open.into()
                            page_only on_open=open_notifications /> }
                        account=move || view! {
                            {language_trigger("language-rail")}
                            <AccountLink guest=guest.into() current=active(Destination::Me) />
                        }
                    />
                </div>
                <script inner_html=rail_bootstrap(context.get_untracked())></script>
            }
            bar=move || view! {
                <div class="contents" data-nosnippet="">
                    <BottomNavigation
                        id="bottom-navigation"
                        label="Điều hướng mobile"
                        destinations=primary(false)
                        item_label=item_label
                        item_lang=item_lang
                        trailing=move || view! {
                            <Show when=move || notifications.available()>
                                <NavItem destination=Destination::Notifications.nav() active=notifications_active
                                    active_icon=IconName::Notifications accessible_label=notification_name
                                    badge=move || view! { <NotificationBadge state=badge /> } />
                            </Show>
                            <AccountLink guest=guest.into() current=Signal::derive(move || match current.get() {
                                Some(Destination::Me) => true,
                                Some(Destination::Moderation) => reviews.get(),
                                _ => false,
                            }) />
                        }
                    />
                </div>
            }
            overlays=move || view! {
                <div class="contents" data-nosnippet="">
                    {language_dialog.run()}
                    <span class="vk-notif-text-probe" aria-hidden="true" node_ref=text_probe></span>
                    <ShellDialog id=POPOVER class="vk-notif-popover" label="Thông báo"
                        labelledby="notification-popover-title"
                        dialog=popover on_close=Callback::new(move |reason| { close_notifications(reason); })>
                        <InboxPopover open=popover_open.into() on_close=Callback::new(move |()| { close_notifications(CloseReason::Dismiss); }) />
                    </ShellDialog>
                    <ShellDialog id=RAIL_MODAL class="vk-rail-modal m-0 p-0 [border:0] [max-inline-size:100%] [max-block-size:100%]" label="Điều hướng chính"
                        dialog=rail_modal on_close=Callback::new(move |reason| { close_rail(reason); })>
                        <NavigationRail
                            id="navigation-expanded"
                            label="Không gian Vink"
                            nav_label=nav_label
                            nav_lang=ui_lang
                            expanded=Signal::stored(true)
                            expand_label="Mở rộng điều hướng"
                            collapse_label="Thu gọn điều hướng"
                            on_toggle=Callback::new(move |()| { close_rail(CloseReason::Dismiss); })
                            destinations=primary(true)
                            item_label=item_label
                            item_lang=item_lang
                            utility=move || review_item(true)
                            account=move || view! {
                                {language_trigger("language-expanded")}
                                <AccountLink guest=guest.into()
                                    current=Signal::derive(move || rail_open.get() && current.get() == Some(Destination::Me)) />
                            }
                        />
                    </ShellDialog>
                </div>
            }
        >
            {children()}
        </AdaptiveScaffold>
    }
}

#[cfg(feature = "browser")]
fn restore_inbox_focus() {
    let document = document();
    // A user navigating away with a tab already has a visible navigation focus target.
    if document.active_element().is_some_and(|element| {
        element
            .closest("#bottom-navigation")
            .ok()
            .flatten()
            .is_some()
    }) {
        return;
    }
    let mobile_selector = format!(
        "#bottom-navigation [data-destination='{}']",
        Destination::Notifications.key()
    );
    let trigger = document
        .query_selector(&mobile_selector)
        .ok()
        .flatten()
        .into_iter()
        .chain(document.get_element_by_id(BELL))
        .find(|entry| entry.get_bounding_client_rect().width() > 0.0)
        .or_else(|| document.get_element_by_id("noi-dung"));
    focus_without_scroll(trigger);
}

/// The confirmed member's display name, trimmed; `None` until the session is Active.
fn account_name() -> Memo<Option<String>> {
    let session = crate::account::Session::current();
    Memo::new(move |_| match session.standing.get() {
        crate::session::Standing::Active(profile) if session.profile_scope.get().is_some() => {
            let name = profile.display_name.trim();
            (!name.is_empty()).then(|| name.to_owned())
        }
        _ => None,
    })
}

#[component]
fn AccountLink(guest: Signal<bool>, current: Signal<bool>) -> impl IntoView {
    let sign_in_open = crate::api::sign_in_open();
    let (label, icon) = if sign_in_open {
        ("Đăng nhập", IconName::Login)
    } else {
        ("Tài khoản", IconName::Person)
    };
    move || {
        if guest.get() {
            let visible = Signal::derive(move || {
                if sign_in_open {
                    reading_language::copy(CopyKey::NavSignIn).to_owned()
                } else {
                    label.to_owned()
                }
            });
            let lang = Signal::derive(move || {
                if sign_in_open {
                    reading_language::current_code()
                } else {
                    "vi"
                }
            });
            view! {
                <NavItem destination=NavDestination::new(Destination::Me.key(), label, icon, ME_PATH)
                    active=current visible_label=visible accessible_label=visible label_lang=lang />
            }
            .into_any()
        } else {
            // The member's own name replaces the generic label once the session confirms it;
            // the accessible name keeps the destination and contains the visible name.
            let destination = Destination::Me.nav();
            let generic = destination.label.clone();
            let name = account_name();
            let visible = Signal::derive({
                let generic = generic.clone();
                move || name.get().unwrap_or_else(|| generic.clone())
            });
            let accessible = Signal::derive(move || {
                name.get()
                    .map_or_else(|| generic.clone(), |name| format!("{name}, {generic}"))
            });
            view! {
                <NavItem destination active=current visible_label=visible accessible_label=accessible
                    leading=move || view! { <AccountAvatar navigation=true /> } />
            }
            .into_any()
        }
    }
}

#[component]
fn ShellDialog(
    id: &'static str,
    class: &'static str,
    label: &'static str,
    #[prop(optional)] labelledby: Option<&'static str>,
    #[prop(optional)] describedby: Option<&'static str>,
    #[prop(optional)] lang: Option<Signal<&'static str>>,
    dialog: NodeRef<html::Dialog>,
    on_close: Callback<CloseReason>,
    children: Children,
) -> impl IntoView {
    view! {
        <dialog id=id class=class aria-label=labelledby.is_none().then_some(label) aria-labelledby=labelledby data-testid=id node_ref=dialog
            aria-describedby=describedby lang=move || lang.map(|lang| lang.get())
            on:keydown=move |event| trap_dialog_tab(event, dialog)
            on:cancel=move |event: leptos::ev::Event| {
                event.prevent_default();
                on_close.run(CloseReason::Escape);
            }
            on:close=move |_| {
                // Ignore a queued native close if the same dialog has already reopened.
                if dialog.get_untracked().is_none_or(|node| !node.open()) {
                    on_close.run(CloseReason::Dismiss);
                }
            }
            on:click=move |event: leptos::ev::MouseEvent| {
                #[cfg(feature = "browser")]
                if event.target() == event.current_target() && let Some(dialog) = dialog.get_untracked() {
                    let rect = dialog.get_bounding_client_rect();
                    let (x, y) = (f64::from(event.client_x()), f64::from(event.client_y()));
                    if x < rect.left() || x >= rect.right() || y < rect.top() || y >= rect.bottom() {
                        on_close.run(CloseReason::Outside);
                    }
                }
                #[cfg(not(feature = "browser"))]
                let _ = event;
            }
        >{children()}</dialog>
    }
}

/// Keep keyboard traversal inside the dialog even when a browser would send an edge Tab to
/// its own chrome. Unchecked radios are one native tab stop with the checked option.
fn trap_dialog_tab(event: leptos::ev::KeyboardEvent, dialog: NodeRef<html::Dialog>) {
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::JsCast;
        if event.key() != "Tab" {
            return;
        }
        let Some(dialog) = dialog.get_untracked() else {
            return;
        };
        let Ok(stops) =
            dialog.query_selector_all("button:not(:disabled), input:checked, a[href], summary")
        else {
            return;
        };
        let (Some(first), Some(last), Some(active)) = (
            stops.item(0),
            stops.item(stops.length().saturating_sub(1)),
            document().active_element(),
        ) else {
            return;
        };
        let target = if event.shift_key()
            && (first.is_same_node(Some(&active)) || active.id() == "notification-popover-title")
        {
            Some(last)
        } else if !event.shift_key() && last.is_same_node(Some(&active)) {
            Some(first)
        } else {
            None
        };
        if let Some(target) = target.and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) {
            event.prevent_default();
            let _ = target.focus();
        }
    }
    #[cfg(not(feature = "browser"))]
    let _ = (event, dialog);
}

fn show_dialog(
    id: &'static str,
    overlays: RwSignal<OverlayLayer>,
    dialog: NodeRef<html::Dialog>,
    page_scroll: StoredValue<f64>,
) -> bool {
    #[cfg(feature = "browser")]
    {
        if let Some(dialog) = dialog.get_untracked().filter(|node| !node.open())
            && document()
                .query_selector("dialog:modal")
                .is_ok_and(|modal| modal.is_none())
            && overlays
                .try_update(|layer| layer.open(id))
                .is_some_and(|result| result.is_ok())
        {
            page_scroll.set_value(window().scroll_y().unwrap_or_default());
            if dialog.show_modal().is_ok() {
                return true;
            }
            overlays.update(|layer| {
                layer.close(id, CloseReason::Dismiss);
            });
        }
    }
    #[cfg(not(feature = "browser"))]
    let _ = (id, overlays, dialog, page_scroll);
    false
}

fn close_dialog(
    id: &'static str,
    reason: CloseReason,
    overlays: RwSignal<OverlayLayer>,
    dialog: NodeRef<html::Dialog>,
    trigger: &'static str,
    page_scroll: StoredValue<f64>,
) -> bool {
    let closed = overlays
        .try_update(|layer| layer.close(id, reason))
        .flatten();
    let Some(closed) = closed else {
        return false;
    };
    if let Some(dialog) = dialog.get_untracked() {
        dialog.close();
    }
    #[cfg(feature = "browser")]
    {
        let trigger = document()
            .get_element_by_id(trigger)
            .filter(|node| node.get_bounding_client_rect().width() > 0.0);
        let target = match closed.reason.focus_return(trigger.is_some()) {
            vink_ui::FocusReturn::Trigger => trigger,
            vink_ui::FocusReturn::Leave => return true,
            vink_ui::FocusReturn::Main => document().get_element_by_id("noi-dung"),
        };
        focus_without_scroll(target);
        restore_scroll(page_scroll);
    }
    #[cfg(not(feature = "browser"))]
    let _ = (closed, trigger, page_scroll);
    true
}

#[cfg(feature = "browser")]
pub(crate) fn focus_without_scroll(target: Option<web_sys::Element>) {
    use wasm_bindgen::JsCast;
    if let Some(target) = target.and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = target.focus_with_options(&options);
    }
}

#[cfg(feature = "browser")]
fn restore_scroll(scroll: StoredValue<f64>) {
    window().scroll_to_with_x_and_y(window().scroll_x().unwrap_or_default(), scroll.get_value());
}

#[cfg(feature = "browser")]
fn place_notifications(dialog: NodeRef<html::Dialog>) -> bool {
    let Some(anchor) = document().get_element_by_id(BELL) else {
        return false;
    };
    let Some(rail) = document().get_element_by_id("navigation") else {
        return false;
    };
    let Some(dialog) = dialog.get_untracked() else {
        return false;
    };
    let top = anchor.get_bounding_client_rect().top().max(12.0);
    let left = rail.get_bounding_client_rect().right() + 8.0;
    let style = web_sys::HtmlElement::style(&dialog);
    let _ = style.set_property("--vk-notif-anchor-top", &format!("{top}px"));
    let _ = style.set_property("--vk-notif-anchor-left", &format!("{left}px"));
    true
}

#[cfg(feature = "browser")]
fn observe_notification_text(
    probe: NodeRef<html::Span>,
    large: RwSignal<bool>,
    close: impl Fn(CloseReason) -> bool + Send + Sync + 'static,
) {
    use wasm_bindgen::{JsCast, closure::Closure};
    let observer = StoredValue::new_local(None);
    let close = Callback::new(move |reason| {
        close(reason);
    });
    Effect::new(move |_| {
        let Some(node) = probe.get() else {
            return;
        };
        let measure = move || {
            let is_large = node.get_bounding_client_rect().width() >= 24.0;
            if is_large {
                close.run(CloseReason::Resize);
            }
            large.set(is_large);
        };
        measure();
        let callback = Closure::<dyn FnMut()>::new(measure);
        if let Ok(resize) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
            if let Some(node) = probe.get_untracked() {
                resize.observe(&node);
            }
            observer.set_value(Some((resize, callback)));
        }
    });
    on_cleanup(move || {
        observer.try_update_value(|value| {
            if let Some((resize, _)) = value.take() {
                resize.disconnect();
            }
        });
    });
}

fn current_window_class() -> WindowClass {
    #[cfg(feature = "browser")]
    {
        let (medium, expanded) = WindowClass::CSS_PX;
        let at_least = |width| {
            window()
                .match_media(&format!("(min-width: {width}px)"))
                .ok()
                .flatten()
                .is_some_and(|media| media.matches())
        };
        if at_least(expanded) {
            WindowClass::Expanded
        } else if at_least(medium) {
            WindowClass::Medium
        } else {
            WindowClass::Compact
        }
    }
    #[cfg(not(feature = "browser"))]
    WindowClass::Expanded
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        nav_destinations: Vec<NavCase>,
    }

    #[derive(Deserialize)]
    struct NavCase {
        path: String,
        destination: Option<String>,
        inbox_page: bool,
        editor_context: bool,
    }

    #[test]
    fn shared_fixture_nav_destinations_inbox_and_editor_context_match() {
        let data: Fixture = serde_json::from_str(include_str!(
            "../../../docs/architecture/canonical-urls-fixtures.json"
        ))
        .expect("canonical URLs fixture parses");
        assert!(!data.nav_destinations.is_empty());
        for case in &data.nav_destinations {
            let expected = match case.destination.as_deref() {
                Some("explore") => Some(Destination::Explore),
                Some("desk") => Some(Destination::Desk),
                Some("notifications") => Some(Destination::Notifications),
                Some("me") => Some(Destination::Me),
                Some("moderation") => Some(Destination::Moderation),
                None => None,
                other => panic!("unexpected destination {other:?} for {}", case.path),
            };
            assert_eq!(Destination::for_path(&case.path), expected, "{}", case.path);
            assert_eq!(is_inbox_page(&case.path), case.inbox_page, "{}", case.path);
            let expected_ctx = if case.editor_context {
                NavContext {
                    compact_rail: true,
                    hide_bar: true,
                }
            } else {
                NavContext::default()
            };
            assert_eq!(editor_context(&case.path), expected_ctx, "{}", case.path);
        }
    }

    /// `for_path` repeats the router's list. A route missing here leaves its page with no current
    /// tab; only these pages belong to no tab.
    #[test]
    fn every_route_marks_its_destination() {
        // The Nét list and its tab land together in #1522.
        const NO_TAB: [&str; 5] = [
            "/sketches/:id",
            "/sketches/:id/:slug",
            "/privacy",
            "/terms",
            "/:author/da-luu",
        ];
        let mut without = Vec::new();
        for tag in include_str!("lib.rs").split("<Route path=path!(\"").skip(1) {
            let (pattern, _) = tag.split_once("\") view=").unwrap();
            let path = pattern
                .split('/')
                .map(|part| if part.starts_with(':') { "@x" } else { part })
                .collect::<Vec<_>>()
                .join("/");
            if Destination::for_path(&path).is_none() {
                without.push(pattern);
            }
        }
        assert_eq!(without, NO_TAB);
    }

    #[test]
    fn readers_belong_to_explore_editors_to_desk_and_unknown_routes_to_none() {
        for (path, expected) in [
            ("/", Some(Destination::Explore)),
            (
                "/tac-pham/33333333-3333-4333-8333-333333333333",
                Some(Destination::Explore),
            ),
            (
                "/bo-suu-tap/33333333-3333-4333-8333-333333333333",
                Some(Destination::Explore),
            ),
            ("/the/ký-ức", Some(Destination::Explore)),
            ("/the/a/b", None),
            ("/desk", Some(Destination::Desk)),
            ("/desk/", Some(Destination::Desk)),
            ("/desk/collections", Some(Destination::Desk)),
            ("/desk/abc", Some(Destination::Desk)),
            ("/desk/abc/revisions/rev1", Some(Destination::Desk)),
            ("/me", Some(Destination::Me)),
            ("/me/saved", Some(Destination::Me)),
            ("/me/edit", Some(Destination::Me)),
            ("/settings", Some(Destination::Me)),
            ("/settings/account", Some(Destination::Me)),
            ("/settings/account/delete", Some(Destination::Me)),
            ("/settings/privacy", Some(Destination::Me)),
            ("/notifications/", Some(Destination::Notifications)),
            (
                "/notifications/comments/c1/1",
                Some(Destination::Notifications),
            ),
            (
                "/notifications/works/w1/endorsers/r1",
                Some(Destination::Notifications),
            ),
            ("/notifications/khac", None),
            // Prefixes and deeper paths are NotFound, not a lit tab.
            ("/desk-other", None),
            ("/desk/abc/revisions/r1/extra", None),
            ("/kiem-duyet", None),
            ("/kiem-duyet/ca/abc", None),
            ("/me/khac", None),
            ("/settings/khac", None),
            ("/tac-pham", None),
            ("/tac-pham/a/b", None),
            ("/kham-pha", None),
        ] {
            assert_eq!(Destination::for_path(path), expected, "{path}");
        }
    }

    #[test]
    fn compact_navigation_for_the_open_editor_and_sketch_reader() {
        for path in ["/desk/abc", "/sketches/abc", "/sketches/abc/net-thu"] {
            assert_eq!(
                editor_context(path),
                NavContext {
                    compact_rail: true,
                    hide_bar: true
                }
            );
        }
        for path in [
            "/",
            "/desk",
            "/desk/collections",
            "/desk/abc/revisions/r1",
            "/me",
            "/settings",
            "/tac-pham/a",
            "/desk-other/x",
        ] {
            assert_eq!(editor_context(path), NavContext::default(), "{path}");
        }
    }

    #[test]
    fn destinations_keep_the_locked_order_and_real_hrefs() {
        let hrefs: Vec<_> = [
            Destination::Explore,
            Destination::Desk,
            Destination::Notifications,
            Destination::Me,
        ]
        .into_iter()
        .map(|d| (d.nav().label, d.nav().href))
        .collect();
        assert_eq!(
            hrefs,
            [
                ("Khám phá".to_string(), "/".to_string()),
                ("Bàn viết".to_string(), "/desk".to_string()),
                ("Thông báo".to_string(), "/notifications".to_string()),
                ("Tài khoản".to_string(), "/me".to_string()),
            ]
        );
    }
}
