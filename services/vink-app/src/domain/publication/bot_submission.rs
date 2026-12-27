//! Q4. One new work per Vietnam day and two simultaneous pending works per bot.
use time::{Duration, OffsetDateTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotSubmissionLimit {
    Daily {
        retry_at: OffsetDateTime,
        retry_after_seconds: u32,
    },
    Pending {
        retry_at: OffsetDateTime,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BotSubmissionQuota {
    pub observed_at: OffsetDateTime,
    pub resets_at: OffsetDateTime,
    pub used_today: bool,
    pub pending: i64,
    pub previously_submitted: bool,
    pub replacing_pending: bool,
}

impl BotSubmissionQuota {
    pub(crate) const MAX_PENDING: u32 = 2;

    pub fn admit(self, needs_review: bool) -> Result<(), BotSubmissionLimit> {
        if needs_review && !self.replacing_pending && self.pending >= i64::from(Self::MAX_PENDING) {
            // A poll hint, not a promise. Only a decision or withdrawal frees a slot.
            return Err(BotSubmissionLimit::Pending {
                retry_at: self.observed_at + Duration::minutes(1),
            });
        }
        if !self.previously_submitted && self.used_today {
            let remaining = self.resets_at - self.observed_at;
            return Err(BotSubmissionLimit::Daily {
                retry_at: self.resets_at,
                retry_after_seconds: (remaining.whole_seconds()
                    + i64::from(remaining.subsec_nanoseconds() > 0))
                .max(1) as u32,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publication_limits_only_count_new_work_and_new_slots() {
        let now = OffsetDateTime::UNIX_EPOCH;
        let full = BotSubmissionQuota {
            observed_at: now,
            resets_at: now + Duration::milliseconds(1001),
            used_today: true,
            pending: 2,
            previously_submitted: true,
            replacing_pending: false,
        };
        assert!(matches!(
            full.admit(true),
            Err(BotSubmissionLimit::Pending { .. })
        ));
        assert_eq!(full.admit(false), Ok(()));
        assert_eq!(
            BotSubmissionQuota {
                replacing_pending: true,
                ..full
            }
            .admit(true),
            Ok(())
        );
        let one_slot = BotSubmissionQuota { pending: 1, ..full };
        assert_eq!(one_slot.admit(true), Ok(()));
        assert_eq!(
            BotSubmissionQuota {
                previously_submitted: false,
                ..one_slot
            }
            .admit(true),
            Err(BotSubmissionLimit::Daily {
                retry_at: full.resets_at,
                retry_after_seconds: 2
            })
        );
    }
}
