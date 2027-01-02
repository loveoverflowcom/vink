//! Keep a mounted search group only while the next keyword is pending. Every
//! URL owns fresh resources, even A → B → A. A late response can only update
//! its own read and never moves the current request backwards.
use super::results::{WorkResults, work_header, works_for};
use crate::contract::WorkList;
use crate::discovery::{ExploreContext, ExploreMode, ExploreQuery, SearchScope};
use crate::freshness::LoadError;
use crate::pages::PublicHead;
use crate::pages::author_discovery::{AuthorSearch, AuthorSearchRead};
use leptos::prelude::*;
use leptos_meta::Title;

pub(super) fn panel_key(context: &ExploreContext) -> (bool, String) {
    let mut key = context.clone();
    let search = !key.query.q.trim().is_empty()
        && key.query.cursor.is_none()
        && key.tag_page.is_none()
        && (key.scope.is_some() || key.mode == ExploreMode::Works);
    if search {
        // A legacy ?q= URL is the Works scope.
        key.scope.get_or_insert(SearchScope::Works);
        key.query.q.clear();
    }
    (search, key.href(None))
}

/// Pure retention rule for a mounted search group: retain the outgoing group only while the
/// audience/session/page-fence is unchanged, the requested read is still pending (`None`), and
/// the currently displayed read succeeded with at least one row (`Some(true)`).
fn retain_previous_read(
    audience_settled: bool,
    same_audience: bool,
    next_has_rows: Option<bool>,
    shown_has_rows: Option<bool>,
) -> bool {
    audience_settled && same_audience && next_has_rows.is_none() && shown_has_rows == Some(true)
}

type Works = Resource<(ExploreQuery, Result<WorkList, LoadError>)>;

#[derive(Clone)]
struct Read {
    id: u64,
    owner: Owner,
    context: ExploreContext,
    works: Option<Works>,
    authors: Option<AuthorSearchRead>,
}

impl Read {
    fn new(owner: Owner, context: ExploreContext, id: u64) -> Self {
        let (works, authors) = owner.with(|| {
            let authors = matches!(context.scope, Some(SearchScope::Authors | SearchScope::All))
                .then(|| AuthorSearchRead::new(&context));
            let works = (context.scope != Some(SearchScope::Authors)).then(|| works_for(&context));
            (works, authors)
        });
        Self {
            id,
            owner,
            context,
            works,
            authors,
        }
    }
}

#[derive(Clone, Copy)]
enum Group {
    Works,
    Authors,
}

impl Group {
    // None means the read is still pending. Only a successful list with rows
    // can be retained. Empty and error states belong to their original URL.
    fn has_rows(self, read: &Read) -> Option<bool> {
        match self {
            Self::Works => read.works?.with(|result| {
                result
                    .as_ref()
                    .map(|(_, answer)| answer.as_ref().is_ok_and(|list| !list.works.is_empty()))
            }),
            Self::Authors => read.authors?.has_rows(),
        }
    }
}

fn panel(
    requested: Memo<Read>,
    group: Group,
    busy: RwSignal<bool>,
    render: impl Fn(Read) -> AnyView + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let displayed = RwSignal::new(requested.get_untracked());
    #[cfg(feature = "browser")]
    let audience = {
        let session = crate::account::Session::current();
        let pages = crate::public_reads::page_fence();
        move || {
            let authority = session.settled_authority();
            let epoch = session.cookie_epoch().get();
            let fence = pages.get();
            (!session.private_scope_fenced()
                && authority != crate::work_view::AuthoritySnapshot::Unsettled)
                .then_some((authority, epoch, fence))
        }
    };
    #[cfg(not(feature = "browser"))]
    let audience = || Some(());
    Effect::new(move |previous: Option<_>| {
        let current = audience();
        let next = requested.get();
        if displayed.with_untracked(|shown| shown.id != next.id) {
            let keep = retain_previous_read(
                current.is_some(),
                previous.as_ref() == Some(&current),
                group.has_rows(&next),
                displayed.with_untracked(|shown| group.has_rows(shown)),
            );
            if !keep {
                displayed.set(next);
            }
            busy.set(keep);
        }
        current
    });
    view! {
        <div class="vk-search-source" aria-busy=move || busy.get().to_string()
            inert=move || busy.get() aria-hidden=move || busy.get().then_some("true")>
            <For each=move || [displayed.get()] key=|read| read.id
                children=move |read| {
                    // Keep the resources alive until the outgoing view is disposed.
                    let owner = read.owner.clone();
                    on_cleanup(move || drop(owner));
                    render(read)
                } />
        </div>
    }
}

#[component]
pub(super) fn SearchResults(
    content: Memo<ExploreContext>,
    author_refresh: RwSignal<u64>,
) -> impl IntoView {
    let parent = Owner::current().expect("search owner").downgrade();
    let requested = Memo::new_owning(move |last: Option<Read>| {
        let context = content.get();
        // The outer keyed view owns scope changes. An outgoing effect may still
        // run before its disposal, but must never open reads for another panel.
        if let Some(previous) = last.as_ref()
            && panel_key(&previous.context) != panel_key(&context)
        {
            return (previous.clone(), false);
        }
        let id = last.map_or(0, |read| read.id + 1);
        let owner = parent.upgrade().expect("mounted search").child();
        (Read::new(owner, context, id), true)
    });
    let scope = content.with_untracked(|ctx| ctx.scope);
    let combined = scope == Some(SearchScope::All);
    let works_busy = RwSignal::new(false);
    let authors_busy = RwSignal::new(false);
    let busy = Signal::derive(move || works_busy.get() || authors_busy.get());
    view! {
        <div id="search-results" role="group" aria-label="Kết quả tìm kiếm" tabindex="-1"
            aria-busy=move || busy.get().to_string()>
            <crate::ui::RefreshProgress active=busy />
            {(scope != Some(SearchScope::Authors)).then(|| {
                panel(requested, Group::Works, works_busy, move |read| {
                    let context = read.context;
                    let works = read.works.expect("work search");
                    let heading = (!combined).then(|| work_header(context.clone(), works));
                    view! {
                        {combined.then(|| view! {
                            <Title text="Tìm kiếm · Vink" />
                            <PublicHead title="Tìm kiếm".to_string() description="Tìm tác phẩm và tác giả trên Vink.".to_string()
                                canonical=crate::canonical_url(&context.href(None)) />
                        })}
                        {heading.map(|heading| view! { <Suspense fallback=|| ()>{heading}</Suspense> })}
                        <WorkResults context works combined_author_read=read.authors />
                    }.into_any()
                })
            })}
            {matches!(scope, Some(SearchScope::Authors | SearchScope::All)).then(|| {
                panel(requested, Group::Authors, authors_busy, move |read| {
                    view! { <AuthorSearch context=read.context read=read.authors.expect("author search") refresh=author_refresh /> }.into_any()
                })
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_refresh_only_reuses_a_panel_for_keywords_in_the_same_public_scope() {
        for scope in [SearchScope::All, SearchScope::Works, SearchScope::Authors] {
            let mut first = ExploreContext {
                scope: Some(scope),
                query: ExploreQuery::new("mưa".into(), vec!["tho".into()], None),
                ..Default::default()
            };
            let key = panel_key(&first);
            first.query.q = "mùa".into();
            assert_eq!(panel_key(&first), key);
            let mut next = first.clone();
            next.mode = ExploreMode::Following;
            assert_ne!(panel_key(&next), key);
            next = first.clone();
            next.scope = Some(if scope == SearchScope::All {
                SearchScope::Authors
            } else {
                SearchScope::All
            });
            assert_ne!(panel_key(&next), key);
            next = first.clone();
            next.query.tags.clear();
            assert_ne!(panel_key(&next), key);
            next = first.clone();
            next.query.cursor = Some("page".into());
            assert_ne!(panel_key(&next), key);
            next = first.clone();
            next.query.q.clear();
            assert_ne!(panel_key(&next), key);
            first.scope = None;
            assert_eq!(panel_key(&first) == key, scope == SearchScope::Works);
        }
    }

    #[test]
    fn retention_keeps_rows_only_while_pending_with_unchanged_audience_and_drops_on_settlement_or_fence()
     {
        // Same settled audience + shown read has rows + next read pending -> retain & mark busy.
        assert!(retain_previous_read(true, true, None, Some(true)));
        // Negative control 1: next read settled (rows, empty, or error) -> swap immediately.
        assert!(!retain_previous_read(true, true, Some(true), Some(true)));
        assert!(!retain_previous_read(true, true, Some(false), Some(true)));
        // Negative control 2: previous read had no rows (empty/error) or was pending -> never retain.
        assert!(!retain_previous_read(true, true, None, Some(false)));
        assert!(!retain_previous_read(true, true, None, None));
        // Negative control 3: audience unsettled or changed (logout/cookie/page_fence) -> drop immediately.
        assert!(!retain_previous_read(false, true, None, Some(true)));
        assert!(!retain_previous_read(true, false, None, Some(true)));
    }
}
