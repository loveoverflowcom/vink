use std::collections::HashMap;

use leptos::{prelude::*, task::spawn_local};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, Icon, IconName, IconSize,
    Link as UiLink,
};

use crate::{
    account::Session,
    api,
    contract::{ApiError, AuthorProjection, FeedResponse, WorkCard},
    discovery::{ExploreContext, author_search_href, encode},
    pages::ExploreRestore,
    read_lifecycle::{Intent, PageChain, ReadOwner, ReadTicket},
    ui::empty_state::{EmptyArtwork, EmptyState},
};

const CHECK_LIMIT: usize = 48;
const FEED_STATE_CLASS: &str = "vk-feed-state my-vk-6 grid justify-items-start gap-vk-3 [--vk-ui-control-radius:var(--vk-radius-control-56)]";

use crate::profile_return::{feed_return_scope, remember_feed_return};

#[derive(Clone, Copy)]
pub(in crate::pages::discovery) struct ReturnScope(Signal<Option<String>>);

impl ReturnScope {
    pub(in crate::pages::discovery) fn remember(self, work: &str) {
        if let Some(scope) = self.0.try_get_untracked().flatten() {
            let _ = remember_feed_return(work, &scope);
        }
    }
}

fn return_hint(hash: &str) -> Option<(String, String)> {
    let work = crate::pages::profile_return_work()
        .or_else(|| hash.strip_prefix("#work-").map(str::to_owned))?;
    let scope = feed_return_scope(&work)?;
    Some((work, scope))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Ready { has_following: bool },
    Unavailable,
    Expired,
    Restricted,
    Disabled,
    Restart,
}

struct Feed {
    owner: ReadOwner<String>,
    chain: PageChain,
    phase: Phase,
    works: Vec<WorkCard>,
    append_error: bool,
    refresh_error: bool,
    origin: Option<(String, String)>,
    return_scope: Option<String>,
}

impl Feed {
    fn reset(&mut self, phase: Phase) {
        self.owner.invalidate();
        self.chain = PageChain::default();
        self.phase = phase;
        self.works.clear();
        self.append_error = false;
        self.refresh_error = false;
        self.origin = None;
        self.return_scope = None;
    }

    fn recheck(works: &mut Vec<WorkCard>, checked: &[String], fresh: Vec<WorkCard>) {
        let mut by_id: HashMap<_, _> = fresh
            .into_iter()
            .map(|work| (work.work_id.clone(), work))
            .collect();
        works.retain_mut(|work| {
            if !checked.contains(&work.work_id) {
                return true;
            }
            if let Some(current) = by_id.remove(&work.work_id) {
                *work = current;
                true
            } else {
                false
            }
        });
    }

    fn fail(&mut self, intent: Intent, error: ApiError) {
        match error {
            ApiError::Unauthenticated => self.reset(Phase::Expired),
            ApiError::Forbidden | ApiError::FollowActorUnavailable => self.reset(Phase::Restricted),
            ApiError::NotFound => self.reset(Phase::Disabled),
            ApiError::Unavailable
            | ApiError::Network
            | ApiError::Unexpected {
                status: 408 | 429 | 500..=599,
            } if intent == Intent::Append
                || intent == Intent::Refresh && matches!(self.phase, Phase::Ready { .. }) =>
            {
                self.append_error = intent == Intent::Append;
                self.refresh_error = intent == Intent::Refresh;
                // Keep the retained rows, but a failed check cannot confirm their badges.
                for work in &mut self.works {
                    if let Some(AuthorProjection::Linked(author)) = &mut work.author {
                        author.is_moderator = None;
                    }
                }
            }
            _ => self.reset(Phase::Unavailable),
        }
    }
}

fn page_query(cursor: Option<&str>, around: Option<&str>, seen: &[String]) -> String {
    let mut pairs = Vec::new();
    if let Some(cursor) = cursor {
        pairs.push(format!("cursor={}", encode(cursor)));
    }
    if let Some(work) = around {
        pairs.push(format!("around={}", encode(work)));
    }
    if !seen.is_empty() {
        pairs.push(format!(
            "seen={}",
            seen.iter()
                .map(|id| encode(id))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if pairs.is_empty() {
        String::new()
    } else {
        format!("?{}", pairs.join("&"))
    }
}

/// Recover only when a control the user was on has actually disappeared. A late response
/// cannot move focus away from a new target or a subsequent route.
fn recover_removed_focus() {
    let Some(active) = document().active_element() else {
        return;
    };
    let Some(region) = document().get_element_by_id("community-stream") else {
        return;
    };
    if active == region || !region.contains(Some(&active)) {
        return;
    }
    request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        if !active.is_connected()
            && region.is_connected()
            && document()
                .active_element()
                .is_some_and(|current| current.tag_name() == "BODY")
            && let Ok(region) = region.dyn_into::<web_sys::HtmlElement>()
        {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = region.focus_with_options(&options);
        }
    });
}

#[component]
pub(super) fn ActiveFeed(
    scope: String,
    context: ExploreContext,
    restore: RwSignal<Option<ExploreRestore>>,
    return_completed: RwSignal<bool>,
) -> impl IntoView {
    let session = Session::current();
    let scope = StoredValue::new(scope);
    let feed = RwSignal::new(Feed {
        owner: ReadOwner::new(scope.get_value()),
        chain: PageChain::default(),
        phase: Phase::Loading,
        works: Vec::new(),
        append_error: false,
        refresh_error: false,
        origin: None,
        return_scope: None,
    });
    provide_context(ReturnScope(Signal::derive(move || {
        (session.profile_scope.get() == Some(scope.get_value()))
            .then(|| feed.with(|state| state.return_scope.clone()))
            .flatten()
    })));
    let live = move |ticket: &ReadTicket<String>| {
        session.profile_scope.try_get_untracked().flatten().as_ref() == Some(&ticket.scope)
            && feed.try_with_untracked(|state| state.owner.accepts(ticket)) == Some(true)
    };
    let location = leptos_router::hooks::use_location();
    let read = Callback::new(move |intent: Intent| {
        let Some(principal) = session.principal.get_untracked() else {
            return;
        };
        if session.profile_scope.get_untracked() != Some(scope.get_value()) {
            return;
        }
        let Some(ticket) = feed
            .try_update(|state| {
                let cursor = if intent == Intent::Append {
                    state.chain.next_cursor.clone()
                } else {
                    None
                };
                state.owner.begin(intent, cursor)
            })
            .flatten()
        else {
            return;
        };
        // A direct visit has no history target, so its restore callback never
        // runs. Do not treat every later wake as another first-page return.
        let hash = location.hash.get_untracked();
        let returning = intent != Intent::Append
            && !return_completed.get_untracked()
            && (hash == "#community-stream"
                || hash.starts_with("#work-")
                || crate::pages::profile_return_work().is_some());
        if returning {
            restore.set(None);
        }
        let around = returning.then(|| return_hint(&hash)).flatten().or_else(|| {
            feed.with_untracked(|state| state.origin.clone())
                .filter(|_| intent == Intent::Refresh && !returning)
        });
        let (depth, binding) =
            feed.with_untracked(|state| (state.chain.pages, state.return_scope.clone()));
        let checked = if intent == Intent::Append {
            feed.with_untracked(|state| {
                state
                    .works
                    .iter()
                    .map(|work| work.work_id.clone())
                    .collect()
            })
        } else {
            Vec::new()
        };
        feed.update(|state| state.append_error = false);

        spawn_local(async move {
            let mut batches = checked.chunks(CHECK_LIMIT);
            let first = batches.next().unwrap_or_default();
            let mut reply = None;
            // Long lists recheck their earlier cards in bounded batches before committing
            // the append. Normal pagination checks the existing cards in the same snapshot.
            for batch in batches {
                let result = api::load_following_feed(&page_query(None, None, batch), None).await;
                if !live(&ticket) {
                    return;
                }
                match result {
                    Ok((FeedResponse::Checked { viewer, retained }, _)) if viewer == principal => {
                        recover_removed_focus();
                        feed.update(|state| Feed::recheck(&mut state.works, batch, retained));
                    }
                    other => {
                        reply = Some(other);
                        break;
                    }
                }
            }
            let result = match reply {
                Some(result) => result,
                None => {
                    api::load_following_feed(
                        &page_query(
                            ticket.cursor.as_deref(),
                            around.as_ref().map(|(work, _)| work.as_str()),
                            first,
                        ),
                        around.as_ref().map(|(_, scope)| scope.as_str()),
                    )
                    .await
                }
            };
            if !live(&ticket) {
                return;
            }
            // A head is not a watermark for the tail. Rebuild from new cursors
            // under the same session ticket and publish the whole chain once.
            if intent == Intent::Refresh && !returning {
                let mut answer = result;
                let mut seen = Vec::new();
                let mut pages = PageChain::default();
                let mut fresh = Vec::new();
                let mut local = ReadOwner::new(());
                let mut page = local.begin(Intent::Initial, None).unwrap();
                loop {
                    match answer {
                        Ok((
                            FeedResponse::Page {
                                viewer,
                                has_following,
                                works,
                                next_cursor,
                                retained,
                            },
                            scope,
                        )) if viewer == principal => {
                            if binding.is_some() && scope != binding {
                                // The same principal can be using a new credential.
                                feed.update(|state| state.reset(Phase::Loading));
                                session.fence_profile();
                                return;
                            }
                            if !pages.accept_page(
                                &local,
                                &page,
                                works.iter().map(|w| w.work_id.clone()),
                                next_cursor,
                            ) {
                                feed.update(|state| state.reset(Phase::Restart));
                                return;
                            }
                            Feed::recheck(&mut fresh, &seen, retained);
                            fresh.extend(works);
                            local.finish(&page);
                            if pages.pages < depth
                                && let Some(cursor) = pages.next_cursor.clone()
                            {
                                page = local.begin(Intent::Append, Some(cursor.clone())).unwrap();
                                // Reconcile the most recent cards again in the next
                                // snapshot, within the existing HTTP batch limit.
                                seen = fresh
                                    .iter()
                                    .rev()
                                    .take(CHECK_LIMIT)
                                    .map(|w| w.work_id.clone())
                                    .collect();
                                answer = api::load_following_feed(
                                    &page_query(Some(&cursor), None, &seen),
                                    None,
                                )
                                .await;
                                if !live(&ticket) {
                                    return;
                                }
                                continue;
                            }
                            crate::pages::list_position::preserve(
                                "#following-cards > li",
                                "community-stream",
                            );
                            feed.update(|state| {
                                state.works = fresh;
                                state.chain = pages;
                                state.phase = Phase::Ready { has_following };
                                state.return_scope = scope;
                                state.refresh_error = false;
                                state.owner.finish(&ticket);
                            });
                        }
                        Ok((FeedResponse::Restart, _)) => {
                            feed.update(|state| state.reset(Phase::Restart))
                        }
                        Ok((other, _)) => {
                            feed.update(|state| state.reset(Phase::Loading));
                            if other.viewer().is_some_and(|viewer| viewer != principal) {
                                session.fence_profile();
                            } else {
                                feed.update(|state| state.reset(Phase::Unavailable));
                            }
                        }
                        Err(error) => {
                            crate::pages::list_position::preserve(
                                "#following-cards > li",
                                "community-stream",
                            );
                            feed.update(|state| {
                                // If the confirmed prefix changed, do not resurrect the
                                // superseded projection on a later network failure.
                                if !fresh.is_empty() && !state.works.starts_with(&fresh) {
                                    state.works = fresh;
                                    state.chain = pages;
                                }
                                state.fail(intent, error);
                                state.owner.finish(&ticket);
                            });
                        }
                    }
                    return;
                }
            }
            recover_removed_focus();
            let viewer_changed = result
                .as_ref()
                .ok()
                .and_then(|(page, _)| page.viewer())
                .is_some_and(|viewer| viewer != principal);
            let anchor = result.as_ref().ok().and_then(|(_, returned_scope)| {
                around.as_ref().and_then(|(work, scope)| {
                    (returned_scope.as_ref() == Some(scope)).then(|| work.clone())
                })
            });
            let settled = feed.try_update(|state| {
                match result {
                    Ok(_) if viewer_changed => state.reset(Phase::Loading),
                    Ok((
                        FeedResponse::Page {
                            has_following,
                            works,
                            retained,
                            next_cursor,
                            ..
                        },
                        return_scope,
                    )) => {
                        let ids = works.iter().map(|work| work.work_id.clone());
                        if !state
                            .chain
                            .accept_page(&state.owner, &ticket, ids, next_cursor)
                        {
                            state.fail(intent, ApiError::Unexpected { status: 200 });
                        } else {
                            if intent == Intent::Append {
                                Feed::recheck(&mut state.works, first, retained);
                                state.works.extend(works);
                            } else {
                                state.works = works;
                                state.origin = around.clone();
                            }
                            state.return_scope = return_scope;
                            state.phase = Phase::Ready { has_following };
                        }
                    }
                    Ok((FeedResponse::Restart, _)) => state.reset(Phase::Restart),
                    Ok((FeedResponse::Checked { .. }, _)) => {
                        state.fail(intent, ApiError::Unexpected { status: 200 })
                    }
                    Err(error) => state.fail(intent, error),
                }
                state.owner.finish(&ticket);
                matches!(
                    state.phase,
                    Phase::Ready { .. } | Phase::Expired | Phase::Restricted | Phase::Disabled
                )
            });
            if viewer_changed {
                session.fence_profile();
            } else if returning && settled == Some(true) {
                restore.set(Some(ExploreRestore::Feed { ticket, anchor }));
            }
        });
    });

    let restart = move || {
        restore.set(None);
        recover_removed_focus();
        feed.update(|state| state.reset(Phase::Loading));
        read.run(Intent::Restart);
    };
    Effect::new(move |_| read.run(Intent::Initial));
    super::super::super::follow::observe_changes(restart);
    super::super::super::profile::observe_changes(restart);
    let restored = StoredValue::new(false);
    crate::read_events::observe_lifecycle(move |hint| {
        if hint == crate::read_events::Hint::HistoryRestored {
            restored.set_value(true);
            restart();
        }
    });
    crate::read_events::observe_projection(move |force| {
        if restored.try_update_value(std::mem::take) == Some(true) {
            return;
        }
        if force {
            feed.update(|state| {
                if state.owner.in_flight_intent() == Some(Intent::Refresh) {
                    state.owner.invalidate();
                }
            });
        }
        read.run(Intent::Refresh);
    });
    // A frozen history document must never paint rows from before revalidation.
    let pagehide = window_event_listener(leptos::ev::pagehide, move |_| {
        restore.set(None);
        feed.update(|state| state.reset(Phase::Loading));
        if let Some(rows) = document().get_element_by_id("following-cards") {
            let _ = rows.set_attribute("hidden", "");
        }
    });
    on_cleanup(move || pagehide.remove());

    let phase = Memo::new(move |_| feed.with(|state| state.phase));
    let ids = Memo::new(move |_| {
        feed.with(|state| {
            state
                .works
                .iter()
                .map(|work| work.work_id.clone())
                .collect::<Vec<_>>()
        })
    });
    let appending = Memo::new(move |_| {
        feed.with(|state| state.owner.in_flight_intent() == Some(Intent::Append))
    });
    let refreshing = Signal::derive(move || {
        phase.get() != Phase::Loading
            && feed.with(|state| state.owner.in_flight_intent() == Some(Intent::Refresh))
    });
    let context = StoredValue::new(context);
    let can_append = Memo::new(move |_| feed.with(|state| state.chain.next_cursor.is_some()));
    view! {
        <div class="vk-feed-content" aria-busy=move || (phase.get() == Phase::Loading || appending.get() || refreshing.get()).to_string()>
            <crate::ui::RefreshProgress active=refreshing />
            {move || match phase.get() {
                Phase::Loading => view! { <crate::ui::PendingRead label="Đang tải tác phẩm…" shape=vink_ui::SkeletonShape::Card attr:data-feed-state="loading" /> }.into_any(),
                Phase::Ready { has_following: false } if ids.with(Vec::is_empty) =>
                    view! { <NoFollows /> }.into_any(),
                Phase::Ready { has_following: true } if ids.with(Vec::is_empty) => view! {
                    <div data-feed-state="no-works">
                        <EmptyState artwork=EmptyArtwork::NoResults announce=true
                            message="Chưa có tác phẩm từ các tác giả bạn theo dõi." />
                    </div>
                }.into_any(),
                Phase::Ready { .. } => ().into_any(),
                // A 401 already started a session check; its answer ends this mode for a
                // guest. Only a session that stays active reaches the ordinary retry.
                Phase::Expired if session.checking() => view! {
                    <crate::ui::PendingRead label="Đang kiểm tra phiên…" attr:data-feed-state="checking" />
                }.into_any(),
                Phase::Restricted => view! { <Restricted /> }.into_any(),
                Phase::Disabled => view! { <FeedOff /> }.into_any(),
                Phase::Expired | Phase::Restart | Phase::Unavailable => {
                    let cursor_expired = phase.get_untracked() == Phase::Restart;
                    view! {
                        <div class=FEED_STATE_CLASS data-feed-state=if cursor_expired { "restart" } else { "error" }>
                            <p class="m-0" role="alert">{if cursor_expired { "Danh sách đã thay đổi. Hãy tải lại từ đầu." }
                            else { "Chưa tải được tác phẩm đang theo dõi." }}</p>
                            <Button id="feed-restart" variant=ButtonVariant::Tonal
                                on_press=move |_| restart()>
                                {if cursor_expired { "Tải lại từ đầu" } else { "Thử lại" }}
                            </Button>
                        </div>
                    }.into_any()
                }
            }}
            <Show when=move || !ids.with(Vec::is_empty)>
                <ul class=super::super::EXPLORE_WORK_LIST_CLASS id="following-cards" role="list">
                    <For each=move || ids.get() key=Clone::clone children={
                        let context = context.get_value();
                        move |id| {
                            let row = id.clone();
                            let work = Memo::new(move |_| feed.with(|state| {
                                state.works.iter().find(|work| work.work_id == row).cloned()
                            }));
                            view! { <super::super::WorkCardRow work_id=id work context=context.clone()
                                cached_unverified=Signal::stored(false) /> }
                        }
                    } />
                </ul>
            </Show>
            <Show when=move || feed.with(|state| state.refresh_error)>
                <p role="alert" data-feed-state="refresh-error">"Chưa làm mới được. Bạn đang xem bản đã tải."</p>
                <Button id="feed-retry" variant=ButtonVariant::Tonal on_press=move |_| read.run(Intent::Refresh)>"Thử lại"</Button>
            </Show>
            <Show when=move || can_append.get()>
                <div class="my-vk-6">
                    <Button id="feed-load-more" variant=ButtonVariant::Tonal
                        state=Signal::derive(move || if appending.get() { ActionState::pending("Đang tải thêm") } else if refreshing.get() || feed.with(|s| s.refresh_error) { ActionState::Disabled { reason: None } } else { ActionState::Enabled })
                        on_press=move |_| read.run(Intent::Append)>"Tải thêm"</Button>
                    <Show when=move || feed.with(|state| state.append_error)>
                        <p role="alert" data-feed-state="append-error">"Chưa tải thêm được tác phẩm. Hãy thử lại."</p>
                    </Show>
                </div>
            </Show>
        </div>
    }
}

#[component]
fn NoFollows() -> impl IntoView {
    view! {
        <div class="vk-feed-no-follows" data-feed-state="no-follows">
            <span class="vk-empty-state__icon"><Icon name=IconName::PersonOutline /></span>
            <Heading id="following-feed-empty-heading" level=HeadingLevel::H2
                role=vink_ui::TypeRole::Title attr:tabindex="-1" attr:data-explore-restore-heading="">
                "Bạn chưa theo dõi tác giả nào."
            </Heading>
            <p class="vk-empty-state__message" role="status">"Khám phá những cây bút bạn yêu thích."</p>
            <a class=ButtonVariant::Tonal.classes() href=author_search_href("", None)>
                <Icon name=IconName::Search size=IconSize::Small />
                <span class="vk-ui-button__label">"Khám phá tác giả"</span>
            </a>
        </div>
    }
}

#[component]
fn Restricted() -> impl IntoView {
    view! {
        <div class=FEED_STATE_CLASS data-feed-state="restricted">
            <p class="m-0" role="status">"Tài khoản hiện chưa có quyền xem Đang theo dõi."</p>
            <UiLink href=crate::routes::ME_PATH>"Mở Tài khoản"</UiLink>
        </div>
    }
}

#[component]
fn FeedOff() -> impl IntoView {
    view! {
        <div class=FEED_STATE_CLASS data-feed-state="disabled">
            <p class="m-0" role="status">"Đang theo dõi hiện chưa khả dụng."</p>
            <UiLink href="/">"Khám phá tác phẩm"</UiLink>
        </div>
    }
}
