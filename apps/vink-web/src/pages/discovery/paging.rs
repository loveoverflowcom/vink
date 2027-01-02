//! Pure public-results pagination, append, refresh-rebuild, fence-reset, and attribution-redaction
//! state machine for Khám phá. Zero Leptos, DOM, or HTTP dependencies so every cursor/race/retry
//! invariant is directly host-testable.
use std::collections::HashSet;

use crate::contract::{WorkCard, WorkList};
use crate::discovery::{ExploreContext, SEARCH_GROUP_LIMIT};
use crate::freshness::{LoadError, Rejection};

#[cfg(any(feature = "browser", test))]
use crate::discovery::ExploreQuery;

#[cfg(any(feature = "browser", test))]
use crate::public_snapshot::clear_card_attribution;
#[cfg(any(feature = "browser", test))]
use crate::read_lifecycle::{Intent, PageChain, ReadOwner, ReadTicket};

#[cfg(any(feature = "browser", test))]
const MAX_HYDRATED_PAGES: usize = 4;

#[derive(Clone, Debug, PartialEq)]
struct AppendedWorkPage {
    cursor: String,
    works: Vec<WorkCard>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AppendedWorks {
    pages: Vec<AppendedWorkPage>,
    next_cursor: Option<Option<String>>,
    pub append_error: Option<LoadError>,
}

impl AppendedWorks {
    #[cfg(feature = "browser")]
    pub(super) fn depth(&self) -> usize {
        self.pages.len()
    }

    pub(super) fn find_work(&self, work_id: &str) -> Option<WorkCard> {
        self.pages
            .iter()
            .flat_map(|page| page.works.iter())
            .find(|work| work.work_id == work_id)
            .cloned()
    }
}

/// Ordered unique row entries for rendering, binding each appended row to the cursor of its page
/// so Reader returns to the exact page and anchor.
pub(super) fn visible_rows(
    head: &WorkList,
    appended: &AppendedWorks,
    context: &ExploreContext,
    combined: bool,
) -> Vec<(String, ExploreContext)> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    let head_slice = if combined {
        &head.works[..head.works.len().min(SEARCH_GROUP_LIMIT)]
    } else {
        head.works.as_slice()
    };
    for work in head_slice {
        if seen.insert(work.work_id.clone()) {
            entries.push((work.work_id.clone(), context.clone()));
        }
    }
    if !combined {
        for page in &appended.pages {
            let mut page_context = context.clone();
            page_context.query.cursor = Some(page.cursor.clone());
            for work in &page.works {
                if seen.insert(work.work_id.clone()) {
                    entries.push((work.work_id.clone(), page_context.clone()));
                }
            }
        }
    }
    entries
}

pub(super) fn effective_next_cursor(
    head: &WorkList,
    appended: &AppendedWorks,
    combined: bool,
) -> Option<String> {
    if combined {
        None
    } else {
        match &appended.next_cursor {
            Some(cursor) => cursor.clone(),
            None => head.next_cursor.clone(),
        }
    }
}

pub(super) fn is_restart_error(appended: &AppendedWorks) -> bool {
    appended.append_error == Some(LoadError::Invalid(Rejection::RestartCursor))
}

pub(super) fn show_next(head: &WorkList, appended: &AppendedWorks, combined: bool) -> bool {
    !is_restart_error(appended) && effective_next_cursor(head, appended, combined).is_some()
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiveStep {
    /// Storage/withdrawal/rejection reset: drop all appended pages and commit the head immediately.
    Reset,
    /// Head check is still running: fence out any in-flight append until the head settles.
    PauseForPending,
    /// Temporary head refresh failure: keep currently displayed rows and appended pages intact.
    KeepOnFailure,
    /// No appended tail (or the fresh head has no next cursor): commit head and clear tail.
    CommitHead,
    /// Revalidate `depth` continuation pages against the fresh head before committing atomically.
    RebuildTail { depth: usize },
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LiveUpdateAction {
    pub redact_attribution: bool,
    pub step: LiveStep,
}

/// Pure classification of how `PublicResults` reacts to a READ-02 live signal / page-fence change.
#[cfg(any(feature = "browser", test))]
#[allow(clippy::too_many_arguments)]
pub(super) fn classify_live_update(
    resets_pages: bool,
    epoch_changed: bool,
    pending: bool,
    failure: bool,
    gone: bool,
    invalid: bool,
    depth: usize,
    head_has_next: bool,
) -> LiveUpdateAction {
    if resets_pages || gone || invalid {
        return LiveUpdateAction {
            redact_attribution: false,
            step: LiveStep::Reset,
        };
    }
    let step = if pending {
        LiveStep::PauseForPending
    } else if failure {
        LiveStep::KeepOnFailure
    } else if depth == 0 || !head_has_next {
        LiveStep::CommitHead
    } else {
        LiveStep::RebuildTail { depth }
    };
    LiveUpdateAction {
        redact_attribution: epoch_changed,
        step,
    }
}

#[cfg(any(feature = "browser", test))]
pub(super) fn redact_work_list(list: &mut WorkList) {
    list.works.iter_mut().for_each(clear_card_attribution);
}

#[cfg(any(feature = "browser", test))]
pub(super) fn redact_appended(tail: &mut AppendedWorks) {
    for page in &mut tail.pages {
        page.works.iter_mut().for_each(clear_card_attribution);
    }
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AppendFetch {
    pub(super) ticket: ReadTicket<ExploreQuery>,
    pub(super) next_query: ExploreQuery,
    pub(super) cursor: String,
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AppendStart {
    /// Prevent native link navigation without starting a duplicate or fenced fetch.
    Swallow,
    /// Yield to the native `<a href="?cursor=...">` link (combined view, past 4-page cap, or no cursor).
    NativeLink,
    /// Perform an in-place continuation fetch bound to `ticket`.
    Fetch(Box<AppendFetch>),
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AppendOutcome {
    /// Response arrived after head revalidation started, fence changed, or ticket was superseded.
    Discarded,
    /// Page accepted; `focus_row` is `Some(first_new_id)` when pagination ended while `#public-next` had focus.
    Applied { focus_row: Option<Option<String>> },
    /// Page rejected by `PageChain` (duplicate work ID, cursor mismatch/loop, or empty cursor page).
    RejectedCursor { focus_restart: bool },
    /// Transport or contract error; `focus_restart` is true when `#public-next` lost focus to `RestartCursor`.
    Failed { focus_restart: bool },
}

/// Ticket and cursor chain owner for one mounted public results list.
#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug)]
pub(super) struct PublicPaging {
    owner: ReadOwner<ExploreQuery>,
    chain: PageChain,
}

#[cfg(any(feature = "browser", test))]
impl PublicPaging {
    pub(super) fn start(query: ExploreQuery, list: &WorkList) -> Self {
        let mut owner = ReadOwner::new(query);
        let mut chain = PageChain::default();
        if let Some(ticket) = owner.begin(Intent::Initial, None) {
            let ids = list.works.iter().map(|work| work.work_id.clone());
            chain.accept_page(&owner, &ticket, ids, list.next_cursor.clone());
            owner.finish(&ticket);
        }
        Self { owner, chain }
    }

    pub(super) fn invalidate(&mut self) {
        self.owner.invalidate();
    }

    // The mounted list has exactly one flight. Its ticket also owns the busy
    // state, including when a head update supersedes an unfinished append.
    pub(super) fn appending(&self) -> bool {
        self.owner.in_flight_intent() == Some(Intent::Append)
    }

    pub(super) fn rebuilding(&self) -> bool {
        self.owner.in_flight_intent() == Some(Intent::Refresh)
    }

    pub(super) fn begin_rebuild(&mut self) -> Option<ReadTicket<ExploreQuery>> {
        self.owner.begin(Intent::Refresh, None)
    }

    // Finish only our own stale flight. An old answer for the same cursor
    // cannot unlock a newer request, even if the live effect has not run yet.
    pub(super) fn accept_response(
        &mut self,
        ticket: &ReadTicket<ExploreQuery>,
        head_checking: bool,
        epoch_unchanged: bool,
    ) -> bool {
        if head_checking || !epoch_unchanged {
            self.owner.finish(ticket);
            return false;
        }
        self.owner.accepts(ticket)
    }

    pub(super) fn has_next_cursor(&self) -> bool {
        self.chain.next_cursor.is_some()
    }

    pub(super) fn begin_append(
        &mut self,
        combined: bool,
        refreshing: bool,
        head: &WorkList,
        appended: &mut AppendedWorks,
    ) -> AppendStart {
        if refreshing {
            return AppendStart::Swallow;
        }
        if combined || self.chain.pages >= MAX_HYDRATED_PAGES {
            return AppendStart::NativeLink;
        }
        let Some(cursor) = effective_next_cursor(head, appended, combined) else {
            return AppendStart::NativeLink;
        };
        if appended.pages.is_empty()
            && self.chain.next_cursor.as_deref() != Some(cursor.as_str())
            && let Some(ticket) = self.owner.begin(Intent::Initial, None)
        {
            let ids = head.works.iter().map(|work| work.work_id.clone());
            self.chain
                .accept_page(&self.owner, &ticket, ids, head.next_cursor.clone());
            self.owner.finish(&ticket);
        }
        let Some(ticket) = self.owner.begin(Intent::Append, Some(cursor.clone())) else {
            return AppendStart::Swallow;
        };
        appended.append_error = None;
        let mut next_query = ticket.scope.clone();
        next_query.cursor = Some(cursor.clone());
        AppendStart::Fetch(Box::new(AppendFetch {
            ticket,
            next_query,
            cursor,
        }))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn finish_append(
        &mut self,
        ticket: &ReadTicket<ExploreQuery>,
        cursor: String,
        outcome: Result<WorkList, LoadError>,
        appended: &mut AppendedWorks,
        head_checking: bool,
        epoch_unchanged: bool,
        focus_on_next: bool,
    ) -> AppendOutcome {
        if !self.accept_response(ticket, head_checking, epoch_unchanged) {
            return AppendOutcome::Discarded;
        }
        let result = match outcome {
            Ok(page) => {
                let first_new_id = page.works.first().map(|work| work.work_id.clone());
                let accepted = self.chain.accept_page(
                    &self.owner,
                    ticket,
                    page.works.iter().map(|work| work.work_id.clone()),
                    page.next_cursor.clone(),
                );
                if accepted {
                    let ended = page.next_cursor.is_none();
                    appended.next_cursor = Some(page.next_cursor);
                    if !page.works.is_empty() {
                        appended.pages.push(AppendedWorkPage {
                            cursor,
                            works: page.works,
                        });
                    }
                    AppendOutcome::Applied {
                        focus_row: (ended && focus_on_next).then_some(first_new_id),
                    }
                } else {
                    appended.append_error = Some(LoadError::Invalid(Rejection::RestartCursor));
                    AppendOutcome::RejectedCursor {
                        focus_restart: focus_on_next,
                    }
                }
            }
            Err(error) => {
                let is_restart = error == LoadError::Invalid(Rejection::RestartCursor);
                appended.append_error = Some(error);
                AppendOutcome::Failed {
                    focus_restart: focus_on_next && is_restart,
                }
            }
        };
        self.owner.finish(ticket);
        result
    }
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RebuildStep {
    pub ticket: ReadTicket<ExploreQuery>,
    pub query: ExploreQuery,
    pub cursor: String,
}

/// Step-by-step pure driver for rebuilding `depth` appended pages against a newly settled head.
#[cfg(any(feature = "browser", test))]
pub(super) struct RebuildSession {
    head: WorkList,
    paging: PublicPaging,
    tail: AppendedWorks,
    remaining: usize,
}

#[cfg(any(feature = "browser", test))]
impl RebuildSession {
    pub(super) fn start(paging: PublicPaging, head: WorkList, depth: usize) -> Self {
        Self {
            head,
            paging,
            tail: AppendedWorks::default(),
            remaining: depth,
        }
    }

    pub(super) fn next_step(&mut self) -> Option<RebuildStep> {
        if self.remaining == 0 || self.tail.append_error.is_some() {
            return None;
        }
        let cursor = self.paging.chain.next_cursor.clone()?;
        let ticket = self
            .paging
            .owner
            .begin(Intent::Append, Some(cursor.clone()))?;
        self.remaining -= 1;
        let mut query = ticket.scope.clone();
        query.cursor = Some(cursor.clone());
        Some(RebuildStep {
            ticket,
            query,
            cursor,
        })
    }

    pub(super) fn apply_step(
        &mut self,
        ticket: &ReadTicket<ExploreQuery>,
        cursor: String,
        outcome: Result<WorkList, LoadError>,
    ) -> bool {
        let ok = match outcome {
            Ok(page)
                if self.paging.chain.accept_page(
                    &self.paging.owner,
                    ticket,
                    page.works.iter().map(|w| w.work_id.clone()),
                    page.next_cursor.clone(),
                ) =>
            {
                self.tail.next_cursor = Some(page.next_cursor);
                self.tail.pages.push(AppendedWorkPage {
                    cursor,
                    works: page.works,
                });
                true
            }
            other => {
                self.tail.append_error = Some(
                    other
                        .err()
                        .unwrap_or(LoadError::Invalid(Rejection::RestartCursor)),
                );
                false
            }
        };
        self.paging.owner.finish(ticket);
        ok
    }

    pub(super) fn into_parts(self) -> (WorkList, AppendedWorks, PublicPaging) {
        (self.head, self.tail, self.paging)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{AuthorProjection, PublicAuthorRef, WorkFilters};
    use crate::discovery::{ExploreMode, SearchScope};

    fn card(id: &str) -> WorkCard {
        WorkCard {
            work_id: id.into(),
            title: format!("Tác phẩm {id}"),
            excerpt: None,
            author_display_name: "Lê Thu".into(),
            author: Some(AuthorProjection::Linked(Box::new(PublicAuthorRef {
                handle: "le-thu".into(),
                pen_name: "Lê Thu".into(),
                href: "/@le-thu".into(),
                avatar: None,
                is_moderator: Some(true),
                account_kind: None,
            }))),
            published_at: "2026-10-30T08:00:00Z".into(),
            first_published_at: None,
            child_tags: vec![],
            tags: vec![],
            stats: None,
        }
    }

    fn page(ids: &[&str], next: Option<&str>) -> WorkList {
        WorkList {
            works: ids.iter().map(|id| card(id)).collect(),
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: next.map(str::to_owned),
        }
    }

    fn query(q: &str) -> ExploreQuery {
        ExploreQuery::new(q.into(), vec!["tho".into()], None)
    }

    #[test]
    fn visible_rows_attach_page_cursor_deduplicate_and_cap_combined_scope() {
        let head = page(&["w1", "w2", "w3", "w4", "w5"], Some("c2"));
        let appended = AppendedWorks {
            pages: vec![AppendedWorkPage {
                cursor: "c2".into(),
                works: vec![card("w5"), card("w6")],
            }],
            next_cursor: Some(Some("c3".into())),
            append_error: None,
        };
        let ctx = ExploreContext {
            mode: ExploreMode::Works,
            scope: Some(SearchScope::Works),
            query: query("mua"),
            ..Default::default()
        };
        let rows = visible_rows(&head, &appended, &ctx, false);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0].1.query.cursor, None);
        assert_eq!(rows[5].0, "w6");
        assert_eq!(rows[5].1.query.cursor.as_deref(), Some("c2"));
        assert_eq!(
            effective_next_cursor(&head, &appended, false).as_deref(),
            Some("c3")
        );

        let all_rows = visible_rows(&head, &appended, &ctx, true);
        assert_eq!(all_rows.len(), SEARCH_GROUP_LIMIT);
        assert_eq!(effective_next_cursor(&head, &appended, true), None);
    }

    #[test]
    fn live_update_classification_covers_reset_redaction_pending_failure_and_rebuild() {
        assert_eq!(
            classify_live_update(true, true, false, false, false, false, 2, true),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::Reset
            }
        );
        assert_eq!(
            classify_live_update(false, false, false, false, true, false, 2, true),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::Reset
            }
        );
        assert_eq!(
            classify_live_update(false, false, false, false, false, true, 2, true),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::Reset
            }
        );
        // Persisted pageshow changes attribution epoch AND starts checking -> redact + pause.
        assert_eq!(
            classify_live_update(false, true, true, false, false, false, 2, true),
            LiveUpdateAction {
                redact_attribution: true,
                step: LiveStep::PauseForPending
            }
        );
        // Temporary refresh failure retains displayed + appended pages.
        assert_eq!(
            classify_live_update(false, false, false, true, false, false, 2, true),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::KeepOnFailure
            }
        );
        // Settled head with no appended pages (or no next cursor) commits immediately.
        assert_eq!(
            classify_live_update(false, false, false, false, false, false, 0, true),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::CommitHead
            }
        );
        assert_eq!(
            classify_live_update(false, false, false, false, false, false, 2, false),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::CommitHead
            }
        );
        // Settled head with appended pages rebuilds exact depth.
        assert_eq!(
            classify_live_update(false, false, false, false, false, false, 3, true),
            LiveUpdateAction {
                redact_attribution: false,
                step: LiveStep::RebuildTail { depth: 3 }
            }
        );
    }

    #[test]
    fn append_lifecycle_caps_hydrated_pages_rejects_late_or_overlapping_pages_and_retries() {
        let head = page(&["w1", "w2"], Some("c2"));
        let mut paging = PublicPaging::start(query("mua"), &head);
        let mut appended = AppendedWorks::default();

        // While refreshing, clicks are swallowed so native GET does not fire.
        assert_eq!(
            paging.begin_append(false, true, &head, &mut appended),
            AppendStart::Swallow
        );
        // Combined scope yields to native link.
        assert_eq!(
            paging.begin_append(true, false, &head, &mut appended),
            AppendStart::NativeLink
        );

        // Start page 2 append, then simulate transient 503 failure -> rows stay, retry works.
        let AppendStart::Fetch(fetch) = paging.begin_append(false, false, &head, &mut appended)
        else {
            panic!("expected fetch");
        };
        let AppendFetch {
            ticket: t1,
            next_query,
            cursor,
        } = *fetch;
        assert_eq!(next_query.cursor.as_deref(), Some("c2"));
        assert!(paging.appending());
        // Duplicate click while in flight is swallowed.
        assert_eq!(
            paging.begin_append(false, false, &head, &mut appended),
            AppendStart::Swallow
        );
        assert_eq!(
            paging.finish_append(
                &t1,
                cursor,
                Err(LoadError::Unavailable),
                &mut appended,
                false,
                true,
                true
            ),
            AppendOutcome::Failed {
                focus_restart: false
            }
        );
        assert!(!paging.appending());
        assert!(show_next(&head, &appended, false));
        assert_eq!(appended.append_error, Some(LoadError::Unavailable));

        // Retry page 2 succeeds, then page 3 and page 4 reach MAX_HYDRATED_PAGES = 4.
        for (expected_cursor, ids, next) in [
            ("c2", &["w3", "w4"][..], Some("c3")),
            ("c3", &["w5", "w6"][..], Some("c4")),
            ("c4", &["w7", "w8"][..], Some("c5")),
        ] {
            let AppendStart::Fetch(fetch) = paging.begin_append(false, false, &head, &mut appended)
            else {
                panic!("expected fetch for {expected_cursor}");
            };
            let AppendFetch { ticket, cursor, .. } = *fetch;
            assert_eq!(cursor, expected_cursor);
            assert_eq!(
                paging.finish_append(
                    &ticket,
                    cursor,
                    Ok(page(ids, next)),
                    &mut appended,
                    false,
                    true,
                    false
                ),
                AppendOutcome::Applied { focus_row: None }
            );
        }
        // Page 5 falls back to native GET link at the four-page cap.
        assert_eq!(
            paging.begin_append(false, false, &head, &mut appended),
            AppendStart::NativeLink
        );
    }

    #[test]
    fn negative_controls_discard_stale_append_and_fence_duplicate_ids_or_expired_cursor() {
        let head = page(&["w1", "w2"], Some("c2"));
        let mut paging = PublicPaging::start(query("mua"), &head);
        let mut appended = AppendedWorks::default();

        // Negative control 1: head refresh invalidates an in-flight append before arrival.
        assert!(paging.has_next_cursor());
        let AppendStart::Fetch(fetch) = paging.begin_append(false, false, &head, &mut appended)
        else {
            panic!("expected fetch");
        };
        let AppendFetch { ticket, cursor, .. } = *fetch;
        assert!(paging.owner.accepts(&ticket));
        paging.invalidate();
        assert!(!paging.owner.accepts(&ticket));
        assert_eq!(
            paging.finish_append(
                &ticket,
                cursor,
                Ok(page(&["w3"], None)),
                &mut appended,
                false,
                true,
                true
            ),
            AppendOutcome::Discarded
        );
        assert!(appended.pages.is_empty());

        // A rejected answer must release the cursor even before the live effect runs.
        for (checking, unchanged) in [(true, true), (false, false)] {
            let AppendStart::Fetch(old) = paging.begin_append(false, false, &head, &mut appended)
            else {
                panic!("fenced append blocked retry");
            };
            assert_eq!(
                paging.finish_append(
                    &old.ticket,
                    old.cursor.clone(),
                    Ok(page(&["w3"], None)),
                    &mut appended,
                    checking,
                    unchanged,
                    true
                ),
                AppendOutcome::Discarded
            );
            assert!(!paging.appending());
            assert!(!paging.owner.accepts(&old.ticket));
            assert!(appended.pages.is_empty());
            let AppendStart::Fetch(new) = paging.begin_append(false, false, &head, &mut appended)
            else {
                panic!("expected retry");
            };
            // A duplicate late answer must not release the retry for the same cursor.
            assert_eq!(
                paging.finish_append(
                    &old.ticket,
                    old.cursor,
                    Ok(page(&["w3"], None)),
                    &mut appended,
                    false,
                    true,
                    true
                ),
                AppendOutcome::Discarded
            );
            assert!(paging.appending() && paging.owner.accepts(&new.ticket));
            paging.invalidate();
        }

        // An overlapping work ID rejects the page and asks for restart.
        let AppendStart::Fetch(fetch) = paging.begin_append(false, false, &head, &mut appended)
        else {
            panic!("expected fetch");
        };
        let AppendFetch { ticket, cursor, .. } = *fetch;
        assert_eq!(
            paging.finish_append(
                &ticket,
                cursor,
                Ok(page(&["w1", "w3"], Some("c3"))),
                &mut appended,
                false,
                true,
                true
            ),
            AppendOutcome::RejectedCursor {
                focus_restart: true
            }
        );
        assert!(is_restart_error(&appended));
        assert!(!show_next(&head, &appended, false));
        assert!(appended.pages.is_empty());

        // Final page focuses the first appended row only when #public-next held focus.
        appended = AppendedWorks::default();
        let AppendStart::Fetch(fetch) = paging.begin_append(false, false, &head, &mut appended)
        else {
            panic!("expected fetch");
        };
        let AppendFetch { ticket, cursor, .. } = *fetch;
        assert_eq!(
            paging.finish_append(
                &ticket,
                cursor,
                Ok(page(&["w3", "w4"], None)),
                &mut appended,
                false,
                true,
                true
            ),
            AppendOutcome::Applied {
                focus_row: Some(Some("w3".into()))
            }
        );
        assert!(!paging.has_next_cursor());
    }

    #[test]
    fn rebuild_and_append_release_only_their_own_flight_on_refresh_or_fence_change() {
        let head = page(&["w1"], Some("c2"));
        let mut paging = PublicPaging::start(query("mua"), &head);
        let mut tail = AppendedWorks::default();
        let AppendStart::Fetch(append) = paging.begin_append(false, false, &head, &mut tail) else {
            panic!("expected append");
        };
        let first = paging.begin_rebuild().unwrap();
        assert!(paging.rebuilding() && !paging.appending());
        assert!(paging.begin_rebuild().is_none());
        assert!(!paging.accept_response(&append.ticket, false, false));
        assert!(paging.accept_response(&first, false, true));
        assert!(!paging.accept_response(&first, true, true));
        assert!(!paging.rebuilding());

        let second = paging.begin_rebuild().unwrap();
        assert!(!paging.accept_response(&first, false, true));
        assert!(paging.rebuilding());
        assert!(!paging.accept_response(&second, false, false));
        assert!(!paging.rebuilding());

        // A failed live head can skip the intermediate pending state.
        let third = paging.begin_rebuild().unwrap();
        paging.invalidate();
        assert!(!paging.rebuilding());
        assert!(!paging.accept_response(&third, false, true));
        assert!(matches!(
            paging.begin_append(false, false, &head, &mut tail),
            AppendStart::Fetch(_)
        ));
    }

    #[test]
    fn rebuild_session_replays_exact_depth_stops_on_error_and_redacts_both_head_and_tail() {
        let mut head = page(&["w1", "w2"], Some("c2"));
        let mut tail = AppendedWorks {
            pages: vec![AppendedWorkPage {
                cursor: "c2".into(),
                works: vec![card("w3")],
            }],
            next_cursor: Some(None),
            append_error: None,
        };
        redact_work_list(&mut head);
        redact_appended(&mut tail);
        assert_eq!(head.works[0].author, Some(AuthorProjection::Unsupported));
        assert_eq!(
            tail.pages[0].works[0].author,
            Some(AuthorProjection::Unsupported)
        );

        let fresh_head = page(&["w0", "w1"], Some("fresh-c2"));
        let mut session = RebuildSession::start(
            PublicPaging::start(query("mua"), &fresh_head),
            fresh_head,
            2,
        );
        let step1 = session.next_step().unwrap();
        assert_eq!(step1.cursor, "fresh-c2");
        assert!(session.apply_step(
            &step1.ticket,
            step1.cursor,
            Ok(page(&["w2", "w3"], Some("fresh-c3")))
        ));
        let step2 = session.next_step().unwrap();
        assert_eq!(step2.cursor, "fresh-c3");
        // Page 3 fails with expired cursor -> rebuild stops, keeps confirmed page 2 + error.
        assert!(!session.apply_step(
            &step2.ticket,
            step2.cursor,
            Err(LoadError::Invalid(Rejection::RestartCursor))
        ));
        assert!(session.next_step().is_none());
        let (committed_head, committed_tail, _) = session.into_parts();
        assert_eq!(committed_head.works.len(), 2);
        assert_eq!(committed_tail.pages.len(), 1);
        assert_eq!(committed_tail.pages[0].works[0].work_id, "w2");
        assert!(is_restart_error(&committed_tail));
    }
}
