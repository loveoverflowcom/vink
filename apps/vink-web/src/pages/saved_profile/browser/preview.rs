//! Two independent, disposable reads for one confirmed session.
use super::{VerifiedOwner, list::SavedPreview};
use crate::{
    account::Session,
    api,
    contract::{ApiError, AuthorProjection, SavedWorkRow},
    profile_return::{focus_return, remember_return},
    ui::{
        adapters::{author_image, author_name, neutral_label},
        empty_state::{EmptyArtwork, EmptyState},
    },
};
use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
use vink_ui::{ActionState, Avatar, AvatarSize, Button, ButtonVariant, Icon, IconButton, IconName};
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

#[derive(Clone)]
struct Card {
    work: String,
    title: String,
    excerpt: Option<String>,
    form: Option<String>,
    author: AuthorProjection,
    at: Option<String>,
}

async fn recent_cards(principal: &str) -> Result<Vec<Card>, ApiError> {
    Ok(api::recent_reads(principal)
        .await?
        .items
        .into_iter()
        .take(15)
        .map(|r| Card {
            work: r.work_id,
            title: r.title,
            excerpt: r.excerpt,
            form: None,
            author: r.author,
            at: Some(r.opened_at),
        })
        .collect())
}

#[component]
fn Recent(owner: StoredValue<VerifiedOwner>, on_denied: Callback<()>) -> impl IntoView {
    let session = Session::current();
    let edges = RwSignal::new((false, false));
    let retry = RwSignal::new(0u64);
    let result = RwSignal::new(None::<Result<Vec<Card>, ApiError>>);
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
                    <Icon name=IconName::History />"Đọc gần đây"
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
                            <li>{work_card(owner, card, true)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

pub(super) fn saved_card(owner: StoredValue<VerifiedOwner>, row: SavedWorkRow) -> impl IntoView {
    let SavedWorkRow::Readable {
        work_id: work,
        title,
        form,
        author,
        published_at: at,
        excerpt,
        ..
    } = row
    else {
        return ().into_any();
    };
    work_card(
        owner,
        Card {
            work,
            title,
            form,
            author,
            at,
            excerpt,
        },
        false,
    )
    .into_any()
}

fn work_card(owner: StoredValue<VerifiedOwner>, card: Card, recent: bool) -> impl IntoView {
    let Card {
        work,
        title,
        excerpt,
        form,
        author,
        at,
    } = card;
    let key = if recent { "recent" } else { "preview" };
    let (name, _) = author_name("", Some(&author));
    let image = author_image(Some(&author));
    let neutral = neutral_label(Some(&author), false);
    // Đọc gần đây leads with when it was read; Đã lưu leads with the
    // form and ends with the work's own publication time, not the
    // membership's. Both show the public excerpt between title and author.
    let body = view! {
        {recent.then(|| at.clone().map(|at| view! {
            <span class="vk-library-eyebrow">"Đã đọc "
                <vink_patterns::Timestamp instant=at class="vk-feed-date" context="Đã đọc" /></span>
        })).flatten()}
        {(!recent).then(|| form.map(|form| view! {
            <span class="vk-library-form">{form}</span>
        })).flatten()}
        <strong>{title.clone()}</strong>
        {excerpt.map(|text| view! { <span class="vk-library-excerpt">{text}</span> })}
        <span class="vk-library-meta">
            <span class="vk-library-byline" data-neutral=neutral.then_some("true")>
                <Avatar name=if neutral { String::new() } else { name.clone() }
                    image=Signal::stored(image) size=AvatarSize::Small decorative=true />
                <span>{name}</span>
            </span>
            {(!recent).then(|| at.clone().map(|at| view! {
                <span class="vk-library-time">
                    <span aria-hidden="true">"·"</span>
                    <vink_patterns::Timestamp instant=at class="vk-feed-date" context="Đăng" />
                </span>
            })).flatten()}
        </span>
    };
    view! {
        <a class="vk-library-card" id=format!("{key}-open-{work}") href=crate::routes::Page::Work.href(&work,Some(&title))
            on:click=move |ev| {
                if super::super::super::is_primary_link_click(&ev) {
                    remember_return(key,&owner.get_value().scope,&work,1);
                }
            }>
            {if recent {
                body.into_any()
            } else {
                // The text column stops at a reading measure; the
                // bookmark stays at the card's trailing edge.
                view! {
                    <span class="vk-library-body">{body}</span>
                    <Icon name=IconName::Bookmark />
                }.into_any()
            }}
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
        // Adjacent pages are one container plus the same gutter as adjacent cards.
        let gap =
            second.get_bounding_client_rect().left() - first.get_bounding_client_rect().right();
        row.set_scroll_left(row.scroll_left() + dir * (row.client_width() + gap.round() as i32));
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
            <IconButton id="recent-prev".to_owned() icon=IconName::ExpandMore label="Trang trước".to_owned()
                state=Signal::derive(move || state(edges.get().0))
                controls="recent-works" on_press=move |_| scroll(-1) />
            <IconButton id="recent-next".to_owned() icon=IconName::ExpandMore label="Trang sau".to_owned()
                state=Signal::derive(move || state(edges.get().1))
                controls="recent-works" on_press=move |_| scroll(1) />
        </span>
    }
}
