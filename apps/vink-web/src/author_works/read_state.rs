//! Read state of the author's work list. One commit carries the accepted page, its cursor and
//! the status the view projects; the shared `ReadOwner` decides which answer may commit.
//! No transport, DOM, focus or draft-creation authority.
use crate::contract::ApiError;
use crate::contract::author_works::AuthorWorkList;
use crate::read_lifecycle::{Intent, ReadOwner, ReadTicket};

use super::paging::AuthorWorkPages;

/// A head failure keeps the last result accepted for this scope; an append failure keeps the
/// loaded works and their cursor. A refused scope (401/403) shows none of its works.
#[derive(Clone, Debug)]
pub struct AuthorWorkReads {
    pub pages: AuthorWorkPages,
    /// A read is in flight; `appending` tells an append from a head read.
    pub loading: bool,
    pub appending: bool,
    /// A head page has succeeded in this mounted scope and no later read found it missing.
    pub ready: bool,
    pub load_error: Option<ApiError>,
    pub page_error: Option<ApiError>,
    pub access_error: Option<ApiError>,
    /// The last head read replaced a longer chain (later pages or a later part).
    pub restarted: bool,
}

/// What a committed answer means for the interaction adapter (focus, wake, creation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    Loaded {
        next_part: bool,
    },
    Denied,
    /// `restart` marks an append whose cursor or page no longer fits the loaded chain:
    /// retrying the same cursor cannot help, only a head read can.
    Failed {
        restart: bool,
    },
}

impl Settled {
    pub fn loaded(self) -> bool {
        matches!(self, Self::Loaded { .. })
    }
}

impl Default for AuthorWorkReads {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthorWorkReads {
    /// A mounted scope opens with its first read pending.
    pub fn new() -> Self {
        Self {
            pages: AuthorWorkPages::default(),
            loading: true,
            appending: false,
            ready: false,
            load_error: None,
            page_error: None,
            access_error: None,
            restarted: false,
        }
    }

    /// A new query, status or sort starts without results. Readiness and refusal belong to the
    /// mounted session scope and stay.
    pub fn change_scope(&mut self) {
        self.pages = AuthorWorkPages::default();
        self.load_error = None;
        self.page_error = None;
        self.restarted = false;
    }

    /// The cursor for `intent`, or `None` when this scope must not start that read: a refused
    /// scope reads nothing and an append needs a cursor.
    pub fn request(&self, intent: Intent) -> Option<Option<String>> {
        if self.access_error.is_some() {
            return None;
        }
        if intent == Intent::Append {
            self.pages.chain.next_cursor.clone().map(Some)
        } else {
            Some(None)
        }
    }

    pub fn begin(&mut self, intent: Intent) {
        self.loading = true;
        self.appending = intent == Intent::Append;
        if intent == Intent::Append {
            self.page_error = None;
        } else {
            self.load_error = None;
        }
    }

    /// Commit `answer` while `owner` still holds `ticket`, then finish that flight. A page that
    /// fails validation leaves works and cursor intact and settles as an invalid cursor.
    /// `None` means the answer was superseded (scope, session or route) and nothing changed.
    pub fn settle<S: Clone + PartialEq>(
        &mut self,
        owner: &mut ReadOwner<S>,
        ticket: &ReadTicket<S>,
        answer: Result<AuthorWorkList, ApiError>,
    ) -> Option<Settled> {
        if self.access_error.is_some() || !owner.accepts(ticket) {
            return None;
        }
        let append = ticket.intent == Intent::Append;
        let next_part = append && self.pages.next_part();
        let old_tail = self.pages.chain.pages > 1 || self.pages.part > 1;
        let answer = answer.and_then(|page| {
            if self.pages.accept(owner, ticket, page) {
                Ok(())
            } else {
                Err(ApiError::Invalid {
                    field: Some("cursor".into()),
                })
            }
        });
        if !owner.finish(ticket) {
            return None;
        }
        let settled = match answer {
            Ok(()) => {
                self.ready = true;
                self.load_error = None;
                self.page_error = None;
                if !append {
                    self.restarted = old_tail;
                }
                Settled::Loaded { next_part }
            }
            Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)) => {
                self.deny(error);
                Settled::Denied
            }
            Err(ApiError::NotFound) => {
                self.pages = AuthorWorkPages::default();
                self.ready = false;
                self.page_error = None;
                self.load_error = Some(ApiError::NotFound);
                Settled::Failed { restart: false }
            }
            Err(error) if append => {
                let restart = matches!(error, ApiError::Invalid { .. });
                self.page_error = Some(error);
                Settled::Failed { restart }
            }
            Err(error) => {
                self.load_error = Some(error);
                Settled::Failed { restart: false }
            }
        };
        self.loading = false;
        self.appending = false;
        Some(settled)
    }

    /// A refused scope drops every work it loaded, so a later session cannot see them.
    pub fn deny(&mut self, error: ApiError) {
        self.access_error = Some(error);
        self.pages = AuthorWorkPages::default();
    }

    /// A head read (initial or refresh) is in flight.
    pub fn refreshing(&self) -> bool {
        self.loading && !self.appending
    }

    /// The current query, status or sort has no accepted page yet and its head read is in
    /// flight: the list waits with placeholder rows.
    pub fn awaiting_rows(&self) -> bool {
        self.refreshing() && !self.pages.loaded
    }

    /// The accepted rows of this scope stay on screen while a head read replaces them.
    pub fn shows_refresh_progress(&self) -> bool {
        self.refreshing() && self.pages.loaded
    }

    /// Nothing has succeeded yet and a read is in flight.
    pub fn opening(&self) -> bool {
        !self.ready && self.loading
    }

    /// Loaded works are on screen while a head read runs or after a failed read.
    pub fn stale(&self) -> bool {
        self.pages.loaded
            && (self.load_error.is_some() || self.page_error.is_some() || self.refreshing())
    }

    /// The loaded chain cannot continue from its cursor; only a head read can.
    pub fn invalid_page(&self) -> bool {
        matches!(self.page_error, Some(ApiError::Invalid { .. }))
    }

    pub fn may_create(&self) -> bool {
        self.ready && self.access_error.is_none()
    }

    /// Emptiness needs a successful head page; a failed or unanswered read never establishes
    /// it. A retained empty head stays while the same scope refreshes (UIS-03 `Empty +
    /// Loading`); a new scope resets the pages, so its stale answer cannot show as the new one.
    pub(crate) fn empty_head(&self) -> bool {
        self.load_error.is_none()
            && self.pages.loaded
            && self.pages.part == 1
            && self.pages.works.is_empty()
    }

    /// Only an unfiltered head without continuation describes an empty corpus.
    pub fn first_use(&self, filtered: bool) -> bool {
        self.ready && self.empty_head() && !filtered && self.pages.chain.next_cursor.is_none()
    }

    /// A filtered miss says nothing about whether this owner has works.
    pub fn no_results(&self, filtered: bool) -> bool {
        !self.first_use(filtered) && self.empty_head()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author_works::paging::{PAGE_SIZE, PAGES_PER_PART};
    use crate::contract::author_works::AuthorWorkCard;
    use crate::draft_list::DraftSort;

    type Owner = ReadOwner<(String, DraftSort)>;

    fn scope(query: &str) -> (String, DraftSort) {
        (query.into(), DraftSort::Recent)
    }

    fn page(start: usize, len: usize, more: bool) -> AuthorWorkList {
        AuthorWorkList {
            works: (start..start + len)
                .map(|id| AuthorWorkCard {
                    work_id: id.to_string(),
                    title: format!("Tác phẩm {id}"),
                    label: None,
                    draft_version: Some(1),
                    publication: None,
                    views: None,
                    updated_at: "2026-12-09T00:00:00Z".into(),
                    created_at: None,
                    first_published_at: None,
                    excerpt: None,
                })
                .collect(),
            next_cursor: more.then(|| format!("cursor-{}", start + len)),
            tab_counts: None,
        }
    }

    fn read(
        state: &mut AuthorWorkReads,
        owner: &mut Owner,
        intent: Intent,
        answer: Result<AuthorWorkList, ApiError>,
    ) -> Option<Settled> {
        let ticket = owner.begin(intent, state.request(intent)?)?;
        state.begin(intent);
        state.settle(owner, &ticket, answer)
    }

    fn ids(state: &AuthorWorkReads) -> Vec<&str> {
        state
            .pages
            .works
            .iter()
            .map(|w| w.work_id.as_str())
            .collect()
    }

    #[test]
    fn head_and_append_failures_keep_works_cursor_and_the_restart_choice() {
        let mut owner = Owner::new(scope(""));
        let mut state = AuthorWorkReads::new();
        assert!(state.opening() && !state.may_create());
        // A work without a draft version is still the author's work.
        let mut first = page(0, PAGE_SIZE, true);
        first.works[0].draft_version = None;
        let loaded = Settled::Loaded { next_part: false };
        assert_eq!(
            read(&mut state, &mut owner, Intent::Initial, Ok(first)),
            Some(loaded)
        );
        assert!(state.ready && !state.loading && !state.stale() && state.may_create());
        assert_eq!(state.pages.works[0].draft_version, None);
        let cursor = state.pages.chain.next_cursor.clone();

        let retry = Settled::Failed { restart: false };
        let network = Err(ApiError::Network);
        assert_eq!(
            read(&mut state, &mut owner, Intent::Append, network),
            Some(retry)
        );
        assert_eq!(
            (state.pages.works.len(), &state.pages.chain.next_cursor),
            (PAGE_SIZE, &cursor)
        );
        assert!(state.stale() && !state.invalid_page() && state.load_error.is_none());

        // An overlapping page cannot be deduplicated into the chain: restart, not retry.
        let overlap = Ok(page(0, PAGE_SIZE, true));
        let restart = Settled::Failed { restart: true };
        assert_eq!(
            read(&mut state, &mut owner, Intent::Append, overlap),
            Some(restart)
        );
        assert_eq!(
            (state.pages.works.len(), &state.pages.chain.next_cursor),
            (PAGE_SIZE, &cursor)
        );
        assert!(state.invalid_page());

        let next = Ok(page(PAGE_SIZE, PAGE_SIZE, true));
        assert_eq!(
            read(&mut state, &mut owner, Intent::Append, next),
            Some(loaded)
        );
        assert_eq!(state.pages.works.len(), 2 * PAGE_SIZE);
        assert!(state.page_error.is_none() && !state.stale());

        let unavailable = Err(ApiError::Unavailable);
        assert_eq!(
            read(&mut state, &mut owner, Intent::Refresh, unavailable),
            Some(retry)
        );
        // An oversized head page is refused as well; the last accepted result stays.
        let oversized = Ok(page(0, PAGE_SIZE + 1, false));
        assert_eq!(
            read(&mut state, &mut owner, Intent::Refresh, oversized),
            Some(retry)
        );
        assert_eq!(state.pages.works.len(), 2 * PAGE_SIZE);
        assert!(state.stale() && state.load_error.is_some());
        assert!(!state.first_use(false) && !state.no_results(false));

        let head = Ok(page(0, PAGE_SIZE, true));
        assert_eq!(
            read(&mut state, &mut owner, Intent::Refresh, head),
            Some(loaded)
        );
        assert_eq!(state.pages.works.len(), PAGE_SIZE);
        assert!(state.restarted && state.load_error.is_none() && !state.stale());
    }

    #[test]
    fn the_part_boundary_replaces_works_and_a_head_read_returns_to_part_one() {
        let mut owner = Owner::new(scope(""));
        let mut state = AuthorWorkReads::new();
        for n in 0..PAGES_PER_PART {
            let intent = if n == 0 {
                Intent::Initial
            } else {
                Intent::Append
            };
            let answer = Ok(page(n * PAGE_SIZE, PAGE_SIZE, true));
            assert!(read(&mut state, &mut owner, intent, answer).is_some_and(Settled::loaded));
        }
        assert_eq!(state.pages.works.len(), PAGE_SIZE * PAGES_PER_PART);
        let answer = Ok(page(PAGE_SIZE * PAGES_PER_PART, PAGE_SIZE, true));
        let next_part = Some(Settled::Loaded { next_part: true });
        assert_eq!(
            read(&mut state, &mut owner, Intent::Append, answer),
            next_part
        );
        assert_eq!((state.pages.part, state.pages.works.len()), (2, PAGE_SIZE));
        let head = Ok(page(0, PAGE_SIZE, true));
        assert!(read(&mut state, &mut owner, Intent::Refresh, head).is_some_and(Settled::loaded));
        assert_eq!((state.pages.part, ids(&state)[0]), (1, "0"));
        assert!(state.restarted);
    }

    #[test]
    fn refused_superseded_and_disposed_answers_never_revive_old_works() {
        let mut owner = Owner::new(scope("a"));
        let mut state = AuthorWorkReads::new();
        let first = Ok(page(0, 2, true));
        assert!(read(&mut state, &mut owner, Intent::Initial, first).is_some_and(Settled::loaded));

        // A → B → A: an answer begun under the first A cannot commit after the return.
        let old = owner.begin(Intent::Refresh, None).unwrap();
        state.begin(Intent::Refresh);
        for query in ["b", "a"] {
            owner.change_scope(scope(query));
            state.change_scope();
        }
        assert_eq!(
            state.settle(&mut owner, &old, Ok(page(100, 1, false))),
            None
        );
        assert!(!state.pages.loaded && ids(&state).is_empty());
        let current = Ok(page(200, 1, false));
        assert!(
            read(&mut state, &mut owner, Intent::Initial, current).is_some_and(Settled::loaded)
        );
        assert_eq!(ids(&state), ["200"]);

        // A refusal from another owner (create) drops the works and every later answer.
        let late = owner.begin(Intent::Refresh, None).unwrap();
        state.deny(ApiError::Forbidden);
        assert_eq!(
            state.settle(&mut owner, &late, Ok(page(300, 1, false))),
            None
        );
        assert!(ids(&state).is_empty() && !state.may_create());
        assert_eq!(
            (
                state.request(Intent::Refresh),
                state.request(Intent::Append)
            ),
            (None, None)
        );
        assert!(!state.first_use(false) && !state.no_results(false));

        for error in [ApiError::Unauthenticated, ApiError::Forbidden] {
            let mut owner = Owner::new(scope(""));
            let mut state = AuthorWorkReads::new();
            let head = Ok(page(0, 1, true));
            assert!(
                read(&mut state, &mut owner, Intent::Initial, head).is_some_and(Settled::loaded)
            );
            let denied = read(&mut state, &mut owner, Intent::Append, Err(error.clone()));
            assert_eq!(denied, Some(Settled::Denied));
            assert_eq!(state.access_error, Some(error));
            assert!(ids(&state).is_empty() && state.pages.chain.next_cursor.is_none());
        }

        // Route disposal: the owner refuses the answer; nothing settles.
        let mut owner = Owner::new(scope(""));
        let mut state = AuthorWorkReads::new();
        let ticket = owner.begin(Intent::Initial, None).unwrap();
        owner.dispose();
        assert_eq!(
            state.settle(&mut owner, &ticket, Ok(page(0, 1, false))),
            None
        );
        assert!(!state.pages.loaded && !state.ready);
    }

    #[test]
    fn a_search_miss_and_a_new_account_have_distinct_empty_states() {
        let mut owner = Owner::new(scope(""));
        let mut state = AuthorWorkReads::new();
        assert!(!state.first_use(false) && !state.no_results(false));
        let empty = Ok(page(0, 0, false));
        assert!(read(&mut state, &mut owner, Intent::Initial, empty).is_some_and(Settled::loaded));
        assert!(state.first_use(false) && !state.no_results(false));
        assert!(!state.first_use(true) && state.no_results(true));

        // The retained empty head stays through a refresh of the same scope.
        let ticket = owner.begin(Intent::Refresh, None).unwrap();
        state.begin(Intent::Refresh);
        assert!(state.first_use(false) && state.refreshing());
        assert_eq!(
            state.settle(&mut owner, &ticket, Err(ApiError::NotFound)),
            Some(Settled::Failed { restart: false })
        );
        // A missing owner is neither an empty corpus nor a search miss.
        assert!(!state.ready && state.load_error == Some(ApiError::NotFound));
        assert!(!state.first_use(false) && !state.no_results(false) && !state.no_results(true));
    }

    #[test]
    fn refresh_progress_needs_accepted_rows_and_a_new_scope_waits_for_its_own() {
        let mut owner = Owner::new(scope("published"));
        let mut state = AuthorWorkReads::new();
        assert!(state.opening() && state.awaiting_rows() && !state.shows_refresh_progress());

        let loaded = Ok(page(0, 1, true));
        assert!(read(&mut state, &mut owner, Intent::Initial, loaded).is_some_and(Settled::loaded));
        assert!(state.ready && !state.shows_refresh_progress());

        // Switching tab/filter drops the old rows while keeping `ready = true`.
        owner.change_scope(scope("drafts"));
        state.change_scope();
        let tab_ticket = owner
            .begin(Intent::Initial, state.request(Intent::Initial).unwrap())
            .unwrap();
        state.begin(Intent::Initial);
        assert!(!state.opening() && state.awaiting_rows() && !state.shows_refresh_progress());
        assert!(
            state
                .settle(&mut owner, &tab_ticket, Ok(page(0, 1, true)))
                .is_some_and(Settled::loaded)
        );
        assert!(!state.shows_refresh_progress());

        // A same-scope refresh keeps its rows under RefreshProgress.
        let refresh_ticket = owner
            .begin(Intent::Refresh, state.request(Intent::Refresh).unwrap())
            .unwrap();
        state.begin(Intent::Refresh);
        assert!(!state.awaiting_rows() && state.shows_refresh_progress());
        assert!(
            state
                .settle(&mut owner, &refresh_ticket, Ok(page(0, 1, true)))
                .is_some_and(Settled::loaded)
        );

        // Append keeps the button spinner instead of RefreshProgress.
        let append_ticket = owner
            .begin(Intent::Append, state.request(Intent::Append).unwrap())
            .unwrap();
        state.begin(Intent::Append);
        assert!(state.appending && !state.awaiting_rows() && !state.shows_refresh_progress());
        assert!(
            state
                .settle(&mut owner, &append_ticket, Ok(page(1, 1, false)))
                .is_some_and(Settled::loaded)
        );
        assert!(!state.shows_refresh_progress());
    }
}
