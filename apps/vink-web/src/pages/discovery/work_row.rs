//! Shared flat work row for both public Khám phá results and Following feed (#1346, #1495).
use crate::contract::WorkCard;
use crate::discovery::ExploreContext;
use crate::ui::{adapters, highlighted_text, patterns::AuthorIdentity};
use leptos::prelude::*;

pub(super) const EXPLORE_WORK_LIST_CLASS: &str = "vk-public-list grid p-0 [list-style:none]";

/// Shared card for both scopes. The feed's date is first-public, supplied by Publication.
#[component]
pub(super) fn WorkCardRow(
    work_id: String,
    work: Memo<Option<WorkCard>>,
    cached_unverified: Signal<bool>,
    context: ExploreContext,
) -> impl IntoView {
    #[cfg(feature = "browser")]
    let navigate = leptos_router::hooks::use_navigate();
    #[cfg(feature = "browser")]
    let feed_scope = use_context::<super::return_position::FeedReturnScope>();
    view! {
        <li id=crate::public_list::work_anchor(&work_id) class="vk-public-row wrap-anywhere" data-work-id=work_id>
            {move || work.get().map(|work| {
                let href = context.reader_href(&work.work_id, (!cached_unverified.get()).then_some(&work.title));
                let title_id = format!("work-title-{}", work.work_id);
                let title_label = title_id.clone();
                #[cfg(feature = "browser")]
                let card_context = context.clone();
                #[cfg(feature = "browser")]
                let return_id = work.work_id.clone();
                #[cfg(feature = "browser")]
                let navigate = navigate.clone();
                let query = context.query.q.clone();
                let author = adapters::card_author(&work, cached_unverified.get());
                let is_bot = adapters::work_bot(work.author.as_ref(), cached_unverified.get());
                let form = work.tags.iter()
                    .find(|tag| tag.facet == "form" && !tag.label.trim().is_empty())
                    .map(|tag| tag.label.clone());
                let excerpt = work
                    .excerpt
                    .clone()
                    .filter(|text| !text.trim().is_empty());
                let stats = adapters::card_stats(work.stats.as_ref(), cached_unverified.get())
                    .map(|(tham, comments, views)| match views {
                        Some(views) => view! {
                            <vink_patterns::PublicWorkStats tham comments views variant=vink_patterns::WorkStatsVariant::Quiet />
                        }.into_any(),
                        None => view! {
                            <vink_patterns::PublicWorkStats tham comments variant=vink_patterns::WorkStatsVariant::Quiet />
                        }.into_any(),
                    });
                #[cfg(feature = "browser")]
                let following = context.mode == crate::discovery::ExploreMode::Following;
                let date = work.first_published_at.as_ref()
                    .filter(|s| vink_intl::timestamp_millis(s).is_some())
                    .map(|instant| view! { <vink_patterns::Timestamp class="vk-feed-date" context="Công khai lần đầu"
                        instant=instant.clone() mode=vink_patterns::TimeMode::Date /> });
                #[cfg(feature = "browser")]
                let author_return = work.work_id.clone();
                // Placeholder labels are not author names: never mark them as search matches.
                let author_text = (!author.neutral).then(|| highlighted_text(&author.name, &query));
                let byline = view! {
                    <div class="vk-public-row__byline vk-card-author min-w-0" on:click=move |_event| {
                        #[cfg(feature = "browser")]
                        if following && crate::pages::is_primary_link_click(&_event)
                            && event_target::<leptos::web_sys::Element>(&_event)
                                .closest("a[data-profile-return]").ok().flatten().is_some()
                            && let Some(scope) = feed_scope
                        {
                            scope.remember(&author_return);
                        }
                    }>
                        <AuthorIdentity author is_bot id=Some(format!("work-{}-author", work.work_id)) name_view=author_text />
                    </div>
                };
                view! {
                    <div class="vk-public-row__card block text-start">
                        <div class="vk-public-row__main min-w-0">
                            // Heading first in the DOM (heading navigation, Tab: work → author).
                            <h2 class="vk-public-row__title m-0 [min-inline-size:0] wrap-anywhere" id=title_id>
                                <a class="vk-public-row__link" href=href aria-labelledby=title_label on:click=move |_event| {
                                    #[cfg(feature = "browser")]
                                    {
                                        if crate::pages::is_primary_link_click(&_event) && let Some(scope) = feed_scope {
                                            scope.remember(&return_id);
                                        }
                                        super::return_position::remember_public_position(&_event, &card_context, &return_id, &navigate);
                                    }
                                }>{highlighted_text(&work.title, &query)}</a>
                            </h2>
                            {(form.is_some() || date.is_some()).then(|| view! {
                                <div data-nosnippet="" class="vk-public-row__eyebrow wrap-anywhere">
                                    {form.map(|tag| view! { <span class="vk-public-row__tag">{tag}</span> })}
                                    {date}
                                </div>
                            })}
                            {excerpt.map(|text| view! { <p class="wrap-anywhere whitespace-pre-wrap vk-public-row__excerpt">{text}</p> })}
                            <div class="vk-public-row__foot">
                                {byline}
                                {stats}
                            </div>
                        </div>
                    </div>
                }
            })}
        </li>
    }
}
