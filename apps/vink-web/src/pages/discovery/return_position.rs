//! Return-position and focus restoration owner for Khám phá (public lists and Following feed).
//! Pure matching and focus-guard rules are host-testable; DOM/history calls live under `browser`.

#[cfg(any(feature = "browser", test))]
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum ExploreRestore {
    Public,
    Feed {
        ticket: crate::read_lifecycle::ReadTicket<String>,
        anchor: Option<String>,
    },
}

/// Resolve the DOM row/landmark ID eligible for return restoration from a URL fragment or
/// a Following profile-return work hint. Unrelated fragments never trigger restoration.
#[cfg(any(feature = "browser", test))]
pub(super) fn resolve_restore_row(hash: &str, author_work: Option<&str>) -> Option<String> {
    let id = hash.trim_start_matches('#');
    if author_work.is_none() && id != "community-stream" && !id.starts_with("work-") {
        return None;
    }
    Some(author_work.map_or_else(|| id.to_owned(), |work| format!("work-{work}")))
}

/// Public reads may focus any settled row matching the URL anchor; Following feed reads only
/// focus the exact work confirmed by the server's scoped `around` response.
#[cfg(any(feature = "browser", test))]
pub(super) fn anchor_permitted(permit: &ExploreRestore, row_id: &str) -> bool {
    match permit {
        ExploreRestore::Public => true,
        ExploreRestore::Feed { anchor, .. } => anchor
            .as_ref()
            .is_some_and(|work| row_id.strip_prefix("work-") == Some(work.as_str())),
    }
}

/// Never steal focus or jump scroll when the reader has already moved focus to search or another
/// interactive control while the list was settling.
#[cfg(any(feature = "browser", test))]
pub(super) fn should_skip_focus(
    active_tag: &str,
    active_id: &str,
    fallback_heading: Option<&str>,
    active_is_row: bool,
    active_is_target: bool,
) -> bool {
    active_tag != "BODY"
        && active_id != "community-stream"
        && !fallback_heading.is_some_and(|id| active_id == id || active_id == "noi-dung")
        && !active_is_row
        && !active_is_target
}

#[cfg(feature = "browser")]
use crate::discovery::ExploreContext;
#[cfg(feature = "browser")]
use crate::profile_return::{
    clear_profile_return, has_profile_return, profile_return_href, profile_return_work,
    remember_feed_return,
};
#[cfg(feature = "browser")]
use leptos::prelude::*;
#[cfg(feature = "browser")]
use leptos_router::hooks::use_location;
#[cfg(feature = "browser")]
use wasm_bindgen::JsCast;

/// Scoped return handle provided by `ActiveFeed` and consumed by `WorkCardRow` without
/// coupling `work_row` to `feed`.
#[cfg(feature = "browser")]
#[derive(Clone, Copy)]
pub(super) struct FeedReturnScope(pub(super) Signal<Option<String>>);

#[cfg(feature = "browser")]
impl FeedReturnScope {
    pub(super) fn new(scope: Signal<Option<String>>) -> Self {
        Self(scope)
    }

    pub(super) fn remember(self, work: &str) {
        if let Some(scope) = self.0.try_get_untracked().flatten() {
            let _ = remember_feed_return(work, &scope);
        }
    }
}

/// Mark only the current history entry. A new tab/modifier click must not move it.
#[cfg(feature = "browser")]
pub(super) fn remember_public_position(
    event: &web_sys::MouseEvent,
    context: &ExploreContext,
    work_id: &str,
    navigate: &impl Fn(&str, leptos_router::NavigateOptions),
) -> bool {
    if !crate::pages::is_primary_link_click(event) {
        return false;
    }
    if let Ok(history) = window().history() {
        clear_profile_return();
        // Use the router's replace so its path stack also learns the row fragment. A raw
        // replaceState leaves the prior path in Leptos: Back doesn't pop Reader, so opening
        // that same Reader again may render its tree without pushing its URL.
        navigate(
            &context.href(Some(work_id)),
            leptos_router::NavigateOptions {
                replace: true,
                scroll: false,
                state: leptos_router::location::State::new(history.state().ok()),
                ..Default::default()
            },
        );
        true
    } else {
        false
    }
}

/// Restore a row fragment once for the settled route, not on background list refresh.
#[cfg(feature = "browser")]
pub(super) fn restore_public_position(stream: NodeRef<leptos::html::Section>, settled: Memo<bool>) {
    let ready = Signal::derive(move || settled.get().then_some(ExploreRestore::Public));
    restore_explore_position(stream, ready, None);
}

#[cfg(feature = "browser")]
pub(super) fn restore_explore_position(
    stream: NodeRef<leptos::html::Section>,
    ready: Signal<Option<ExploreRestore>>,
    private: Option<(&'static str, RwSignal<bool>)>,
) {
    let location = use_location();
    Effect::new(move |_| {
        let path = location.pathname.get();
        let query = location.search.get();
        let hash = location.hash.get();
        let fallback_heading = private.map(|(heading, _)| heading);
        let author_work = private.and_then(|_| profile_return_work());
        let author_href = author_work.as_ref().and_then(|_| profile_return_href());
        let Some(row_id) = resolve_restore_row(&hash, author_work.as_deref()) else {
            return;
        };
        let Some(permit) = ready.get() else {
            return;
        };
        let Some(stream) = stream.get() else {
            return;
        };
        let align = move || {
            let address = window().location();
            // Own the exact mounted result region and URL. Same row IDs can occur in
            // several queries, even when a stale callback sees the same path and hash.
            // A later author click can intentionally leave that row fragment in place.
            if !stream.is_connected()
                || ready.try_get_untracked().flatten().as_ref() != Some(&permit)
                || if fallback_heading.is_some() {
                    author_work != profile_return_work()
                } else {
                    has_profile_return()
                }
                || address.pathname().ok().as_deref() != Some(path.as_str())
                || address
                    .search()
                    .ok()
                    .as_deref()
                    .map(|s| s.trim_start_matches('?'))
                    != Some(query.as_str())
                || address.hash().ok().as_deref() != Some(hash.as_str())
            {
                return;
            }
            let allow_anchor = anchor_permitted(&permit, &row_id);
            let row = allow_anchor
                .then(|| document().get_element_by_id(&row_id))
                .flatten()
                .filter(|row| {
                    row.class_list().contains("vk-public-row") && stream.contains(Some(row))
                });
            let anchor = row.as_ref().and_then(|row| {
                let selector = if author_work.is_some() {
                    "a[data-profile-return]"
                } else {
                    ".vk-public-row__link"
                };
                row.query_selector(selector)
                    .ok()
                    .flatten()
                    .filter(|link| {
                        author_work.is_none() || link.get_attribute("href") == author_href
                    })
                    .and_then(|link| link.dyn_into::<web_sys::HtmlElement>().ok())
            });
            let fallback = match fallback_heading {
                Some(id) => stream
                    .query_selector("[data-explore-restore-heading]")
                    .ok()
                    .flatten()
                    .or_else(|| document().get_element_by_id(id))
                    .filter(|heading| stream.contains(Some(heading)))
                    .and_then(|heading| heading.dyn_into::<web_sys::HtmlElement>().ok()),
                None => Some(stream.clone().unchecked_into()),
            };
            let Some(target) = anchor.as_ref().or(fallback.as_ref()) else {
                return;
            };
            if let Some((_, completed)) = private {
                completed.set(true);
            }
            // The result may arrive after the reader has already focused search or another
            // control. Leave both their focus and viewport alone in that case.
            if document().active_element().is_some_and(|active| {
                should_skip_focus(
                    &active.tag_name(),
                    &active.id(),
                    fallback_heading,
                    row.as_ref().is_some_and(|row| row == &active),
                    target.is_same_node(Some(&active)),
                )
            }) {
                return;
            }
            if author_work.is_none()
                && let (Some(row), Some(_)) = (row, anchor.as_ref())
            {
                row.scroll_into_view();
            } else {
                target.scroll_into_view();
            }
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = target.focus_with_options(&options);
        };

        // A newly mounted result can still use the previous viewport's row sizes in its
        // first rendering opportunity. Align once after that layout has been painted.
        let pending = StoredValue::new(None);
        if let Ok(first) = request_animation_frame_with_handle(move || {
            pending.set_value(request_animation_frame_with_handle(align).ok());
        }) {
            pending.set_value(Some(first));
            on_cleanup(move || {
                if let Some(Some(frame)) = pending.try_get_value() {
                    frame.cancel();
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_lifecycle::{Intent, ReadOwner};

    #[test]
    fn restore_row_accepts_only_work_anchors_stream_or_feed_profile_return() {
        assert_eq!(
            resolve_restore_row("#work-abc", None).as_deref(),
            Some("work-abc")
        );
        assert_eq!(
            resolve_restore_row("#community-stream", None).as_deref(),
            Some("community-stream")
        );
        assert_eq!(resolve_restore_row("", None), None);
        assert_eq!(resolve_restore_row("#tim-kiem", None), None);
        assert_eq!(resolve_restore_row("#other", None), None);
        // Feed profile return overrides an arbitrary hash.
        assert_eq!(
            resolve_restore_row("#other", Some("w-42")).as_deref(),
            Some("work-w-42")
        );
    }

    #[test]
    fn anchor_permission_separates_public_and_scoped_feed_tickets() {
        assert!(anchor_permitted(&ExploreRestore::Public, "work-123"));
        let mut owner = ReadOwner::new("principal/1".to_owned());
        let ticket = owner.begin(Intent::Initial, None).unwrap();
        let matched = ExploreRestore::Feed {
            ticket: ticket.clone(),
            anchor: Some("123".into()),
        };
        let missing = ExploreRestore::Feed {
            ticket,
            anchor: None,
        };
        assert!(anchor_permitted(&matched, "work-123"));
        assert!(!anchor_permitted(&matched, "work-999"));
        assert!(!anchor_permitted(&matched, "community-stream"));
        assert!(!anchor_permitted(&missing, "work-123"));
    }

    #[test]
    fn focus_guard_never_steals_focus_from_search_or_other_controls() {
        // User typing in search or focused on another control keeps focus.
        assert!(should_skip_focus(
            "INPUT",
            "public-query",
            None,
            false,
            false
        ));
        assert!(should_skip_focus(
            "BUTTON",
            "open-tag-filters",
            Some("following-feed-heading"),
            false,
            false
        ));
        // Neutral body, stream landmark, fallback heading, or target/row itself may align.
        assert!(!should_skip_focus("BODY", "", None, false, false));
        assert!(!should_skip_focus(
            "SECTION",
            "community-stream",
            None,
            false,
            false
        ));
        assert!(!should_skip_focus(
            "MAIN",
            "noi-dung",
            Some("following-feed-heading"),
            false,
            false
        ));
        assert!(should_skip_focus("MAIN", "noi-dung", None, false, false));
        assert!(!should_skip_focus("LI", "work-1", None, true, false));
        assert!(!should_skip_focus("A", "", None, false, true));
    }
}
