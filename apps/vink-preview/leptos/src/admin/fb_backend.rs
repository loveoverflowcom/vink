//! Pure synchronous fixture "App" for the Admin "Phản hồi" draft (#835).
//!
//! Mirrors the real Staff rules in `services/vink-app/src/{domain,persistence,http}/reports.rs`:
//! two lanes behind one Admin seat (feedback `open`, escalated content reports `escalated`),
//! `Disposition::validate` (feedback: `actioned` without a decision version; escalated:
//! `actioned` with a recorded one; `dismissed` for both), the `expected_version` compare-and-set
//! (`report_version_stale`), `report_closed` and `report_decision_mismatch`. It never reaches
//! the network.

use super::backend::{Failure, Plan};
use super::fb_fixture::{self, FbRecord, OTHER_ADMIN_NAME};
use super::fb_model::{
    FbDisposition, FbHistoryEntry, FbItem, FbKindFilter, FbOp, FbPage, FbReply, FbStatus,
    FbStatusFilter, reason_error,
};
use super::fixture::{PAGE_SIZE, VIEWER_ID, VIEWER_NAME, rfc3339};
use super::mod_fixture::OTHER_ADMIN_ID;

pub struct FbBackend {
    records: Vec<FbRecord>,
}

impl FbBackend {
    pub fn new(empty: bool) -> Self {
        Self {
            records: if empty {
                Vec::new()
            } else {
                fb_fixture::records()
            },
        }
    }

    fn find(&self, report_id: &str) -> Result<&FbRecord, Failure> {
        self.records
            .iter()
            .find(|r| r.report.report_id == report_id)
            .ok_or(Failure::NotFound)
    }

    /// The conflicting change another Admin makes first (fixture plan `Concurrent`, or the
    /// "người khác vừa xử lý" control): the report is closed with a new version.
    pub fn compete(&mut self, request: &FbOp, now: i64) {
        let report_id = match request {
            FbOp::Resolve { report_id, .. } | FbOp::SimOtherAdminResolved { report_id } => {
                report_id
            }
            FbOp::Queue { .. } | FbOp::Detail { .. } => return,
        };
        let ts = rfc3339(now);
        let Some(record) = self
            .records
            .iter_mut()
            .find(|r| r.report.report_id == *report_id)
        else {
            return;
        };
        if !record.report.status.is_pending() {
            return;
        }
        record.report.version += 1;
        record.report.status = FbStatus::Dismissed;
        record.report.history.push(FbHistoryEntry {
            version: record.report.version,
            disposition: FbStatus::Dismissed,
            actor_id: OTHER_ADMIN_ID.into(),
            actor_label: OTHER_ADMIN_NAME.into(),
            moderator_grant_id: None,
            reason: Some("Một Admin khác vừa xử lý phản hồi này trước bạn.".into()),
            related_decision_version: None,
            created_at: ts,
        });
    }

    pub fn apply(&mut self, request: &FbOp, now: i64, _plan: Plan) -> Result<FbReply, Failure> {
        match request {
            FbOp::Queue {
                kind,
                status,
                cursor,
            } => self.queue(*kind, *status, cursor.as_deref()),
            FbOp::Detail { report_id } => self
                .find(report_id)
                .map(|r| FbReply::Detail(Box::new(r.report.clone()))),
            FbOp::SimOtherAdminResolved { report_id } => {
                self.find(report_id)?;
                self.compete(request, now);
                self.find(report_id)
                    .map(|r| FbReply::Detail(Box::new(r.report.clone())))
            }
            FbOp::Resolve {
                report_id,
                expected_version,
                disposition,
                reason,
                related_decision_version,
            } => self.resolve(
                report_id,
                *expected_version,
                *disposition,
                reason,
                *related_decision_version,
                now,
            ),
        }
    }

    fn queue(
        &self,
        kind: FbKindFilter,
        status: FbStatusFilter,
        cursor: Option<&str>,
    ) -> Result<FbReply, Failure> {
        let prefix = format!("{}.{}.", kind.key(), status.key());
        let offset = match cursor {
            None => 0usize,
            Some(raw) => raw
                .strip_prefix(&prefix)
                .and_then(|rest| rest.parse::<usize>().ok())
                .ok_or(Failure::Validation("cursor"))?,
        };
        let all: Vec<FbItem> = self
            .records
            .iter()
            .filter(|r| kind.matches(r.report.kind) && status.matches(r.report.status))
            .map(|r| FbItem::from_report(&r.report))
            .collect();
        let total = all.len();
        let items: Vec<FbItem> = all.into_iter().skip(offset).take(PAGE_SIZE).collect();
        let next = offset + items.len();
        Ok(FbReply::Page(FbPage {
            items,
            next_cursor: (next < total).then(|| format!("{prefix}{next}")),
        }))
    }

    fn resolve(
        &mut self,
        report_id: &str,
        expected_version: i64,
        disposition: FbDisposition,
        reason: &str,
        related: Option<i64>,
        now: i64,
    ) -> Result<FbReply, Failure> {
        if reason_error(reason).is_some() {
            return Err(Failure::Validation("reason"));
        }
        let record = self.find(report_id)?;
        if record.report.version != expected_version {
            return Err(Failure::Conflict("report_version_stale"));
        }
        if !record.report.status.is_pending() {
            return Err(Failure::Conflict("report_closed"));
        }
        // `Disposition::validate`: the decision version belongs to escalated content reports.
        let related = match (disposition, record.report.kind.is_feedback(), related) {
            (FbDisposition::Dismissed, _, _) => None,
            (FbDisposition::Actioned, true, None) => None,
            (FbDisposition::Actioned, false, Some(version)) if version > 0 => Some(version),
            _ => return Err(Failure::Validation("disposition")),
        };
        if let Some(version) = related
            && !record.recorded_decisions.contains(&version)
        {
            return Err(Failure::Conflict("report_decision_mismatch"));
        }
        let ts = rfc3339(now);
        let record = self
            .records
            .iter_mut()
            .find(|r| r.report.report_id == report_id)
            .ok_or(Failure::NotFound)?;
        record.report.version += 1;
        record.report.status = disposition.status();
        record.report.history.push(FbHistoryEntry {
            version: record.report.version,
            disposition: disposition.status(),
            actor_id: VIEWER_ID.into(),
            actor_label: VIEWER_NAME.into(),
            moderator_grant_id: None,
            reason: Some(reason.trim().to_owned()),
            related_decision_version: related,
            created_at: ts,
        });
        Ok(FbReply::Detail(Box::new(record.report.clone())))
    }

    #[cfg(test)]
    pub fn report(&self, report_id: &str) -> Option<&super::fb_model::FbReport> {
        self.find(report_id).ok().map(|r| &r.report)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.records.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::fb_fixture::{ESCALATED_COMMENT_ID, ESCALATED_WORK_ID, FEEDBACK_PRIVACY_ID};
    use crate::admin::fixture::NOW;

    fn resolve(
        b: &mut FbBackend,
        id: &str,
        version: i64,
        d: FbDisposition,
        related: Option<i64>,
    ) -> Result<FbReply, Failure> {
        b.apply(
            &FbOp::Resolve {
                report_id: id.into(),
                expected_version: version,
                disposition: d,
                reason: "Đã xử lý".into(),
                related_decision_version: related,
            },
            NOW,
            Plan::Normal,
        )
    }

    fn page(b: &mut FbBackend, k: FbKindFilter, s: FbStatusFilter, c: Option<&str>) -> FbPage {
        match b
            .apply(
                &FbOp::Queue {
                    kind: k,
                    status: s,
                    cursor: c.map(Into::into),
                },
                NOW,
                Plan::Normal,
            )
            .expect("queue")
        {
            FbReply::Page(p) => p,
            FbReply::Detail(_) => panic!("page expected"),
        }
    }

    #[test]
    fn the_inbox_shows_both_lanes_and_filters_each_kind() {
        let mut b = FbBackend::new(false);
        let all = page(&mut b, FbKindFilter::All, FbStatusFilter::All, None);
        assert_eq!(all.items.len(), PAGE_SIZE);
        let cursor = all.next_cursor.expect("two pages");
        let rest = page(
            &mut b,
            FbKindFilter::All,
            FbStatusFilter::All,
            Some(&cursor),
        );
        assert_eq!(all.items.len() + rest.items.len(), b.len());
        assert!(rest.next_cursor.is_none());
        for (kind, count) in [
            (FbKindFilter::Feedback, 5),
            (FbKindFilter::Work, 2),
            (FbKindFilter::Comment, 2),
        ] {
            let p = page(&mut b, kind, FbStatusFilter::All, None);
            assert_eq!(p.items.len(), count, "{}", kind.key());
            assert!(p.items.iter().all(|i| kind.matches(i.kind)));
        }
        let pending = page(&mut b, FbKindFilter::All, FbStatusFilter::Pending, None);
        assert!(pending.items.iter().all(|i| i.status.is_pending()));
    }

    #[test]
    fn a_cursor_from_another_filter_is_refused() {
        let mut b = FbBackend::new(false);
        let all = page(&mut b, FbKindFilter::All, FbStatusFilter::All, None);
        let cursor = all.next_cursor.expect("cursor");
        let reply = b.apply(
            &FbOp::Queue {
                kind: FbKindFilter::Work,
                status: FbStatusFilter::All,
                cursor: Some(cursor),
            },
            NOW,
            Plan::Normal,
        );
        assert_eq!(reply, Err(Failure::Validation("cursor")));
    }

    #[test]
    fn feedback_is_actioned_without_a_decision_version_and_escalated_needs_a_recorded_one() {
        let mut b = FbBackend::new(false);
        assert_eq!(
            resolve(
                &mut b,
                FEEDBACK_PRIVACY_ID,
                1,
                FbDisposition::Actioned,
                Some(3)
            ),
            Err(Failure::Validation("disposition"))
        );
        assert_eq!(
            resolve(&mut b, ESCALATED_WORK_ID, 2, FbDisposition::Actioned, None),
            Err(Failure::Validation("disposition"))
        );
        assert_eq!(
            resolve(
                &mut b,
                ESCALATED_WORK_ID,
                2,
                FbDisposition::Actioned,
                Some(9)
            ),
            Err(Failure::Conflict("report_decision_mismatch"))
        );
        assert!(
            b.report(ESCALATED_WORK_ID)
                .is_some_and(|r| r.status == FbStatus::Escalated && r.version == 2),
            "a refused write changes nothing"
        );
        let done = resolve(
            &mut b,
            ESCALATED_WORK_ID,
            2,
            FbDisposition::Actioned,
            Some(3),
        )
        .expect("recorded decision");
        let FbReply::Detail(report) = done else {
            panic!("detail expected")
        };
        assert_eq!((report.status, report.version), (FbStatus::Actioned, 3));
        assert_eq!(
            report.resolution().and_then(|h| h.related_decision_version),
            Some(3)
        );
        assert!(
            report.escalation().is_some(),
            "the escalation reason is kept"
        );
    }

    #[test]
    fn dismissing_needs_no_decision_version_and_a_reason() {
        let mut b = FbBackend::new(false);
        assert_eq!(
            b.apply(
                &FbOp::Resolve {
                    report_id: ESCALATED_COMMENT_ID.into(),
                    expected_version: 2,
                    disposition: FbDisposition::Dismissed,
                    reason: "   ".into(),
                    related_decision_version: None,
                },
                NOW,
                Plan::Normal,
            ),
            Err(Failure::Validation("reason"))
        );
        assert!(
            resolve(
                &mut b,
                ESCALATED_COMMENT_ID,
                2,
                FbDisposition::Dismissed,
                None
            )
            .is_ok()
        );
    }

    #[test]
    fn a_stale_version_or_a_closed_report_is_a_conflict_and_nothing_is_written_twice() {
        let mut b = FbBackend::new(false);
        resolve(
            &mut b,
            FEEDBACK_PRIVACY_ID,
            1,
            FbDisposition::Actioned,
            None,
        )
        .expect("first");
        assert_eq!(
            resolve(
                &mut b,
                FEEDBACK_PRIVACY_ID,
                1,
                FbDisposition::Dismissed,
                None
            ),
            Err(Failure::Conflict("report_version_stale"))
        );
        assert_eq!(
            resolve(
                &mut b,
                FEEDBACK_PRIVACY_ID,
                2,
                FbDisposition::Dismissed,
                None
            ),
            Err(Failure::Conflict("report_closed"))
        );
        let report = b.report(FEEDBACK_PRIVACY_ID).expect("report");
        assert_eq!(report.history.len(), 1, "one outcome recorded");
    }

    #[test]
    fn another_admin_resolving_first_turns_our_write_into_a_409() {
        let mut b = FbBackend::new(false);
        let request = FbOp::Resolve {
            report_id: FEEDBACK_PRIVACY_ID.into(),
            expected_version: 1,
            disposition: FbDisposition::Actioned,
            reason: "Đã xử lý".into(),
            related_decision_version: None,
        };
        b.compete(&request, NOW);
        assert_eq!(
            b.apply(&request, NOW, Plan::Concurrent),
            Err(Failure::Conflict("report_version_stale"))
        );
        let report = b.report(FEEDBACK_PRIVACY_ID).expect("report");
        assert!(!report.status.is_pending());
        assert_eq!(
            report.resolution().map(|h| h.actor_label.as_str()),
            Some(OTHER_ADMIN_NAME)
        );
    }

    #[test]
    fn an_unknown_report_is_not_found_and_an_empty_backend_has_an_empty_inbox() {
        let mut b = FbBackend::new(false);
        assert_eq!(
            b.apply(
                &FbOp::Detail {
                    report_id: "nope".into()
                },
                NOW,
                Plan::Normal
            ),
            Err(Failure::NotFound)
        );
        let mut empty = FbBackend::new(true);
        let p = page(&mut empty, FbKindFilter::All, FbStatusFilter::All, None);
        assert!(p.items.is_empty() && p.next_cursor.is_none());
    }

    #[test]
    fn the_list_never_carries_the_reporters_words() {
        let b = FbBackend::new(false);
        let report = b.report(FEEDBACK_PRIVACY_ID).expect("report");
        assert!(report.details.is_some());
        let item = FbItem::from_report(report);
        let shown = format!("{item:?}");
        assert!(!shown.contains("quyền riêng tư") && !shown.contains(&report.reporter_id));
    }
}
