//! One in-memory inbox per active surface and confirmed browser session.
#[cfg(feature = "browser")]
use super::contract::SnapshotCommand;
use super::contract::{Freshness, Item, Page};
use vink_ui::BadgeState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Load {
    #[default]
    Idle,
    Loading,
    Failed,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Inbox {
    pub snapshot: Option<String>,
    pub items: Vec<Item>,
    pub next: Option<String>,
    /// The request cursors for all pages successfully rendered.
    pub pages: Vec<Option<String>>,
    pub first: Load,
    pub more: Load,
    pub mark: Load,
    #[cfg(feature = "browser")]
    pub mark_command: Option<SnapshotCommand>,
    #[cfg(feature = "browser")]
    pub seen_command: Option<SnapshotCommand>,
}

impl Inbox {
    pub fn append(&mut self, cursor: Option<String>, page: Page) {
        if cursor.is_none() {
            self.snapshot = Some(page.inbox_snapshot);
            self.items.clear();
            self.pages.clear();
        }
        self.next = page
            .next_cursor
            .filter(|next| Some(next) != cursor.as_ref());
        self.pages.push(cursor);
        for item in page.items {
            if !self
                .items
                .iter()
                .any(|shown| shown.group_id == item.group_id)
            {
                self.items.push(item);
            }
        }
    }
}

impl Freshness {
    pub fn badge(&self) -> BadgeState {
        match self {
            Self::Fresh {
                count_is_lower_bound: true,
                ..
            } => BadgeState::LowerBound,
            Self::Stale {
                count_is_lower_bound: true,
                ..
            } => BadgeState::StaleLowerBound,
            Self::Fresh {
                unseen_group_count, ..
            } => BadgeState::Count(*unseen_group_count),
            Self::Stale {
                last_known_count, ..
            } => BadgeState::Stale(*last_known_count),
        }
    }
}

#[cfg(feature = "browser")]
pub(super) fn stale(badge: BadgeState) -> BadgeState {
    match badge {
        BadgeState::Count(n) => BadgeState::Stale(n),
        BadgeState::LowerBound => BadgeState::StaleLowerBound,
        other => other,
    }
}

pub(super) fn poll_delay(failures: u32, entropy: f64) -> u64 {
    if failures == 0 {
        30_000 + (entropy * 30_000.0) as u64
    } else {
        (30_000_u64 << (failures - 1).min(3)) + (entropy * 15_000.0) as u64
    }
}

/// Only automatic retries respect this floor. A manual check or an ACK invalidates
/// a stale observation and must be able to request a new count immediately.
#[derive(Default)]
pub(super) struct PollClock {
    failures: u32,
    retry_at: f64,
    last_hint: Option<f64>,
}

impl PollClock {
    pub fn settled(&mut self, now: f64, failed: bool, entropy: f64) -> f64 {
        self.failures = if failed {
            (self.failures + 1).min(4)
        } else {
            0
        };
        let due = now + poll_delay(self.failures, entropy) as f64;
        self.retry_at = if failed { due } else { 0.0 };
        due
    }

    pub fn pause(&mut self) {
        self.last_hint = None;
    }

    pub fn resume(&mut self, now: f64, jitter: u64) -> Option<f64> {
        // A train of duplicate hints can outlive the first GET. Treat gaps
        // shorter than the minimum resume jitter as one burst. Never touch
        // the running timer on a duplicate. An actual pause ends the burst.
        const MIN_JITTER: f64 = 500.0;
        if self
            .last_hint
            .replace(now)
            .is_some_and(|last| now - last < MIN_JITTER)
        {
            return None;
        }
        Some((now + MIN_JITTER + jitter as f64).max(self.retry_at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_contract_maps_verified_stale_and_lower_bound_without_a_fake_zero() {
        use super::super::contract::Count;
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/notifications-examples.json"
        ))
        .unwrap();
        let verified: Count = serde_json::from_value(fixture["counts"][0].clone()).unwrap();
        let cached: Count = serde_json::from_value(fixture["counts"][1].clone()).unwrap();
        assert_eq!(verified.freshness.badge(), BadgeState::Count(3));
        assert_eq!(cached.freshness.badge(), BadgeState::Stale(3));
        assert_eq!(
            Freshness::Stale {
                last_known_count: 0,
                count_is_lower_bound: false
            }
            .badge()
            .digits(),
            None
        );
    }

    #[test]
    fn healthy_poll_is_jittered_and_failure_backoff_is_bounded() {
        assert_eq!(poll_delay(0, 0.0), 30_000);
        assert_eq!(poll_delay(0, 0.999), 59_970);
        assert_eq!(poll_delay(2, 0.0), 60_000);
        assert_eq!(poll_delay(3, 0.5), 127_500);
        assert_eq!(poll_delay(20, 0.5), 247_500);
    }

    #[test]
    fn resume_cannot_advance_a_retry_or_starve_the_existing_timer() {
        let mut clock = PollClock::default();
        let first = clock.settled(100., true, 0.);
        assert_eq!(first, 30_100.);
        assert_eq!(clock.resume(250., 0), Some(first));
        let second = clock.settled(first, true, 0.);
        assert_eq!(second, 90_100.);
        assert_eq!(clock.resume(35_000., 1_499), Some(second));
        assert_eq!(clock.resume(100_000., 1_499), Some(101_999.));
        assert_eq!(clock.settled(110_000., false, 0.5), 155_000.);
        assert_eq!(clock.resume(111_000., 0), Some(111_500.));
        for i in 1..=30 {
            if i == 5 {
                assert_eq!(clock.settled(111_600., false, 0.), 141_600.);
            }
            assert_eq!(clock.resume(111_000. + 125. * i as f64, 0), None);
        }
        clock.pause();
        assert_eq!(clock.resume(114_800., 0), Some(115_300.));
    }

    #[test]
    fn filtered_page_continues_and_cannot_move_the_seen_watermark() {
        let mut inbox = Inbox::default();
        inbox.append(
            None,
            Page {
                inbox_snapshot: "first".into(),
                next_cursor: Some("next".into()),
                ..Page::default()
            },
        );
        assert_eq!(inbox.next.as_deref(), Some("next"));
        inbox.append(
            Some("next".into()),
            Page {
                inbox_snapshot: "future".into(),
                ..Page::default()
            },
        );
        assert_eq!(inbox.snapshot.as_deref(), Some("first"));
        assert!(inbox.next.is_none());
    }
}
