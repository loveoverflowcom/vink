use crate::contract::{AuthorResolution, ProfileWork, ProfileWorks};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_params_map, use_query_map};
use vink_ui::{Button, ButtonVariant, HiddenField, Link as UiLink};

use crate::ui::empty_state::{EmptyArtwork, EmptyState, NotFoundContent};

type SummaryUpdate = Callback<Option<crate::contract::follow::PublicRelationships>>;
type ProfileResult = Result<AuthorResolution, crate::api::LoadError>;

const NO_PUBLIC_WORKS: &str = "Chưa có tác phẩm công khai";

#[component]
pub fn Author() -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    view! { <For
        each=move || vec![(params.read().get("author").unwrap_or_default(), query.read().get("cursor"))]
        key=Clone::clone
        children=|(segment, cursor)| match segment.strip_prefix('@') {
            Some(name) => view!{<PublicProfile name=name.to_string() cursor />}.into_any(),
            None => view!{<super::NotFound />}.into_any()
        }
    /> }
}

#[component]
fn PublicProfile(name: String, cursor: Option<String>) -> impl IntoView {
    let (generation, advance) = signal(0u64);
    // Answers older than `floor` may still show a field that was revoked since (a profile
    // change) or the failure the reader asked to retry. Lifecycle wake-ups only revalidate:
    // the current answer stays mounted with its focus and scroll until the new one arrives.
    let (floor, set_floor) = signal(0u64);
    let own_relationships: RwSignal<
        Option<(String, crate::contract::follow::OwnRelationshipsSummary)>,
    > = RwSignal::new(None);
    let summary_update = StoredValue::new(None::<SummaryUpdate>);
    let replacement = RwSignal::new(None::<(u64, ProfileResult)>);
    let refresh_error = RwSignal::new(false);
    let retry_focus = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let flight = crate::read_events::ProjectionFlight::new();
    let renew = move || {
        #[cfg(feature = "browser")]
        flight.invalidate();
        refresh_error.set(false);
        replacement.set(None);
        own_relationships.set(None);
        advance.update(|stamp| *stamp += 1);
        set_floor.set(generation.get_untracked());
    };
    let data = crate::api::author_resource(name.clone(), cursor.clone(), generation);
    let status = super::ResponseStatus::capture();
    status.set_no_store();
    #[cfg(feature = "browser")]
    let accepted = StoredValue::new(None::<(u64, ProfileResult)>);
    #[cfg(feature = "browser")]
    let refresh = {
        super::profile::observe_changes(renew);
        let target = StoredValue::new((name.clone(), cursor.clone()));
        // A different window may change permissions without hiding this tab.
        let left_during_read = StoredValue::new(false);
        let blur = window_event_listener(leptos::ev::blur, move |_| {
            left_during_read.set_value(flight.pending());
        });
        on_cleanup(move || blur.remove());
        let refresh = Callback::new(move |force: bool| {
            let Some((stamp, mut previous)) = accepted.get_value() else {
                return;
            };
            if generation.get_untracked() != stamp {
                return;
            }
            let Some(ticket) = flight.begin(force) else {
                return;
            };
            let (handle, cursor) = target.get_value();
            leptos::task::spawn_local_scoped_with_cancellation(async move {
                let answer = crate::api::refresh_author(&handle, cursor.as_deref()).await;
                if !flight.finish(ticket) || generation.try_get_untracked() != Some(stamp) {
                    return;
                }
                let next = match answer {
                    Ok(value) => Ok(value),
                    Err(error)
                        if crate::api::temporary_read(&error)
                            && matches!(previous, Ok(AuthorResolution::Current { .. })) =>
                    {
                        refresh_error.set(true);
                        return;
                    }
                    Err(crate::contract::ApiError::NotFound) => Ok(AuthorResolution::Missing),
                    Err(crate::contract::ApiError::ProfileGone) => Ok(AuthorResolution::Gone),
                    Err(_) => Err(crate::api::LoadError::Unavailable),
                };
                if refresh_error.get_untracked()
                    && document().active_element().is_some_and(|el| {
                        el.closest("#profile-refresh-error")
                            .ok()
                            .flatten()
                            .is_some()
                    })
                {
                    crate::shell::focus_without_scroll(
                        document().get_element_by_id("author-profile-heading"),
                    );
                }
                refresh_error.set(false);
                // Counts and links have their own reactive owner. Changes on that axis
                // alone must not remount the action, score or collections.
                if let (
                    Ok(AuthorResolution::Current {
                        relationships: old, ..
                    }),
                    Ok(AuthorResolution::Current {
                        relationships: new, ..
                    }),
                ) = (&mut previous, &next)
                {
                    old.clone_from(new);
                }
                if next != previous {
                    own_relationships.set(None);
                    replacement.set(Some((stamp, next)));
                } else if let Ok(AuthorResolution::Current { relationships, .. }) = next
                    && let Some(publish) = summary_update.get_value()
                {
                    // Even an identical GET supersedes the post-write overlay and its pending read.
                    publish.run(Some(*relationships));
                }
            });
        });
        // The write ACK supplies a newer public summary. Supersede only an
        // overlapping pre-write GET so it cannot restore earlier counts or grants.
        super::follow::observe_targets(move |changed| {
            if flight.pending() && target.with_value(|(handle, _)| changed.as_ref() == Some(handle))
            {
                refresh.run(true);
            }
        });
        // A new visit must replace a pre-hide result. Ordinary hints in
        // later frames of the same visit share the outstanding ticket.
        crate::read_events::observe_projection(move |force| {
            let crossed = left_during_read.get_value();
            left_during_read.set_value(false);
            refresh.run(force || crossed);
        });
        Callback::new(move |()| refresh.run(false))
    };
    #[cfg(not(feature = "browser"))]
    let refresh = Callback::new(|()| {});
    view! {
        <Transition fallback=|| view! { <crate::ui::PendingRead label="Đang mở trang tác giả…" shape=vink_ui::SkeletonShape::Byline /> }>
            {move || match data.get() {
                Some((stamp, result)) if stamp >= floor.get() => {
                    let result = replacement.get().filter(|(key,_)| *key == stamp).map_or(result, |(_,next)| next);
                    #[cfg(feature="browser")]
                    accepted.set_value(Some((stamp,result.clone())));
                    if retry_focus.get_untracked() {
                        retry_focus.set(false);
                        super::focus_recovery("author-profile-heading");
                    }
                    render_profile(
                        result,
                        &status,
                        &name,
                        cursor.clone(),
                        own_relationships,
                        summary_update,
                        move || {
                            #[cfg(feature = "browser")]
                            retry_focus.set(document().active_element().is_some_and(|el| el.id() == "profile-retry"));
                            renew();
                        },
                    )
                }
                _ => view! { <crate::ui::PendingRead label="Đang mở trang tác giả…" shape=vink_ui::SkeletonShape::Byline /> }.into_any(),
            }}
        </Transition>
        <Show when=move || refresh_error.get()>
            <div id="profile-refresh-error">
                <crate::ui::empty_state::ReadFailure message="Chưa làm mới được hồ sơ" inline=true retry=refresh />
            </div>
        </Show>
    }
}

fn render_profile(
    result: Result<AuthorResolution, crate::api::LoadError>,
    status: &super::ResponseStatus,
    name: &str,
    cursor: Option<String>,
    own_relationships: RwSignal<Option<(String, crate::contract::follow::OwnRelationshipsSummary)>>,
    summary_update: StoredValue<Option<SummaryUpdate>>,
    retry: impl Fn() + Copy + Send + Sync + 'static,
) -> AnyView {
    let continued = cursor.is_some();
    let (code, heading, detail) = match result {
        Ok(AuthorResolution::Current {
            author,
            is_moderator,
            bio,
            publications,
            has_public_works,
            relationships,
            ..
        }) if author.valid_href().is_some() => {
            // The overlay belongs to this exact public projection. An authoritative refresh
            // may have revoked a list or count since the write; no old overlay may outlive it.
            let (public_summary, on_summary) =
                profile_summary(author.handle.clone(), *relationships);
            summary_update.set_value(Some(on_summary));
            let profile_handle = author.handle.clone();
            let score_handle = profile_handle.clone();
            let description = super::metadata::introduction(bio.as_deref(), || {
                format!("Tác phẩm và tuyển tập của {} trên Vink.", author.pen_name)
            });
            let href = author.href.clone();
            let canonical = move || crate::canonical_url(&href);
            let name = author.pen_name.clone();
            return view! {
                <Title text=format!("{} · Vink", author.pen_name) />
                {move || view! { <super::PublicHead title=name.clone() description=description.clone() canonical=canonical() kind="profile" /> }}
                <article class="vk-author-public">
                    <MobileBrand />
                    <super::follow::ProfileSocial
                        handle=profile_handle
                        image=author.avatar_image(true)
                        pen_name=author.pen_name
                        is_moderator
                        bio
                        public=public_summary.into()
                        on_summary
                        own_relationships
                    >
                        {crate::api::reputation_reads_enabled().then(|| view! {
                            <super::reputation::ProfileScore handle=score_handle />
                        })}
                    </super::follow::ProfileSocial>
                    <ProfileTabs handle=author.handle publications has_public_works continued href=author.href
                        retry=Callback::new(move |()| retry()) />
                </article>
            }.into_any();
        }
        Ok(AuthorResolution::Alias { href }) => {
            redirect_alias(status, &format!("/@{name}"), &href);
            return view! { <a href=href><span data-nosnippet="">"Mở địa chỉ hiện tại"</span></a> }
                .into_any();
        }
        Ok(AuthorResolution::Gone) => (
            410,
            "Hồ sơ không còn trên Vink",
            "Tài khoản của tác giả đã được xóa. Địa chỉ này sẽ không dẫn đến hồ sơ khác.",
        ),
        Ok(AuthorResolution::Missing) => {
            status.set(404);
            return view! {
                <Meta name="robots" content="noindex" />
                <NotFoundContent heading_id="author-profile-heading" />
            }
            .into_any();
        }
        _ => (
            503,
            "Chưa tải được hồ sơ",
            "Kết nối có thể bị gián đoạn hoặc máy chủ đang bận. Bạn có thể thử lại ngay tại đây.",
        ),
    };
    status.set(code);
    let retry_path = format!("/@{name}");
    view! {
        <Title text=format!("{heading} · Vink") />
        <Meta name="robots" content="noindex" />
        <section id="profile-unavailable" class="vk-state-page"
            aria-labelledby="author-profile-heading">
            <EmptyState heading=vink_ui::HeadingLevel::H1 title=heading
                title_id="author-profile-heading" message=detail>
                {if code == 503 {
                    view! {
                        <RetryRead id="profile-retry" path=retry_path cursor
                            on_retry=Callback::new(move |()| retry()) />
                    }.into_any()
                } else {
                    view! {
                        <UiLink variant=vink_ui::LinkVariant::Standalone attr:id="profile-unavailable-explore"
                            href="/">"Về Khám phá"</UiLink>
                    }.into_any()
                }}
            </EmptyState>
        </section>
    }
    .into_any()
}

// Neither public list exposes a total. A continuation cannot tell us how many
// items preceded it, and a failed read is not an empty list.
pub(super) fn count_suffix(len: usize, more: bool, continued: bool) -> String {
    if continued || (more && len == 0) {
        String::new()
    } else if more {
        format!(" ({len}+)")
    } else {
        format!(" ({len})")
    }
}

#[component]
fn ProfileTabs(
    handle: String,
    publications: Option<ProfileWorks>,
    has_public_works: bool,
    continued: bool,
    href: String,
    retry: Callback<()>,
) -> AnyView {
    let works_count = match &publications {
        Some(ProfileWorks::Page { works, next_cursor }) => {
            count_suffix(works.len(), next_cursor.is_some(), continued)
        }
        None if !has_public_works && !continued => " (0)".to_owned(),
        _ => String::new(),
    };
    let (collections_count, set_count) = signal(String::new());
    let query = use_query_map();
    let collections = RwSignal::new(query.with_untracked(|q| {
        q.get(super::collections::CANONICAL_CURSOR)
            .or_else(|| q.get(super::collections::CURSOR))
            .is_some()
    }));
    let navigate = move |event: leptos::ev::KeyboardEvent| {
        let next = match event.key().as_str() {
            "ArrowLeft" | "ArrowRight" => !collections.get_untracked(),
            "Home" => false,
            "End" => true,
            _ => return,
        };
        event.prevent_default();
        collections.set(next);
        #[cfg(feature = "browser")]
        crate::shell::focus_without_scroll(document().get_element_by_id(if next {
            "author-collections-tab"
        } else {
            "author-works-tab"
        }));
    };
    // Keep the concrete tab controls out of the parent SSR future. In debug
    // builds the nested async view otherwise exceeds the default thread stack.
    let tabs = view! {
        <div data-nosnippet="" class="vk-profile-tabs" role="tablist" aria-label="Nội dung công khai" on:keydown=navigate>
            <Button id="author-works-tab" variant=ButtonVariant::Text role="tab"
                selected=Signal::derive(move || !collections.get()) controls="author-works-panel".to_owned()
                tab_index=Signal::derive(move || if collections.get() { -1 } else { 0 })
                on_press=Callback::new(move |()| collections.set(false))>
                "Tác phẩm"{works_count}
            </Button>
            <Button id="author-collections-tab" variant=ButtonVariant::Text role="tab"
                selected=Signal::derive(move || collections.get()) controls="author-collections-panel".to_owned()
                tab_index=Signal::derive(move || if collections.get() { 0 } else { -1 })
                on_press=Callback::new(move |()| collections.set(true))>
                "Tuyển tập"{collections_count}
            </Button>
        </div>
    }.into_any();
    view! {
        {tabs}
        <section id="author-works-panel" role="tabpanel" aria-labelledby="author-works-tab"
            hidden=move || collections.get() tabindex="0"
            class="[&>.vk-ui-link]:inline-block [&>.vk-ui-link]:[margin-inline-end:var(--vk-space-3)]">
            <h2 id="author-works-heading" class="vk-ui-visually-hidden"><span data-nosnippet="">"Tác phẩm"</span></h2>
            {works_region(publications, has_public_works, continued, href, move || retry.run(()))}
        </section>
        <div id="author-collections-panel" role="tabpanel" aria-labelledby="author-collections-tab"
            hidden=move || !collections.get() tabindex="0">
            <super::collections::ProfileCollections handle set_count />
        </div>
    }.into_any()
}

/// Works region of a current public profile (#587). Only a settled, empty first page with no
/// further page is a true empty and carries the illustration. A continuation or an
/// unexpected empty head, a cursor restart and a failed list read keep their own text and
/// recovery without artwork, so none of them passes for an author who never published.
fn works_region(
    publications: Option<ProfileWorks>,
    has_public_works: bool,
    continued: bool,
    href: String,
    retry: impl Fn() + Copy + Send + Sync + 'static,
) -> AnyView {
    match publications {
        Some(ProfileWorks::Page { works, next_cursor }) => {
            let next = next_cursor.map(|cursor| format!("{href}?cursor={cursor}"));
            let body = if !works.is_empty() {
                view! { <ul class="vk-author-works">
                    {works.into_iter().map(|work| view! { <ProfileWorkItem work /> }).collect_view()}
                </ul> }.into_any()
            } else if continued || next.is_some() {
                view! { <EmptyState compact=true hook="vk-author-works-empty"
                message="Trang này không còn tác phẩm." /> }
                .into_any()
            } else {
                no_public_works()
            };
            view! {
                {body}
                {next.map(|href| view! { <UiLink href><span data-nosnippet="">"Trang tiếp"</span></UiLink> })}
                {continued.then(|| view! { <UiLink href><span data-nosnippet="">"Về trang đầu"</span></UiLink> })}
            }
            .into_any()
        }
        Some(ProfileWorks::Restart) => view! {
            <p role="alert"><span data-nosnippet="">"Trang tác phẩm không còn khớp với hồ sơ này."</span></p>
            <UiLink href><span data-nosnippet="">"Về trang đầu"</span></UiLink>
        }
        .into_any(),
        None if !has_public_works => no_public_works(),
        None => view! {
            <p role="alert"><span data-nosnippet="">"Chưa tải được danh sách tác phẩm."</span></p>
            <vink_ui::Button leading=vink_ui::IconName::Refresh variant=vink_ui::ButtonVariant::Tonal
                on_press=Callback::new(move |()| retry())><span data-nosnippet="">"Thử lại"</span></vink_ui::Button>
        }
        .into_any(),
    }
}

/// True empty: the shared illustration and text, in the works region's own flow (CHOICE-01).
/// No action: guests and other readers have nothing to do here, and the owner's way to write
/// is the Desk destination the shell already offers.
fn no_public_works() -> AnyView {
    view! {
        <EmptyState region=true artwork=EmptyArtwork::NoPublicWorks
            hook="vk-profile-empty vk-author-works-empty" title=NO_PUBLIC_WORKS
            message="Khi tác giả đăng bài công khai, bạn sẽ thấy bài viết ở đây." />
    }
    .into_any()
}

/// One editorial row (#587): the title is the only link and its overlay covers the row, so the
/// row is one focus stop named by the title alone. The meta line (primary tag, first public
/// date) and the excerpt are shown only when the public projection supplied them; the meta line
/// follows the heading in the DOM and is drawn above it. No byline: the profile names the author.
#[component]
fn ProfileWorkItem(work: ProfileWork) -> impl IntoView {
    let ProfileWork {
        work_id,
        title,
        excerpt,
        first_published_at,
        tags,
        stats,
    } = work;
    let stats =
        crate::ui::adapters::card_stats(stats.as_ref(), false).map(|(tham, comments, views)| {
            match views {
                Some(views) => view! {
                    <vink_patterns::PublicWorkStats tham comments views variant=vink_patterns::WorkStatsVariant::Quiet />
                }
                .into_any(),
                None => view! {
                    <vink_patterns::PublicWorkStats tham comments variant=vink_patterns::WorkStatsVariant::Quiet />
                }
                .into_any(),
            }
        });
    let primary_tag = tags.into_iter().next().map(|tag| tag.label);
    let date = first_published_at.filter(|s| vink_intl::timestamp_millis(s).is_some()).map(|instant| {
        view! { <vink_patterns::Timestamp class="vk-feed-date" context="Công khai lần đầu" instant mode=vink_patterns::TimeMode::Date /> }
    });
    let separate = primary_tag.is_some() && date.is_some();
    let meta = (primary_tag.is_some() || date.is_some()).then(|| {
        view! {
            <div data-nosnippet="" class="vk-public-row__eyebrow vk-profile-work__meta">
                {primary_tag.map(|tag| view! { <span class="vk-public-row__tag">{tag}</span> })}
                {separate.then_some(" · ")}
                {date}
            </div>
        }
    });
    // Line-broken text (verse, stanzas) keeps one more visible line than running prose.
    let excerpt = excerpt.filter(|text| !text.trim().is_empty()).map(|text| {
        let class = if text.contains('\n') {
            "vk-public-row__excerpt vk-profile-work__excerpt vk-profile-work__excerpt--lines"
        } else {
            "vk-public-row__excerpt vk-profile-work__excerpt"
        };
        view! { <p class=class>{text}</p> }
    });
    view! {
        <li class="vk-profile-work">
            <h3 class="vk-public-row__title vk-profile-work__title">
                <a class="vk-profile-work__link" id=format!("profile-work-{work_id}")
                    data-profile-return="true" href=crate::routes::Page::Work.href(&work_id,Some(&title))>{title.clone()}</a>
            </h3>
            {meta}
            {excerpt}
            {stats}
        </li>
    }
}

// The public summary lives with the rendered profile. A viewer change affects the
// command/receipt and the private overlay, but the public read can still settle or retry.
fn profile_summary(
    handle: String,
    initial: crate::contract::follow::PublicRelationships,
) -> (
    ReadSignal<super::follow::RelationshipSummary>,
    Callback<Option<crate::contract::follow::PublicRelationships>>,
) {
    use super::follow::RelationshipSummary;
    let (summary, set_summary) = signal(RelationshipSummary::Ready(initial));
    #[cfg(feature = "browser")]
    let publish = {
        let ticket = RwSignal::new(0u64);
        Callback::new(
            move |confirmed: Option<crate::contract::follow::PublicRelationships>| {
                ticket.update(|n| *n += 1);
                match confirmed {
                    Some(relationships) => {
                        set_summary.set(RelationshipSummary::Ready(relationships))
                    }
                    None => {
                        let target = handle.clone();
                        let request = ticket.get_untracked();
                        set_summary.set(RelationshipSummary::Reading);
                        leptos::task::spawn_local(async move {
                            let result =
                                crate::api::load_author_relationships_summary(&target).await;
                            if ticket.try_get_untracked() == Some(request) {
                                set_summary.set(match result {
                                    Ok(relationships) => RelationshipSummary::Ready(relationships),
                                    Err(_) => RelationshipSummary::Unavailable,
                                });
                            }
                        });
                    }
                }
            },
        )
    };
    #[cfg(not(feature = "browser"))]
    let publish = Callback::new(
        move |_: Option<crate::contract::follow::PublicRelationships>| {
            let _ = (&handle, set_summary);
        },
    );
    (summary, publish)
}

// A native GET is the fallback for the same path and cursor before hydration or without JS.
#[component]
pub(super) fn RetryRead(
    id: &'static str,
    path: String,
    cursor: Option<String>,
    on_retry: Callback<()>,
) -> impl IntoView {
    let action = crate::follow_state::safe_profile_return(&path);
    view! {
        <form method="get" action=action on:submit=move |event: leptos::ev::SubmitEvent| {
            event.prevent_default();
            on_retry.run(());
        }>
            {cursor.map(|value| view! { <HiddenField name="cursor" value=Signal::stored(value) /> })}
            <vink_ui::Button id=id leading=vink_ui::IconName::Refresh variant=vink_ui::ButtonVariant::Tonal kind=vink_ui::ButtonKind::Submit>
                "Thử lại"
            </vink_ui::Button>
        </form>
    }
}

pub(super) fn redirect_alias(status: &super::ResponseStatus, source_path: &str, href: &str) {
    #[cfg(feature = "ssr")]
    if let Some(opts) = &status.0
        && let Ok(url) = http::HeaderValue::from_str(href)
    {
        opts.set_status(http::StatusCode::MOVED_PERMANENTLY);
        opts.insert_header(http::header::LOCATION, url);
    }
    #[cfg(feature = "browser")]
    replace_profile_alias(source_path, href);
    let _ = (status, source_path, href);
}

#[cfg(feature = "browser")]
use crate::profile_return::replace_profile_alias;

#[component]
pub(super) fn ProfileSeal(
    pen_name: String,
    #[prop(optional)] image: vink_ui::ImageState,
) -> impl IntoView {
    view! { <span class="vk-author-seal" aria-hidden="true">
        <vink_ui::Avatar name=pen_name image=Signal::stored(image) decorative=true />
    </span> }
}

#[component]
pub(super) fn MobileBrand() -> impl IntoView {
    view! { <a class="vk-brand vk-handle-brand hidden [@media(max-width:759px)]:inline-flex [@media(max-width:759px)]:[margin-block-end:1rem]" href="/" aria-label="Vink — trang chủ">
    <span class="vk-brand__lockup" aria-hidden="true"></span></a> }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::PublicTagDto;

    const ART: &str = "data-illustration=\"works\"";

    /// Drops the renderer's placeholder comments so assertions read the visible markup.
    fn clean(html: String) -> String {
        html.replace("<!---->", "").replace("<!>", "")
    }

    fn find_true_empty_region(html: &str) -> Option<usize> {
        let class_attr = "class=\"";
        html.match_indices(class_attr).find_map(|(offset, _)| {
            let classes = html[offset + class_attr.len()..].split_once('"')?.0;
            let has_classes = ["vk-empty-state--region", "vk-author-works-empty"]
                .iter()
                .all(|class| {
                    classes
                        .split_ascii_whitespace()
                        .any(|token| token == *class)
                });
            has_classes.then_some(offset)
        })
    }

    fn region(
        publications: Option<ProfileWorks>,
        has_public_works: bool,
        continued: bool,
    ) -> String {
        clean(Owner::new().with(|| {
            works_region(
                publications,
                has_public_works,
                continued,
                "/@le-thu".into(),
                || {},
            )
            .to_html()
        }))
    }

    fn page(works: Vec<ProfileWork>, next: Option<&str>) -> Option<ProfileWorks> {
        Some(ProfileWorks::Page {
            works,
            next_cursor: next.map(str::to_owned),
        })
    }

    fn work(id: &str, title: &str) -> ProfileWork {
        ProfileWork {
            work_id: id.into(),
            title: title.into(),
            excerpt: None,
            first_published_at: None,
            tags: vec![],
            stats: None,
        }
    }

    fn tag(facet: &str, label: &str) -> PublicTagDto {
        PublicTagDto {
            tag_id: format!("{facet}-{label}"),
            facet: facet.into(),
            label: label.into(),
            slug: label.into(),
        }
    }

    /// The whole public profile for one resolution, as the route renders it.
    fn profile(
        publications: serde_json::Value,
        has_public_works: bool,
        cursor: Option<&str>,
    ) -> String {
        let resolution: AuthorResolution = serde_json::from_value(serde_json::json!({
            "state": "current",
            "author": {"pen_name": "Lê Thu", "handle": "le-thu", "href": "/@le-thu"},
            "has_public_works": has_public_works,
            "publications": publications,
        }))
        .unwrap();
        let _ = any_spawner::Executor::init_futures_executor();
        clean(Owner::new().with(|| {
            leptos_meta::provide_meta_context();
            crate::account::Session::provide();
            provide_context(leptos_router::location::RequestUrl::new("/@le-thu"));
            let status = crate::pages::ResponseStatus::capture();
            let cursor = cursor.map(str::to_owned);
            view! {
                <leptos_router::components::Router>
                    {render_profile(Ok(resolution), &status, "le-thu", cursor, RwSignal::new(None), StoredValue::new(None), || {})}
                </leptos_router::components::Router>
            }
            .to_html()
        }))
    }

    #[test]
    fn tab_counts_distinguish_empty_partial_and_unknown() {
        assert_eq!(count_suffix(0, false, false), " (0)");
        assert_eq!(count_suffix(1, false, false), " (1)");
        assert_eq!(count_suffix(20, true, false), " (20+)");
        assert_eq!(count_suffix(1, false, true), "");
        assert_eq!(count_suffix(0, true, false), "");
    }

    #[test]
    fn true_empty_first_page_shows_illustration_inside_the_works_section() {
        let out = profile(
            serde_json::json!({"state": "page", "works": []}),
            false,
            None,
        );
        let section = out
            .find("aria-labelledby=\"author-works-tab\"")
            .expect("works section");
        let heading = out
            .find("id=\"author-works-heading\"")
            .expect("works heading");
        let state = find_true_empty_region(&out).expect("region state");
        let art = out.find(ART).expect("illustration");
        let message = out.find(NO_PUBLIC_WORKS).expect("message");
        assert!(
            section < heading && heading < state && state < art && art < message,
            "{out}"
        );
        assert!(
            out[section..].contains("</section>")
                && message < section + out[section..].find("</section>").unwrap(),
            "{out}"
        );
        // No call to action and no compact or page-wide placement for this state.
        assert!(!out[state..].contains("vk-empty-state__actions"), "{out}");
        assert!(
            !out.contains("vk-empty-state--compact") && !out.contains("vk-state-page"),
            "{out}"
        );
        assert_eq!(out.matches(ART).count(), 1, "{out}");
    }

    #[test]
    fn only_a_settled_empty_head_is_a_true_empty() {
        for out in [
            region(page(vec![], None), false, false),
            region(None, false, false),
        ] {
            assert!(find_true_empty_region(&out).is_some(), "{out}");
            assert!(out.contains(ART) && out.contains(NO_PUBLIC_WORKS), "{out}");
            assert!(
                !out.contains("<a") && !out.contains("vk-ui-button") && !out.contains("role="),
                "{out}"
            );
        }
        let tail = region(page(vec![], None), false, true);
        assert!(
            tail.contains("vk-empty-state--compact vk-author-works-empty"),
            "{tail}"
        );
        assert!(
            tail.contains("Trang này không còn tác phẩm.") && tail.contains("Về trang đầu"),
            "{tail}"
        );
        let head_with_next = region(page(vec![], Some("c2")), true, false);
        assert!(
            head_with_next.contains("Trang tiếp") && head_with_next.contains("?cursor=c2"),
            "{head_with_next}"
        );
        let restart = region(Some(ProfileWorks::Restart), true, true);
        assert!(
            restart.contains("role=\"alert\"") && restart.contains("Về trang đầu"),
            "{restart}"
        );
        let failed = region(None, true, false);
        assert!(
            failed.contains("Chưa tải được danh sách tác phẩm.")
                && failed.contains("vk-ui-button")
                && failed.contains("Thử lại"),
            "{failed}"
        );
        for out in [&tail, &head_with_next, &restart, &failed] {
            assert!(
                !out.contains("vk-empty-state__art") && !out.contains(ART),
                "{out}"
            );
            assert!(
                !out.contains(NO_PUBLIC_WORKS) && !out.contains("vk-empty-state--region"),
                "{out}"
            );
        }
        for out in [&restart, &failed] {
            assert!(!out.contains("vk-empty-state"), "{out}");
        }
        // The profile's unavailable pages keep their own branch without the works artwork.
        for resolution in [
            Ok(AuthorResolution::Gone),
            Ok(AuthorResolution::Missing),
            Err(crate::api::LoadError::Unavailable),
        ] {
            let out = Owner::new().with(|| {
                leptos_meta::provide_meta_context();
                let status = crate::pages::ResponseStatus::capture();
                render_profile(
                    resolution,
                    &status,
                    "le-thu",
                    None,
                    RwSignal::new(None),
                    StoredValue::new(None),
                    || {},
                )
                .to_html()
            });
            assert!(
                !out.contains(ART) && !out.contains(NO_PUBLIC_WORKS),
                "{out}"
            );
        }
    }

    #[test]
    fn editorial_item_shows_only_supplied_public_facts_behind_one_link() {
        let mut rich = work("w-1", "Mưa tháng Bảy");
        rich.excerpt = Some("Trời ngả chiều qua mái ngói cũ.\nGió về chậm qua hiên.".into());
        rich.first_published_at = Some("2026-10-29T18:00:00Z".into());
        rich.tags = vec![tag("form", "Thơ"), tag("theme", "Ký ức")];
        let mut prose = work("w-2", "Gió ngoài hiên");
        prose.excerpt = Some("Chiều hôm ấy, gió trở về qua những tán cây.".into());
        let long = "Mộtnhanđềrấtdàikhôngcókhoảngtrắngđểxuốngdòngtrênmànhìnhhẹp".repeat(3);
        let out = region(
            page(vec![rich, prose, work("w-3", &long)], None),
            true,
            false,
        );
        assert_eq!(out.matches("<li").count(), 3, "{out}");
        assert_eq!(out.matches("<a").count(), 3, "{out}");
        assert!(
            !out.contains("vk-ui-button") && !out.contains("vk-ui-link"),
            "{out}"
        );
        for (id, title) in [
            ("w-1", "Mưa tháng Bảy"),
            ("w-2", "Gió ngoài hiên"),
            ("w-3", long.as_str()),
        ] {
            let path = crate::routes::Page::Work.href(id, Some(title));
            let link = format!(
                "<a id=\"profile-work-{id}\" data-profile-return=\"true\" href=\"{path}\" class=\"vk-profile-work__link\">{title}</a>"
            );
            assert!(out.contains(&link), "{out}");
        }
        // Each anchor holds only its title: meta and excerpt sit outside and no link nests.
        for chunk in out.split("<a ").skip(1) {
            let inner = &chunk[..chunk.find("</a>").unwrap()];
            assert!(
                !inner.contains("<p") && !inner.contains("<time") && !inner.contains("<a"),
                "{inner}"
            );
        }
        let first = &out[..out.find("profile-work-w-2").unwrap()];
        assert!(
            first.contains("Thơ</span> · ")
                && first.contains("datetime=\"2026-10-29T18:00:00Z\"")
                && first.contains("Công khai lần đầu")
                && first.contains("29/10/2026, 18:00 UTC"),
            "{first}"
        );
        assert!(
            !first.contains("Ký ức"),
            "only the primary tag is shown: {first}"
        );
        // Line breaks of verse survive the render; prose gets the shorter clamp.
        assert!(first.contains("vk-profile-work__excerpt--lines\">Trời ngả chiều qua mái ngói cũ.\nGió về chậm qua hiên.</p>"), "{first}");
        let second =
            &out[out.find("profile-work-w-2").unwrap()..out.find("profile-work-w-3").unwrap()];
        assert!(
            second
                .contains("class=\"vk-public-row__excerpt vk-profile-work__excerpt\">Chiều hôm ấy"),
            "{second}"
        );
        assert!(
            !second.contains("vk-profile-work__meta") && !second.contains("<time"),
            "{second}"
        );
        let third = &out[out.find("profile-work-w-3").unwrap()..];
        assert!(
            !third.contains("vk-profile-work__meta") && !third.contains("vk-profile-work__excerpt"),
            "{third}"
        );
        assert!(
            !out.contains("vk-empty-state") && !out.contains(ART),
            "{out}"
        );
        // No invented counters: the profile item carries no Thấm, comment or view number.
        for counter in ["Thấm", "nhận xét", "Hữu ích", "lượt xem", "Lượt xem"] {
            assert!(!out.contains(counter), "{counter}: {out}");
        }
        // Date alone, or tag alone, renders without a dangling separator.
        let mut dated = work("w-4", "Chỉ có ngày");
        dated.first_published_at = Some("2026-10-30T08:00:00Z".into());
        let mut tagged = work("w-5", "Chỉ có thẻ");
        tagged.tags = vec![tag("form", "Tản văn")];
        let mut invalid = work("w-6", "Ngày hỏng");
        invalid.first_published_at = Some("không phải ngày".into());
        invalid.excerpt = Some("   ".into());
        let out = region(page(vec![dated, tagged, invalid], None), true, false);
        assert!(
            out.contains("<div data-nosnippet=\"\" class=\"vk-public-row__eyebrow vk-profile-work__meta\"><time"),
            "{out}"
        );
        assert!(
            out.contains("<span class=\"vk-public-row__tag\">Tản văn</span></div>"),
            "{out}"
        );
        assert!(!out.contains(" · "), "{out}");
        let broken = &out[out.find("profile-work-w-6").unwrap()..];
        assert!(
            !broken.contains("vk-profile-work__meta")
                && !broken.contains("vk-profile-work__excerpt"),
            "{broken}"
        );

        let mut counted = work("w-7", "Có số liệu");
        counted.stats = Some(crate::contract::PublicWorkStatsDto {
            tham: 0,
            comments: 1200,
            views: Some(crate::contract::PublicWorkViewsDto {
                count: 45,
                counted_since: None,
            }),
        });
        let counted_out = region(page(vec![counted], None), true, false);
        assert!(
            counted_out.contains("vk-work-stats--quiet")
                && counted_out.contains("data-variant=\"quiet\"")
                && counted_out.contains("title=\"Chưa có Thấm\"")
                && counted_out.contains("title=\"1.200 nhận xét\"")
                && counted_out.contains("title=\"45 lượt xem\""),
            "{counted_out}"
        );
    }
}
