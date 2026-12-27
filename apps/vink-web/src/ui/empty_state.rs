//! App-owned Empty State composition; callers keep read/create/focus and announcement ownership.
//!
//! Placement (#558): a full-size state centres itself in the free block space of its owner
//! (Desk index, Explore, or a page marked `.vk-state-page`, optionally through one
//! `.vk-state-slot`). A `compact` state belongs to a region that stays in normal flow
//! (a dialog, the inbox, a profile list) and never turns `.vk-main` into a flex column.
//! A `region` state (#587) also stays in its region's normal flow, but keeps the full-size
//! artwork → sentence group (the public profile's true-empty works, the Reader's empty discussion).
mod literary;

use leptos::prelude::*;

pub use literary::EmptyArtwork;

// Native Tab can leave an already-visible link behind the fixed bottom navigation.
// Scroll only a focused recovery control that actually intersects that navigation.
fn reveal_recovery(_event: leptos::ev::FocusEvent) {
    #[cfg(feature = "browser")]
    {
        let control = event_target::<leptos::web_sys::Element>(&_event);
        request_animation_frame(move || {
            if document().active_element().as_ref() != Some(&control) {
                return;
            }
            if let Some(bar) = document().get_element_by_id("bottom-navigation") {
                let bounds = bar.get_bounding_client_rect();
                let overlap = control.get_bounding_client_rect().bottom() - bounds.top();
                if bounds.height() > 0.0 && overlap > 0.0 {
                    // Leave room for the focus outline on the scrollable page.
                    window().scroll_by_with_x_and_y(0.0, overlap.ceil() + 8.0);
                }
            }
        });
    }
}

/// One decoration (artwork, icon or none), an HTML title/message and real caller-owned actions.
/// `announce` makes the text group (title + message, never the actions) one polite status;
/// opt in only when the caller has no other result announcement.
#[component]
pub fn EmptyState(
    #[prop(optional)] artwork: Option<EmptyArtwork>,
    #[prop(optional)] icon: Option<vink_ui::IconName>,
    #[prop(default = vink_ui::HeadingLevel::H3)] heading: vink_ui::HeadingLevel,
    #[prop(optional, into)] title: Option<TextProp>,
    /// A named page heading can also receive focus from the route's navigation owner.
    #[prop(optional)]
    title_id: Option<&'static str>,
    #[prop(optional, into)] message: Option<TextProp>,
    #[prop(optional)] announce: bool,
    /// Announce a failed read immediately, keeping retry outside the live region.
    #[prop(optional)]
    alert: bool,
    /// Region-local state in normal flow: smaller decoration and rhythm.
    #[prop(optional)]
    compact: bool,
    /// Region-local state in normal flow that may carry artwork with its own breathing room;
    /// excluded from the page-centring chain like `compact` (#587). Never both.
    #[prop(optional)]
    region: bool,
    /// Stable caller hook (test id or legacy selector); never a style override.
    #[prop(optional)]
    id: Option<&'static str>,
    #[prop(optional)] hook: Option<&'static str>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    debug_assert!(
        !(compact && region),
        "a region Empty State is the in-flow variant with artwork, not a compact one"
    );
    let placement = if compact {
        " vk-empty-state--compact"
    } else if region {
        " vk-empty-state--region"
    } else {
        ""
    };
    let class = match hook {
        None => format!("vk-empty-state{placement}"),
        Some(hook) => format!("vk-empty-state{placement} {hook}"),
    };
    let decoration = if let Some(artwork) = artwork {
        Some(artwork.render())
    } else {
        icon.map(|name| {
            view! {
                <span class="vk-empty-state__icon"><vink_ui::Icon name /></span>
            }
            .into_any()
        })
    };
    view! {
        <div class=class id=id data-nosnippet="">
            {decoration}
            <div class="vk-empty-state__text" role=if alert { Some("alert") } else { announce.then_some("status") } aria-atomic=(announce || alert).then_some("true")>
                {title.map(|title| view! { <vink_ui::Heading class:vk-empty-state__title=true
                    level=heading role=vink_ui::TypeRole::Title attr:id=title_id attr:tabindex=title_id.map(|_| "-1")>{move || title.get()}</vink_ui::Heading> })}
                {message.map(|message| view! { <p class="vk-empty-state__message">{move || message.get()}</p> })}
            </div>
            {children.map(|children| view! { <div class="vk-empty-state__actions" on:focusin=reveal_recovery>{children()}</div> })}
        </div>
    }
}

/// A failed read with a caller-owned retry. Retained data stays next to an inline notice.
#[component]
pub(crate) fn ReadFailure(
    message: &'static str,
    retry: Callback<()>,
    #[prop(optional)] inline: bool,
    /// Some historical callers reconcile a write through this presentation.
    #[prop(optional)]
    write_retry: bool,
    #[prop(optional)] compact: bool,
    #[prop(optional, into)] state: Signal<vink_ui::ActionState>,
) -> AnyView {
    use vink_ui::{Button, ButtonVariant, HeadingLevel, IconName};
    if inline {
        return view! {
            <div data-nosnippet="" class="vk-read-failure vk-read-failure-inline">
                <p role="alert">{message}</p>
                {if write_retry {
                    view! { <Button variant=ButtonVariant::Text state on_press=move |_| retry.run(())>"Thử lại"</Button> }.into_any()
                } else {
                    view! { <Button variant=ButtonVariant::Text leading=IconName::Refresh state on_press=move |_| retry.run(())>"Thử lại"</Button> }.into_any()
                }}
            </div>
        }.into_any();
    }
    view! {
        <EmptyState compact hook="vk-read-failure" icon=IconName::Error heading=if compact { HeadingLevel::H3 } else { HeadingLevel::H2 }
            title=message alert=true>
            <Button variant=ButtonVariant::Tonal leading=IconName::Refresh state on_press=move |_| retry.run(())>"Thử lại"</Button>
        </EmptyState>
    }.into_any()
}

/// A recovery destination, independent of the browser history stack.
#[component]
pub(crate) fn ExploreRecovery(
    #[prop(default = "/".to_owned())] href: String,
    #[prop(default = "Về Khám phá".into(), into)] label: TextProp,
) -> impl IntoView {
    view! {
        <vink_ui::LinkButton href variant=vink_ui::ButtonVariant::Tonal leading=vink_ui::IconName::Explore
            leading_size=vink_ui::IconSize::Medium>
            {move || label.get()}
        </vink_ui::LinkButton>
    }
}

/// Shared presentation. The route keeps ownership of status, robots and cache headers.
#[component]
pub(crate) fn NotFoundContent(
    #[prop(default = "/".to_string())] return_href: String,
    #[prop(default = "not-found-title")] heading_id: &'static str,
    #[prop(optional)] reader_copy: bool,
) -> impl IntoView {
    use crate::reading_language::{self, CopyKey, Language};
    if reader_copy && reading_language::pilot_enabled() {
        let lang = Signal::derive(reading_language::current_code);
        let title =
            TextProp::from(move || reading_language::copy(CopyKey::ReaderNotFound).to_owned());
        let message =
            TextProp::from(move || reading_language::current().copy(CopyKey::ReaderCheckLink));
        let label = TextProp::from(move || {
            match reading_language::current() {
                Language::Vi => "Về Khám phá",
                Language::En => Language::En.copy(CopyKey::NavExplore),
            }
            .to_owned()
        });
        return view! {
            <leptos_meta::Title text=move || format!("{} — Vink", reading_language::copy(CopyKey::ReaderNotFound)) />
            <section class="vk-state-page" data-panel="error:not-found" aria-labelledby=heading_id lang=move || lang.get()>
                <EmptyState icon=vink_ui::IconName::Search heading=vink_ui::HeadingLevel::H1 title=title
                    title_id=heading_id message=message>
                    <ExploreRecovery href=return_href label=label />
                </EmptyState>
            </section>
        }.into_any();
    }
    view! {
        <leptos_meta::Title text="Không tìm thấy — Vink" />
        <section class="vk-state-page" data-panel="error:not-found" aria-labelledby=heading_id>
            <EmptyState icon=vink_ui::IconName::Search heading=vink_ui::HeadingLevel::H1 title="Không tìm thấy trang này."
                title_id=heading_id message="Hãy kiểm tra lại đường dẫn.">
                <ExploreRecovery href=return_href />
            </EmptyState>
        </section>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(view: impl FnOnce() -> AnyView) -> String {
        Owner::new().with(|| view().to_html())
    }

    #[test]
    fn not_found_keeps_one_native_destination_with_a_leading_decorative_compass() {
        let out =
            html(|| view! { <NotFoundContent return_href="/?q=tho".to_owned() /> }.into_any());
        let actions = out.split_once("vk-empty-state__actions").unwrap().1;
        let (link, _) = actions.split_once("</a>").unwrap();
        assert_eq!(actions.matches("<a ").count(), 1);
        assert!(link.contains("href=\"/?q=tho\""));
        let (_, glyph) = link.split_once("<svg").unwrap();
        let (svg, label) = glyph.split_once("</svg>").unwrap();
        assert!(
            svg.contains("data-icon=\"explore-outline\"") && svg.contains("aria-hidden=\"true\"")
        );
        assert!(label.contains("Về Khám phá"));
        assert!(out.contains("<h1") && out.contains("vk-ui-type-title"));
    }

    #[test]
    fn announce_covers_title_and_message_but_not_actions() {
        let out = html(|| {
            view! {
                <EmptyState title="Chưa có" message="Thử lại sau." announce=true>
                    <a href="/">"Về Khám phá"</a>
                </EmptyState>
            }
            .into_any()
        });
        let status = out.find("role=\"status\"").expect("status");
        let actions = out.find("vk-empty-state__actions").expect("actions");
        assert!(
            status < out.find("Chưa có").unwrap() && out.find("Thử lại sau.").unwrap() < actions,
            "{out}"
        );
        assert_eq!(out.matches("role=\"status\"").count(), 1, "{out}");
    }

    #[test]
    fn compact_artwork_is_decorative_and_keeps_the_message_in_html() {
        for artwork in [EmptyArtwork::Discussion, EmptyArtwork::FirstDraft] {
            let out = html(|| {
                view! { <EmptyState compact=true artwork message="Chưa có bài." /> }.into_any()
            });
            assert_eq!(out.matches("Chưa có bài.").count(), 1);
            assert!(!out.contains("vk-empty-state__icon") && !out.contains("role="));
            if artwork == EmptyArtwork::FirstDraft {
                assert!(out.contains("vink-empty-first-draft.webp") && out.contains("alt=\"\""));
                assert!(!out.contains("<svg"));
            } else {
                assert!(
                    out.contains("aria-hidden=\"true\"") && out.contains("focusable=\"false\"")
                );
                assert!(!out.contains("<img"));
            }
        }
    }

    #[test]
    fn compact_keeps_hooks_and_optional_message() {
        let out = html(|| {
            view! { <EmptyState compact=true id="relationship-empty" hook="vk-rel-empty"
            icon=vink_ui::IconName::PersonOutline message="Chưa có người theo dõi." /> }
            .into_any()
        });
        assert!(
            out.contains("class=\"vk-empty-state vk-empty-state--compact vk-rel-empty\""),
            "{out}"
        );
        assert!(out.contains("id=\"relationship-empty\""), "{out}");
        assert!(!out.contains("role=\"status\""), "{out}");
        let titled = html(|| {
            view! { <EmptyState heading=vink_ui::HeadingLevel::H1 title="Nội dung không còn khả dụng" /> }.into_any()
        });
        assert!(
            titled.contains("<h1") && !titled.contains("vk-empty-state__message"),
            "{titled}"
        );
    }

    #[test]
    fn region_keeps_artwork_in_flow_without_compact_or_page_placement() {
        let out = html(|| {
            view! { <EmptyState region=true artwork=EmptyArtwork::NoPublicWorks
            hook="vk-author-works-empty" message="Chưa có tác phẩm công khai." /> }
            .into_any()
        });
        assert!(
            out.contains("class=\"vk-empty-state vk-empty-state--region vk-author-works-empty\""),
            "{out}"
        );
        assert!(!out.contains("vk-empty-state--compact"), "{out}");
        assert!(
            out.contains("data-illustration=\"works\"")
                && out.contains("aria-hidden=\"true\"")
                && !out.contains("<img"),
            "{out}"
        );
        let art = out.find("data-illustration").unwrap();
        assert!(
            art < out.find("Chưa có tác phẩm công khai.").unwrap(),
            "{out}"
        );
        assert!(
            !out.contains("role=\"status\"") && !out.contains("<h"),
            "{out}"
        );
        let collections = html(|| {
            view! { <EmptyState region=true artwork=EmptyArtwork::NoCollections /> }.into_any()
        });
        assert!(
            collections.contains("data-illustration=\"collections\"")
                && collections.contains("aria-hidden=\"true\"")
        );
        let page = html(|| view! { <EmptyState message="x" /> }.into_any());
        assert!(page.contains("class=\"vk-empty-state\""), "{page}");
    }
}
