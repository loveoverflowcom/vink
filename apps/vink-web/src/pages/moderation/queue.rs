//! The queue: oldest first, more pages as the reader nears the end, refreshed on return.
use super::state::{Joined, Queue as Loaded, Stage, stage, take};
use super::{Refused, Viewer, author, keep_fresh, title_or_untitled};
use crate::contract::ApiError;
use crate::contract::work_cases::WorkCase;
use crate::read_events::{WakePolicy, now};
use leptos::prelude::*;
use std::cell::RefCell;
use vink_patterns::{AuthorIdentity, TimeMode, Timestamp};
use vink_ui::{
    BackLink, Button, ButtonVariant, HeadingLevel, Icon, IconName, IconSize, LoadingView,
};

/// Where the reader left the queue: opaque IDs only, in memory, for the same session scope.
struct Left {
    scope: String,
    case: String,
    pages: usize,
}

thread_local! {
    static LEFT: RefCell<Option<Left>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    Idle,
    First,
    Refresh,
    More,
    FirstFailed,
    MoreFailed,
}

/// Reads up to `pages` pages as one list. A list that moved meanwhile starts over from its head.
async fn collect(pages: usize) -> Result<Loaded, ApiError> {
    let mut list = Loaded::first(crate::api::work_cases::page(None).await?);
    while list.pages < pages {
        let Some(cursor) = list.next.clone() else {
            break;
        };
        if list.join(crate::api::work_cases::page(Some(&cursor)).await?) == Joined::Restart {
            return Ok(Loaded::first(crate::api::work_cases::page(None).await?));
        }
    }
    Ok(list)
}

#[component]
pub(super) fn Queue(viewer: Viewer, refused: Refused) -> impl IntoView {
    let list = RwSignal::new(None::<Loaded>);
    let load = RwSignal::new(Load::First);
    let policy = StoredValue::new(WakePolicy::default());
    let latest = StoredValue::new(0u64);
    let viewer = StoredValue::new(viewer);
    let back = LEFT
        .with_borrow_mut(Option::take)
        .filter(|left| viewer.with_value(|viewer| viewer.scope == left.scope));

    let outcome = viewer.with_value(|viewer| take(&viewer.scope));
    let finished = outcome.is_some();

    let read = move |pages: usize, focus: Option<String>| {
        latest.update_value(|n| *n += 1);
        let ticket = latest.get_value();
        load.set(if list.with_untracked(Option::is_some) {
            Load::Refresh
        } else {
            Load::First
        });
        policy.update_value(WakePolicy::started);
        leptos::task::spawn_local(async move {
            let answer = collect(pages).await;
            // Also false once this page is gone: a late answer never reaches another viewer.
            if latest.try_get_value() != Some(ticket) {
                return;
            }
            policy.update_value(|policy| policy.settled(now(), answer.is_ok()));
            match answer {
                Ok(loaded) => {
                    if list.with_untracked(|old| old.as_ref() != Some(&loaded)) {
                        list.set(Some(loaded));
                    }
                    load.set(Load::Idle);
                    if let Some(id) = focus {
                        request_animation_frame(move || show_card(&id));
                    }
                }
                Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)) => {
                    refused.run(error);
                }
                Err(_) if list.with_untracked(Option::is_some) => load.set(Load::Idle),
                Err(_) => load.set(Load::FirstFailed),
            }
        });
    };
    let more = move || {
        let Some(cursor) = list.with_untracked(|l| l.as_ref().and_then(|l| l.next.clone())) else {
            return;
        };
        latest.update_value(|n| *n += 1);
        let ticket = latest.get_value();
        load.set(Load::More);
        leptos::task::spawn_local(async move {
            let answer = crate::api::work_cases::page(Some(&cursor)).await;
            if latest.try_get_value() != Some(ticket) {
                return;
            }
            match answer {
                Ok(page) => {
                    let joined = list
                        .try_update(|list| list.as_mut().map(|list| list.join(page)))
                        .flatten();
                    if joined == Some(Joined::Added) {
                        load.set(Load::Idle);
                    } else {
                        read(1, None);
                    }
                }
                Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)) => {
                    refused.run(error);
                }
                // The cursor no longer fits this list.
                Err(ApiError::Invalid { .. }) => read(1, None),
                Err(_) => load.set(Load::MoreFailed),
            }
        });
    };
    match back {
        // A finished case has no card to return to; its dialog holds the focus.
        Some(left) => read(left.pages, (!finished).then_some(left.case)),
        None => read(1, None),
    }
    keep_fresh(policy, move || {
        if matches!(
            load.get_untracked(),
            Load::Idle | Load::MoreFailed | Load::FirstFailed
        ) {
            let pages = list.with_untracked(|l| l.as_ref().map_or(1, |l| l.pages));
            read(pages, None);
        }
    });

    let end = NodeRef::<leptos::html::Div>::new();
    near(
        end,
        move || {
            load.get() == Load::Idle && list.with(|l| l.as_ref().is_some_and(|l| l.next.is_some()))
        },
        more,
    );

    let ids = Memo::new(move |_| {
        list.with(|list| {
            list.as_ref().map(|list| {
                list.items
                    .iter()
                    .map(|case| case.id.clone())
                    .collect::<Vec<_>>()
            })
        })
    });
    let open = move |id: String| {
        let pages = list.with_untracked(|l| l.as_ref().map_or(1, |l| l.pages));
        let scope = viewer.with_value(|viewer| viewer.scope.clone());
        LEFT.set(Some(Left {
            scope,
            case: id,
            pages,
        }));
    };
    let ready = Memo::new(move |_| ids.with(Option::is_some));
    view! {
        {outcome.map(|finished| view! { <super::outcome::OutcomeDialog finished /> })}
        <header class="vk-mod-head">
            <div class="vk-mod-compact-only"><BackLink attr:id="mod-queue-back" href=crate::routes::ME_PATH.to_owned() label="Tài khoản" /></div>
            <h1 id="mod-queue-title" class="vk-ui-heading vk-ui-type-page-title" tabindex="-1">"Kiểm duyệt"</h1>
        </header>
        <Show when=move || ready.get() fallback=move || view! {
            <Show when=move || load.get() == Load::FirstFailed fallback=|| view! {
                <crate::ui::PendingRead label="Đang tải hàng chờ…" shape=vink_ui::SkeletonShape::Card />
            }>
                <crate::ui::empty_state::ReadFailure message="Chưa tải được hàng chờ."
                    retry=Callback::new(move |()| read(1, None)) />
            </Show>
        }>
            <Show when=move || ids.with(|ids| ids.as_ref().is_some_and(|ids| !ids.is_empty())) fallback=|| view! {
                <crate::ui::empty_state::EmptyState icon=IconName::VerifiedUserOutline
                    heading=HeadingLevel::H2 title="Không có bài chờ duyệt" announce=true />
            }>
                <ul id="mod-queue-list" class="vk-mod-list">
                    <For each=move || ids.get().unwrap_or_default() key=Clone::clone children=move |id| {
                        let key = id.clone();
                        let case = Memo::new(move |_| list.with(|list| {
                            list.as_ref()?.items.iter().find(|case| case.id == key).cloned()
                        }));
                        let opened = id.clone();
                        view! {
                            <li id=card_id(&id) class="vk-mod-card">
                                {move || case.get().map(|case| view! {
                                    <Card case viewer open=Callback::new({ let id = opened.clone(); move |()| open(id.clone()) }) />
                                })}
                            </li>
                        }
                    } />
                </ul>
                <div class="vk-mod-end" node_ref=end>
                    {move || match load.get() {
                        Load::More => view! { <LoadingView label="Đang tải thêm" /> }.into_any(),
                        Load::MoreFailed => view! {
                            <p role="alert">"Chưa tải được phần tiếp theo."</p>
                            <Button id="mod-queue-more-retry" variant=ButtonVariant::Tonal leading=IconName::Refresh
                                on_press=move |_| more()>"Thử lại"</Button>
                        }.into_any(),
                        _ if list.with(|l| l.as_ref().is_some_and(|l| l.next.is_none())) => view! {
                            <p id="mod-queue-end">"Đã hết danh sách"</p>
                        }.into_any(),
                        _ => ().into_any(),
                    }}
                </div>
            </Show>
        </Show>
    }
}

fn card_id(id: &str) -> String {
    format!("mod-case-{id}")
}

/// Back from a case: return to its card, or to the page title when it has left the queue.
fn show_card(id: &str) {
    use wasm_bindgen::JsCast;
    let card = document()
        .get_element_by_id(&card_id(id))
        .and_then(|card| card.query_selector("a").ok().flatten());
    let target = card.or_else(|| document().get_element_by_id("mod-queue-title"));
    if let Some(target) = target.and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = target.focus();
    }
}

/// Calls `run` when `node` comes within one screen of the viewport while `wanted` holds.
fn near(
    node: NodeRef<leptos::html::Div>,
    wanted: impl Fn() -> bool + 'static,
    run: impl Fn() + Copy + 'static,
) {
    use wasm_bindgen::{JsCast, closure::Closure};
    Effect::new(move |_| {
        let Some(node) = node.get().filter(|_| wanted()) else {
            return;
        };
        let seen = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            let close = entries.iter().any(|entry| {
                entry
                    .dyn_into::<web_sys::IntersectionObserverEntry>()
                    .is_ok_and(|entry| entry.is_intersecting())
            });
            if close {
                run();
            }
        });
        let options = web_sys::IntersectionObserverInit::new();
        options.set_root_margin("0px 0px 100% 0px");
        if let Ok(observer) =
            web_sys::IntersectionObserver::new_with_options(seen.as_ref().unchecked_ref(), &options)
        {
            observer.observe(&node);
            let held = send_wrapper::SendWrapper::new((observer, seen));
            on_cleanup(move || held.take().0.disconnect());
        }
    });
}

#[component]
fn Card(case: WorkCase, viewer: StoredValue<Viewer>, open: Callback<()>) -> impl IntoView {
    let stage = viewer
        .with_value(|viewer| stage(&case.state, case.claimed_by.as_deref(), &viewer.principal));
    let pill = match stage {
        Stage::Mine => Some(("mine", IconName::Check, "Bạn đang duyệt")),
        Stage::Other => Some(("other", IconName::Person, "Người khác đang duyệt")),
        Stage::Escalated => Some(("escalated", IconName::VerifiedUser, "Đã chuyển Admin")),
        Stage::Free | Stage::Done => None,
    };
    let author = author(&case.author_name, case.avatar.as_ref(), &case.created_at);
    view! {
        <h2 class="vk-mod-card__title wrap-anywhere">
            <a href=crate::routes::moderation_case_href(&case.id) on:click=move |event| {
                if crate::pages::is_primary_link_click(&event) {
                    open.run(());
                }
            }>{title_or_untitled(case.title.as_deref())}</a>
        </h2>
        <div class="vk-mod-card__meta">
            <Timestamp instant=case.created_at.clone() mode=TimeMode::Social context="Gửi duyệt" />
            {pill.map(|(kind, icon, label)| view! {
                <span class="vk-mod-pill" data-kind=kind><Icon name=icon size=IconSize::Small />{label}</span>
            })}
        </div>
        {case.excerpt.map(|text| view! { <p class="vk-mod-card__excerpt wrap-anywhere">{text}</p> })}
        <div class="vk-mod-card__author"><AuthorIdentity author is_bot={case.author_kind.as_deref() == Some("bot")} /></div>
    }
}
