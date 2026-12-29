//! Two independent, disposable reads for one confirmed session.
use super::{VerifiedOwner, list::SavedPreview};
use crate::{
    account::Session,
    api,
    contract::{ApiError, RecentRead},
    profile_return::{focus_return, remember_return},
    ui::{
        adapters::{author_image, author_name, neutral_label, work_bot},
        empty_state::{EmptyArtwork, EmptyState},
    },
};
use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
use vink_ui::{ActionState, Avatar, AvatarSize, Button, ButtonVariant, IconButton, IconName};
use wasm_bindgen::{JsCast, closure::Closure};

#[component]
pub(in crate::pages::saved_profile) fn Preview(
    owner: VerifiedOwner,
    on_denied: Callback<()>,
) -> impl IntoView {
    let owner = StoredValue::new(owner);
    view! {
        <div class="vk-library">
            <Recent owner on_denied />
            <SavedPreview owner on_denied />
        </div>
    }
}

/// The account keeps 16 recent reads; the page offers the newest few to pick up again.
const RECENT_LIMIT: usize = 8;

async fn recent_cards(principal: &str) -> Result<Vec<RecentRead>, ApiError> {
    let mut items = api::recent_reads(principal).await?.items;
    items.truncate(RECENT_LIMIT);
    Ok(items)
}

#[component]
fn Recent(owner: StoredValue<VerifiedOwner>, on_denied: Callback<()>) -> impl IntoView {
    let session = Session::current();
    let edges = RwSignal::new((false, false));
    let retry = RwSignal::new(0u64);
    let result = RwSignal::new(None::<Result<Vec<RecentRead>, ApiError>>);
    Effect::new(move |_| {
        let ticket = retry.get();
        let actor = owner.get_value();
        edges.set((false, false));
        result.set(None);
        spawn_local_scoped_with_cancellation(async move {
            let answer = recent_cards(&actor.principal).await;
            if session.profile_scope.try_get_untracked().flatten().as_ref() != Some(&actor.scope)
                || retry.try_get_untracked() != Some(ticket)
            {
                return;
            }
            if matches!(answer, Err(ApiError::Unauthenticated | ApiError::Forbidden)) {
                on_denied.run(());
                return;
            }
            result.set(Some(answer));
            focus_return("recent", Some(actor.scope));
        });
    });
    view! {
        <section class="min-w-0" aria-labelledby="recent-heading">
            <div class="vk-library-head">
                <h2 id="recent-heading" class="vk-profile-section__heading" tabindex="-1">
                    "Đọc gần đây"
                </h2>
                <ScrollControls edges />
            </div>
            {move || match result.get() {
                None => view! { <crate::ui::PendingRead label="Đang tải danh sách…" /> }.into_any(),
                Some(Err(_)) => view! {
                    <p role="alert">"Chưa tải được mục Đọc gần đây."</p>
                    <Button id="recent-retry" variant=ButtonVariant::Tonal leading=IconName::Refresh on_press=move |_| retry.update(|n|*n+=1)>"Thử lại"</Button>
                }.into_any(),
                Some(Ok(rows)) if rows.is_empty() => view! {
                    <EmptyState compact=true id="recent-empty" hook="vk-library-empty" artwork=EmptyArtwork::RecentPreview message="Bạn chưa đọc bài nào gần đây." />
                }.into_any(),
                Some(Ok(rows)) => view! {
                    <ul id="recent-works" class="vk-library-list" on:scroll=move |_| measure(edges)>
                        {rows.into_iter().map(move |card| view! {
                            <li>{work_card(owner, card)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// One work to a card: title, public excerpt, then who wrote it and when it was read.
fn work_card(owner: StoredValue<VerifiedOwner>, card: RecentRead) -> impl IntoView {
    let RecentRead {
        work_id: work,
        title,
        excerpt,
        author,
        opened_at,
    } = card;
    let (name, _) = author_name("", Some(&author));
    let image = author_image(Some(&author));
    let neutral = neutral_label(Some(&author), false);
    let is_bot = work_bot(Some(&author), false);
    view! {
        <a class="vk-library-card" id=format!("recent-open-{work}") href=crate::routes::Page::Work.href(&work,Some(&title))
            on:click=move |ev| {
                if super::super::super::is_primary_link_click(&ev) {
                    remember_return("recent",&owner.get_value().scope,&work,1);
                }
            }>
            <strong>{title.clone()}</strong>
            {excerpt.map(|text| view! { <span class="vk-library-excerpt">{text}</span> })}
            <span class="vk-library-meta" data-bot=is_bot.then_some("true")>
                <span class="vk-library-byline" data-neutral=neutral.then_some("true")>
                    <Avatar name=if neutral { String::new() } else { name.clone() }
                        image=Signal::stored(image) size=AvatarSize::Small decorative=true />
                    <span>{name}</span>
                </span>
                {is_bot.then(|| view! { <vink_ui::BotBadge /> })}
                <span class="vk-library-time">
                    <span aria-hidden="true">"·"</span>
                    <span>"Đọc "<vink_patterns::Timestamp instant=opened_at class="vk-feed-date" context="Đọc" /></span>
                </span>
            </span>
        </a>
    }
}

type Edges = RwSignal<(bool, bool)>;

fn measure(edges: Edges) {
    let Some(row) = document().get_element_by_id("recent-works") else {
        return;
    };
    let x = row.scroll_left();
    edges.set((x > 1, x + row.client_width() + 1 < row.scroll_width()));
}

#[component]
fn ScrollControls(edges: Edges) -> impl IntoView {
    let probe = NodeRef::<leptos::html::Span>::new();
    let observer = StoredValue::new_local(None);
    Effect::new(move |_| {
        let Some(node) = probe
            .get()
            .and_then(|n| n.parent_element())
            .and_then(|p| p.parent_element())
        else {
            return;
        };
        let cb = Closure::<dyn FnMut()>::new(move || measure(edges));
        if let Ok(resize) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            resize.observe(&node);
            observer.set_value(Some((resize, cb)));
        }
    });
    on_cleanup(move || {
        observer.try_update_value(|v| {
            if let Some((resize, _)) = v.take() {
                resize.disconnect();
            }
        });
    });
    let scroll = move |dir: i32| {
        let Some(row) = document().get_element_by_id("recent-works") else {
            return;
        };
        let Some(first) = row.first_element_child() else {
            return;
        };
        let Some(second) = first.next_element_sibling() else {
            return;
        };
        // The next card on that side, also from the last stop, where no card meets the left edge.
        let step =
            second.get_bounding_client_rect().left() - first.get_bounding_client_rect().left();
        let at = f64::from(row.scroll_left()) / step;
        let card = if dir < 0 {
            (at - 0.05).ceil() - 1.0
        } else {
            (at + 0.05).floor() + 1.0
        };
        row.set_scroll_left((card.max(0.0) * step).round() as i32);
    };
    let state = |available| {
        if available {
            ActionState::Enabled
        } else {
            ActionState::Disabled { reason: None }
        }
    };
    view! {
        <span node_ref=probe hidden=move || edges.get() == (false, false)>
            <IconButton id="recent-prev".to_owned() icon=IconName::ExpandMore label="Bài trước".to_owned()
                state=Signal::derive(move || state(edges.get().0))
                controls="recent-works" on_press=move |_| scroll(-1) />
            <IconButton id="recent-next".to_owned() icon=IconName::ExpandMore label="Bài sau".to_owned()
                state=Signal::derive(move || state(edges.get().1))
                controls="recent-works" on_press=move |_| scroll(1) />
        </span>
    }
}
