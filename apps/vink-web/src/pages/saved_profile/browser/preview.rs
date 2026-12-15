//! Two independent, disposable reads for one confirmed session.
use super::VerifiedOwner;
use crate::{
    account::{SAVED_HREF, Session},
    api,
    contract::{ApiError, AuthorProjection, SavedWorkRow},
    profile_return::{focus_return, remember_return},
    ui::adapters::{author_image, author_name},
};
use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
use vink_ui::{
    Avatar, AvatarSize, Button, ButtonVariant, Icon, IconButton, IconName, Link, LinkVariant,
};
use wasm_bindgen::{JsCast, closure::Closure};

#[component]
pub(in crate::pages::saved_profile) fn Preview(
    owner: VerifiedOwner,
    on_denied: Callback<()>,
) -> impl IntoView {
    let owner = StoredValue::new(owner);
    view! {
        <div class="vk-library">
            <Section owner on_denied recent=true />
            <Section owner on_denied recent=false />
        </div>
    }
}

#[derive(Clone)]
enum Card {
    Work {
        work: String,
        title: String,
        author: AuthorProjection,
        at: String,
    },
    Neutral(&'static str),
}

async fn cards(principal: &str, recent: bool) -> Result<Vec<Card>, ApiError> {
    if recent {
        return Ok(api::recent_reads(principal)
            .await?
            .items
            .into_iter()
            .map(|r| Card::Work {
                work: r.work_id,
                title: r.title,
                author: r.author,
                at: r.opened_at,
            })
            .collect());
    }
    Ok(api::load_saved_works(None, principal)
        .await?
        .items
        .into_iter()
        .take(3)
        .map(|r| match r {
            SavedWorkRow::Readable {
                work_id,
                title,
                author,
                saved_at,
                ..
            } => Card::Work {
                work: work_id,
                title,
                author,
                at: saved_at,
            },
            SavedWorkRow::Hidden { .. } => Card::Neutral("Nội dung đã được ẩn"),
            SavedWorkRow::AuthorDeleted { .. } => Card::Neutral("Nội dung đã được tác giả xoá"),
        })
        .collect())
}

#[component]
fn Section(
    owner: StoredValue<VerifiedOwner>,
    recent: bool,
    on_denied: Callback<()>,
) -> impl IntoView {
    let session = Session::current();
    let (heading, title, empty, key) = if recent {
        (
            "recent-heading",
            "Đọc gần đây",
            "Bạn chưa đọc bài nào gần đây.",
            "recent",
        )
    } else {
        (
            "saved-preview-heading",
            "Đã lưu",
            "Bạn chưa lưu bài nào.",
            "preview",
        )
    };
    let retry = RwSignal::new(0u64);
    let result = RwSignal::new(None::<Result<Vec<Card>, ApiError>>);
    Effect::new(move |_| {
        let ticket = retry.get();
        let actor = owner.get_value();
        result.set(None);
        spawn_local_scoped_with_cancellation(async move {
            let answer = cards(&actor.principal, recent).await;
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
            focus_return(key, Some(actor.scope));
        });
    });
    view! {
        <section class="min-w-0" aria-labelledby=heading>
            <div class="vk-library-head">
                <h2 id=heading class="vk-profile-section__heading" tabindex="-1">{title}</h2>
                <Show when=move || !recent && result.with(|r|matches!(r,Some(Ok(rows)) if !rows.is_empty()))>
                    <Link attr:id="saved-profile-link" attr:data-profile-return="true"
                        variant=LinkVariant::Standalone href=SAVED_HREF>"Xem tất cả"<span aria-hidden="true">" ›"</span></Link>
                </Show>
                {recent.then(|| view! { <ScrollControls /> })}
            </div>
            {move || match result.get() {
                None => view! { <crate::ui::PendingRead label="Đang tải danh sách…" /> }.into_any(),
                Some(Err(_)) => view! {
                    <p role="alert">{format!("Chưa tải được mục {title}.")}</p>
                    <Button id=if recent {"recent-retry"} else {"preview-retry"} variant=ButtonVariant::Tonal leading=IconName::Refresh on_press=move |_| retry.update(|n|*n+=1)>"Thử lại"</Button>
                }.into_any(),
                Some(Ok(rows)) if rows.is_empty() => view! { <p class="vk-muted">{empty}</p> }.into_any(),
                Some(Ok(rows)) => view! {
                    <ul id=if recent {"recent-works"} else {"saved-preview"} class="vk-library-list">
                        {rows.into_iter().map(move |card| view! {
                            <li>{match card {
                                Card::Neutral(message)=>view! { <span class="vk-library-card">{message}</span> }.into_any(),
                                Card::Work{work,title,author,at}=>{
                                    let (name,profile)=author_name("",Some(&author));
                                    let image=author_image(Some(&author));
                                    let handle=profile.filter(|_|!recent).map(|p|format!(" @{}",p.handle));
                                    let label=if recent {"Đã đọc"} else {"Đã lưu"};
                                    view! {
                                        <a class="vk-library-card" id=format!("{key}-open-{work}") href=format!("/tac-pham/{work}")
                                            on:click=move |ev| {
                                                if super::super::super::is_primary_link_click(&ev) {
                                                    remember_return(key,&owner.get_value().scope,&work,1);
                                                }
                                            }>
                                            <strong>{title}</strong>
                                            <span class="vk-library-byline">
                                                <Avatar name=name.clone() image=Signal::stored(image) size=AvatarSize::Small decorative=true />
                                                <span>{name}<span class="vk-muted">{handle}</span></span>
                                                {(!recent).then(|| view! { <Icon name=IconName::Bookmark /> })}
                                            </span>
                                            <span class="vk-muted">{label}" "<vink_patterns::Timestamp instant=at class="vk-feed-date" context=label /></span>
                                        </a>
                                    }.into_any()
                                }
                            }}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ScrollControls() -> impl IntoView {
    let overflow = RwSignal::new(false);
    let probe = NodeRef::<leptos::html::Span>::new();
    let observer = StoredValue::new_local(None);
    let row = || document().get_element_by_id("recent-works");
    Effect::new(move |_| {
        let Some(node) = probe
            .get()
            .and_then(|n| n.parent_element())
            .and_then(|p| p.parent_element())
        else {
            return;
        };
        let measure = move || {
            overflow.set(row().is_some_and(|r| r.scroll_width() > r.client_width() + 1));
        };
        let cb = Closure::<dyn FnMut()>::new(measure);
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
        if let Some(r) = row() {
            r.set_scroll_left(r.scroll_left() + dir * r.client_width() * 4 / 5);
        }
    };
    view! {
        <span node_ref=probe hidden=move || !overflow.get()>
            <IconButton id="recent-prev".to_owned() icon=IconName::ExpandMore label="Trước".to_owned()
                controls="recent-works" on_press=move |_| scroll(-1) />
            <IconButton id="recent-next".to_owned() icon=IconName::ExpandMore label="Sau".to_owned()
                controls="recent-works" on_press=move |_| scroll(1) />
        </span>
    }
}
