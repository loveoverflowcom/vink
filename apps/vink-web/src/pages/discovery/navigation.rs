//! Route parameter derivation, search-dock open state, and navigation transition plans for
//! Khám phá. Owns URL/filter/scope navigation rules without touching HTTP transport or results.
use crate::discovery::{ExploreContext, ExploreMode, ExploreQuery, FollowingAccess, SearchScope};
use leptos::prelude::*;
use leptos_router::{hooks::use_query_map, params::ParamsMap};

/// Plain URL parameters extracted from the router or a raw query list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ExploreParams {
    q: Option<String>,
    tags: Vec<String>,
    cursor: Option<String>,
    mode: Option<String>,
    search: Option<String>,
    from_tag: Option<String>,
}

impl ExploreParams {
    pub(super) fn from_map(params: &ParamsMap) -> Self {
        Self {
            q: params.get("q"),
            tags: params.get_all("tag").unwrap_or_default(),
            cursor: params.get("cursor"),
            mode: params.get("mode"),
            search: params.get("search"),
            from_tag: params.get("from_tag"),
        }
    }

    fn explore_query(&self) -> ExploreQuery {
        ExploreQuery::new(
            self.q.clone().unwrap_or_default(),
            self.tags.clone(),
            self.cursor.clone(),
        )
    }
}

pub(super) fn mode_from(params: &ParamsMap) -> ExploreMode {
    ExploreMode::from_param(params.get("mode").as_deref())
}

fn requested_mode(
    has_tag_page: bool,
    raw_mode: Option<&str>,
    ranking_enabled: bool,
) -> ExploreMode {
    match (!has_tag_page, ExploreMode::from_param(raw_mode)) {
        (true, ExploreMode::Following) => ExploreMode::Following,
        (true, ExploreMode::Ranking) if ranking_enabled => ExploreMode::Ranking,
        _ => ExploreMode::Works,
    }
}

/// Resolve the effective Khám phá route context from URL parameters and confirmed access.
pub(super) fn resolve_context(
    params: &ExploreParams,
    tag_page: Option<String>,
    tag_document: Option<(String, String)>,
    ranking_enabled: bool,
    access: FollowingAccess,
) -> (ExploreMode, ExploreContext) {
    let requested = requested_mode(tag_page.is_some(), params.mode.as_deref(), ranking_enabled);
    let mode = access.effective(requested);
    let scope = tag_page
        .is_none()
        .then(|| SearchScope::from_params(params.search.as_deref(), params.mode.as_deref()))
        .flatten();
    let mut query = if scope.is_some() || mode == ExploreMode::Works {
        params.explore_query()
    } else {
        ExploreQuery::default()
    };
    if let Some(slug) = &tag_page {
        query.tags.push(slug.clone());
        query.tags.sort();
        query.tags.dedup();
    }
    // Summary views never accept a cursor from either provider, and the public fallback
    // of a Following URL keeps its public filters but never a cursor meant for the feed.
    if scope == Some(SearchScope::All) || requested != mode {
        query.cursor = None;
    }
    (
        requested,
        ExploreContext {
            mode,
            scope,
            query,
            tag_document,
            tag_page,
        },
    )
}

/// Resolve the return context carried into Reader from its query parameters.
fn resolve_reader_context(
    params: &ExploreParams,
    feed_enabled: bool,
    ranking_enabled: bool,
) -> ExploreContext {
    let scope = SearchScope::from_params(params.search.as_deref(), None)
        .filter(|scope| *scope != SearchScope::Authors);
    let mode = match ExploreMode::from_param(params.mode.as_deref()) {
        ExploreMode::Following if feed_enabled => ExploreMode::Following,
        ExploreMode::Ranking if ranking_enabled && scope.is_some() => ExploreMode::Ranking,
        _ => ExploreMode::Works,
    };
    ExploreContext {
        mode,
        scope,
        query: if scope.is_some() || mode == ExploreMode::Works {
            params.explore_query()
        } else {
            ExploreQuery::default()
        },
        tag_document: None,
        tag_page: params.from_tag.clone().filter(|s| !s.is_empty()),
    }
}

pub(super) fn reader_context(feed_enabled: bool, ranking_enabled: bool) -> Memo<ExploreContext> {
    let params = use_query_map();
    Memo::new(move |_| {
        let parsed = ExploreParams::from_map(&params.read());
        resolve_reader_context(&parsed, feed_enabled, ranking_enabled)
    })
}

/// Keep the current browse feed mounted while SearchScope::All has no submitted query.
pub(super) fn content_context(mut page: ExploreContext) -> ExploreContext {
    if matches!(page.mode, ExploreMode::Works | ExploreMode::Following)
        && page.scope == Some(SearchScope::All)
        && page.query.q.trim().is_empty()
    {
        page.scope = None;
        page.query.q.clear();
    }
    page
}

pub(super) fn search_is_open(context: &ExploreContext, hash: &str) -> bool {
    context.scope.is_some() || !context.query.q.is_empty() || hash == "#tim-kiem"
}

/// Whether a history Back destination URL on `/` leaves search mode for the browse view.
#[cfg(any(feature = "browser", test))]
pub(super) fn url_is_root_browse_without_search<'a>(
    path: &str,
    query_pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
    fragment: Option<&str>,
    ranking_enabled: bool,
) -> bool {
    if path != "/" {
        return false;
    }
    let mut search = None;
    let mut mode = None;
    let mut q = None;
    for (key, value) in query_pairs {
        match key {
            "search" => search = Some(value),
            "mode" => mode = Some(value),
            "q" => q = Some(value),
            _ => (),
        }
    }
    let opens_search = SearchScope::from_params(search, mode).is_some()
        || fragment == Some("tim-kiem")
        || (mode != Some("following")
            && !(ranking_enabled && mode == Some("ranking"))
            && q.is_some_and(|q| !q.is_empty()));
    !opens_search
}

/// Planned client navigation target for the search dock and scope chips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NavTarget {
    pub href: String,
    pub replace: bool,
    pub scroll: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ClearAction {
    Navigate(NavTarget),
    RefreshAuthors,
    Noop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SubmitAction {
    IgnoreComposing,
    RefreshAuthors {
        focus_scope: SearchScope,
    },
    Navigate {
        target: NavTarget,
        focus_scope: SearchScope,
    },
}

#[cfg(any(feature = "browser", test))]
pub(super) fn plan_open_search(
    context: &ExploreContext,
    already_open: bool,
    narrow: bool,
) -> Option<NavTarget> {
    if already_open {
        return None;
    }
    Some(NavTarget {
        href: context.search_in(SearchScope::All).href(None),
        replace: false,
        scroll: narrow,
    })
}

pub(super) fn plan_close_search(context: &ExploreContext) -> NavTarget {
    let mut next = context.clone();
    next.scope = None;
    next.query.q.clear();
    next.query.cursor = None;
    NavTarget {
        href: next.href(None),
        replace: true,
        scroll: false,
    }
}

pub(super) fn plan_clear_search(context: &ExploreContext, narrow: bool) -> ClearAction {
    let mut next = context.clone();
    next.scope = Some(next.scope.unwrap_or(SearchScope::Works));
    let unchanged = next.query.q.is_empty() && next.query.cursor.is_none();
    next.query.q.clear();
    next.query.cursor = None;
    if !unchanged {
        ClearAction::Navigate(NavTarget {
            href: next.href(None),
            replace: narrow,
            scroll: false,
        })
    } else if next.scope == Some(SearchScope::Authors) {
        ClearAction::RefreshAuthors
    } else {
        ClearAction::Noop
    }
}

pub(super) fn plan_submit_search(
    context: &ExploreContext,
    is_tag: bool,
    selected_scope: SearchScope,
    submitted_q: String,
    is_authors_scope: bool,
    composing: bool,
    replaces_history: bool,
) -> SubmitAction {
    if composing {
        return SubmitAction::IgnoreComposing;
    }
    let focus_scope = if is_tag {
        SearchScope::Works
    } else {
        selected_scope
    };
    if is_authors_scope && context.query.q == submitted_q && context.query.cursor.is_none() {
        return SubmitAction::RefreshAuthors { focus_scope };
    }
    let mut next = context.clone();
    next.query.q = submitted_q;
    next.query.cursor = None;
    next.scope = (!is_tag).then_some(focus_scope);
    SubmitAction::Navigate {
        target: NavTarget {
            href: next.href(None),
            replace: replaces_history,
            scroll: false,
        },
        focus_scope,
    }
}

pub(super) fn plan_scope_click(
    context: &ExploreContext,
    scope: SearchScope,
    buffer: String,
    composition_settled: bool,
    replaces_history: bool,
) -> Option<NavTarget> {
    if !composition_settled {
        return None;
    }
    Some(NavTarget {
        href: context.search_for(scope, buffer).href(None),
        replace: replaces_history,
        scroll: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(
        q: Option<&str>,
        tags: &[&str],
        cursor: Option<&str>,
        mode: Option<&str>,
        search: Option<&str>,
        from_tag: Option<&str>,
    ) -> ExploreParams {
        ExploreParams {
            q: q.map(str::to_owned),
            tags: tags.iter().map(|s| (*s).to_owned()).collect(),
            cursor: cursor.map(str::to_owned),
            mode: mode.map(str::to_owned),
            search: search.map(str::to_owned),
            from_tag: from_tag.map(str::to_owned),
        }
    }

    #[test]
    fn resolve_context_enforces_access_tag_page_and_cursor_fences() {
        // Summary search drops cursor while keeping q and tags.
        let p = params(Some("mưa"), &["tho"], Some("c1"), None, Some("all"), None);
        let (req, ctx) = resolve_context(&p, None, None, false, FollowingAccess::Denied);
        assert_eq!(req, ExploreMode::Works);
        assert_eq!(ctx.mode, ExploreMode::Works);
        assert_eq!(ctx.scope, Some(SearchScope::All));
        assert_eq!(ctx.query.q, "mưa");
        assert_eq!(ctx.query.tags, ["tho"]);
        assert_eq!(ctx.query.cursor, None);

        // Following fallback for unconfirmed/denied viewer drops any feed cursor.
        let f = params(
            Some("mưa"),
            &["tho"],
            Some("feed-cursor"),
            Some("following"),
            None,
            None,
        );
        let (req, fallback) = resolve_context(&f, None, None, false, FollowingAccess::Unconfirmed);
        assert_eq!(req, ExploreMode::Following);
        assert_eq!(fallback.mode, ExploreMode::Works);
        assert_eq!(fallback.query.q, "mưa");
        assert_eq!(fallback.query.tags, ["tho"]);
        assert_eq!(fallback.query.cursor, None);

        // Confirmed member in Following without search scope clears public query.
        let (_, member_feed) = resolve_context(&f, None, None, false, FollowingAccess::Member);
        assert_eq!(member_feed.mode, ExploreMode::Following);
        assert_eq!(member_feed.query, ExploreQuery::default());

        // Legacy ?mode=authors maps to SearchScope::Authors with Works outer mode.
        let legacy_authors = params(Some("đỗ"), &[], Some("c2"), Some("authors"), None, None);
        let (_, authors) =
            resolve_context(&legacy_authors, None, None, false, FollowingAccess::Denied);
        assert_eq!(authors.mode, ExploreMode::Works);
        assert_eq!(authors.scope, Some(SearchScope::Authors));
        assert_eq!(authors.query.cursor.as_deref(), Some("c2"));

        // Tag page merges and deduplicates its own slug, ignoring outer modes and search scope.
        let tp = params(
            Some("mưa"),
            &["tho", "ky-uc"],
            Some("p2"),
            Some("following"),
            Some("authors"),
            None,
        );
        let (req, tag_ctx) = resolve_context(
            &tp,
            Some("tho".into()),
            Some(("t1".into(), "tho".into())),
            true,
            FollowingAccess::Member,
        );
        assert_eq!(req, ExploreMode::Works);
        assert_eq!(tag_ctx.mode, ExploreMode::Works);
        assert_eq!(tag_ctx.scope, None);
        assert_eq!(tag_ctx.query.tags, ["ky-uc", "tho"]);
        assert_eq!(tag_ctx.query.cursor.as_deref(), Some("p2"));

        // Ranking requires ranking_enabled; without it, mode falls back to Works.
        let r = params(None, &[], None, Some("ranking"), None, None);
        let (_, off) = resolve_context(&r, None, None, false, FollowingAccess::Denied);
        assert_eq!(off.mode, ExploreMode::Works);
        let (_, on) = resolve_context(&r, None, None, true, FollowingAccess::Denied);
        assert_eq!(on.mode, ExploreMode::Ranking);
    }

    #[test]
    fn reader_context_preserves_return_query_tags_cursor_and_excludes_authors_scope() {
        let p = params(
            Some("mưa"),
            &["ky-uc"],
            Some("p2"),
            None,
            Some("works"),
            Some("tho"),
        );
        let ctx = resolve_reader_context(&p, true, true);
        assert_eq!(ctx.mode, ExploreMode::Works);
        assert_eq!(ctx.scope, Some(SearchScope::Works));
        assert_eq!(ctx.tag_page.as_deref(), Some("tho"));
        assert_eq!(ctx.query.cursor.as_deref(), Some("p2"));

        // Authors scope never attaches to Reader work return context.
        let authors = params(Some("đỗ"), &[], Some("p2"), None, Some("authors"), None);
        assert_eq!(resolve_reader_context(&authors, true, true).scope, None);

        // Following return without search scope omits public query/cursor.
        let following = params(
            Some("mưa"),
            &["tho"],
            Some("c"),
            Some("following"),
            None,
            None,
        );
        let feed_ctx = resolve_reader_context(&following, true, false);
        assert_eq!(feed_ctx.mode, ExploreMode::Following);
        assert_eq!(feed_ctx.query, ExploreQuery::default());
        assert_eq!(
            resolve_reader_context(&following, false, false).mode,
            ExploreMode::Works
        );

        // Ranking mode in Reader requires both ranking_enabled and an explicit search scope.
        let ranking_plain = params(None, &[], None, Some("ranking"), None, None);
        assert_eq!(
            resolve_reader_context(&ranking_plain, true, true).mode,
            ExploreMode::Works
        );
        let ranking_search = params(Some("mưa"), &[], None, Some("ranking"), Some("all"), None);
        assert_eq!(
            resolve_reader_context(&ranking_search, true, true).mode,
            ExploreMode::Ranking
        );
    }

    #[test]
    fn content_context_keeps_browse_mounted_for_blank_all_and_url_classifier_matches_shell() {
        let blank_all = ExploreContext {
            mode: ExploreMode::Following,
            scope: Some(SearchScope::All),
            query: ExploreQuery::new("   ".into(), vec![], None),
            ..Default::default()
        };
        let mounted = content_context(blank_all.clone());
        assert_eq!(mounted.scope, None);
        assert!(mounted.query.q.is_empty());
        assert!(search_is_open(&blank_all, ""));

        let non_blank_all = ExploreContext {
            scope: Some(SearchScope::All),
            query: ExploreQuery::new("mưa".into(), vec![], None),
            ..Default::default()
        };
        assert_eq!(content_context(non_blank_all.clone()), non_blank_all);

        assert!(url_is_root_browse_without_search("/", [], None, true));
        assert!(url_is_root_browse_without_search(
            "/",
            [("mode", "following"), ("q", "ignored")],
            None,
            true
        ));
        assert!(url_is_root_browse_without_search(
            "/",
            [("mode", "ranking"), ("q", "ignored")],
            None,
            true
        ));
        assert!(!url_is_root_browse_without_search(
            "/",
            [("mode", "ranking"), ("q", "kept-when-ranking-off")],
            None,
            false
        ));
        assert!(!url_is_root_browse_without_search(
            "/",
            [("search", "works")],
            None,
            true
        ));
        assert!(!url_is_root_browse_without_search(
            "/",
            [],
            Some("tim-kiem"),
            true
        ));
        assert!(!url_is_root_browse_without_search("/me", [], None, true));
    }

    #[test]
    fn ranking_dock_history_and_close_match_the_resolved_route() {
        let resolve = |search| {
            let route = params(None, &[], None, Some("ranking"), search, None);
            resolve_context(&route, None, None, true, FollowingAccess::Denied).1
        };
        let browse = resolve(None);
        let dock = resolve(Some("all"));
        let opened = plan_open_search(&browse, false, true).unwrap();
        assert_eq!(opened.href, dock.href(None));
        assert!(!opened.replace);
        // Browser Back and Forward traverse the same two URLs.
        for context in [browse.clone(), dock.clone(), browse, dock.clone()] {
            let href = context.href(None);
            let pairs = href
                .strip_prefix("/?")
                .unwrap()
                .split('&')
                .map(|p| p.split_once('=').unwrap());
            assert_eq!(
                url_is_root_browse_without_search("/", pairs, None, true),
                !search_is_open(&context, "")
            );
        }
        let closed = plan_close_search(&dock);
        assert!(closed.replace && !closed.scroll);
        assert_eq!(closed.href, "/?mode=ranking");
    }

    #[test]
    fn search_dock_plans_preserve_ime_chips_cursor_reset_and_history_rules() {
        let ctx = ExploreContext {
            mode: ExploreMode::Works,
            scope: Some(SearchScope::Works),
            query: ExploreQuery::new("mưa".into(), vec!["tho".into()], Some("p2".into())),
            ..Default::default()
        };
        // Open search keeps tags, drops cursor, scrolls only on narrow viewports.
        let opened = plan_open_search(&ctx, false, true).unwrap();
        assert_eq!(opened.href, "/?q=m%C6%B0a&tag=tho&search=all");
        assert!(!opened.replace && opened.scroll);
        assert_eq!(plan_open_search(&ctx, true, true), None);

        // Close search drops scope, q, cursor while retaining tags and always replaces history.
        let closed = plan_close_search(&ctx);
        assert_eq!(closed.href, "/?tag=tho");
        assert!(closed.replace && !closed.scroll);

        // Clear search keeps scope & tags, drops q & cursor, replaces only on narrow viewports.
        assert_eq!(
            plan_clear_search(&ctx, false),
            ClearAction::Navigate(NavTarget {
                href: "/?tag=tho&search=works".into(),
                replace: false,
                scroll: false,
            })
        );
        let blank_authors = ExploreContext {
            scope: Some(SearchScope::Authors),
            ..Default::default()
        };
        assert_eq!(
            plan_clear_search(&blank_authors, true),
            ClearAction::RefreshAuthors
        );
        let blank_works = ExploreContext {
            scope: Some(SearchScope::Works),
            ..Default::default()
        };
        assert_eq!(plan_clear_search(&blank_works, true), ClearAction::Noop);

        // Submit respects IME composition, drops cursor, keeps tags, and refreshes identical Authors.
        assert_eq!(
            plan_submit_search(
                &ctx,
                false,
                SearchScope::Works,
                "nắng".into(),
                false,
                true,
                false
            ),
            SubmitAction::IgnoreComposing
        );
        assert_eq!(
            plan_submit_search(
                &ctx,
                false,
                SearchScope::All,
                "nắng".into(),
                false,
                false,
                true
            ),
            SubmitAction::Navigate {
                target: NavTarget {
                    href: "/?q=n%E1%BA%AFng&tag=tho&search=all".into(),
                    replace: true,
                    scroll: false,
                },
                focus_scope: SearchScope::All,
            }
        );
        let same_authors = ExploreContext {
            scope: Some(SearchScope::Authors),
            query: ExploreQuery::new("đỗ".into(), vec![], None),
            ..Default::default()
        };
        assert_eq!(
            plan_submit_search(
                &same_authors,
                false,
                SearchScope::Authors,
                "đỗ".into(),
                true,
                false,
                false
            ),
            SubmitAction::RefreshAuthors {
                focus_scope: SearchScope::Authors,
            }
        );

        // Scope chip (#1250) carries live typed buffer (even empty), keeps tags, drops cursor,
        // and refuses while IME composition is still open.
        assert_eq!(
            plan_scope_click(&ctx, SearchScope::Authors, "manh".into(), false, false),
            None
        );
        assert_eq!(
            plan_scope_click(&ctx, SearchScope::Authors, "manh".into(), true, true),
            Some(NavTarget {
                href: "/?q=manh&tag=tho&search=authors".into(),
                replace: true,
                scroll: false,
            })
        );
        assert_eq!(
            plan_scope_click(&ctx, SearchScope::Works, String::new(), true, false),
            Some(NavTarget {
                href: "/?tag=tho&search=works".into(),
                replace: false,
                scroll: false,
            })
        );
    }
}
