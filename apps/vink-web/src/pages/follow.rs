//! Social Follow Graph UI views (#294): action control, counts/links and paginated list pages.

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::hooks::{use_params_map, use_query_map};
use vink_ui::{
    ActionState, AvatarSize, BackLink, Button, ButtonVariant, Heading, HeadingLevel, Icon,
    IconName, IconSize, Link as UiLink, LinkButton, LinkVariant, TypeRole,
};

use crate::ui::empty_state::{EmptyArtwork, EmptyState, ExploreRecovery, NotFoundContent};
use crate::ui::patterns::{Author as BylineAuthor, AuthorIdentity, ProfileLink};

use super::handle::ProfileSeal;
use crate::account::Session;
use crate::contract::PublicAuthorRef;
use crate::contract::follow::{
    AuthorRelationshipsLoad, FollowDirection, OwnRelationshipsSummary, PublicRelationships,
    valid_canonical_handle,
};
use crate::contract::profile::Visibility;
use crate::follow_state::safe_profile_return;
use crate::session::Standing;
use vink_intl::format_vi_count;

#[cfg(feature = "browser")]
mod browser;
#[cfg(feature = "browser")]
pub(super) use browser::{
    announce_follow_changed, generate_command_id, observe_changes, observe_targets,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RelationshipPersonRow {
    pub author: PublicAuthorRef,
    pub mutual: bool,
    pub return_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LiveListState {
    #[cfg(feature = "browser")]
    Loading,
    Page {
        author: PublicAuthorRef,
        direction: FollowDirection,
        is_own: bool,
        count: Option<i64>,
        people: Vec<RelationshipPersonRow>,
        next_cursor: Option<String>,
        appending: bool,
        append_error: bool,
    },
    Alias {
        href: String,
    },
    Restart {
        author: PublicAuthorRef,
        direction: FollowDirection,
    },
    Private,
    Gone,
    Missing,
    Unavailable,
}

#[cfg(any(feature = "browser", test))]
/// Neither an old cursor nor a page from another projection may extend this list.
fn extend_page(state: &mut LiveListState, page: LiveListState, cursor: &str) -> bool {
    let LiveListState::Page {
        people,
        next_cursor,
        count,
        author,
        direction,
        is_own,
        appending,
        append_error,
    } = state
    else {
        return false;
    };
    let LiveListState::Page {
        people: mut rows,
        next_cursor: next,
        count: total,
        author: target,
        direction: way,
        is_own: own,
        ..
    } = page
    else {
        *state = page;
        return false;
    };
    let mut seen: std::collections::HashSet<_> =
        people.iter().map(|row| &row.author.handle).collect();
    if next_cursor.as_deref() != Some(cursor)
        || author.handle != target.handle
        || *direction != way
        || *is_own != own
        || rows.iter().any(|row| !seen.insert(&row.author.handle))
        || next.as_deref().is_some_and(|n| {
            n == cursor
                || rows.is_empty()
                || people
                    .iter()
                    .any(|row| row.return_cursor.as_deref() == Some(n))
        })
    {
        *state = LiveListState::Restart {
            author: author.clone(),
            direction: *direction,
        };
        return false;
    }
    for row in &mut rows {
        row.return_cursor = Some(cursor.to_owned());
    }
    people.extend(rows);
    *next_cursor = next;
    *count = total;
    *appending = false;
    *append_error = false;
    true
}

impl From<AuthorRelationshipsLoad> for LiveListState {
    fn from(loaded: AuthorRelationshipsLoad) -> Self {
        match loaded {
            AuthorRelationshipsLoad::Page {
                author,
                direction,
                count,
                people,
                next_cursor,
            } => Self::Page {
                author,
                direction,
                is_own: false,
                count,
                people: people
                    .into_iter()
                    .map(|author| RelationshipPersonRow {
                        author,
                        mutual: false,
                        return_cursor: None,
                    })
                    .collect(),
                next_cursor,
                appending: false,
                append_error: false,
            },
            AuthorRelationshipsLoad::Restart { author, direction } => {
                Self::Restart { author, direction }
            }
            AuthorRelationshipsLoad::Alias { href } => Self::Alias { href },
            AuthorRelationshipsLoad::Private => Self::Private,
            AuthorRelationshipsLoad::Gone => Self::Gone,
            AuthorRelationshipsLoad::Missing => Self::Missing,
        }
    }
}

pub(super) fn encode_next_target(handle: &str) -> String {
    let raw = format!("/@{handle}");
    crate::routes::me_sign_in_href(safe_profile_return(&raw).as_deref())
}

/// Names the kind of account under an unfollow question. The question itself keeps the pen name
/// only, so the label describes the dialog and is read right after it.
#[cfg(feature = "browser")]
pub(super) fn bot_note(is_bot: bool, handle: &str) -> Option<AnyView> {
    bot_note_id(is_bot, handle)
        .map(|id| view! { <div id=id><vink_ui::BotBadge /></div> }.into_any())
}

#[cfg(feature = "browser")]
pub(super) fn bot_note_id(is_bot: bool, handle: &str) -> Option<String> {
    is_bot.then(|| format!("unfollow-kind-{handle}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RelationshipSummary {
    Ready(PublicRelationships),
    #[cfg(feature = "browser")]
    Reading,
    #[cfg(feature = "browser")]
    Unavailable,
}

#[component]
pub(super) fn ProfileSocial(
    handle: String,
    pen_name: String,
    #[prop(optional)] is_moderator: bool,
    is_bot: bool,
    #[prop(optional)] image: vink_ui::ImageState,
    #[prop(optional_no_strip)] bio: Option<String>,
    public: Signal<RelationshipSummary>,
    on_summary: Callback<Option<PublicRelationships>>,
    own_relationships: RwSignal<Option<(String, OwnRelationshipsSummary)>>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let session = Session::current();
    let display_handle = format!("@{handle}");
    let stored_handle = StoredValue::new(handle);
    let is_bot = is_bot && !pen_name.trim().is_empty();
    if is_bot && is_moderator {
        leptos::logging::warn!("Conflicting profile projection: bot with Moderator role");
    }
    // A single erased slot keeps both SVG views out of the enclosing SSR stack frame.
    let badge = if is_bot {
        Some(view! { <vink_ui::BotBadge profile=true /> }.into_any())
    } else if is_moderator && !pen_name.trim().is_empty() {
        Some(view! { <vink_ui::ModeratorBadge profile=true /> }.into_any())
    } else {
        None
    };
    let bio = if is_bot && bio.as_deref().is_none_or(|text| text.trim().is_empty()) {
        Some("Tài khoản tự động. Mỗi bài đều có người duyệt trước khi đăng.".into())
    } else {
        bio
    };
    let pen_name = StoredValue::new(pen_name);
    let mutual_scope = RwSignal::new(None::<String>);
    let show_mutual = move || {
        !is_bot
            && mutual_scope.with(|owner| owner.is_some() && *owner == session.profile_scope.get())
    };

    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        if session.profile_scope.get().is_none() {
            own_relationships.set(None);
        }
    });
    view! {
        <header class="vk-author-identity vk-author-social vk-profile-surface">
          <div class="vk-author-identity__top">
            <ProfileSeal pen_name=pen_name.get_value() image />
            <div data-nosnippet="" id="follow" class="vk-follow-region">
            {move || match session.standing.get() {
                // This native link carries no session authority. It is the SSR fallback while
                // the browser is checking standing, and remains the guest action after hydration.
                Standing::Anonymous | Standing::Unknown | Standing::NeedsPrincipal => {
                    let href = encode_next_target(&stored_handle.get_value());
                    view! {
                        // #714: Auth handles availability after activation.
                        <LinkButton attr:id="follow-sign-in" attr:data-profile-return="true"
                            leading=IconName::PersonAdd href>
                            "Theo dõi"
                        </LinkButton>
                    }.into_any()
                }
                Standing::Active(_) => {
                    #[cfg(feature = "browser")]
                    {
                        let scoped_session = move || session.profile_scope.get().into_iter().collect::<Vec<_>>();
                        view! {
                            <For
                                each=scoped_session
                                key=Clone::clone
                                children=move |scope| view! {
                                    <browser::ActiveFollowRegion
                                        scope
                                        handle=stored_handle.get_value()
                                        pen_name=pen_name.get_value()
                                        is_bot
                                        mutual_scope
                                        on_summary
                                        own_relationships
                                    />
                                }
                            />
                        }.into_any()
                    }
                    #[cfg(not(feature = "browser"))]
                    {
                        view! { <span class="vk-follow-ssr-placeholder"></span> }.into_any()
                    }
                }
                Standing::Suspended | Standing::Unavailable => {
                    view! { <span class="vk-follow-ssr-placeholder"></span> }.into_any()
                }
            }}
            </div>
          </div>
          <div class="vk-author-identity__name">
            <div class="vk-author-identity__name-row">
                <h1 id="author-profile-heading" class="vk-ui-identity-name" tabindex="-1">{pen_name.get_value()}</h1>
                {badge}
            </div>
            <p class="vk-ui-identity-handle"><span data-nosnippet="">{display_handle}</span></p>
          </div>
          {bio.map(|text| view! { <p class="vk-author-bio">{text}</p> })}
          <div data-nosnippet="" class="vk-author-social__facts" data-tooltip-group="">
            <ProfileRelationships public own=own_relationships.read_only()
                on_retry=Callback::new(move |()| on_summary.run(None)) />
            {children.map(|score| score())}
          </div>
          <Show when=show_mutual>
              <span data-nosnippet="" id="follow-mutual" class="vk-follow-mutual">"Theo dõi lẫn nhau"</span>
          </Show>
        </header>
    }
    .into_any()
}

#[component]
fn ProfileRelationships(
    public: Signal<RelationshipSummary>,
    own: ReadSignal<Option<(String, OwnRelationshipsSummary)>>,
    on_retry: Callback<()>,
) -> impl IntoView {
    let session = Session::current();
    let summary = Memo::new(move |_| {
        if let Some((scope, own_rel)) = own.get()
            && session.profile_scope.get().as_deref() == Some(scope.as_str())
        {
            Ok((
                Some(own_rel.followers_count),
                own_rel
                    .valid_followers_href()
                    .and_then(|href| FollowDirection::Followers.canonical_href(href)),
                Some(own_rel.following_count),
                own_rel
                    .valid_following_href()
                    .and_then(|href| FollowDirection::Following.canonical_href(href)),
                own_rel.following_visibility,
            ))
        } else {
            #[cfg(not(feature = "browser"))]
            let RelationshipSummary::Ready(pub_rel) = public.get();
            #[cfg(feature = "browser")]
            let pub_rel = match public.get() {
                RelationshipSummary::Ready(rel) => rel,
                RelationshipSummary::Reading => return Err(false),
                RelationshipSummary::Unavailable => return Err(true),
            };
            let following_href = pub_rel
                .valid_following_href()
                .and_then(|href| FollowDirection::Following.canonical_href(href));
            Ok((
                pub_rel.followers_count,
                pub_rel
                    .valid_followers_href()
                    .and_then(|href| FollowDirection::Followers.canonical_href(href)),
                following_href.as_ref().and(pub_rel.following_count),
                following_href,
                None,
            ))
        }
    });

    move || {
        let (f_count, f_href, g_count, g_href, following_visibility) = match summary.get() {
            Ok(facts) => facts,
            Err(failed) => return view! {
                <div id="profile-relationships" class="vk-profile-relationships">
                    {if failed {
                        view! {
                            <p role="status">"Chưa tải được danh sách và số đếm theo dõi."</p>
                            <Button id="profile-relationships-retry" leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal on_press=on_retry>
                                "Thử lại thông tin theo dõi"
                            </Button>
                        }.into_any()
                    } else {
                        view! { <crate::ui::PendingRead label="Đang cập nhật danh sách và số đếm theo dõi…" /> }.into_any()
                    }}
                </div>
            }.into_any(),
        };
        if f_count.is_none() && f_href.is_none() && g_count.is_none() && g_href.is_none() {
            return ().into_any();
        }
        view! {
            <nav id="profile-relationships" class="vk-profile-relationships" aria-label="Quan hệ theo dõi">
                <RelationshipMetric direction=FollowDirection::Followers href=f_href count=f_count />
                <RelationshipMetric direction=FollowDirection::Following href=g_href count=g_count
                    visibility=following_visibility />
            </nav>
        }
        .into_any()
    }
}

pub(super) fn following_visibility_icon(visibility: Visibility) -> IconName {
    match visibility {
        Visibility::Owner => IconName::LockOutline,
        Visibility::Everyone => IconName::PublicOutline,
    }
}

#[component]
fn RelationshipMetric(
    direction: FollowDirection,
    #[prop(optional_no_strip)] href: Option<String>,
    #[prop(optional_no_strip)] count: Option<i64>,
    #[prop(optional_no_strip)] visibility: Option<Visibility>,
) -> impl IntoView {
    let (link_id, count_id) = match direction {
        FollowDirection::Followers => ("profile-followers-link", "profile-followers-count"),
        FollowDirection::Following => ("profile-following-link", "profile-following-count"),
    };
    let label = direction_label(direction);
    let indicator = visibility.filter(|_| count.is_some()).map(|policy| {
        let icon = following_visibility_icon(policy);
        let (name, value) = match policy {
            Visibility::Owner => ("Chỉ mình tôi", "self"),
            Visibility::Everyone => ("Công khai", "everyone"),
        };
        view! {
            <span id="profile-following-visibility-indicator" data-visibility=value>
                <Icon name=icon size=IconSize::Small />
                <span class="vk-ui-visually-hidden">{name}</span>
            </span>
        }
    });
    let number = count.map(|value| {
        view! {
            <span class="vk-profile-metric__value">
                <span class="vk-rel-num vk-profile-metric__number tabular-nums">{format_vi_count(value)}</span>
            </span>
        }
    });
    let content = view! { {number}<span class="vk-rel-label vk-profile-metric__label">{label}{indicator}</span> };
    match href {
        Some(href) => view! {
            <UiLink variant=LinkVariant::Standalone attr:class="vk-rel-stat" attr:id=link_id
                attr:data-profile-return="true" href=href>{content}</UiLink>
        }
        .into_any(),
        None if count.is_some() => view! {
            <span id=count_id class="vk-rel-stat">{content}</span>
        }
        .into_any(),
        None => ().into_any(),
    }
}

#[component]
pub fn FollowersList() -> impl IntoView {
    view! { <RelationshipList direction=FollowDirection::Followers /> }
}

#[component]
pub fn FollowingList() -> impl IntoView {
    view! { <RelationshipList direction=FollowDirection::Following /> }
}

#[component]
fn RelationshipList(direction: FollowDirection) -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    view! {
        <For
            each=move || {
                vec![(
                    params.read().get("author").unwrap_or_default(),
                    query.read().get("cursor"),
                )]
            }
            key=Clone::clone
            children=move |(author, cursor)| match author.strip_prefix('@') {
                Some(name) => view! {
                    <RelationshipListPage name=name.to_string() direction cursor />
                }.into_any(),
                None => view! { <super::NotFound /> }.into_any(),
            }
        />
    }
}

fn direction_label(direction: FollowDirection) -> &'static str {
    match direction {
        FollowDirection::Followers => "Người theo dõi",
        FollowDirection::Following => "Đang theo dõi",
    }
}

fn zero_relationships_copy(direction: FollowDirection) -> &'static str {
    match direction {
        FollowDirection::Followers => "Chưa có người theo dõi.",
        FollowDirection::Following => "Chưa theo dõi tác giả nào.",
    }
}

#[component]
fn RelationshipListPage(
    name: String,
    direction: FollowDirection,
    cursor: Option<String>,
) -> impl IntoView {
    let (generation, _advance) = signal(0u64);
    let live_state: RwSignal<Option<LiveListState>> = RwSignal::new(None);
    let hydrated = RwSignal::new(false);
    let append_trigger = RwSignal::new(0u64);
    let direction_trigger = RwSignal::new(0u64);
    let reload_trigger = RwSignal::new(0u64);
    let first_trigger = RwSignal::new(0u64);

    let data = crate::api::author_relationships_resource(
        name.clone(),
        direction,
        cursor.clone(),
        generation,
    );
    let status = super::ResponseStatus::capture();
    status.set_no_store();

    let renew = move || {
        #[cfg(feature = "browser")]
        reload_trigger.update(|n| *n += 1);
        #[cfg(not(feature = "browser"))]
        _advance.update(|n| *n += 1);
    };

    #[cfg(feature = "browser")]
    {
        Effect::new(move |_| {
            hydrated.set(true);
        });
    }

    let name_for_view = StoredValue::new(name);
    let route_cursor = StoredValue::new(cursor.clone());

    view! {
        <div class="vk-rel-wrapper">
            {
                #[cfg(feature = "browser")]
                {
                    view! {
                        <browser::ListSyncHost
                            name=name_for_view.get_value()
                            direction
                            cursor
                            ssr_data=data
                            live_state
                            append_trigger
                            direction_trigger
                            reload_trigger
                            first_trigger
                        />
                    }.into_any()
                }
                #[cfg(not(feature = "browser"))]
                {
                    let _ = (&cursor, &append_trigger, &reload_trigger);
                    view! { <span></span> }.into_any()
                }
            }
            <Transition fallback=|| view! { <crate::ui::PendingList label="Đang mở danh sách…" shape=vink_ui::SkeletonShape::Byline /> }>
                {move || data.get().map(|(_, result)| view! {
                    <RelationshipListProjection
                        name=name_for_view.get_value()
                        direction
                        cursor=route_cursor.get_value()
                        status=status.clone()
                        initial=result.map_or(LiveListState::Unavailable, LiveListState::from)
                        live=live_state
                        hydrated
                        append_generation=direction_trigger.read_only()
                        on_append=Callback::new(move |()| append_trigger.update(|n| *n += 1))
                        on_retry=Callback::new(move |()| renew())
                        on_first=Callback::new(move |()| first_trigger.update(|n| *n += 1))
                    />
                })}
            </Transition>
        </div>
    }
}

#[component]
fn RelationshipListProjection(
    name: String,
    direction: FollowDirection,
    cursor: Option<String>,
    status: super::ResponseStatus,
    initial: LiveListState,
    live: RwSignal<Option<LiveListState>>,
    hydrated: RwSignal<bool>,
    append_generation: ReadSignal<u64>,
    on_append: Callback<()>,
    on_retry: Callback<()>,
    on_first: Callback<()>,
) -> impl IntoView {
    let initial = StoredValue::new(initial);
    let continued = cursor.is_some();
    let state = Memo::new(move |_| live.get().unwrap_or_else(|| initial.get_value()));
    let page_key = Memo::new(move |_| {
        state.with(|state| match state {
            LiveListState::Page { author, is_own, .. } => Some((
                author.handle.clone(),
                author.pen_name.clone(),
                author.valid_href().map(str::to_owned),
                author.avatar_image(true),
                author.is_bot(),
                *is_own,
            )),
            _ => None,
        })
    });

    view! {
        <For
            each=move || page_key.get().into_iter()
            key=Clone::clone
            children=move |(handle, pen_name, href, image, is_bot, is_own)| view! {
                <RelationshipResults handle pen_name href image is_bot direction is_own
                    continued state hydrated append_generation on_append on_first />
            }
        />
        {move || state.with(|state| match state {
            LiveListState::Page { .. } => ().into_any(),
            current => render_list_status(
                current.clone(),
                &status,
                &name,
                direction,
                cursor.clone(),
                move || on_retry.run(()),
            ),
        })}
    }
}

#[component]
fn RelationshipResults(
    handle: String,
    pen_name: String,
    #[prop(optional_no_strip)] href: Option<String>,
    image: vink_ui::ImageState,
    is_bot: bool,
    direction: FollowDirection,
    is_own: bool,
    continued: bool,
    state: Memo<LiveListState>,
    hydrated: RwSignal<bool>,
    append_generation: ReadSignal<u64>,
    on_append: Callback<()>,
    on_first: Callback<()>,
) -> impl IntoView {
    let heading = format!("{pen_name} · {}", direction_label(direction));
    let public_handle = href.as_ref().map(|_| format!("@{handle}"));
    let seal_name = pen_name.clone();
    let list_url = StoredValue::new(format!("/@{handle}/{}", direction.web_segment()));
    let canonical = crate::canonical_url(&list_url.get_value());
    let count = Memo::new(move |_| {
        state.with(|state| match state {
            LiveListState::Page { count, .. } => *count,
            _ => None,
        })
    });
    let rows = Memo::new(move |_| {
        state.with(|state| match state {
            LiveListState::Page { people, .. } => people
                .iter()
                .filter(|row| row.author.valid_href().is_some())
                .cloned()
                .collect::<Vec<_>>(),
            _ => vec![],
        })
    });
    let has_previous_page = Memo::new(move |_| {
        continued
            || rows.with(|people| {
                people
                    .first()
                    .is_some_and(|row| row.return_cursor.is_some())
            })
    });
    let cursor = Memo::new(move |_| {
        state.with(|state| match state {
            LiveListState::Page { next_cursor, .. } => next_cursor.clone(),
            _ => None,
        })
    });
    let failed = Memo::new(move |_| {
        matches!(
            &*state.read(),
            LiveListState::Page {
                append_error: true,
                ..
            }
        )
    });
    let pending = Memo::new(move |_| {
        matches!(
            &*state.read(),
            LiveListState::Page {
                appending: true,
                ..
            }
        )
    });
    let button_state = Signal::derive(move || {
        if pending.get() {
            ActionState::pending("Đang tải thêm…")
        } else {
            ActionState::Enabled
        }
    });

    let page_title = format!("{heading} · Vink");
    let title = view! {
        <Heading id="relationship-title" level=HeadingLevel::H1 role=TypeRole::Title
            attr:tabindex="-1" attr:aria-label=heading
            attr:class="m-0 font-vk-ui text-vk-page-title max-[759px]:text-vk-size-page-title-narrow vk-ui-identity-name">
            {pen_name}
        </Heading>
    }
    .into_any();
    view! {
        <Title text=page_title />
        {if is_own {
            view! { <Meta name="robots" content="noindex" /> }.into_any()
        } else {
            view! { <Link rel="canonical" href=canonical.clone() /><Meta property="og:url" content=canonical /> }.into_any()
        }}
        <section id="relationship-list"
            class="vk-rel-page vk-rel-page--results vk-state-page mx-auto flex w-full box-border flex-col gap-vk-3 py-vk-3"
            aria-labelledby="relationship-title">
            {href.map(|href| view! {
                <BackLink href label="Hồ sơ"
                    attr:id="rel-back-profile" attr:data-profile-return="true" />
            })}
            <header class="vk-rel-header vk-profile-surface">
                <div class="vk-rel-header__identity">
                    <ProfileSeal pen_name=seal_name image />
                    <div class="vk-author-identity__name">
                        {if is_bot {
                            // Outside the heading: its `aria-label` would hide the label.
                            view! {
                                <div class="vk-author-identity__name-row">
                                    {title}<vink_ui::BotBadge profile=true />
                                </div>
                            }.into_any()
                        } else {
                            title
                        }}
                        {public_handle.map(|handle| view! {
                            <p class="vk-ui-identity-handle"><span data-nosnippet="">{handle}</span></p>
                        })}
                    </div>
                </div>
                <RelationshipDirections handle direction is_own count append_generation />
            </header>
            <Show when=move || rows.with(Vec::is_empty) fallback=move || view! {
                <ul class="vk-rel-list m-0 grid list-none gap-vk-1 p-0">
                    <For
                        each=move || rows.get()
                        key=|row| (row.author.handle.clone(), row.author.pen_name.clone(),
                            row.author.href.clone(), row.author.avatar.clone(), row.author.is_bot(), row.mutual, row.return_cursor.clone())
                        children=move |row| {
                            let row_id = format!("rel-person-{}", row.author.handle);
                            let is_bot = row.author.is_bot();
                            let author = BylineAuthor {
                                image: row.author.avatar_image(false),
                                name: row.author.pen_name,
                                key: None,
                                published_at: String::new(),
                                profile: Some(ProfileLink { href: row.author.href, handle: row.author.handle }),
                                neutral: false,
                                is_moderator: false,
                            };
                            view! {
                                <li class=r"vk-rel-item flex min-w-0 flex-wrap items-center gap-vk-2 py-vk-2 [&>.vk-ui-byline]:flex-[1_1_12rem] [&>.vk-ui-byline>.vk-ui-byline\_\_identity]:w-full"
                                    data-rel-cursor=row.return_cursor>
                                    <AuthorIdentity author is_bot id=Some(row_id) size=AvatarSize::Medium />
                                    {(is_own && row.mutual).then(|| view! {
                                        <span data-nosnippet="" class="vk-follow-mutual bg-transparent px-0 font-vk-ui text-vk-caption text-vk-on-surface-variant">
                                            "Theo dõi lẫn nhau"
                                        </span>
                                    })}
                                </li>
                            }
                        }
                    />
                </ul>
            }>
                {move || state.with(|state| {
                    match state {
                        LiveListState::Page { people, count, next_cursor: None, .. }
                            if !continued && people.is_empty() =>
                        {
                            let title = if *count == Some(0) {
                                zero_relationships_copy(direction)
                            } else {
                                "Danh sách chưa có mục để hiển thị."
                            };
                            view! {
                                <div class=r"vk-state-slot [&_.vk-empty-state\_\_title]:font-vk-ui">
                                    <EmptyState id="relationship-empty" hook="vk-rel-empty"
                                        artwork=EmptyArtwork::Following heading=HeadingLevel::H2 title />
                                </div>
                            }.into_any()
                        }
                        _ => {
                            let message = if continued {
                                "Trang này không còn người nào."
                            } else {
                                "Danh sách chưa có mục để hiển thị."
                            };
                            view! {
                                <EmptyState compact=true id="relationship-empty" message />
                            }.into_any()
                        }
                    }
                })}
            </Show>
            <Show when=move || has_previous_page.get()>
                <UiLink variant=LinkVariant::Standalone attr:id="rel-first-page"
                    attr:data-profile-return="true" href=list_url.get_value()
                    on:click=move |event: leptos::ev::MouseEvent| {
                        // A Back-resumed page can share the first page's address.
                        if !continued && event.button() == 0 && !event.ctrl_key() && !event.meta_key()
                            && !event.shift_key() && !event.alt_key()
                        {
                            event.prevent_default();
                            on_first.run(());
                        }
                    }>
                    <span data-nosnippet="">"Về trang đầu"</span>
                </UiLink>
            </Show>
            <Show when=move || cursor.with(Option::is_some)>
                <div data-nosnippet="" class="vk-rel-pagination grid justify-items-start gap-vk-2">
                    <Show when=move || hydrated.get() fallback=move || {
                        cursor.get().map(|c| view! {
                            <UiLink variant=LinkVariant::Standalone attr:id="rel-next-link"
                                href=format!("{}?cursor={c}", list_url.get_value())>
                                "Trang tiếp"
                            </UiLink>
                        })
                    }>
                        <p class="vk-rel-append-error m-0 text-vk-error" role="status">
                            {move || if failed.get() {
                                "Chưa tải thêm được danh sách. Bạn có thể thử lại tại đây."
                            } else { "" }}
                        </p>
                        <Button id="rel-load-more" variant=ButtonVariant::Tonal state=button_state on_press=on_append>
                            {move || if failed.get() { "Thử lại tải thêm" } else { "Tải thêm" }}
                        </Button>
                    </Show>
                </div>
            </Show>
        </section>
    }
}

const RELATIONSHIP_DIRECTIONS_CLASS: &str = "vk-rel-directions";

#[component]
fn CurrentRelationshipDirection(
    direction: FollowDirection,
    count: Memo<Option<i64>>,
    #[prop(optional)] selected: bool,
) -> impl IntoView {
    view! {
        <span data-nosnippet="" class="vk-rel-direction" aria-current=selected.then_some("page")>
            <span class="min-w-0 wrap-anywhere">{direction_label(direction)}</span>
            {move || count.get().map(|count| view! {
                <span id="relationship-count"
                    class="vk-rel-direction__count tabular-nums">
                    {format_vi_count(count)}
                </span>
            })}
        </span>
    }
}

// Use each direction's effective grant from the public author projection.
#[component]
fn RelationshipDirections(
    handle: String,
    direction: FollowDirection,
    is_own: bool,
    count: Memo<Option<i64>>,
    append_generation: ReadSignal<u64>,
) -> impl IntoView {
    let opposite = match direction {
        FollowDirection::Followers => FollowDirection::Following,
        FollowDirection::Following => FollowDirection::Followers,
    };
    let expected = format!("/@{handle}/{}", opposite.web_segment());
    let (generation, advance) = signal(0);
    Effect::new(move |previous: Option<u64>| {
        let append = append_generation.get();
        if previous.is_some_and(|old| old != append) {
            advance.update(|n| *n += 1);
        }
        append
    });
    let data = (!is_own).then(|| crate::api::author_resource(handle.clone(), None, generation));
    view! {
        <Suspense fallback=move || view! { <CurrentRelationshipDirection direction count /> }>
            {move || {
                let result = if is_own { Some(Ok(true)) } else {
                    data.and_then(|read| read.get()).and_then(|(stamp, result)| {
                        (stamp == generation.get()).then(|| match result {
                            Ok(crate::contract::AuthorResolution::Current { author, relationships, .. })
                                if author.handle == handle => {
                                let href = match opposite {
                                    FollowDirection::Followers => relationships.valid_followers_href(),
                                    FollowDirection::Following => relationships.valid_following_href(),
                                };
                                Ok(href.and_then(|h|opposite.canonical_href(h)).as_deref() == Some(expected.as_str()))
                            }
                            Ok(_) => Ok(false),
                            Err(_) => Err(()),
                        })
                    })
                };
                match result {
                    Some(Ok(true)) => {
                        let current = view! { <CurrentRelationshipDirection direction count selected=true /> };
                        let other = view! {
                            <UiLink variant=LinkVariant::Standalone attr:id="rel-other-direction"
                                attr:data-profile-return="true"
                                attr:class="vk-rel-direction"
                                href=expected.clone()>
                                <span data-nosnippet="">{direction_label(opposite)}</span>
                            </UiLink>
                        };
                        let (left, right) = match direction {
                            FollowDirection::Followers => (current.into_any(), other.into_any()),
                            FollowDirection::Following => (other.into_any(), current.into_any()),
                        };
                        view! {
                            <nav class=RELATIONSHIP_DIRECTIONS_CLASS aria-label="Danh sách theo dõi">
                                {left}{right}
                            </nav>
                        }.into_any()
                    }
                    Some(Err(())) => view! {
                        <div>
                            <CurrentRelationshipDirection direction count />
                            <div data-nosnippet="" class=RELATIONSHIP_DIRECTIONS_CLASS>
                                <p class="m-0" role="status">"Chưa kiểm tra được danh sách theo dõi còn lại."</p>
                                <Button id="rel-direction-retry" leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal
                                    on_press=Callback::new(move |()| advance.update(|n| *n += 1))>
                                    "Thử lại"
                                </Button>
                            </div>
                        </div>
                    }.into_any(),
                    _ => view! { <CurrentRelationshipDirection direction count /> }.into_any(),
                }
            }}
        </Suspense>
    }
}

#[component]
fn RelationshipState(
    icon: IconName,
    title: &'static str,
    message: &'static str,
    #[prop(optional)] state_id: Option<&'static str>,
    #[prop(optional)] alert: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <section data-nosnippet="" id="relationship-list" class="vk-state-page [--vk-type-title-font:var(--vk-font-ui)]"
            aria-labelledby="relationship-title">
            <div id=state_id class="vk-state-slot">
                <EmptyState icon heading=HeadingLevel::H1 title title_id="relationship-title" message alert>
                    {children()}
                </EmptyState>
            </div>
        </section>
    }
}

fn render_list_status(
    state: LiveListState,
    status: &super::ResponseStatus,
    name: &str,
    direction: FollowDirection,
    cursor: Option<String>,
    retry_initial: impl Fn() + Copy + Send + Sync + 'static,
) -> AnyView {
    match state {
        #[cfg(feature = "browser")]
        LiveListState::Loading => {
            view! { <crate::ui::PendingList label="Đang tải danh sách…" shape=vink_ui::SkeletonShape::Byline /> }.into_any()
        }
        LiveListState::Page { .. } => ().into_any(),
        LiveListState::Alias { href } => {
            let Some(href)=direction.canonical_href(&href) else {
                status.set(404);
                return view!{<Meta name="robots" content="noindex"/><NotFoundContent />}.into_any();
            };
            super::handle::redirect_alias(
                status,
                &format!("/@{name}/{}", direction.web_segment()),
                &href,
            );
            view! { <UiLink href=href><span data-nosnippet="">"Mở địa chỉ hiện tại"</span></UiLink> }.into_any()
        }
        LiveListState::Restart { author, direction } => {
            let list_url = format!("/@{}/{}", author.handle, direction.web_segment());
            view! {
                <Title text="Danh sách theo dõi · Vink" />
                <RelationshipState icon=IconName::Refresh title="Danh sách đã thay đổi"
                    message="Vị trí trang không còn khớp với danh sách hiện tại." alert=true>
                    <UiLink variant=LinkVariant::Standalone href=list_url attr:id="rel-first-page"
                        attr:data-profile-return="true">"Về trang đầu"</UiLink>
                </RelationshipState>
            }
            .into_any()
        }
        LiveListState::Private => {
            status.set(403);
            let profile_href = valid_canonical_handle(name).then(|| format!("/@{name}"));
            view! {
                <Title text="Danh sách riêng tư · Vink" />
                <Meta name="robots" content="noindex" />
                <RelationshipState icon=IconName::Lock title="Danh sách riêng tư"
                    message="Chỉ tác giả có thể xem danh sách này." state_id="relationship-private">
                    {match profile_href {
                        Some(href) => view! {
                            <BackLink href label="hồ sơ" show_destination=true
                                attr:id="rel-back-profile" attr:data-profile-return="true" />
                        }.into_any(),
                        None => view! { <ExploreRecovery /> }.into_any(),
                    }}
                </RelationshipState>
            }
            .into_any()
        }
        LiveListState::Gone => {
            status.set(410);
            view! {
                <Title text="Hồ sơ không còn trên Vink" />
                <RelationshipState icon=IconName::PersonRemove title="Hồ sơ không còn trên Vink"
                    message="Tài khoản của tác giả đã được xóa.">
                    <ExploreRecovery />
                </RelationshipState>
            }
            .into_any()
        }
        LiveListState::Missing => {
            status.set(404);
            view! { <NotFoundContent heading_id="relationship-title" /> }.into_any()
        }
        LiveListState::Unavailable => {
            status.set(503);
            let path = format!("/@{name}/{}", direction.web_segment());
            view! {
                <Title text="Chưa tải được danh sách · Vink" />
                <Meta name="robots" content="noindex" />
                <RelationshipState icon=IconName::Error title="Chưa tải được danh sách"
                    message="Hãy kiểm tra kết nối rồi thử lại.">
                    <super::handle::RetryRead id="rel-retry" path cursor
                        on_retry=Callback::new(move |()| retry_initial()) />
                </RelationshipState>
            }
            .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(handle: &str, next: Option<&str>) -> LiveListState {
        let author = |handle: &str| PublicAuthorRef {
            pen_name: handle.into(),
            handle: handle.into(),
            href: format!("/@{handle}"),
            avatar: None,
            is_moderator: None,
            account_kind: None,
        };
        AuthorRelationshipsLoad::Page {
            author: author("song"),
            direction: FollowDirection::Followers,
            count: Some(3),
            people: vec![author(handle)],
            next_cursor: next.map(str::to_owned),
        }
        .into()
    }

    #[test]
    fn relationship_chain_rejects_overlap_cycle_wrong_cursor_and_changed_authority() {
        let mut chain = page("one", Some("p2"));
        assert!(extend_page(&mut chain, page("two", Some("p3")), "p2"));
        assert!(matches!(&chain, LiveListState::Page {people, ..}
            if people.len()==2 && people[1].return_cursor.as_deref()==Some("p2")));
        let mut private = page("three", None);
        if let LiveListState::Page { is_own, .. } = &mut private {
            *is_own = true;
        }
        for (tail, cursor) in [
            (page("two", None), "p3"),
            (page("three", Some("p2")), "p3"),
            (page("three", None), "stale"),
            (private, "p3"),
        ] {
            let mut copy = chain.clone();
            assert!(!extend_page(&mut copy, tail, cursor));
            assert!(matches!(copy, LiveListState::Restart { .. }));
        }
        assert!(!extend_page(&mut chain, LiveListState::Private, "p3"));
        assert_eq!(chain, LiveListState::Private);
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn a_bot_is_labelled_beside_its_name_in_the_list_and_its_heading() {
        use crate::contract::AccountKind;
        let render = |owner_kind, row_kind| {
            let LiveListState::Page { author, .. } = page("one", None) else {
                unreachable!()
            };
            let person = |handle: &str, account_kind| PublicAuthorRef {
                handle: handle.into(),
                href: format!("/@{handle}"),
                account_kind,
                ..author.clone()
            };
            let state = LiveListState::Page {
                author: person("song", owner_kind),
                direction: FollowDirection::Following,
                is_own: true,
                count: Some(2),
                // Two people may share a pen name. Only the confirmed bot carries the label.
                people: [("ban", None), ("may", row_kind)]
                    .map(|(handle, kind)| RelationshipPersonRow {
                        author: person(handle, kind),
                        mutual: false,
                        return_cursor: None,
                    })
                    .into(),
                next_cursor: None,
                appending: false,
                append_error: false,
            };
            Owner::new().with(|| {
                leptos_meta::provide_meta_context();
                provide_context(leptos_router::location::RequestUrl::new("/"));
                let live = RwSignal::new(Some(state));
                view! {
                    <leptos_router::components::Router>
                        <RelationshipListProjection name="song".into()
                            direction=FollowDirection::Following cursor=None
                            status=super::super::ResponseStatus::capture()
                            initial=LiveListState::Unavailable live hydrated=RwSignal::new(true)
                            append_generation=RwSignal::new(0).read_only()
                            on_append=Callback::new(|()| {}) on_retry=Callback::new(|()| {})
                            on_first=Callback::new(|()| {}) />
                    </leptos_router::components::Router>
                }
                .to_html()
            })
        };
        let bot = Some(AccountKind::Bot);
        let undeclared = render(None, None);
        assert!(!undeclared.contains("vk-ui-bot-badge"), "{undeclared}");
        for kind in [AccountKind::Member, AccountKind::Unknown] {
            assert_eq!(render(Some(kind), Some(kind)), undeclared, "{kind:?}");
        }
        let row = render(None, bot);
        assert_eq!(row.matches("vk-ui-bot-badge").count(), 1, "{row}");
        assert!(row.find("rel-person-may").unwrap() < row.find("vk-ui-bot-badge").unwrap());
        let heading = render(bot, None);
        assert_eq!(heading.matches("vk-ui-bot-badge").count(), 1, "{heading}");
        let label = heading.find("vk-ui-bot-badge").unwrap();
        assert!(heading.find("</h1>").unwrap() < label, "{heading}");
        assert!(label < heading.find(">@song<").unwrap(), "{heading}");
    }

    #[test]
    fn private_list_uses_one_safe_return_with_the_destination_icon() {
        for (handle, href, icon, label) in [
            ("ben-song", "/@ben-song", "arrow-back", "Về hồ sơ"),
            ("ben-song/../", "/", "explore-outline", "Về Khám phá"),
            (
                "ben-song/dang-theo-doi",
                "/",
                "explore-outline",
                "Về Khám phá",
            ),
        ] {
            let html = Owner::new().with(|| {
                leptos_meta::provide_meta_context();
                render_list_status(
                    LiveListState::Private,
                    &super::super::ResponseStatus::capture(),
                    handle,
                    FollowDirection::Followers,
                    None,
                    || {},
                )
                .to_html()
            });
            let actions = html.split_once("vk-empty-state__actions").unwrap().1;
            assert_eq!(actions.matches("<a ").count(), 1);
            assert!(actions.contains(&format!("href=\"{href}\"")));
            let (glyph, text) = actions.split_once("</svg>").unwrap();
            assert!(glyph.contains(&format!("data-icon=\"{icon}\"")));
            assert!(glyph.contains("aria-hidden=\"true\"") && text.contains(label));
        }
    }
}
