//! Actor-free author search inside Khám phá. The hydrated Follow overlay has its own session scope.
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_navigate;
use vink_ui::{Heading, HeadingLevel, TypeRole};

use super::{ResponseStatus, focus_recovery};
use crate::api::{self, InvalidRead, LoadError};
use crate::contract::{PublicAuthorPage, PublicAuthorRef};
use crate::discovery::{ExploreContext, SEARCH_GROUP_LIMIT, SearchScope};
use crate::ui::empty_state::{EmptyArtwork, EmptyState};
use crate::ui::patterns::{Author, AuthorIdentity, ProfileLink};

#[cfg(feature = "browser")]
mod browser;

const RESULTS_HEADING: &str = "author-search-results-heading";
const RESULTS_SECTION: &str = "author-search-results";

#[derive(Clone, Copy)]
pub(crate) struct AuthorSearchRead {
    q: StoredValue<String>,
    active_cursor: RwSignal<Option<String>>,
    generation: RwSignal<u64>,
    resource: Resource<(u64, Result<PublicAuthorPage, LoadError>)>,
}

impl AuthorSearchRead {
    pub(super) fn new(context: &ExploreContext) -> Self {
        let q = StoredValue::new(context.query.q.clone());
        let active_cursor = RwSignal::new(context.query.cursor.clone());
        let generation = RwSignal::new(0u64);
        let resource = api::author_search_resource(q, active_cursor, generation);
        Self {
            q,
            active_cursor,
            generation,
            resource,
        }
    }

    pub(super) fn has_rows(self) -> Option<bool> {
        self.resource.with(|result| {
            result.as_ref().map(|(stamp, answer)| {
                *stamp == self.generation.get()
                    && answer.as_ref().is_ok_and(|page| {
                        page.authors
                            .iter()
                            .any(|author| author.valid_href().is_some())
                    })
            })
        })
    }

    pub(super) fn confirmed_empty(self) -> bool {
        self.active_cursor.with(Option::is_none)
            && self.resource.with(|result| {
                matches!(result, Some((stamp, Ok(page))) if *stamp == self.generation.get()
                && page.authors.is_empty() && page.next_cursor.is_none())
            })
    }
}

#[component]
pub(super) fn AuthorSearch(
    context: ExploreContext,
    read: AuthorSearchRead,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    #[cfg(all(feature = "wasm-split", feature = "csr", target_family = "wasm"))]
    return crate::split_routes::author_search(context, read, refresh);
    #[cfg(not(all(feature = "wasm-split", feature = "csr", target_family = "wasm")))]
    author_search_content(context, read, refresh)
}

pub(crate) fn author_search_content(
    context: ExploreContext,
    read: AuthorSearchRead,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    let status = ResponseStatus::capture();
    status.set_no_store();
    let combined = context.scope == Some(SearchScope::All);
    // #738: in Tất cả, tag filters narrow the works group only; authors keep their own scope.
    let tag_scope_note = combined && !context.query.tags.is_empty();
    let first = context.search_in(SearchScope::Authors);
    let url_has_cursor = context.query.cursor.is_some();
    let context = StoredValue::new(context);
    let AuthorSearchRead {
        q,
        active_cursor,
        generation,
        resource,
    } = read;
    let renew = move || generation.update(|value| *value += 1);
    #[cfg(feature = "browser")]
    browser::observe(active_cursor, renew);
    #[cfg(feature = "browser")]
    let return_notice = browser::return_notice(resource, active_cursor, generation);
    #[cfg(not(feature = "browser"))]
    let return_notice = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let own_handle = browser::own_handle();
    #[cfg(not(feature = "browser"))]
    let own_handle = Signal::stored(None);

    let canonical = context.with_value(|ctx| crate::canonical_url(&ctx.href(None)));
    let navigate = use_navigate();
    let reset = move || {
        return_notice.set(false);
        #[cfg(feature = "browser")]
        super::clear_profile_return();
        if url_has_cursor {
            navigate(&first.href(None), Default::default());
        } else {
            active_cursor.set(None);
            renew();
        }
    };
    let focus_target = if combined {
        RESULTS_SECTION
    } else {
        RESULTS_HEADING
    };
    let restart = Callback::new({
        let reset = reset.clone();
        move |()| {
            reset();
            focus_recovery(focus_target);
        }
    });
    Effect::watch(move || refresh.get(), move |_, _, _| reset(), false);
    let suggestions = q.with_value(|q| q.trim().is_empty());
    let refresh_results = Callback::new(move |()| {
        focus_recovery(focus_target);
        renew();
    });

    view! {
        {(!combined).then(|| view! {
            <Title text="Tìm tác giả · Vink" />
            <super::PublicHead title="Tìm tác giả".to_owned() description="Tìm tác giả Vink theo bút danh hoặc @handle.".to_owned() canonical />
        })}
        <section id=RESULTS_SECTION tabindex=combined.then_some("-1") aria-label=combined.then_some("Tác giả") aria-labelledby=(!combined).then_some(RESULTS_HEADING) class="vk-author-search vk-author-search__results grid [grid-template-columns:minmax(0,1fr)] [min-inline-size:0] wrap-anywhere"
            class=("gap-vk-2", combined) class=("gap-vk-3", !combined)>
            {(!combined).then(|| q.with_value(|q| results_heading(q)))}
            <Show when=move || return_notice.get()>
                <p id="author-search-notice" role="status" class="vk-author-search__notice">
                    <span data-nosnippet="">"Một hồ sơ không còn truy cập được; danh sách đã cập nhật."</span>
                </p>
            </Show>
            <Transition fallback=move || view! {
                {combined.then(author_group_heading)}
                {search_loading(suggestions)}
            }>
                {move || {
                    let current = resource.get();
                    if combined && read.confirmed_empty() && !return_notice.get() {
                        return ().into_any();
                    }
                    let content = match current {
                        Some((stamp, result)) if stamp == generation.get() => match result {
                            Ok(page) => view! {
                                <AuthorResults page q context combined cursor=active_cursor.get_untracked() own_handle
                                    on_refresh=refresh_results on_restart=restart />
                            }.into_any(),
                            Err(error) => {
                                if !combined {
                                    status.set(if error.is_invalid() { 422 } else { 503 });
                                }
                                view! {
                                    <SearchError error context cursor=active_cursor.get_untracked()
                                        on_retry=Callback::new(move |()| renew()) on_restart=restart />
                                }.into_any()
                            }
                        },
                        _ => search_loading(suggestions).into_any(),
                    };
                    view! {
                        {combined.then(author_group_heading)}
                        {tag_scope_note.then(|| view! {
                            <p id="author-search-tag-scope" class="vk-author-search__scope-note"><span data-nosnippet="">"Bộ lọc thẻ chỉ áp dụng cho tác phẩm."</span></p>
                        })}
                        {content}
                    }.into_any()
                }}
            </Transition>
        </section>
    }
}

fn author_group_heading() -> impl IntoView {
    view! {
        <div data-nosnippet="" class="vk-search-group-heading">
            <Heading id=RESULTS_HEADING level=HeadingLevel::H2 role=TypeRole::Title>"Tác giả"</Heading>
        </div>
    }
}

fn results_heading(q: &str) -> impl IntoView + use<> {
    let suggestions = q.trim().is_empty();
    let title = if suggestions {
        "Tác giả đề xuất".into()
    } else {
        format!("Tác giả khớp “{q}”")
    };
    view! {
        <Heading id=RESULTS_HEADING level=HeadingLevel::H2 role=TypeRole::Title attr:tabindex="-1">
            <span data-nosnippet="">{title}</span>
        </Heading>
    }
}

fn search_loading(suggestions: bool) -> impl IntoView {
    view! {
        <crate::ui::PendingList shape=vink_ui::SkeletonShape::Byline attr:id="author-search-loading"
            label=if suggestions { "Đang tải tác giả đề xuất…" } else { "Đang tìm tác giả…" } />
    }
}

#[component]
fn SearchError(
    error: LoadError,
    context: StoredValue<ExploreContext>,
    cursor: Option<String>,
    on_retry: Callback<()>,
    on_restart: Callback<()>,
) -> impl IntoView {
    let restart = error == LoadError::Invalid(InvalidRead::RestartCursor);
    let (message, label, href, can_retry) = match error {
        LoadError::Invalid(InvalidRead::RestartCursor) => (
            "Vị trí trang không còn khớp với kết quả tìm.",
            "Về trang đầu",
            search_page_href(context, None),
            false,
        ),
        LoadError::Invalid(_) => (
            "Hãy nhập bút danh tối đa 100 ký tự hoặc @handle hiện tại.",
            "Sửa từ khóa",
            "#public-query".into(),
            false,
        ),
        LoadError::Unavailable | LoadError::NotFound => (
            "Chưa tải được danh sách tác giả",
            "Thử lại",
            search_page_href(context, cursor),
            true,
        ),
    };
    view! {
        <div data-nosnippet="" class="vk-author-search__error grid gap-vk-2" id="author-search-error" role="alert">
            {if can_retry {
                view! {
                    <Heading level=HeadingLevel::H3 role=TypeRole::Title>{message}</Heading>
                }.into_any()
            } else {
                view! { <p>{message}</p> }.into_any()
            }}
            <a id=restart.then_some("author-search-first") class="vk-ui-link" href=href on:click=move |event| {
                if restart && ordinary_click(&event) {
                    event.prevent_default();
                    on_restart.run(());
                } else if can_retry && ordinary_click(&event) {
                    event.prevent_default();
                    focus_recovery(if context.with_value(|context| context.scope == Some(SearchScope::All)) {
                        RESULTS_SECTION
                    } else {
                        RESULTS_HEADING
                    });
                    on_retry.run(());
                }
            }>{label}</a>
        </div>
    }
}

#[component]
fn SearchEmpty(suggestions: bool) -> impl IntoView {
    if suggestions {
        return view! { <div id="author-search-empty" role="status">
            <EmptyState artwork=EmptyArtwork::Following message="Chưa có tác giả đề xuất." />
        </div> }
        .into_any();
    }
    view! {
        <div id="author-search-empty">
            <EmptyState artwork=EmptyArtwork::NoResults hook="vk-discovery-query-miss"
                heading=HeadingLevel::H2 title="Không tìm thấy tác giả" announce=true
                message="Thử một từ khóa khác." />
        </div>
    }
    .into_any()
}

fn search_page_href(context: StoredValue<ExploreContext>, cursor: Option<String>) -> String {
    let mut context = context.get_value();
    context.query.cursor = cursor;
    context.href(None)
}

fn ordinary_click(event: &leptos::ev::MouseEvent) -> bool {
    !event.default_prevented()
        && event.button() == 0
        && !(event.ctrl_key() || event.meta_key() || event.shift_key() || event.alt_key())
}

#[derive(Clone)]
struct AuthorRow {
    author: PublicAuthorRef,
    cursor: Option<String>,
}

#[derive(Clone)]
struct SearchResults {
    rows: Vec<AuthorRow>,
    next: Option<String>,
    appending: bool,
    append_error: Option<LoadError>,
}

#[component]
fn AuthorResults(
    page: PublicAuthorPage,
    q: StoredValue<String>,
    context: StoredValue<ExploreContext>,
    combined: bool,
    cursor: Option<String>,
    on_refresh: Callback<()>,
    on_restart: Callback<()>,
    own_handle: Signal<Option<String>>,
) -> impl IntoView {
    let has_cursor = cursor.is_some();
    let has_next = page.next_cursor.is_some();
    let source_empty = page.authors.is_empty();
    let mut rows = rows(page.authors, cursor.as_deref());
    let more_in_scope = combined && (rows.len() > SEARCH_GROUP_LIMIT || has_next);
    if combined {
        rows.truncate(SEARCH_GROUP_LIMIT);
    }
    let first_href =
        context.with_value(|context| context.search_in(SearchScope::Authors).href(None));
    let results = RwSignal::new(SearchResults {
        rows,
        next: page.next_cursor.filter(|_| !combined),
        appending: false,
        append_error: None,
    });
    #[cfg(feature = "browser")]
    let (append, membership) = browser::enhance(q, results);
    #[cfg(not(feature = "browser"))]
    let _ = (on_refresh, own_handle);

    let suggestions = q.with_value(|q| q.trim().is_empty());
    view! {
        <Show when=move || results.with(|state| state.rows.is_empty())>
            {if has_cursor || has_next {
                view! { <p role="status"><span data-nosnippet="">"Trang này chưa có tác giả."</span></p> }.into_any()
            } else if !source_empty {
                view! { <p role="status"><span data-nosnippet="">"Chưa thể hiển thị kết quả tác giả."</span></p> }.into_any()
            } else if !combined {
                view! { <SearchEmpty suggestions /> }.into_any()
            } else {
                ().into_any()
            }}
        </Show>
        <ul class="vk-author-search__list" id="author-search-list" role="list"
            aria-busy=move || results.with(|state| state.appending).to_string()>
            <For each=move || results.with(|state| state.rows.clone())
                key=|row| (row.author.handle.clone(), row.author.pen_name.clone(), row.author.is_bot())
                children=move |row| {
                    let author = row.author;
                    let handle = author.handle.clone();
                    #[cfg(feature = "browser")]
                    let (pen_name, is_bot) = (author.pen_name.clone(), author.is_bot());
                    let id = format!("search-author-{handle}");
                    let identity = q.with_value(|q| search_author_identity(author, id, q));
                    view! {
                        <li class="vk-author-search__row" data-author-cursor=row.cursor>
                            {identity}
                            {
                                #[cfg(feature = "browser")]
                                { view! { <browser::AuthorFollow handle pen_name is_bot membership own_handle on_refresh /> } }
                                #[cfg(not(feature = "browser"))]
                                { let _ = handle; }
                            }
                        </li>
                    }
                }
            />
        </ul>
        {more_in_scope.then(|| view! {
            <a id="search-more-authors" class="vk-ui-link vk-search-more" href=first_href><span data-nosnippet="">"Xem thêm tác giả"</span></a>
        })}
        <div data-nosnippet="" class="grid justify-items-start gap-vk-2">
            {move || results.with(|state| state.append_error.as_ref().map(|error| {
                let (message, restart) = match error {
                    LoadError::Invalid(InvalidRead::RestartCursor) =>
                        ("Danh sách đã thay đổi. Hãy tìm lại từ trang đầu.", true),
                    _ => ("Chưa tải thêm được tác giả.", false),
                };
                view! { <div data-nosnippet="" class="vk-author-search__error grid gap-vk-2" role="alert">
                    <p>{message}</p>
                    {restart.then(|| view! { <FirstSearchPage context on_restart /> })}
                </div> }
            }))}
            <Show when=move || results.with(|state| {
                state.next.is_some()
                    && state.append_error != Some(LoadError::Invalid(InvalidRead::RestartCursor))
            })>
                <div class="flex flex-wrap items-center gap-vk-2">
                    <a id="author-search-more" class="vk-ui-link"
                        aria-disabled=move || results.with(|state| state.appending).then_some("true")
                        href=move || results.with(|state| search_page_href(context, state.next.clone()))
                        on:click=move |event| {
                            #[cfg(feature = "browser")]
                            if ordinary_click(&event) && append() {
                                event.prevent_default();
                            }
                            #[cfg(not(feature = "browser"))]
                            let _ = event;
                        }>
                        {move || results.with(|state| if state.append_error.is_some() {
                            "Thử tải thêm"
                        } else { "Tải thêm tác giả" })}
                    </a>
                    <Show when=move || results.with(|state| state.appending)>
                        <crate::ui::PendingRead label="Đang tải thêm tác giả…" />
                    </Show>
                </div>
            </Show>
            <Show when=move || has_cursor && results.with(|state| state.rows.is_empty()
                && state.append_error != Some(LoadError::Invalid(InvalidRead::RestartCursor)))>
                <FirstSearchPage context on_restart />
            </Show>
        </div>
    }
}

fn search_author_identity(author: PublicAuthorRef, id: String, q: &str) -> AnyView {
    let q = q.trim();
    let handle_query = q.starts_with('@');
    let profile = author.valid_href().map(|href| ProfileLink {
        href: href.into(),
        handle: author.handle.clone(),
    });
    let highlight_handle = q.strip_prefix('@').is_some_and(|requested| {
        profile
            .as_ref()
            .is_some_and(|profile| profile.handle.eq_ignore_ascii_case(requested))
    });
    let name_view =
        (!handle_query).then(|| super::discovery::highlighted_text(&author.pen_name, q));
    let is_bot = author.is_bot();
    let author = Author {
        image: author.avatar_image(false),
        profile,
        name: author.pen_name,
        key: None,
        published_at: String::new(),
        neutral: false,
        is_moderator: false,
    };
    view! { <AuthorIdentity author is_bot id=Some(id) name_view highlight_handle /> }.into_any()
}

#[component]
fn FirstSearchPage(
    context: StoredValue<ExploreContext>,
    on_restart: Callback<()>,
) -> impl IntoView {
    view! {
        <a id="author-search-first" class="vk-ui-link" href=search_page_href(context, None)
            on:click=move |event| {
                if ordinary_click(&event) {
                    event.prevent_default();
                    on_restart.run(());
                }
            }>"Về trang đầu"</a>
    }
}

fn rows(authors: Vec<PublicAuthorRef>, cursor: Option<&str>) -> Vec<AuthorRow> {
    authors
        .into_iter()
        .filter(|author| author.valid_href().is_some())
        .map(|author| AuthorRow {
            author,
            cursor: cursor.map(str::to_owned),
        })
        .collect()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::discovery::ExploreQuery;

    fn author_context(q: &str) -> StoredValue<ExploreContext> {
        StoredValue::new(ExploreContext {
            scope: Some(SearchScope::Authors),
            query: ExploreQuery::new(q.into(), Vec::new(), None),
            ..Default::default()
        })
    }

    #[test]
    fn headings_and_loading_labels_follow_the_query() {
        Owner::new().with(|| {
            let suggestions = results_heading("").to_html();
            assert!(suggestions.contains("Tác giả đề xuất"));
            assert!(!suggestions.contains("author-search-note"));
            assert!(!suggestions.contains("Ai cũng thấy"));

            let matching = results_heading("Bút danh Đỗ").to_html();
            assert!(matching.contains("id=\"author-search-results-heading\""));
            assert!(matching.contains("tabindex=\"-1\""));
            assert!(matching.contains("Tác giả khớp “Bút danh Đỗ”"));
            assert!(!matching.contains("author-search-note"));

            assert!(
                search_loading(true)
                    .to_html()
                    .contains("Đang tải tác giả đề xuất…")
            );
            assert!(
                search_loading(false)
                    .to_html()
                    .contains("Đang tìm tác giả…")
            );
        });
    }

    #[test]
    fn empty_search_has_one_concise_status_and_no_actions() {
        Owner::new().with(|| {
            let missing = view! { <SearchEmpty suggestions=false /> }.to_html();
            assert!(missing.contains("Không tìm thấy tác giả"));
            assert!(missing.contains("Thử một từ khóa khác."));
            assert_eq!(missing.matches("role=\"status\"").count(), 1);
            assert!(!missing.contains("href="));

            let suggestions = view! { <SearchEmpty suggestions=true /> }.to_html();
            assert!(suggestions.contains("Chưa có tác giả đề xuất."));
            assert!(!suggestions.contains("href="));
        });
    }

    #[test]
    fn failure_calls_for_retry_with_the_same_cursor_and_keeps_invalid_recovery() {
        Owner::new().with(|| {
            let render = |error| {
                let context = author_context("bút danh");
                let noop = Callback::new(|()| {});
                view! { <SearchError error context cursor=Some("page-2".into()) on_retry=noop on_restart=noop /> }
                    .to_html()
            };
            for error in [LoadError::Unavailable, LoadError::NotFound] {
                let retry = render(error);
                assert!(retry.contains("id=\"author-search-error\" role=\"alert\""));
                assert!(retry.contains("Chưa tải được danh sách tác giả"));
                assert!(retry.contains("Thử lại"));
                assert!(retry.contains("&amp;cursor=page-2&amp;search=authors\""));
                assert!(!retry.contains("author-search-empty"));
            }
            let restart = render(LoadError::Invalid(InvalidRead::RestartCursor));
            assert!(restart.contains("Vị trí trang không còn khớp với kết quả tìm."));
            assert!(restart.contains("Về trang đầu"));
            assert!(!restart.contains("cursor=page-2"));

            let invalid = render(LoadError::Invalid(InvalidRead::Fallback));
            assert!(invalid.contains("Hãy nhập bút danh tối đa 100 ký tự hoặc @handle hiện tại."));
            assert!(invalid.contains("href=\"#public-query\""));
            assert!(invalid.contains("Sửa từ khóa"));
        });
    }

    #[test]
    fn exact_handle_mark_preserves_canonical_text_and_accessible_identity() {
        Owner::new().with(|| {
            let render = |q| {
                search_author_identity(
                    PublicAuthorRef {
                        is_moderator: None,
                        account_kind: None,
                        avatar: None,
                        pen_name: "Đỗ Ánh".into(),
                        handle: "do-anh".into(),
                        href: "/@do-anh".into(),
                    },
                    "search-author-do-anh".into(),
                    q,
                )
                .to_html()
            };
            let matching = render(" @DO-ANH ");
            let plain = render("");
            assert!(plain.contains("<span data-nosnippet=\"\" class=\"vk-ui-byline__handle vk-ui-identity-handle\">@do-anh</span>"));
            assert!(matching.contains("<span class=\"vk-ui-byline__name vk-ui-identity-name\">Đỗ Ánh</span>"));
            let marked = "<span data-nosnippet=\"\" class=\"vk-ui-byline__handle vk-ui-identity-handle\"><mark class=\"vk-search-mark\">@do-anh</mark></span>";
            assert!(matching.contains(marked));
            assert_eq!(matching.matches("<mark").count(), 1);
            for html in [&plain, &matching] {
                assert_eq!(html.matches("class=\"vk-ui-byline__handle vk-ui-identity-handle\"").count(), 1);
                assert_eq!(html.matches("<a ").count(), 1);
                assert!(html.contains("aria-label=\"Mở hồ sơ Đỗ Ánh (@do-anh)\""));
                assert!(html.contains("href=\"/@do-anh\""));
                assert!(html.contains("data-profile-return=\"true\""));
                assert!(html.contains("aria-hidden=\"true\""));
            }
            assert!(!render("@do").contains("<mark"));
            assert!(render("do").contains("<mark class=\"vk-search-mark\">Đỗ</mark>"));
        });
    }

    #[test]
    fn a_confirmed_bot_row_adds_one_label_and_a_member_row_stays_the_same() {
        use crate::contract::AccountKind;
        Owner::new().with(|| {
            let render = |account_kind| {
                search_author_identity(
                    PublicAuthorRef {
                        is_moderator: None,
                        account_kind,
                        avatar: None,
                        pen_name: "Đỗ Ánh".into(),
                        handle: "do-anh".into(),
                        href: "/@do-anh".into(),
                    },
                    "search-author-do-anh".into(),
                    "đỗ",
                )
                .to_html()
            };
            let undeclared = render(None);
            assert!(!undeclared.contains("vk-ui-bot-badge"), "{undeclared}");
            for kind in [AccountKind::Member, AccountKind::Unknown] {
                assert_eq!(render(Some(kind)), undeclared, "{kind:?}");
            }
            let bot = render(Some(AccountKind::Bot));
            assert_eq!(bot.matches("vk-ui-bot-badge").count(), 1, "{bot}");
            // The label follows the link, whose accessible name keeps the pen name and handle.
            assert!(
                bot.find("</a>").unwrap() < bot.find("vk-ui-bot-badge").unwrap(),
                "{bot}"
            );
            assert!(
                bot.contains("aria-label=\"Mở hồ sơ Đỗ Ánh (@do-anh)\""),
                "{bot}"
            );
        });
    }

    #[test]
    fn valid_cursor_page_omits_first_page_link_while_empty_page_keeps_recovery() {
        Owner::new().with(|| {
            provide_context(leptos_router::location::RequestUrl::new("/"));
            let mut ctx = author_context("đỗ").get_value();
            ctx.query.cursor = Some("page-2".into());
            let context = StoredValue::new(ctx);
            let noop = Callback::new(|()| {});
            let valid = view! {
                <leptos_router::components::Router>
                    <AuthorResults
                        page=PublicAuthorPage {
                            authors: vec![PublicAuthorRef {
                                is_moderator: None,
                                account_kind: None,
                                avatar: None,
                                pen_name: "Đỗ Ánh".into(),
                                handle: "do-anh".into(),
                                href: "/@do-anh".into(),
                            }],
                            next_cursor: None,
                        }
                        q=StoredValue::new("đỗ".into())
                        context
                        combined=false
                        cursor=Some("page-2".into())
                        on_refresh=noop
                        on_restart=noop
                        own_handle=Signal::stored(None)
                    />
                </leptos_router::components::Router>
            }
            .to_html();
            assert!(!valid.contains("id=\"author-search-first\""), "{valid}");
            assert!(!valid.contains("Về trang đầu"), "{valid}");

            let empty = view! {
                <leptos_router::components::Router>
                    <AuthorResults
                        page=PublicAuthorPage {
                            authors: vec![],
                            next_cursor: None,
                        }
                        q=StoredValue::new("đỗ".into())
                        context
                        combined=false
                        cursor=Some("page-2".into())
                        on_refresh=noop
                        on_restart=noop
                        own_handle=Signal::stored(None)
                    />
                </leptos_router::components::Router>
            }
            .to_html();
            assert!(empty.contains("id=\"author-search-first\""), "{empty}");
            assert!(empty.contains("Về trang đầu"), "{empty}");
        });
    }
}
