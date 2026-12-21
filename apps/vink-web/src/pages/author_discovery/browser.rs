use leptos::{prelude::*, task::spawn_local};
use vink_ui::{
    ActionState, Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, Icon, IconName, IconSize,
};
use wasm_bindgen::JsValue;

use super::{RESULTS_HEADING, SearchResults, rows};
use crate::account::Session;
use crate::api::{self, InvalidRead, LoadError};
use crate::contract::PublicAuthorPage;
use crate::contract::follow::{MembershipItem, ViewerRelationship};
use crate::follow_state::{FollowController, FollowEffect, FollowNotice, FollowPhase, FollowScope};
use crate::read_lifecycle::{Intent, PageChain, ReadOwner};
use crate::session::Standing;

use crate::profile_return::author_search_return_cursor;

pub(super) fn observe(
    cursor: RwSignal<Option<String>>,
    renew: impl Fn() + Copy + Send + Sync + 'static,
) {
    Effect::new(move |_| {
        if let Some(restored) = author_search_return_cursor()
            && cursor.get_untracked().as_ref() != Some(&restored)
        {
            cursor.set(Some(restored));
            renew();
        }
    });
    super::super::profile::observe_changes(renew);
    crate::read_events::observe_lifecycle(move |hint| {
        if hint == crate::read_events::Hint::HistoryRestored {
            renew();
        }
    });
}

pub(super) fn return_notice(
    resource: Resource<(u64, Result<PublicAuthorPage, LoadError>)>,
    cursor: RwSignal<Option<String>>,
    generation: RwSignal<u64>,
) -> RwSignal<bool> {
    let notice = RwSignal::new(false);
    Effect::new(move |_| {
        let generation = generation.get();
        let cursor = cursor.get();
        if notice.get_untracked() || !super::super::has_profile_return() {
            return;
        }
        // Appended rows return to their own page. Wait for it, including when the
        // first page was already in the hydrated document.
        if let Some(expected) = author_search_return_cursor()
            && cursor.as_deref() != Some(expected.as_str())
        {
            return;
        }
        let Some((stamp, Ok(page))) = resource.get() else {
            return;
        };
        if stamp != generation {
            return;
        }
        // Use the same id and href as profile navigation's focus restoration.
        // has_profile_return has already checked that the entry owns the current address.
        let Some((handle, href)) = author_search_return_target() else {
            return;
        };
        if !page
            .authors
            .iter()
            .any(|author| author.handle == handle && author.valid_href() == Some(href.as_str()))
        {
            notice.set(true);
        }
    });
    notice
}

fn author_search_return_target() -> Option<(String, String)> {
    fn property(value: &JsValue, key: &str) -> Option<JsValue> {
        js_sys::Reflect::get(value, &JsValue::from_str(key)).ok()
    }
    let state = window().history().ok()?.state().ok()?;
    let entry = property(&state, "vinkProfileReturn")?;
    let id = property(&entry, "id")?.as_string()?;
    let href = property(&entry, "href")?.as_string()?;
    Some((id.strip_prefix("search-author-")?.to_owned(), href))
}

pub(super) fn own_handle() -> Signal<Option<String>> {
    let session = Session::current();
    let own = RwSignal::new(None::<(String, String)>);
    Effect::new(move |_| {
        own.set(None);
        let Some(scope) = session.profile_scope.get() else {
            return;
        };
        spawn_local(async move {
            if let Ok(profile) = api::load_own_profile().await
                && session.profile_scope.try_get_untracked().flatten().as_ref() == Some(&scope)
                && session.principal.try_get_untracked().flatten().as_deref()
                    == Some(profile.principal_id.as_str())
            {
                own.try_set(Some((scope, profile.handle)));
            }
        });
    });
    Signal::derive(move || {
        let scope = session.profile_scope.get()?;
        own.with(|own| {
            own.as_ref()
                .filter(|(stored, _)| stored == &scope)
                .map(|(_, handle)| handle.clone())
        })
    })
}

#[derive(Clone, PartialEq)]
pub(super) struct Membership {
    scope: String,
    items: Vec<MembershipItem>,
}

pub(super) fn enhance(
    query: StoredValue<String>,
    results: RwSignal<SearchResults>,
) -> (impl Fn() -> bool + Copy, Signal<Option<Membership>>) {
    // Four hydrated pages (12 rows per page) fit in one Graph membership batch.
    // The same next link then opens a fresh page over GET.
    const MAX_HYDRATED_PAGES: usize = 4;
    let paging = RwSignal::new({
        let mut owner = ReadOwner::new(query.get_value());
        let mut chain = PageChain::default();
        if let Some(ticket) = owner.begin(Intent::Initial, None) {
            results.with_untracked(|state| {
                let handles = state.rows.iter().map(|row| row.author.handle.clone());
                chain.accept_page(&owner, &ticket, handles, state.next.clone());
            });
            owner.finish(&ticket);
        }
        (owner, chain)
    });
    let append = move || {
        if paging.with_untracked(|(_, chain)| chain.pages >= MAX_HYDRATED_PAGES) {
            return false;
        }
        let next = results.with_untracked(|state| state.next.clone());
        let Some(ticket) = paging
            .try_update(|(owner, _)| owner.begin(Intent::Append, next))
            .flatten()
        else {
            return true;
        };
        results.update(|state| {
            state.appending = true;
            state.append_error = None;
        });
        spawn_local(async move {
            let cursor = ticket.cursor.as_deref();
            let outcome = api::load_author_search(&ticket.scope, cursor).await;
            if paging.try_with_untracked(|(owner, _)| owner.accepts(&ticket)) != Some(true) {
                return;
            }
            let mut focus = None;
            results.update(|state| {
                state.appending = false;
                match outcome {
                    Ok(page) if page.authors.is_empty() => {
                        state.append_error = Some(LoadError::Invalid(InvalidRead::RestartCursor));
                    }
                    Ok(page) => {
                        let more = rows(page.authors, cursor);
                        let accepted = paging
                            .try_update(|(owner, chain)| {
                                chain.accept_page(
                                    owner,
                                    &ticket,
                                    more.iter().map(|row| row.author.handle.clone()),
                                    page.next_cursor.clone(),
                                )
                            })
                            .unwrap_or(false);
                        if accepted {
                            state.next = page.next_cursor;
                            if state.next.is_none()
                                && document()
                                    .active_element()
                                    .is_some_and(|el| el.id() == "author-search-more")
                            {
                                focus = Some(more.first().map_or_else(
                                    || RESULTS_HEADING.into(),
                                    |row| format!("search-author-{}", row.author.handle),
                                ));
                            }
                            state.rows.extend(more);
                        } else {
                            state.append_error =
                                Some(LoadError::Invalid(InvalidRead::RestartCursor));
                        }
                    }
                    Err(error) => state.append_error = Some(error),
                }
                if state.append_error == Some(LoadError::Invalid(InvalidRead::RestartCursor))
                    && document()
                        .active_element()
                        .is_some_and(|el| el.id() == "author-search-more")
                {
                    focus = Some("author-search-first".into());
                }
            });
            paging.update(|(owner, _)| {
                owner.finish(&ticket);
            });
            if let Some(id) = focus {
                super::super::focus_recovery(id);
            }
        });
        true
    };

    let session = Session::current();
    let handles = Memo::new(move |_| {
        results.with(|state| {
            state
                .rows
                .iter()
                .map(|row| row.author.handle.clone())
                .collect::<Vec<_>>()
        })
    });
    let generation = RwSignal::new(0u64);
    let items = RwSignal::new(None::<Membership>);
    // Keep invalidations outstanding until the matching batch settles. If append or a
    // second write supersedes a request, its replacement includes every unresolved row.
    let dirty = RwSignal::new(Vec::<String>::new());
    super::super::follow::observe_targets(move |target| {
        let visible = handles.get_untracked();
        let targets = match target {
            Some(handle) if visible.contains(&handle) => vec![handle],
            Some(_) => return,
            None => visible,
        };
        generation.update(|stamp| *stamp += 1);
        dirty.update(|pending| {
            for handle in targets {
                if !pending.contains(&handle) {
                    pending.push(handle);
                }
            }
        });
    });
    Effect::new(move |_| {
        let scope = session.profile_scope.get();
        let visible = handles.get();
        let pending = dirty.get();
        let stamp = generation.get_untracked() + 1;
        generation.set(stamp);
        let Some(scope) = scope.filter(|_| !visible.is_empty()) else {
            items.set(None);
            return;
        };
        let mut retained = items
            .get_untracked()
            .filter(|batch| batch.scope == scope)
            .map(|batch| batch.items)
            .unwrap_or_default();
        retained.retain(|row| visible.contains(&row.handle) && !pending.contains(&row.handle));
        let requested = visible
            .iter()
            .filter(|h| !retained.iter().any(|row| &row.handle == *h))
            .cloned()
            .collect::<Vec<_>>();
        if requested.is_empty() {
            return;
        }
        spawn_local(async move {
            let result = api::load_follow_membership(&requested).await;
            if generation.try_get_untracked() != Some(stamp)
                || session.profile_scope.get_untracked().as_ref() != Some(&scope)
                || handles.get_untracked() != visible
            {
                return;
            }
            // Missing or failed rows stay unknown. Never synthesize a negative edge.
            if let Ok(batch) = result {
                retained.extend(
                    batch
                        .items
                        .into_iter()
                        .filter(|row| requested.contains(&row.handle)),
                );
            }
            dirty.write_untracked().clear();
            items.set(Some(Membership {
                scope,
                items: retained,
            }));
        });
    });
    let membership = Signal::derive(move || {
        let scope = session.profile_scope.get()?;
        items.get().filter(|items| items.scope == scope)
    });
    (append, membership)
}

#[component]
pub(super) fn AuthorFollow(
    handle: String,
    pen_name: String,
    membership: Signal<Option<Membership>>,
    own_handle: Signal<Option<String>>,
    on_refresh: Callback<()>,
) -> impl IntoView {
    let session = Session::current();
    let target = StoredValue::new(handle);
    let pen_name = StoredValue::new(pen_name);
    let guest_action = move || {
        matches!(
            session.standing.get(),
            Standing::Anonymous | Standing::NeedsPrincipal
        )
    };
    let is_self =
        move || own_handle.with(|own| target.with_value(|target| own.as_ref() == Some(target)));
    let scope = Memo::new(move |_| {
        if is_self() {
            return None;
        }
        membership.with(|value| {
            let value = value.as_ref()?;
            target
                .with_value(|target| value.items.iter().any(|item| &item.handle == target))
                .then(|| value.scope.clone())
        })
    });
    view! {
        <Show when=guest_action>
            <div data-nosnippet="" class="vk-author-search__follow">
                <FollowSizer />
                <a id=target.with_value(|handle| format!("search-follow-{handle}"))
                    class=ButtonVariant::Tonal.classes()
                    aria-describedby=target.with_value(|handle| format!("search-author-{handle}"))
                    data-profile-return="true"
                    href=target.with_value(|handle| super::super::follow::encode_next_target(handle))>
                    <span class="vk-ui-button__label"><Icon name=IconName::Add size=IconSize::Small />"Theo dõi"</span>
                </a>
            </div>
        </Show>
        <Show when=is_self>
            <span data-nosnippet="" class="vk-author-search__self">"Bạn"</span>
        </Show>
        <For each={move || scope.get().into_iter().collect::<Vec<_>>()} key=Clone::clone
            children=move |scope| view! { <ActiveAuthorFollow target pen_name scope membership on_refresh /> } />
    }
}

#[component]
fn ActiveAuthorFollow(
    pen_name: StoredValue<String>,
    target: StoredValue<String>,
    scope: String,
    membership: Signal<Option<Membership>>,
    on_refresh: Callback<()>,
) -> impl IntoView {
    use super::super::follow::{announce_follow_changed, generate_command_id};

    let session = Session::current();
    let expected = StoredValue::new(scope);
    let follow_scope = StoredValue::new(FollowScope {
        session_gen: 0,
        target_handle: target.get_value(),
    });
    let controller = RwSignal::new(FollowController::new(follow_scope.get_value()));
    let checking = RwSignal::new(false);
    let active = move || {
        expected
            .try_get_value()
            .is_some_and(|scope| session.profile_scope.get_untracked().as_ref() == Some(&scope))
    };
    let apply = move |effect: FollowEffect| {
        if let Some(invalidation) = effect.invalidation {
            announce_follow_changed(&invalidation);
        }
        if effect.should_focus_heading {
            on_refresh.run(());
        }
    };
    Effect::new(move |_| {
        if let Some(batch) = membership.get()
            && batch.scope == expected.get_value()
            && let Some(item) = batch
                .items
                .into_iter()
                .find(|item| item.handle == target.get_value())
        {
            controller.update(|owner| {
                owner.finish_load(
                    &follow_scope.get_value(),
                    Ok(ViewerRelationship::Other {
                        target_handle: item.handle,
                        can_follow: true,
                        following: item.following,
                        mutual: item.mutual,
                        pair_version: item.pair_version,
                        accepted_order: item.accepted_order,
                    }),
                );
            });
        }
    });
    let reconcile = move |command_id: String| {
        if checking.get_untracked() || !active() {
            return;
        }
        checking.set(true);
        let target = target.get_value();
        spawn_local(async move {
            let receipt = api::load_follow_receipt(&command_id).await;
            let current = api::load_viewer_relationship(&target).await;
            if !active() {
                return;
            }
            checking.set(false);
            if let Some(effect) = controller.try_update(|owner| {
                owner.finish_reconcile(
                    &follow_scope.get_value(),
                    &command_id,
                    Some(receipt),
                    current,
                )
            }) {
                apply(effect);
            }
        });
    };
    let confirm = RwSignal::new(false);
    let can_unfollow = move || {
        controller.with(|owner| {
            matches!(owner.phase(),
        FollowPhase::Ready { state, can_follow: true, .. } if state.following)
        })
    };
    Effect::new(move |_| {
        if !can_unfollow() {
            confirm.set(false);
        }
    });
    let press = move |confirmed: bool| {
        if !active() {
            return;
        }
        if let Some(command) = controller.with_untracked(|owner| match owner.phase() {
            FollowPhase::Reconciling { command, .. } => Some(command.command_id.clone()),
            _ => None,
        }) {
            reconcile(command);
            return;
        }
        if can_unfollow() != confirmed {
            confirm.set(!confirmed);
            return;
        }
        let Some(command_id) = generate_command_id() else {
            return;
        };
        let Some(request) = controller
            .try_update(|owner| owner.begin_intent(command_id.clone(), Some(!confirmed)))
            .flatten()
        else {
            return;
        };
        let handle = target.get_value();
        spawn_local(async move {
            let response = api::set_follow(&handle, &request).await;
            if !active() {
                return;
            }
            if let Some(effect) = controller.try_update(|owner| {
                owner.finish_write(&follow_scope.get_value(), &command_id, response)
            }) {
                apply(effect);
                if controller.try_with_untracked(|owner| {
                    matches!(owner.phase(), FollowPhase::Reconciling { .. })
                }) == Some(true)
                {
                    reconcile(command_id);
                }
            }
        });
    };

    let following = Signal::derive(move || {
        controller.with(|owner| match owner.phase() {
            FollowPhase::Ready { state, .. } => state.following,
            FollowPhase::Pending { shown, .. } | FollowPhase::Reconciling { shown, .. } => {
                shown.following
            }
            _ => false,
        })
    });
    let variant = Signal::derive(move || {
        if following.get() {
            ButtonVariant::Outlined
        } else {
            ButtonVariant::Tonal
        }
    });
    let state = Signal::derive(move || {
        controller.with(|owner| match owner.phase() {
            FollowPhase::Ready {
                can_follow: true, ..
            } => ActionState::Enabled,
            FollowPhase::Pending { .. } => ActionState::pending("Đang gửi yêu cầu theo dõi…"),
            FollowPhase::Reconciling { .. } if checking.get() => {
                ActionState::pending("Đang đối chiếu trạng thái…")
            }
            FollowPhase::Reconciling { .. } => ActionState::Enabled,
            _ => ActionState::Disabled { reason: None },
        })
    });
    // A transient pending note stays in the accessible description; reconciling keeps it visible.
    let phase = move || {
        controller.with(|owner| match owner.phase() {
            FollowPhase::Pending { .. } => "pending",
            FollowPhase::Reconciling { .. } => "reconciling",
            _ => "ready",
        })
    };
    // The row's own invalidation reloads membership and `finish_load` drops the controller
    // notice; keep the last outcome so a reload neither flashes nor silences it (#851).
    let notice = RwSignal::new(None::<FollowNotice>);
    Effect::new(move |_| {
        controller.with(|owner| match owner.phase() {
            FollowPhase::Ready {
                notice: Some(next), ..
            } => notice.set(Some(next.clone())),
            FollowPhase::Pending { .. } => notice.set(None),
            _ => {}
        });
    });
    view! {
        <div data-nosnippet="" class="vk-author-search__follow" data-phase=phase>
            <FollowSizer />
            <Button variant state on_press=move |()| press(false)
                id=target.with_value(|handle| format!("search-follow-{handle}"))
                described_by=target.with_value(|handle| format!("search-author-{handle}"))>
                {move || controller.with(|owner| match owner.phase() {
                    FollowPhase::Reconciling { .. } => view! { "Đối chiếu" }.into_any(),
                    _ if following.get() => view! { <Icon name=IconName::Check size=IconSize::Small />"Đang theo dõi" }.into_any(),
                    _ => view! { <Icon name=IconName::Add size=IconSize::Small />"Theo dõi" }.into_any(),
                })}
            </Button>
            <Dialog id=format!("search-unfollow-{}", target.get_value()) open=confirm
                title=format!("Bỏ theo dõi {}?", pen_name.get_value())
                role=DialogRole::AlertDialog dismiss=DismissPolicy::EscapeAndOutside
                on_dismiss=move |_| confirm.set(false)
                actions=move || view! {
                    <Button variant=ButtonVariant::Text autofocus=true
                        on_press=move |()| confirm.set(false)>"Hủy"</Button>
                    <Button variant=ButtonVariant::Filled on_press=move |()| {
                        if confirm.get_untracked() {
                            confirm.set(false);
                            press(true);
                        }
                    }>"Bỏ theo dõi"</Button>
                } />
            // One persistent live region per row: the button label already shows a confirmed
            // state, so a success ACK is announced only; errors stay visible beside the action.
            <p role="status" class="vk-author-search__follow-status"
                class:vk-ui-visually-hidden=move || notice.with(|n| !n.as_ref().is_some_and(|n| n.is_error))
                data-error=move || notice.with(|n| n.as_ref().is_some_and(|n| n.is_error)).then_some("true")>
                {move || notice.with(|n| n.as_ref().map(|n| n.text))}
            </p>
        </div>
    }
}

/// Reserves the inline size of the longest Follow label in the shared action column, so
/// Theo dõi, Đang theo dõi, Đối chiếu, pending and hover never change the button's geometry.
#[component]
fn FollowSizer() -> impl IntoView {
    view! {
        <span data-nosnippet="" class=format!("vk-author-search__follow-sizer {}", ButtonVariant::Outlined.classes())
            aria-hidden="true">
            <span class="vk-ui-button__label"><Icon name=IconName::Check size=IconSize::Small />"Đang theo dõi"</span>
        </span>
    }
}
