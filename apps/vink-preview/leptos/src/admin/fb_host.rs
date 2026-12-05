//! Feedback group behaviour on [`AdminHost`]: inbox reads with tickets, opening a report, Back
//! to the same filters/pages/scroll/focus, the detail read, and the resolve write behind the
//! single in-flight gate. Pages read the projections and submit intents; nothing here talks to
//! a network.

use leptos::prelude::*;
use vink_ui::Tone;

use super::backend::{Failure, Id, Op, Reply};
use super::fb_model::{
    FbDetailTicket, FbDisposition, FbItem, FbKindFilter, FbOp, FbReadOutcome, FbReadTicket,
    FbReply, FbReport, FbStatusFilter, FbWriteTicket, short_id,
};
use super::history::Route;
use super::host::{
    AdminHost, CardNotice, FocusTarget, browser_back, failure_message, push_browser_history,
    restore_scroll_and_focus_id, schedule_focus, scroll_to_top,
};
use crate::components::log;

/// What the dialog that submitted a resolve should do with its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FbOutcome {
    /// Written: close the dialog; the page shows the result.
    Resolved,
    /// Refused for something the Admin can fix in the dialog: keep it open and say why.
    Inline(String),
    /// The page is the right place to explain (409, unknown result, lost session): close.
    Closed,
}

#[derive(Clone)]
pub struct FbResolve {
    pub report_id: Id,
    pub expected_version: i64,
    pub disposition: FbDisposition,
    pub reason: String,
    pub related_decision_version: Option<i64>,
    pub on_settled: Callback<FbOutcome>,
}

/// Feedback-specific wording. Everything else falls through to the shared messages.
pub fn fb_failure_message(failure: &Failure) -> String {
    match failure {
        Failure::Conflict("report_version_stale") => {
            "Phản hồi này vừa được người khác xử lý (409 `report_version_stale`). Các nút quyết định tạm khóa; bấm “Đọc lại” để thấy trạng thái mới."
                .into()
        }
        Failure::Conflict("report_closed") => {
            "Phản hồi này đã đóng (`report_closed`). Bấm “Đọc lại” để xem kết quả và lịch sử."
                .into()
        }
        Failure::Conflict("report_decision_mismatch") => {
            "Phiên bản quyết định này chưa được ghi trên đối tượng bị báo cáo (409 `report_decision_mismatch`). Kiểm tra lại ở Kiểm duyệt & AI rồi nhập đúng phiên bản."
                .into()
        }
        Failure::Validation("reason") => {
            "Lý do không hợp lệ: cần một dòng, tối đa 240 ký tự.".into()
        }
        Failure::Validation("disposition") => {
            "Cách xử lý này không hợp lệ cho loại phản hồi (422 `disposition`): phản hồi tài khoản không kèm phiên bản quyết định, báo cáo chuyển lên Admin cần phiên bản đã ghi."
                .into()
        }
        other => failure_message(other),
    }
}

fn stale_conflict(failure: &Failure) -> bool {
    matches!(
        failure,
        Failure::Conflict("report_version_stale" | "report_closed")
    )
}

impl AdminHost {
    // ---- Inbox reads ----

    pub fn ensure_feedback_loaded(self) {
        if !self.fb_queue.with_untracked(|q| q.loaded() || q.reading()) {
            self.load_feedback();
        }
    }

    pub fn load_feedback(self) {
        let (kind, status) = self.fb_queue.with_untracked(|q| (q.kind, q.status));
        self.query_feedback(kind, status);
    }

    pub fn query_feedback(self, kind: FbKindFilter, status: FbStatusFilter) {
        let mut ticket = None;
        self.fb_queue
            .update(|q| ticket = Some(q.begin_query(kind, status)));
        if let Some(ticket) = ticket {
            self.dispatch_fb_queue_read(ticket);
        }
    }

    pub fn set_fb_kind(self, kind: FbKindFilter) {
        let status = self.fb_queue.with_untracked(|q| q.status);
        self.fb_queue.update(|q| q.scroll_top = 0);
        self.query_feedback(kind, status);
    }

    pub fn set_fb_status(self, status: FbStatusFilter) {
        let kind = self.fb_queue.with_untracked(|q| q.kind);
        self.fb_queue.update(|q| q.scroll_top = 0);
        self.query_feedback(kind, status);
    }

    pub fn more_feedback(self) {
        let mut ticket = None;
        self.fb_queue.update(|q| ticket = q.begin_more());
        if let Some(ticket) = ticket {
            self.dispatch_fb_queue_read(ticket);
        }
    }

    pub fn retry_feedback(self) {
        let mut ticket = None;
        self.fb_queue.update(|q| ticket = q.retry());
        if let Some(ticket) = ticket {
            self.dispatch_fb_queue_read(ticket);
        }
    }

    fn dispatch_fb_queue_read(self, ticket: FbReadTicket) {
        let label = match &ticket.cursor {
            None => format!(
                "đọc hộp phản hồi ({} · {})",
                ticket.kind.label(),
                ticket.status.label()
            ),
            Some(_) => format!(
                "tải thêm hộp phản hồi ({} · {})",
                ticket.kind.label(),
                ticket.status.label()
            ),
        };
        let request = Op::Fb(FbOp::Queue {
            kind: ticket.kind,
            status: ticket.status,
            cursor: ticket.cursor.clone(),
        });
        self.send(label, request, move |reply| {
            if let Err(ref err) = reply
                && self.handle_gate_failure(err)
            {
                return;
            }
            let page = match reply {
                Ok(Reply::Fb(boxed)) => match *boxed {
                    FbReply::Page(page) => Ok(page),
                    FbReply::Detail(_) => Err(Failure::Network),
                },
                Ok(_) => Err(Failure::Network),
                Err(err) => Err(err),
            };
            let mut outcome = FbReadOutcome::Stale;
            self.fb_queue
                .update(|q| outcome = q.complete(&ticket, page));
            if outcome == FbReadOutcome::Stale {
                log("admin · bỏ qua trang hộp phản hồi đến muộn (bộ lọc đã đổi)");
            }
        });
    }

    // ---- Open, Back and the detail read ----

    fn push_feedback_route(self, route: Route, focus: &'static str, message: String) {
        self.leave_last_seat_if_needed(&route);
        self.fb_notice.set(None);
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(route) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        log(message);
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element(focus));
    }

    /// Open one report from the inbox. The row that held focus and the scroll offset are kept
    /// for Back.
    pub fn open_feedback(self, report_id: &str) {
        self.record_list_scroll();
        self.fb_queue
            .update(|q| q.focus = Some(report_id.to_owned()));
        self.push_feedback_route(
            Route::FeedbackDetail(report_id.to_owned()),
            "feedback-detail-heading",
            format!("admin · mở phản hồi {}", short_id(report_id)),
        );
        self.reload_feedback(report_id);
    }

    /// Back to the inbox: real browser Back when the previous entry is the inbox, so the
    /// browser history stays aligned; otherwise push it. Filters, pages, scroll and focus are
    /// restored from the owned read model without reading again.
    pub fn back_to_feedback(self) {
        let prev_is_inbox = self.history.with_untracked(|h| {
            h.previous().is_some_and(|idx| {
                let mut probe = h.clone();
                matches!(probe.go(idx), Some(Route::Feedback))
            })
        });
        if prev_is_inbox && browser_back() {
            return;
        }
        self.leave_last_seat_if_needed(&Route::Feedback);
        self.fb_notice.set(None);
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(Route::Feedback) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        self.ensure_feedback_loaded();
        self.restore_feedback_context();
    }

    pub(super) fn restore_feedback_context(self) {
        let (scroll_top, focus) = self
            .fb_queue
            .with_untracked(|q| (q.scroll_top, q.focus.clone()));
        restore_scroll_and_focus_id(
            "adm-main",
            scroll_top,
            focus.map(|id| format!("fb-item-{id}")),
            "feedback-heading",
        );
    }

    /// Read (or re-read) one report. A re-read after a `409` is what unlocks the decisions.
    pub fn reload_feedback(self, report_id: &str) {
        let mut ticket = None;
        self.fb_detail.update(|d| ticket = Some(d.begin(report_id)));
        let Some(ticket) = ticket else { return };
        self.dispatch_fb_detail_read(ticket);
    }

    fn dispatch_fb_detail_read(self, ticket: FbDetailTicket) {
        let id = ticket.report_id.clone();
        self.send(
            format!("đọc lại phản hồi {}", short_id(&id)),
            Op::Fb(FbOp::Detail {
                report_id: id.clone(),
            }),
            move |reply| {
                if let Err(ref err) = reply
                    && self.handle_gate_failure(err)
                {
                    return;
                }
                let result = match reply {
                    Ok(Reply::Fb(boxed)) => match *boxed {
                        FbReply::Detail(report) => Ok(*report),
                        FbReply::Page(_) => Err(Failure::Network),
                    },
                    Ok(_) => Err(Failure::Network),
                    Err(err) => Err(err),
                };
                let fresh = result.as_ref().ok().cloned();
                let mut outcome = FbReadOutcome::Stale;
                self.fb_detail
                    .update(|d| outcome = d.complete(&ticket, result));
                match (outcome, fresh) {
                    (FbReadOutcome::Applied, Some(report)) => {
                        self.fb_queue
                            .update(|q| q.patch(FbItem::from_report(&report)));
                    }
                    (FbReadOutcome::Stale, _) => {
                        log(format!(
                            "admin · bỏ qua lần đọc phản hồi {} đến muộn",
                            short_id(&id)
                        ));
                    }
                    _ => {}
                }
            },
        );
    }

    /// A write returned the report as it now is: show it and update its inbox row in place.
    pub fn apply_fb_report(self, report: FbReport) {
        self.fb_queue
            .update(|q| q.patch(FbItem::from_report(&report)));
        self.fb_detail.update(|d| d.replace(report));
    }

    // ---- Writes ----

    pub fn begin_fb_write(self, subject: &str) -> Option<FbWriteTicket> {
        let mut ticket = None;
        self.fb_in_flight.update(|g| ticket = g.begin(subject));
        ticket
    }

    pub fn finish_fb_write(self, ticket: &FbWriteTicket) {
        self.fb_in_flight.update(|g| {
            g.finish(ticket);
        });
    }

    /// Resolve one report. A second call while one is open starts nothing. A write whose reply
    /// was lost is reconciled by reading, never replayed.
    pub fn resolve_feedback(self, cmd: FbResolve) {
        let Some(ticket) = self.begin_fb_write(&cmd.report_id) else {
            return;
        };
        self.fb_notice.set(None);
        let verb = match cmd.disposition {
            FbDisposition::Actioned => "ghi đã xử lý",
            FbDisposition::Dismissed => "bỏ qua",
        };
        let label = format!("{verb} phản hồi {}", short_id(&cmd.report_id));
        let request = Op::Fb(FbOp::Resolve {
            report_id: cmd.report_id.clone(),
            expected_version: cmd.expected_version,
            disposition: cmd.disposition,
            reason: cmd.reason.clone(),
            related_decision_version: cmd.related_decision_version,
        });
        let settled = cmd.on_settled;
        let disposition = cmd.disposition;
        self.send(label, request, move |reply| {
            self.finish_fb_write(&ticket);
            match reply {
                Ok(Reply::Fb(boxed)) => {
                    if let FbReply::Detail(report) = *boxed {
                        self.apply_fb_report(*report);
                    }
                    self.fb_notice.set(Some(CardNotice {
                        tone: Tone::Success,
                        message: match disposition {
                            FbDisposition::Actioned => {
                                "Đã ghi nhận cách xử lý. Danh sách và chi tiết cùng hiển thị kết quả mới."
                            }
                            FbDisposition::Dismissed => {
                                "Đã bỏ qua phản hồi. Danh sách và chi tiết cùng hiển thị kết quả mới."
                            }
                        }
                        .into(),
                        reconcile: false,
                    }));
                    settled.run(FbOutcome::Resolved);
                }
                Ok(_) => settled.run(FbOutcome::Closed),
                Err(Failure::Uncertain) => {
                    self.fb_notice.set(Some(CardNotice {
                        tone: Tone::Warning,
                        message: failure_message(&Failure::Uncertain),
                        reconcile: true,
                    }));
                    settled.run(FbOutcome::Closed);
                }
                Err(err) => {
                    if self.handle_gate_failure(&err) {
                        settled.run(FbOutcome::Closed);
                        return;
                    }
                    match err {
                        Failure::Conflict("report_decision_mismatch")
                        | Failure::Validation(_) => {
                            settled.run(FbOutcome::Inline(fb_failure_message(&err)));
                        }
                        _ => {
                            if stale_conflict(&err) {
                                self.fb_detail.update(|d| d.mark_stale());
                            }
                            let gone =
                                matches!(err, Failure::Conflict(_) | Failure::NotFound);
                            self.fb_notice.set(Some(CardNotice {
                                tone: if gone { Tone::Warning } else { Tone::Error },
                                message: fb_failure_message(&err),
                                reconcile: gone,
                            }));
                            settled.run(FbOutcome::Closed);
                        }
                    }
                }
            }
        });
    }

    /// Preview-only: another Admin resolves the open report right now. The visible detail is
    /// left as it was, so the next decision meets the real `409`.
    pub fn simulate_other_admin(self, report_id: &str) {
        let Some(ticket) = self.begin_fb_write(report_id) else {
            return;
        };
        self.fb_notice.set(None);
        let id = report_id.to_owned();
        self.send(
            format!("mẫu · Admin khác xử lý phản hồi {}", short_id(report_id)),
            Op::Fb(FbOp::SimOtherAdminResolved {
                report_id: id.clone(),
            }),
            move |reply| {
                self.finish_fb_write(&ticket);
                match reply {
                    Ok(_) => self.fb_notice.set(Some(CardNotice {
                        tone: Tone::Info,
                        message: format!(
                            "[Mẫu] Một Admin khác vừa xử lý phản hồi {} ở hậu trường. Thử gửi quyết định để thấy chặn 409, hoặc bấm “Đọc lại” để đồng bộ.",
                            short_id(&id)
                        ),
                        reconcile: true,
                    })),
                    Err(err) => {
                        if !self.handle_gate_failure(&err) {
                            self.fb_notice.set(Some(CardNotice {
                                tone: Tone::Warning,
                                message: fb_failure_message(&err),
                                reconcile: true,
                            }));
                        }
                    }
                }
            },
        );
    }
}
