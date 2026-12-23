//! Which private images may be removed (WR-08, #1217). Every decision is pure: the adapter loads
//! the facts, once for a dry run and again under the image's lock before anything is removed.
//!
//! Only data that no rule keeps is ever removed: uploads that never finished, images nothing uses,
//! and the images of an erased account (DEL-04, DEL-08). Images of a work its author deleted stay
//! until O-08 is decided. How long temporary data waits is the operator's explicit choice; without
//! one it is only reported.

use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::ids::AssetId;
use super::work_image::Sha256Digest;

/// Longest time a write accepted under a lease could still reach the store: 60 seconds of body,
/// the codec's queue and the write itself, with a wide margin. This is a technical floor under
/// every wait, not a retention period.
pub const WRITER_MARGIN: Duration = Duration::hours(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Pending { lease_until: OffsetDateTime },
    Ready { since: OffsetDateTime },
    Rejected { since: OffsetDateTime },
    Failed { since: OffsetDateTime },
    Purging,
    Purged { since: OffsetDateTime },
}

/// What still refers to a ready image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageUse {
    /// The current version of its draft or an immutable revision.
    Linked,
    /// No link, but the saved draft or a captured revision of the work names it in its source.
    Named,
    None,
}

/// One row with everything that decides about it, read in one snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageRecord {
    pub asset: AssetId,
    pub object: Uuid,
    pub state: RowState,
    /// Size and digest of the recorded object; only a ready image has them.
    pub stored: Option<(u64, Sha256Digest)>,
    pub used: ImageUse,
    /// The last save of the draft. Only a save removes a link, so an unused image has been unused
    /// at least since then.
    pub draft_saved: Option<OffsetDateTime>,
    /// The author or a moderator ended the work.
    pub work_ended: bool,
    /// The account was deleted and its texts are already erased.
    pub account_erased: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// A live reservation: its author may still finish it.
    InFlight,
    Linked,
    Named,
    /// Waiting for O-08.
    EndedWork,
    /// Answers a repeated command.
    Receipt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temporary {
    /// The upload never got a receipt. The store may or may not hold its bytes.
    Unfinished,
    /// Ready, and nothing uses it.
    Unused,
    /// Belonged to an erased account.
    Erased,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Keep(Kept),
    /// Would be removed, but its wait is not over or nobody chose one.
    Wait(Temporary),
    Remove(Temporary),
    /// A removal that did not finish: delete the object again.
    Resume,
    /// The receipt is no longer needed: delete the row.
    Forget,
}

/// `temporary` is the applied wait for temporary data, if an operator chose one.
pub fn decide(row: &ImageRecord, now: OffsetDateTime, temporary: Option<Duration>) -> Verdict {
    let wait = if row.account_erased {
        Some(WRITER_MARGIN)
    } else {
        temporary.map(|wait| wait.max(WRITER_MARGIN))
    };
    let due = |since: OffsetDateTime| wait.is_some_and(|wait| now - since >= wait);
    let remove = |kind, since| {
        let kind = if row.account_erased {
            Temporary::Erased
        } else {
            kind
        };
        if due(since) {
            Verdict::Remove(kind)
        } else {
            Verdict::Wait(kind)
        }
    };
    match row.state {
        RowState::Pending { lease_until } if lease_until > now => Verdict::Keep(Kept::InFlight),
        RowState::Pending { lease_until: since } | RowState::Failed { since } => {
            remove(Temporary::Unfinished, since)
        }
        RowState::Ready { .. } if row.used == ImageUse::Linked => Verdict::Keep(Kept::Linked),
        RowState::Ready { since } if row.account_erased => remove(Temporary::Erased, since),
        RowState::Ready { .. } if row.work_ended => Verdict::Keep(Kept::EndedWork),
        RowState::Ready { .. } if row.used == ImageUse::Named => Verdict::Keep(Kept::Named),
        RowState::Ready { since } => remove(
            Temporary::Unused,
            row.draft_saved.map_or(since, |saved| saved.max(since)),
        ),
        RowState::Purging => Verdict::Resume,
        RowState::Rejected { since } | RowState::Purged { since } => {
            if due(since) {
                Verdict::Forget
            } else {
                Verdict::Keep(Kept::Receipt)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH.saturating_add(Duration::days(20_000));
    const WAIT: Option<Duration> = Some(Duration::hours(24));

    fn ago(hours: i64) -> OffsetDateTime {
        NOW - Duration::hours(hours)
    }

    fn row(state: RowState) -> ImageRecord {
        ImageRecord {
            asset: AssetId::from_uuid(Uuid::from_u128(1)),
            object: Uuid::from_u128(2),
            state,
            stored: None,
            used: ImageUse::None,
            draft_saved: Some(ago(1_000)),
            work_ended: false,
            account_erased: false,
        }
    }

    #[test]
    fn temporary_data_is_only_reported_until_a_wait_is_applied_and_over() {
        for (state, kind) in [
            (
                RowState::Pending {
                    lease_until: ago(24),
                },
                Temporary::Unfinished,
            ),
            (RowState::Failed { since: ago(24) }, Temporary::Unfinished),
            (RowState::Ready { since: ago(24) }, Temporary::Unused),
        ] {
            let row = row(state);
            assert_eq!(decide(&row, NOW, None), Verdict::Wait(kind));
            assert_eq!(decide(&row, NOW, WAIT), Verdict::Remove(kind));
            let sooner = NOW - Duration::seconds(1);
            assert_eq!(decide(&row, sooner, WAIT), Verdict::Wait(kind));
        }
        for state in [
            RowState::Rejected { since: ago(24) },
            RowState::Purged { since: ago(24) },
        ] {
            assert_eq!(decide(&row(state), NOW, None), Verdict::Keep(Kept::Receipt));
            assert_eq!(decide(&row(state), NOW, WAIT), Verdict::Forget);
        }
        assert_eq!(decide(&row(RowState::Purging), NOW, None), Verdict::Resume);
    }

    #[test]
    fn a_wait_never_undercuts_a_write_still_on_its_way() {
        let row = |minutes| {
            row(RowState::Pending {
                lease_until: NOW - Duration::minutes(minutes),
            })
        };
        let none = Some(Duration::ZERO);
        assert_eq!(
            decide(&row(-1), NOW, none),
            Verdict::Keep(Kept::InFlight),
            "a live reservation"
        );
        assert_eq!(
            decide(&row(59), NOW, none),
            Verdict::Wait(Temporary::Unfinished)
        );
        assert_eq!(
            decide(&row(60), NOW, none),
            Verdict::Remove(Temporary::Unfinished)
        );
    }

    #[test]
    fn an_image_in_use_or_of_an_ended_work_is_never_removed() {
        let ready = row(RowState::Ready { since: ago(9_999) });
        for (used, work_ended, kept) in [
            (ImageUse::Linked, false, Kept::Linked),
            (ImageUse::Named, false, Kept::Named),
            (ImageUse::None, true, Kept::EndedWork),
            (ImageUse::Named, true, Kept::EndedWork),
        ] {
            let row = ImageRecord {
                used,
                work_ended,
                ..ready
            };
            assert_eq!(decide(&row, NOW, WAIT), Verdict::Keep(kept));
        }
        // An unfinished upload never became part of the ended work.
        let row = ImageRecord {
            work_ended: true,
            ..row(RowState::Failed { since: ago(24) })
        };
        assert_eq!(
            decide(&row, NOW, WAIT),
            Verdict::Remove(Temporary::Unfinished)
        );
    }

    #[test]
    fn an_unused_image_waits_from_the_last_save_that_could_have_unlinked_it() {
        let row = |draft_saved| ImageRecord {
            draft_saved,
            ..row(RowState::Ready { since: ago(500) })
        };
        assert_eq!(
            decide(&row(Some(ago(23))), NOW, WAIT),
            Verdict::Wait(Temporary::Unused)
        );
        for saved in [Some(ago(24)), None] {
            assert_eq!(
                decide(&row(saved), NOW, WAIT),
                Verdict::Remove(Temporary::Unused)
            );
        }
    }

    #[test]
    fn an_erased_account_leaves_nothing_even_without_an_applied_wait() {
        let erased = |state, used| ImageRecord {
            used,
            work_ended: true,
            account_erased: true,
            ..row(state)
        };
        for state in [
            RowState::Ready { since: ago(1) },
            RowState::Failed { since: ago(1) },
            RowState::Pending {
                lease_until: ago(1),
            },
        ] {
            assert_eq!(
                decide(&erased(state, ImageUse::None), NOW, None),
                Verdict::Remove(Temporary::Erased)
            );
        }
        assert_eq!(
            decide(
                &erased(RowState::Purged { since: ago(1) }, ImageUse::None),
                NOW,
                None
            ),
            Verdict::Forget
        );
        // A link that survived the erasure contradicts it: keep the image and look first.
        assert_eq!(
            decide(
                &erased(RowState::Ready { since: ago(9) }, ImageUse::Linked),
                NOW,
                WAIT
            ),
            Verdict::Keep(Kept::Linked)
        );
    }
}
