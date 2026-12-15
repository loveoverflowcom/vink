use super::{Fault, Row, Status};
use crate::contract::reputation::Page;
use crate::read_events::WakePolicy;
use crate::read_lifecycle::{Intent, PageChain, ReadOwner, ReadTicket};

type Scope = (&'static str, &'static str);
pub(super) type Ticket = ReadTicket<Scope>;

pub(super) struct BoardState {
    pub owner: ReadOwner<Scope>,
    chain: PageChain,
    snapshot: String,
    head_len: usize,
    end: Option<i64>,
    wake: WakePolicy,
    restore: bool,
    stale_cursor: bool,
    pub status: Status,
    pub more: bool,
}

impl BoardState {
    pub fn new(scope: Scope) -> Self {
        Self {
            owner: ReadOwner::new(scope),
            chain: PageChain::default(),
            snapshot: String::new(),
            head_len: 0,
            end: None,
            wake: WakePolicy::default(),
            restore: false,
            stale_cursor: false,
            status: Status::Loading,
            more: false,
        }
    }

    pub fn begin(&mut self, intent: Intent) -> Option<Ticket> {
        if self.owner.flight().is_some() || (intent == Intent::Append && !self.more) {
            return None;
        }
        let cursor = (intent == Intent::Append)
            .then(|| self.chain.next_cursor.clone())
            .flatten();
        let ticket = self.owner.begin(intent, cursor)?;
        if intent == Intent::Refresh {
            self.restore = false;
        } else {
            self.status = Status::Loading;
        }
        Some(ticket)
    }

    // Remember persisted pageshow even when hidden or waiting for an older read.
    pub fn hint(&mut self, restored: bool, visible: bool, now: f64, wall: i64) -> bool {
        self.restore |= restored;
        visible
            && self.owner.flight().is_none()
            && (self.wake.due(now) || self.delay(now, wall) == Some(0.0))
    }

    pub fn delay(&self, now: f64, wall: i64) -> Option<f64> {
        let remaining = if self.restore || self.stale_cursor {
            0.0
        } else {
            self.end?.saturating_sub(wall).max(0) as f64
        };
        Some(remaining.max(self.wake.retry_in(now)))
    }

    // Return whether to notify the keyed list. Status and pagination are separate projections.
    pub fn finish(
        &mut self,
        ticket: &Ticket,
        result: Result<Page, Fault>,
        rows: &mut Vec<Row>,
        now: f64,
        wall: i64,
    ) -> bool {
        if !self.owner.finish(ticket) {
            return false;
        }
        let result = result.and_then(|page| self.commit(ticket, page, rows));
        if result == Err(Fault::Stale) && ticket.intent == Intent::Append {
            self.stale_cursor = true;
            self.more = false;
            self.status = Status::Ready;
            return false;
        }
        // A server still serving the expired period must not cause a tight timer loop.
        let expired_head =
            ticket.intent != Intent::Append && self.end.is_some_and(|end| end <= wall);
        self.wake.settled(now, result.is_ok() && !expired_head);
        match result {
            Ok(changed) => {
                self.status = Status::Ready;
                changed
            }
            Err(Fault::Network) if !rows.is_empty() => {
                if ticket.intent == Intent::Append {
                    self.status = Status::Failed(Fault::Network);
                }
                false
            }
            Err(error) => {
                self.status = Status::Failed(error);
                self.snapshot.clear();
                self.chain = PageChain::default();
                self.more = false;
                self.stale_cursor = false;
                self.end = None;
                rows.clear();
                true
            }
        }
    }

    fn commit(&mut self, ticket: &Ticket, page: Page, rows: &mut Vec<Row>) -> Result<bool, Fault> {
        let append = ticket.intent == Intent::Append;
        let end = vink_intl::timestamp_millis(&page.period_ends_at).ok_or(Fault::Unavailable)?;
        let (metric, calendar) = ticket.scope;
        let len = page.entries.len();
        if page.board != metric
            || page.calendar != calendar
            || page.snapshot.is_empty()
            || len > 20
            || (append && rows.len() + len > 100)
            || page.entries.iter().any(|r| {
                (metric == "growth") != r.growth_tenths.is_some()
                    || r.growth_tenths.is_some_and(|g| g < 0)
            })
        {
            return Err(Fault::Unavailable);
        }
        let same = page.snapshot == self.snapshot;
        if append && !same {
            return Err(Fault::Stale);
        }
        // A changed membership, page boundary or invalidated cursor needs a fresh chain.
        if ticket.intent == Intent::Refresh
            && same
            && !self.stale_cursor
            && self.chain.pages > 1
            && len == self.head_len
            && page.next_cursor.is_some()
            && rows
                .iter()
                .take(len)
                .map(|r| &r.handle)
                .eq(page.entries.iter().map(|r| &r.handle))
        {
            self.end = Some(end);
            if rows[..len] == page.entries {
                return Ok(false);
            }
            rows[..len].clone_from_slice(&page.entries);
            return Ok(true);
        }
        if !self.chain.accept(
            ticket,
            page.entries.iter().map(|r| r.handle.clone()),
            page.next_cursor,
        ) {
            return Err(Fault::Unavailable);
        }
        self.snapshot = page.snapshot;
        self.end = Some(end);
        self.stale_cursor = false;
        let changed = if append {
            rows.extend(page.entries);
            len > 0
        } else {
            self.head_len = len;
            if *rows == page.entries {
                false
            } else {
                *rows = page.entries;
                true
            }
        };
        self.more = self.chain.next_cursor.is_some() && rows.len() < 100;
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(start: usize) -> Page {
        Page {
            board: "rating".into(),
            calendar: "week".into(),
            snapshot: "a".into(),
            period_ends_at: "1970-01-01T00:01:00Z".into(),
            entries: (start..start + 20)
                .map(|i| Row {
                    handle: i.to_string(),
                    pen_name: i.to_string(),
                    avatar: None,
                    score: 100,
                    growth_tenths: None,
                })
                .collect(),
            next_cursor: (start < 80).then(|| format!("c{start}")),
        }
    }

    fn loaded() -> (BoardState, Vec<Row>) {
        let mut s = BoardState::new(("rating", "week"));
        let mut rows = Vec::new();
        let t = s.begin(Intent::Initial).unwrap();
        assert!(s.finish(&t, Ok(page(0)), &mut rows, 0., 0));
        (s, rows)
    }

    #[test]
    fn wake_expiry_restore_and_disposal() {
        let (mut s, mut rows) = loaded();
        assert!(!s.hint(false, true, 119_999., 59_999));
        assert!(s.hint(false, true, 120_000., 59_999));
        assert!(!s.hint(false, false, 1., 60_000));
        assert!(s.hint(false, true, 1., 60_000));
        let t = s.begin(Intent::Append).unwrap();
        assert!(!s.hint(false, true, 120_000., 60_000));
        assert!(!s.hint(true, false, 2., 0));
        assert!(s.begin(Intent::Refresh).is_none());
        assert!(s.finish(&t, Ok(page(20)), &mut rows, 3., 0));
        assert!(s.hint(false, true, 4., 0));
        let t = s.begin(Intent::Refresh).unwrap();
        assert_eq!(s.status, Status::Ready);
        s.owner.dispose();
        assert!(!s.finish(&t, Err(Fault::Disabled), &mut rows, 5., 0));
        assert_eq!(rows.len(), 40);
    }

    #[test]
    fn unchanged_prefix_preserves_tail_until_new_snapshot() {
        let (mut s, mut rows) = loaded();
        for start in (20..100).step_by(20) {
            let t = s.begin(Intent::Append).unwrap();
            assert!(s.finish(&t, Ok(page(start)), &mut rows, 0., 0));
            let t = s.begin(Intent::Refresh).unwrap();
            assert!(!s.finish(&t, Ok(page(0)), &mut rows, 0., 0));
            assert_eq!(rows.len(), start + 20);
            assert_eq!(s.more, start < 80);
        }
        let mut head = page(0);
        head.entries[0].pen_name = "Mới".into();
        let t = s.begin(Intent::Refresh).unwrap();
        assert!(s.finish(&t, Ok(head), &mut rows, 1., 0));
        assert_eq!(rows[0].pen_name, "Mới");
        assert_eq!(rows[99].handle, "99");
        let mut head = page(0);
        head.snapshot = "b".into();
        head.entries.swap(0, 1);
        head.entries[0].score = 101;
        let t = s.begin(Intent::Refresh).unwrap();
        assert!(s.finish(&t, Ok(head), &mut rows, 2., 0));
        assert_eq!((rows.len(), rows[0].score, s.chain.pages), (20, 101, 1));
        assert!(s.more);
    }

    #[test]
    fn expired_network_backoff_and_authority() {
        for fault in [
            Fault::Disabled,
            Fault::Hidden,
            Fault::Incomplete,
            Fault::Unavailable,
        ] {
            let (mut s, mut rows) = loaded();
            for (now, wait) in [(0., 5000.), (5000., 10000.)] {
                let t = s.begin(Intent::Refresh).unwrap();
                assert!(!s.finish(&t, Err(Fault::Network), &mut rows, now, 60000));
                assert_eq!(s.status, Status::Ready);
                assert_eq!(rows.len(), 20);
                assert_eq!(s.delay(now, 60000), Some(wait));
                assert!(!s.hint(true, true, now + wait - 1., 60000));
                assert!(s.hint(false, true, now + wait, 60000));
            }
            let t = s.begin(Intent::Refresh).unwrap();
            assert!(s.finish(&t, Err(fault), &mut rows, 15000., 60000));
            assert!(rows.is_empty() && !s.more && s.end.is_none() && s.chain.pages == 0);
            assert_eq!(s.status, Status::Failed(fault));
            s.begin(Intent::Restart).unwrap();
            assert_eq!(s.status, Status::Loading);
        }
    }

    #[test]
    fn stale_append_recovers_from_head_even_after_transport_loss() {
        for answer in [
            Err(Fault::Stale),
            Ok(Page {
                snapshot: "b".into(),
                ..page(20)
            }),
        ] {
            let (mut s, mut rows) = loaded();
            let t = s.begin(Intent::Append).unwrap();
            assert!(!s.finish(&t, answer, &mut rows, 0., 0));
            assert_eq!(s.delay(0., 0), Some(0.));
            let t = s.begin(Intent::Refresh).unwrap();
            assert!(!s.finish(&t, Err(Fault::Network), &mut rows, 1., 0));
            assert_eq!(s.delay(1., 0), Some(5000.));
            assert!(s.begin(Intent::Append).is_none());
            assert_eq!(rows.len(), 20);
            let t = s.begin(Intent::Refresh).unwrap();
            assert!(!s.finish(&t, Ok(page(0)), &mut rows, 5001., 0));
            assert!(s.more);
        }
    }
}
