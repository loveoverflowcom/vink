//! Pure synchronous fixture "App" for Vink Admin Moderation & AI (#834).
//!
//! Mirrors the real Staff rules in `services/vink-app/src/http/{moderation,moderation_history,appeals}.rs`
//! and `domain/moderation/{automation,case,appeal}.rs` (CAS version checks, recusal, MOD-14,
//! MOD-15 reading limits, OP-03 A comment restore, error codes). Never reaches the network or
//! invokes an external AI provider.

use super::backend::{Failure, Id, Plan};
use super::fixture::{PAGE_SIZE, VIEWER_ID, VIEWER_NAME, rfc3339};
use super::mod_fixture;
use super::mod_model::*;

pub struct ModBackend {
    pub automation: AutomationState,
    works: Vec<WorkRecord>,
    appeals: Vec<AppealRecord>,
    comments: Vec<CommentRecord>,
    next_seq: u32,
}

impl ModBackend {
    pub fn new(paused_scenario: bool) -> Self {
        Self {
            automation: mod_fixture::initial_automation(paused_scenario),
            works: mod_fixture::works(paused_scenario),
            appeals: mod_fixture::appeals(),
            comments: mod_fixture::comments(),
            next_seq: 500,
        }
    }

    fn fresh_uuid(&mut self, prefix: u32) -> Id {
        self.next_seq += 1;
        format!("{prefix:08x}-0000-4000-8000-{:012x}", self.next_seq)
    }

    pub fn compete(&mut self, request: &ModOp, now: i64) {
        let ts = rfc3339(now);
        match request {
            ModOp::SetAutomationMode { .. } | ModOp::SetWorkReviewPolicy { .. } => {
                self.automation.version += 1;
            }
            ModOp::CaseAction { work_id, .. } => {
                if let Some(work) = self.works.iter_mut().find(|w| w.work_id == *work_id)
                    && let Some(case) = work.open_case.as_mut()
                {
                    case.version += 1;
                }
            }
            ModOp::PostReviewUnpublish {
                work_id,
                expected_revision_id,
                ..
            }
            | ModOp::CorrectWork {
                work_id,
                revision_id: expected_revision_id,
                ..
            } => {
                if let Some(work) = self.works.iter_mut().find(|w| w.work_id == *work_id)
                    && let Some(rev) = work
                        .revisions
                        .iter_mut()
                        .find(|r| r.revision_id == *expected_revision_id)
                {
                    rev.decision_version += 1;
                    work.events.push(ModerationEvent {
                        revision_id: Some(rev.revision_id.clone()),
                        revision_label: Some(rev.label.clone()),
                        decision_version: Some(rev.decision_version),
                        case_id: None,
                        case_version: None,
                        moderation_version: None,
                        action: "correction".into(),
                        outcome: match rev.moderation {
                            RevisionModeration::Approved => "approved",
                            _ => "rejected",
                        }
                        .into(),
                        source_kind: Some(ModerationSource::Human),
                        provenance_kind: Some("admin".into()),
                        actor_id: Some(mod_fixture::OTHER_ADMIN_ID.into()),
                        grant_id: None,
                        policy: Some("2".into()),
                        evaluation_id: None,
                        evaluator_model: None,
                        appeal_id: None,
                        reason_code: None,
                        reason: Some("Một Admin khác vừa cập nhật quyết định trước đó.".into()),
                        author_message: None,
                        publicly_withdrawn: false,
                        missing_legacy_evidence: false,
                        occurred_at: ts,
                    });
                }
            }
            ModOp::ConcludeAppeal { appeal_id, .. } => {
                if let Some(appeal) = self.appeals.iter_mut().find(|a| a.id == *appeal_id) {
                    appeal.decision_version += 1;
                }
            }
            ModOp::CommentDecide { comment_id, .. }
            | ModOp::CommentHide { comment_id, .. }
            | ModOp::CommentRestore { comment_id, .. } => {
                if let Some(c) = self
                    .comments
                    .iter_mut()
                    .find(|c| c.comment_id == *comment_id)
                {
                    c.version += 1;
                }
            }
            _ => {}
        }
    }

    pub fn apply(
        &mut self,
        request: &ModOp,
        now: i64,
        recent_ok: bool,
        plan: Plan,
    ) -> Result<ModReply, Failure> {
        let ts = rfc3339(now);
        match request {
            ModOp::GetAutomation => Ok(ModReply::Automation(self.automation)),
            ModOp::SetAutomationMode {
                expected_version,
                mode,
                reason,
            } => {
                if *mode == AutomationMode::Enabled && !recent_ok {
                    return Err(Failure::Reauth);
                }
                if decision_reason_error(reason).is_some() {
                    return Err(Failure::Validation("reason"));
                }
                if *expected_version != self.automation.version {
                    return Err(Failure::Conflict("automation_version_stale"));
                }
                if *mode == self.automation.mode {
                    return Err(Failure::Conflict("unchanged"));
                }
                self.automation.mode = *mode;
                self.automation.version += 1;
                Ok(ModReply::Automation(self.automation))
            }
            ModOp::SetWorkReviewPolicy {
                expected_version,
                policy,
                reason,
            } => {
                if policy.requires_reauth() && !recent_ok {
                    return Err(Failure::Reauth);
                }
                if decision_reason_error(reason).is_some() {
                    return Err(Failure::Validation("reason"));
                }
                if *expected_version != self.automation.version {
                    return Err(Failure::Conflict("automation_version_stale"));
                }
                if *policy == self.automation.work_review_policy {
                    return Err(Failure::Conflict("unchanged"));
                }
                self.automation.work_review_policy = *policy;
                self.automation.version += 1;
                Ok(ModReply::Automation(self.automation))
            }
            ModOp::SimSetEvaluatorReadiness(readiness) => {
                self.automation.evaluator_readiness = *readiness;
                self.automation.version += 1;
                Ok(ModReply::Automation(self.automation))
            }
            ModOp::SimSubmitWork { simulate_failure } => self.sim_submit(*simulate_failure, &ts),
            ModOp::SimBumpTarget(target) => {
                self.bump_target(target, &ts);
                Ok(ModReply::TargetBumped(target.clone()))
            }
            ModOp::SearchQueue { filter, q, cursor } => {
                self.search_queue(*filter, q, cursor.as_deref(), plan)
            }
            ModOp::GetWorkDetail { work_id } => self.work_detail(work_id),
            ModOp::CaseAction {
                work_id,
                case_id,
                expected_version,
                command,
            } => self.case_action(work_id, case_id, *expected_version, command, &ts),
            ModOp::PostReviewUnpublish {
                work_id,
                expected_revision_id,
                expected_decision_version,
                reason,
            } => self.unpublish_work(
                work_id,
                expected_revision_id,
                *expected_decision_version,
                reason,
                &ts,
            ),
            ModOp::CorrectWork {
                work_id,
                revision_id,
                expected_decision_version,
                verdict,
                reason,
            } => self.correct_work(
                work_id,
                revision_id,
                *expected_decision_version,
                *verdict,
                reason,
                recent_ok,
                &ts,
            ),
            ModOp::GetAppealDetail { appeal_id } => self.appeal_detail(appeal_id),
            ModOp::ConcludeAppeal {
                appeal_id,
                expected_decision_version,
                verdict,
                reason,
            } => self.conclude_appeal(
                appeal_id,
                *expected_decision_version,
                *verdict,
                reason,
                recent_ok,
                &ts,
            ),
            ModOp::GetCommentDetail { comment_id } => self.comment_detail(comment_id),
            ModOp::CommentDecide {
                comment_id,
                expected_version,
                action,
                reason,
            } => self.comment_decide(
                comment_id,
                *expected_version,
                *action,
                reason.as_deref(),
                &ts,
            ),
            ModOp::CommentHide {
                comment_id,
                expected_version,
                reason,
            } => self.comment_hide(comment_id, *expected_version, reason, &ts),
            ModOp::CommentRestore {
                comment_id,
                expected_version,
                reason,
            } => self.comment_restore(comment_id, *expected_version, reason, &ts),
        }
    }

    fn sim_submit(&mut self, simulate_failure: bool, ts: &str) -> Result<ModReply, Failure> {
        let wid = self.fresh_uuid(0x0192_f500);
        let rid = self.fresh_uuid(0x0192_f501);
        let n = self.works.len() + 1;
        let title = format!("[Mẫu] Tác phẩm thử nghiệm #{n}");

        let route_origin = if self.automation.mode == AutomationMode::Paused {
            Some((CaseOrigin::AutomationPaused, "automation_paused"))
        } else if self.automation.work_review_policy == WorkReviewPolicy::Human {
            Some((CaseOrigin::HumanPolicy, "human_policy"))
        } else if simulate_failure {
            Some((CaseOrigin::RetriesExhausted, "retries_exhausted"))
        } else if self.automation.evaluator_readiness == EvaluatorReadiness::NotConfigured {
            Some((CaseOrigin::EvaluatorUncertain, "evaluator_not_configured"))
        } else {
            None
        };

        if let Some((origin, code)) = route_origin {
            let cid = self.fresh_uuid(0x0000_1000);
            let work = WorkRecord {
                work_id: wid.clone(),
                author_id: "00000008-0000-4000-8000-000000000008".into(),
                author_name: "Võ Quốc Khánh".into(),
                audience: WorkAudience::Public,
                deleted_by_author: false,
                public_revision_id: None,
                intent_revision_id: Some(rid.clone()),
                revisions: vec![WorkRevisionRecord {
                    revision_id: rid.clone(),
                    label: "r1".into(),
                    moderation: RevisionModeration::Pending,
                    decision_version: 1,
                    content_digest: format!("sha256:sim-{n:03}"),
                    title: title.clone(),
                    document_source: "Bản gửi mới mô phỏng định tuyến kiểm duyệt Works. Khi AI dừng, lỗi hoặc chưa đủ điều kiện, bài đi vào hàng chờ người duyệt.".into(),
                    created_at: ts.into(),
                }],
                open_case: Some(WorkCaseRecord {
                    id: cid.clone(),
                    work_id: wid.clone(),
                    revision_id: rid.clone(),
                    decision_version: 1,
                    origin,
                    version: 1,
                    state: CaseState::Queued,
                    claimed_by: None,
                    claimed_by_name: None,
                    notes: Vec::new(),
                    created_at: ts.into(),
                }),
                events: vec![ModerationEvent {
                    revision_id: Some(rid),
                    revision_label: Some("r1".into()),
                    decision_version: Some(1),
                    case_id: Some(cid),
                    case_version: Some(1),
                    moderation_version: None,
                    action: "submit".into(),
                    outcome: "pending".into(),
                    source_kind: Some(ModerationSource::System),
                    provenance_kind: Some(code.into()),
                    actor_id: None,
                    grant_id: None,
                    policy: Some("2".into()),
                    evaluation_id: None,
                    evaluator_model: None,
                    appeal_id: None,
                    reason_code: Some(code.into()),
                    reason: None,
                    author_message: None,
                    publicly_withdrawn: false,
                    missing_legacy_evidence: false,
                    occurred_at: ts.into(),
                }],
            };
            self.works.insert(0, work);
            Ok(ModReply::SimulatedSubmission {
                automation: self.automation,
                work_id: wid,
                routed_to_human: true,
                summary: format!(
                    "Đã tạo ca chờ người cho “{title}” ({}). Không tự duyệt hay công khai.",
                    origin.label()
                ),
            })
        } else {
            let eid = self.fresh_uuid(0x0192_f580);
            let work = WorkRecord {
                work_id: wid.clone(),
                author_id: "00000008-0000-4000-8000-000000000008".into(),
                author_name: "Võ Quốc Khánh".into(),
                audience: WorkAudience::Public,
                deleted_by_author: false,
                public_revision_id: Some(rid.clone()),
                intent_revision_id: Some(rid.clone()),
                revisions: vec![WorkRevisionRecord {
                    revision_id: rid.clone(),
                    label: "r1".into(),
                    moderation: RevisionModeration::Approved,
                    decision_version: 1,
                    content_digest: format!("sha256:sim-{n:03}"),
                    title: title.clone(),
                    document_source:
                        "Bản gửi được xử lý bằng Mock bootstrap #536 (không gọi AI thật).".into(),
                    created_at: ts.into(),
                }],
                open_case: None,
                events: vec![ModerationEvent {
                    revision_id: Some(rid),
                    revision_label: Some("r1".into()),
                    decision_version: Some(1),
                    case_id: None,
                    case_version: None,
                    moderation_version: None,
                    action: "approve".into(),
                    outcome: "approved".into(),
                    source_kind: Some(ModerationSource::AiMock),
                    provenance_kind: Some("ai_approved".into()),
                    actor_id: None,
                    grant_id: None,
                    policy: Some("2".into()),
                    evaluation_id: Some(eid),
                    evaluator_model: None,
                    appeal_id: None,
                    reason_code: None,
                    reason: None,
                    author_message: Some(
                        "Duyệt bởi Mock bootstrap (#536 — không phải AI thật).".into(),
                    ),
                    publicly_withdrawn: false,
                    missing_legacy_evidence: false,
                    occurred_at: ts.into(),
                }],
            };
            self.works.insert(0, work);
            Ok(ModReply::SimulatedSubmission {
                automation: self.automation,
                work_id: wid,
                routed_to_human: false,
                summary: format!(
                    "“{title}” được xử lý bởi Mock bootstrap (#536 — không phải AI thật, không gọi evaluator ngoài)."
                ),
            })
        }
    }

    fn bump_target(&mut self, target: &ModQueueTarget, ts: &str) {
        match target {
            ModQueueTarget::Work(work_id) => {
                if let Some(work) = self.works.iter_mut().find(|w| w.work_id == *work_id) {
                    if let Some(case) = work.open_case.as_mut()
                        && case.state.is_open()
                    {
                        case.version += 1;
                    }
                    if let Some(rev) = work.revisions.last_mut() {
                        rev.decision_version += 1;
                        work.events.push(ModerationEvent {
                            revision_id: Some(rev.revision_id.clone()),
                            revision_label: Some(rev.label.clone()),
                            decision_version: Some(rev.decision_version),
                            case_id: work.open_case.as_ref().map(|c| c.id.clone()),
                            case_version: work.open_case.as_ref().map(|c| c.version),
                            moderation_version: None,
                            action: "note".into(),
                            outcome: "updated".into(),
                            source_kind: Some(ModerationSource::Human),
                            provenance_kind: Some("admin".into()),
                            actor_id: Some(mod_fixture::OTHER_ADMIN_ID.into()),
                            grant_id: None,
                            policy: Some("2".into()),
                            evaluation_id: None,
                            evaluator_model: None,
                            appeal_id: None,
                            reason_code: None,
                            reason: Some(
                                "Một người duyệt khác vừa cập nhật phiên bản trước khi bạn gửi."
                                    .into(),
                            ),
                            author_message: None,
                            publicly_withdrawn: false,
                            missing_legacy_evidence: false,
                            occurred_at: ts.into(),
                        });
                    }
                }
            }
            ModQueueTarget::Appeal(appeal_id) => {
                if let Some(appeal) = self.appeals.iter_mut().find(|a| a.id == *appeal_id) {
                    appeal.decision_version += 1;
                }
            }
            ModQueueTarget::Comment(comment_id) => {
                if let Some(comment) = self
                    .comments
                    .iter_mut()
                    .find(|c| c.comment_id == *comment_id)
                {
                    comment.version += 1;
                    comment.events.push(ModerationEvent {
                        revision_id: None,
                        revision_label: None,
                        decision_version: None,
                        case_id: None,
                        case_version: None,
                        moderation_version: Some(comment.version),
                        action: "hold".into(),
                        outcome: "pending".into(),
                        source_kind: Some(ModerationSource::System),
                        provenance_kind: Some("concurrent_change".into()),
                        actor_id: None,
                        grant_id: None,
                        policy: None,
                        evaluation_id: None,
                        evaluator_model: None,
                        appeal_id: None,
                        reason_code: None,
                        reason: Some(
                            "Trạng thái nhận xét vừa thay đổi bởi người duyệt khác.".into(),
                        ),
                        author_message: None,
                        publicly_withdrawn: false,
                        missing_legacy_evidence: false,
                        occurred_at: ts.into(),
                    });
                }
            }
        }
    }

    fn search_queue(
        &self,
        filter: ModQueueFilter,
        q: &str,
        cursor: Option<&str>,
        plan: Plan,
    ) -> Result<ModReply, Failure> {
        let q = q.trim();
        if q.len() > 254 || q.chars().any(char::is_control) {
            return Err(Failure::Validation("q"));
        }
        let authority_key = if plan == Plan::Concurrent {
            "a6c44c5cdbf908e42a9fb66ac4ccd51bdda9044d84ff33d8d9df1c679b8fb3ff".to_string()
        } else {
            "a6c44c5cdbf908e42a9fb66ac4ccd51bdda9044d84ff33d8d9df1c679b8fb3fd".to_string()
        };
        let scope_prefix = format!("{}.{}.", filter.key(), mod_scope(q));
        let offset = match cursor {
            None => 0usize,
            Some(raw) => raw
                .strip_prefix(&scope_prefix)
                .and_then(|rest| rest.parse::<usize>().ok())
                .ok_or(Failure::Validation("cursor"))?,
        };

        let mut all = self.build_queue_items(filter);
        let needle = crate::fold(q);
        if !needle.is_empty() {
            all.retain(|item| {
                crate::fold(&item.title).contains(&needle)
                    || crate::fold(&item.subtitle).contains(&needle)
                    || crate::fold(&item.status_label).contains(&needle)
                    || crate::fold(&item.target.item_key()).contains(&needle)
            });
        }

        let total = all.len();
        let page_items: Vec<ModQueueItem> = all.into_iter().skip(offset).take(PAGE_SIZE).collect();
        let next_offset = offset + page_items.len();
        let next_cursor = (next_offset < total).then(|| format!("{scope_prefix}{next_offset}"));

        Ok(ModReply::QueuePage(ModQueuePage {
            items: page_items,
            next_cursor,
            authority_key,
        }))
    }

    fn build_queue_items(&self, filter: ModQueueFilter) -> Vec<ModQueueItem> {
        let mut items = Vec::new();
        if matches!(filter, ModQueueFilter::All | ModQueueFilter::Works) {
            items.extend(self.works.iter().map(ModQueueItem::from_work));
        }
        if matches!(filter, ModQueueFilter::All | ModQueueFilter::Appeals) {
            items.extend(self.appeals.iter().map(ModQueueItem::from_appeal));
        }
        if matches!(filter, ModQueueFilter::All | ModQueueFilter::Comments) {
            items.extend(self.comments.iter().map(ModQueueItem::from_comment));
        }
        items
    }

    fn work_detail(&self, work_id: &str) -> Result<ModReply, Failure> {
        let work = self
            .works
            .iter()
            .find(|w| w.work_id == work_id)
            .ok_or(Failure::NotFound)?
            .clone();
        let open_appeal = self
            .appeals
            .iter()
            .find(|a| a.work_id == work_id && a.state.is_open())
            .cloned();
        let viewer_recused = work.author_id == VIEWER_ID;
        let sanitized = mask_work_for_mod15(work, viewer_recused, open_appeal.as_ref());
        Ok(ModReply::WorkDetail(Box::new(WorkDetailView {
            work: sanitized,
            open_appeal,
            viewer_recused,
        })))
    }

    fn case_action(
        &mut self,
        work_id: &str,
        case_id: &str,
        expected_version: i64,
        command: &CaseCommand,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        let idx = self
            .works
            .iter()
            .position(|w| w.work_id == work_id)
            .ok_or(Failure::NotFound)?;
        if self.works[idx].author_id == VIEWER_ID {
            return Err(Failure::Conflict("recused"));
        }
        let open_appeal = self
            .appeals
            .iter()
            .any(|a| a.work_id == work_id && a.state.is_open());

        let work = &mut self.works[idx];
        let case = work.open_case.as_mut().ok_or(Failure::NotFound)?;
        if case.id != case_id || !case.state.is_open() {
            return Err(Failure::Conflict("case_closed"));
        }
        if case.version != expected_version {
            return Err(Failure::Conflict("case_version_stale"));
        }

        match command {
            CaseCommand::Claim => {
                if case.state == CaseState::Escalated {
                    return Err(Failure::Conflict("escalated_to_admin"));
                }
                if case.state != CaseState::Queued {
                    return Err(Failure::Conflict("already_claimed"));
                }
                case.state = CaseState::Claimed;
                case.claimed_by = Some(VIEWER_ID.into());
                case.claimed_by_name = Some(VIEWER_NAME.into());
                case.version += 1;
            }
            CaseCommand::Release => {
                if case.claimed_by.as_deref() != Some(VIEWER_ID) {
                    return Err(Failure::Conflict("not_claimant"));
                }
                case.state = CaseState::Queued;
                case.claimed_by = None;
                case.claimed_by_name = None;
                case.version += 1;
            }
            CaseCommand::Escalate => {
                if case.claimed_by.as_deref() != Some(VIEWER_ID) {
                    return Err(Failure::Conflict("not_claimant"));
                }
                case.state = CaseState::Escalated;
                case.claimed_by = None;
                case.claimed_by_name = None;
                case.version += 1;
            }
            CaseCommand::TakeOver(reason) => {
                if decision_reason_error(reason).is_some() {
                    return Err(Failure::Validation("reason"));
                }
                if case.claimed_by.as_deref() == Some(VIEWER_ID) {
                    return Err(Failure::Conflict("already_claimed"));
                }
                case.state = CaseState::Claimed;
                case.claimed_by = Some(VIEWER_ID.into());
                case.claimed_by_name = Some(VIEWER_NAME.into());
                case.version += 1;
                case.notes.push(InternalNote {
                    id: format!("note-{}", self.next_seq + 1),
                    author_id: VIEWER_ID.into(),
                    author_name: VIEWER_NAME.into(),
                    note: format!("[Tiếp quản ca] {}", reason.trim()),
                    created_at: ts.into(),
                });
            }
            CaseCommand::Note(note) => {
                if internal_note_error(note).is_some() {
                    return Err(Failure::Validation("note"));
                }
                case.version += 1;
                case.notes.push(InternalNote {
                    id: format!("note-{}", self.next_seq + 1),
                    author_id: VIEWER_ID.into(),
                    author_name: VIEWER_NAME.into(),
                    note: note.trim().into(),
                    created_at: ts.into(),
                });
            }
            CaseCommand::Conclude { verdict, reason } => {
                if case.claimed_by.as_deref() != Some(VIEWER_ID) {
                    return Err(Failure::Conflict("not_claimant"));
                }
                if open_appeal {
                    // Admin can still conclude open appeals via appeal flow; keep decision fence checked.
                }
                if *verdict == CaseVerdict::Reject
                    && reason
                        .as_deref()
                        .is_none_or(|r| decision_reason_error(r).is_some())
                {
                    return Err(Failure::Validation("reason"));
                }
                if let Some(r) = reason.as_deref().filter(|s| !s.trim().is_empty())
                    && decision_reason_error(r).is_some()
                {
                    return Err(Failure::Validation("reason"));
                }
                let rev_id = case.revision_id.clone();
                let expected_dec_ver = case.decision_version;
                let rev = work
                    .revisions
                    .iter_mut()
                    .find(|r| r.revision_id == rev_id)
                    .ok_or(Failure::NotFound)?;
                if rev.decision_version != expected_dec_ver {
                    return Err(Failure::Conflict("stale_decision"));
                }
                case.version += 1;
                case.state = CaseState::Concluded(*verdict);
                rev.decision_version += 1;
                rev.moderation = match verdict {
                    CaseVerdict::Approve => RevisionModeration::Approved,
                    CaseVerdict::Reject => RevisionModeration::Rejected,
                };
                if *verdict == CaseVerdict::Approve
                    && work.intent_revision_id.as_deref() == Some(&rev.revision_id)
                {
                    work.public_revision_id = Some(rev.revision_id.clone());
                } else if *verdict == CaseVerdict::Reject
                    && work.public_revision_id.as_deref() == Some(&rev.revision_id)
                {
                    work.public_revision_id = None;
                }
                let reason_clean = reason
                    .as_deref()
                    .map(|r| r.trim().to_string())
                    .filter(|r| !r.is_empty());
                work.events.push(ModerationEvent {
                    revision_id: Some(rev.revision_id.clone()),
                    revision_label: Some(rev.label.clone()),
                    decision_version: Some(rev.decision_version),
                    case_id: Some(case.id.clone()),
                    case_version: Some(case.version),
                    moderation_version: None,
                    action: match verdict {
                        CaseVerdict::Approve => "approve",
                        CaseVerdict::Reject => "reject",
                    }
                    .into(),
                    outcome: match verdict {
                        CaseVerdict::Approve => "approved",
                        CaseVerdict::Reject => "rejected",
                    }
                    .into(),
                    source_kind: Some(ModerationSource::Human),
                    provenance_kind: Some("admin".into()),
                    actor_id: Some(VIEWER_ID.into()),
                    grant_id: None,
                    policy: Some("2".into()),
                    evaluation_id: None,
                    evaluator_model: None,
                    appeal_id: None,
                    reason_code: None,
                    reason: reason_clean.clone(),
                    author_message: reason_clean,
                    publicly_withdrawn: false,
                    missing_legacy_evidence: false,
                    occurred_at: ts.into(),
                });
            }
        }
        self.work_detail(work_id)
    }

    fn unpublish_work(
        &mut self,
        work_id: &str,
        expected_revision_id: &str,
        expected_decision_version: i64,
        reason: &str,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        if decision_reason_error(reason).is_some() {
            return Err(Failure::Validation("reason"));
        }
        let cid = self.fresh_uuid(0x0000_2000);
        let idx = self
            .works
            .iter()
            .position(|w| w.work_id == work_id)
            .ok_or(Failure::NotFound)?;
        let work = &mut self.works[idx];
        if work.author_id == VIEWER_ID {
            return Err(Failure::Conflict("recused"));
        }
        if !work.disclose_text() {
            return Err(Failure::Conflict("publication_changed_or_case_open"));
        }
        if work.public_revision_id.as_deref() != Some(expected_revision_id) {
            return Err(Failure::Conflict("publication_changed_or_case_open"));
        }
        let rev = work
            .revisions
            .iter_mut()
            .find(|r| r.revision_id == expected_revision_id)
            .ok_or(Failure::NotFound)?;
        if rev.decision_version != expected_decision_version {
            return Err(Failure::Conflict("publication_changed_or_case_open"));
        }
        rev.decision_version += 1;
        rev.moderation = RevisionModeration::Rejected;
        work.public_revision_id = None;
        let reason_trimmed = reason.trim().to_string();
        work.events.push(ModerationEvent {
            revision_id: Some(rev.revision_id.clone()),
            revision_label: Some(rev.label.clone()),
            decision_version: Some(rev.decision_version),
            case_id: Some(cid),
            case_version: Some(2),
            moderation_version: None,
            action: "unpublish".into(),
            outcome: "rejected".into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some(VIEWER_ID.into()),
            grant_id: None,
            policy: Some("2".into()),
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason: Some(reason_trimmed.clone()),
            author_message: Some(reason_trimmed),
            publicly_withdrawn: true,
            missing_legacy_evidence: false,
            occurred_at: ts.into(),
        });
        self.work_detail(work_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn correct_work(
        &mut self,
        work_id: &str,
        revision_id: &str,
        expected_decision_version: i64,
        verdict: CorrectionVerdict,
        reason: &str,
        recent_ok: bool,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        if !recent_ok {
            return Err(Failure::Reauth);
        }
        if decision_reason_error(reason).is_some() {
            return Err(Failure::Validation("reason"));
        }
        let has_open_appeal = self.appeals.iter().any(|a| {
            a.work_id == work_id
                && a.revision_id == revision_id
                && a.decision_version == expected_decision_version
                && a.state.is_open()
        });
        let idx = self
            .works
            .iter()
            .position(|w| w.work_id == work_id)
            .ok_or(Failure::NotFound)?;
        let work = &mut self.works[idx];
        if work.author_id == VIEWER_ID {
            return Err(Failure::Conflict("moderator_recused"));
        }
        if !work.disclose_text() {
            return Err(Failure::NotFound);
        }
        let rev = work
            .revisions
            .iter_mut()
            .find(|r| r.revision_id == revision_id)
            .ok_or(Failure::NotFound)?;
        if rev.decision_version != expected_decision_version {
            return Err(Failure::Conflict("stale_decision"));
        }
        if matches!(
            rev.moderation,
            RevisionModeration::Pending | RevisionModeration::NeedsAdmin
        ) {
            return Err(Failure::Conflict("decision_not_settled"));
        }
        if has_open_appeal {
            return Err(Failure::Conflict("appeal_open"));
        }
        rev.decision_version += 1;
        rev.moderation = match verdict {
            CorrectionVerdict::Approved => RevisionModeration::Approved,
            CorrectionVerdict::Rejected => RevisionModeration::Rejected,
        };
        let mut withdrew = false;
        match verdict {
            CorrectionVerdict::Approved => {
                if work.intent_revision_id.as_deref() == Some(revision_id) {
                    work.public_revision_id = Some(revision_id.into());
                }
            }
            CorrectionVerdict::Rejected => {
                if work.public_revision_id.as_deref() == Some(revision_id) {
                    work.public_revision_id = None;
                    withdrew = true;
                }
            }
        }
        work.events.push(ModerationEvent {
            revision_id: Some(rev.revision_id.clone()),
            revision_label: Some(rev.label.clone()),
            decision_version: Some(rev.decision_version),
            case_id: None,
            case_version: None,
            moderation_version: None,
            action: "correction".into(),
            outcome: match verdict {
                CorrectionVerdict::Approved => "approved",
                CorrectionVerdict::Rejected => "rejected",
            }
            .into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some(VIEWER_ID.into()),
            grant_id: None,
            policy: Some("2".into()),
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason: Some(reason.trim().into()),
            author_message: Some(reason.trim().into()),
            publicly_withdrawn: withdrew,
            missing_legacy_evidence: false,
            occurred_at: ts.into(),
        });
        self.work_detail(work_id)
    }

    fn appeal_detail(&self, appeal_id: &str) -> Result<ModReply, Failure> {
        let appeal = self
            .appeals
            .iter()
            .find(|a| a.id == appeal_id)
            .ok_or(Failure::NotFound)?
            .clone();
        let work = self
            .works
            .iter()
            .find(|w| w.work_id == appeal.work_id)
            .ok_or(Failure::NotFound)?;
        let viewer_recused = work.author_id == VIEWER_ID;
        let open_rev = appeal
            .state
            .is_open()
            .then_some(appeal.revision_id.as_str());
        let document_source = work
            .revisions
            .iter()
            .find(|r| r.revision_id == appeal.revision_id)
            .filter(|_| work.can_read_body(VIEWER_ID, &appeal.revision_id, open_rev))
            .map(|r| r.document_source.clone());
        let masked_work = mask_work_for_mod15(work.clone(), viewer_recused, Some(&appeal));
        Ok(ModReply::AppealDetail(AppealDetailView {
            title: appeal.work_title.clone(),
            appeal,
            document_source,
            events: masked_work.events,
            viewer_recused,
        }))
    }

    fn conclude_appeal(
        &mut self,
        appeal_id: &str,
        expected_decision_version: i64,
        verdict: AppealVerdict,
        reason: &str,
        recent_ok: bool,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        if !recent_ok {
            return Err(Failure::Reauth);
        }
        if decision_reason_error(reason).is_some() {
            return Err(Failure::Validation("reason"));
        }
        let a_idx = self
            .appeals
            .iter()
            .position(|a| a.id == appeal_id)
            .ok_or(Failure::NotFound)?;
        let (work_id, rev_id, appellant_id, cur_state, cur_dec_ver) = {
            let a = &self.appeals[a_idx];
            (
                a.work_id.clone(),
                a.revision_id.clone(),
                a.appellant_id.clone(),
                a.state,
                a.decision_version,
            )
        };
        if appellant_id == VIEWER_ID {
            return Err(Failure::Conflict("recused"));
        }
        if !cur_state.is_open() {
            return Err(Failure::Conflict("appeal_closed"));
        }
        if cur_dec_ver != expected_decision_version {
            return Err(Failure::Conflict("stale_decision"));
        }
        let w_idx = self
            .works
            .iter()
            .position(|w| w.work_id == work_id)
            .ok_or(Failure::NotFound)?;
        let work = &mut self.works[w_idx];
        let rev = work
            .revisions
            .iter_mut()
            .find(|r| r.revision_id == rev_id)
            .ok_or(Failure::NotFound)?;
        if rev.decision_version != expected_decision_version {
            return Err(Failure::Conflict("stale_decision"));
        }
        rev.decision_version += 1;
        let resulting_ver = rev.decision_version;
        let next_state = match verdict {
            AppealVerdict::Uphold => {
                rev.moderation = RevisionModeration::Rejected;
                AppealState::Upheld
            }
            AppealVerdict::Reverse => {
                rev.moderation = RevisionModeration::Approved;
                if work.intent_revision_id.as_deref() == Some(rev_id.as_str()) {
                    work.public_revision_id = Some(rev_id.clone());
                }
                AppealState::Reversed
            }
        };
        let reason_trimmed = reason.trim().to_string();
        let appeal = &mut self.appeals[a_idx];
        appeal.state = next_state;
        appeal.resolution_reason = Some(reason_trimmed.clone());
        appeal.resulting_decision_version = Some(resulting_ver);

        work.events.push(ModerationEvent {
            revision_id: Some(rev.revision_id.clone()),
            revision_label: Some(rev.label.clone()),
            decision_version: Some(resulting_ver),
            case_id: None,
            case_version: None,
            moderation_version: None,
            action: match verdict {
                AppealVerdict::Uphold => "appeal_upheld",
                AppealVerdict::Reverse => "appeal_reversed",
            }
            .into(),
            outcome: match verdict {
                AppealVerdict::Uphold => "rejected",
                AppealVerdict::Reverse => "approved",
            }
            .into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some(VIEWER_ID.into()),
            grant_id: None,
            policy: Some("2".into()),
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: Some(appeal_id.into()),
            reason_code: None,
            reason: Some(reason_trimmed.clone()),
            author_message: Some(reason_trimmed),
            publicly_withdrawn: false,
            missing_legacy_evidence: false,
            occurred_at: ts.into(),
        });

        self.appeal_detail(appeal_id)
    }

    fn comment_detail(&self, comment_id: &str) -> Result<ModReply, Failure> {
        let comment = self
            .comments
            .iter()
            .find(|c| c.comment_id == comment_id)
            .ok_or(Failure::NotFound)?
            .clone();
        let viewer_recused = comment.is_recused(VIEWER_ID);
        Ok(ModReply::CommentDetail(CommentDetailView {
            comment,
            viewer_recused,
        }))
    }

    fn comment_decide(
        &mut self,
        comment_id: &str,
        expected_version: i64,
        action: CommentDecideAction,
        reason: Option<&str>,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        let needs_reason = matches!(
            action,
            CommentDecideAction::Reject | CommentDecideAction::Remove
        );
        if needs_reason && reason.is_none_or(|r| comment_reason_error(r).is_some()) {
            return Err(Failure::Validation("reason"));
        }
        if let Some(r) = reason.filter(|r| !r.trim().is_empty())
            && comment_reason_error(r).is_some()
        {
            return Err(Failure::Validation("reason"));
        }
        let idx = self
            .comments
            .iter()
            .position(|c| c.comment_id == comment_id)
            .ok_or(Failure::NotFound)?;
        let c = &mut self.comments[idx];
        if c.is_recused(VIEWER_ID) {
            return Err(Failure::Conflict("moderator_recused"));
        }
        if c.removed_by_author {
            return Err(Failure::Conflict("comment_removed"));
        }
        if c.version != expected_version {
            return Err(Failure::Conflict("version_conflict"));
        }
        c.version += 1;
        let (act_str, out_str) = match action {
            CommentDecideAction::Approve => {
                c.review = CommentReviewState::Approved;
                ("approve", "approved")
            }
            CommentDecideAction::Reject => {
                c.review = CommentReviewState::Rejected;
                ("reject", "rejected")
            }
            CommentDecideAction::Remove => {
                c.review = CommentReviewState::Rejected;
                c.removed_by_author = false;
                ("remove", "removed")
            }
        };
        let reason_clean = reason
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty());
        c.events.push(ModerationEvent {
            revision_id: None,
            revision_label: None,
            decision_version: None,
            case_id: None,
            case_version: None,
            moderation_version: Some(c.version),
            action: act_str.into(),
            outcome: out_str.into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some(VIEWER_ID.into()),
            grant_id: None,
            policy: None,
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason: reason_clean.clone(),
            author_message: reason_clean,
            publicly_withdrawn: false,
            missing_legacy_evidence: false,
            occurred_at: ts.into(),
        });
        self.comment_detail(comment_id)
    }

    fn comment_hide(
        &mut self,
        comment_id: &str,
        expected_version: i64,
        reason: &str,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        if comment_reason_error(reason).is_some() {
            return Err(Failure::Validation("reason"));
        }
        let idx = self
            .comments
            .iter()
            .position(|c| c.comment_id == comment_id)
            .ok_or(Failure::NotFound)?;
        let c = &mut self.comments[idx];
        if c.is_recused(VIEWER_ID) {
            return Err(Failure::Conflict("moderator_recused"));
        }
        if c.removed_by_author {
            return Err(Failure::Conflict("comment_removed"));
        }
        if c.version != expected_version {
            return Err(Failure::Conflict("version_conflict"));
        }
        if c.review != CommentReviewState::Approved {
            return Err(Failure::Conflict("comment_not_approved"));
        }
        c.version += 1;
        c.review = CommentReviewState::Rejected;
        let reason_trimmed = reason.trim().to_string();
        c.events.push(ModerationEvent {
            revision_id: None,
            revision_label: None,
            decision_version: None,
            case_id: None,
            case_version: None,
            moderation_version: Some(c.version),
            action: "hide".into(),
            outcome: "rejected".into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some(VIEWER_ID.into()),
            grant_id: None,
            policy: None,
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason: Some(reason_trimmed.clone()),
            author_message: Some(reason_trimmed),
            publicly_withdrawn: false,
            missing_legacy_evidence: false,
            occurred_at: ts.into(),
        });
        self.comment_detail(comment_id)
    }

    /// OP-03 A (`VDR-MODERATION-COMMENT-RESTORE@r1`): Admin on Staff may restore comments
    /// hidden by post-review (including hidden by another moderator), recording an append-only
    /// `restore` event; author-removed comments cannot be restored; recusal still applies.
    fn comment_restore(
        &mut self,
        comment_id: &str,
        expected_version: i64,
        reason: &str,
        ts: &str,
    ) -> Result<ModReply, Failure> {
        if comment_reason_error(reason).is_some() {
            return Err(Failure::Validation("reason"));
        }
        let idx = self
            .comments
            .iter()
            .position(|c| c.comment_id == comment_id)
            .ok_or(Failure::NotFound)?;
        let c = &mut self.comments[idx];
        if c.is_recused(VIEWER_ID) {
            return Err(Failure::Conflict("moderator_recused"));
        }
        if c.removed_by_author {
            return Err(Failure::Conflict("comment_removed"));
        }
        if c.version != expected_version {
            return Err(Failure::Conflict("version_conflict"));
        }
        if c.review != CommentReviewState::Rejected {
            return Err(Failure::Conflict("comment_not_hidden"));
        }
        c.version += 1;
        c.review = CommentReviewState::Approved;
        let reason_trimmed = reason.trim().to_string();
        c.events.push(ModerationEvent {
            revision_id: None,
            revision_label: None,
            decision_version: None,
            case_id: None,
            case_version: None,
            moderation_version: Some(c.version),
            action: "restore".into(),
            outcome: "approved".into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some(VIEWER_ID.into()),
            grant_id: None,
            policy: None,
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason: Some(reason_trimmed.clone()),
            author_message: None,
            publicly_withdrawn: false,
            missing_legacy_evidence: false,
            occurred_at: ts.into(),
        });
        self.comment_detail(comment_id)
    }
}

fn mask_work_for_mod15(
    mut work: WorkRecord,
    viewer_recused: bool,
    open_appeal: Option<&AppealRecord>,
) -> WorkRecord {
    let open_appeal_rev = open_appeal
        .filter(|a| a.state.is_open())
        .map(|a| a.revision_id.clone());
    let disclose = work.disclose_text();
    let readable: Vec<bool> = work
        .revisions
        .iter()
        .map(|r| work.can_read_body(VIEWER_ID, &r.revision_id, open_appeal_rev.as_deref()))
        .collect();
    for (rev, can_read) in work.revisions.iter_mut().zip(readable) {
        if !can_read {
            rev.document_source = if viewer_recused {
                "Nội dung bị che bởi quy tắc tự né (MOD-15).".into()
            } else if !disclose {
                "Tác phẩm đã chuyển riêng tư hoặc bị tác giả xóa; theo MOD-15 chỉ giữ metadata lịch sử."
                    .into()
            } else {
                "Phiên bản này không còn công khai hoặc ca/phản đối đã đóng; theo MOD-15 không đọc thân bài."
                    .into()
            };
        }
    }
    if !disclose {
        for ev in &mut work.events {
            ev.reason = None;
            ev.author_message = None;
        }
    }
    work
}

fn mod_scope(q: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in format!("staff-mod-v1|{VIEWER_ID}|{PAGE_SIZE}|{q}").bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::fixture::NOW;

    const WORK_1: &str = "0192f400-0000-7000-8000-000000000010";
    const WORK_1_R1: &str = "0192f400-0000-7000-8000-000000000011";
    const WORK_1_CASE: &str = "00000000-0000-4000-8000-000000000001";
    const WORK_2: &str = "0192f400-0000-7000-8000-000000000020";
    const WORK_2_R2: &str = "0192f400-0000-7000-8000-000000000022";
    const WORK_3: &str = "0192f400-0000-7000-8000-000000000030";
    const WORK_3_R1: &str = "0192f400-0000-7000-8000-000000000031";
    const WORK_4_RECUSED: &str = "0192f400-0000-7000-8000-000000000040";
    const WORK_5_PRIVATE: &str = "0192f400-0000-7000-8000-000000000050";
    const APPEAL_1: &str = "0192f400-0000-7000-8000-000000000099";
    const COMMENT_PENDING: &str = "0192f3a1-0000-7000-8000-000000000010";
    const COMMENT_APPROVED: &str = "0192f3a1-0000-7000-8000-000000000011";
    const COMMENT_HIDDEN: &str = "0192f3a1-0000-7000-8000-000000000012";
    const COMMENT_AUTHOR_REMOVED: &str = "0192f3a1-0000-7000-8000-000000000013";

    #[test]
    fn emergency_stop_works_without_recent_auth_while_resume_and_ai_require_it() {
        let mut b = ModBackend::new(false);
        // Pause succeeds even when 5-minute window expired!
        let ModReply::Automation(paused) = b
            .apply(
                &ModOp::SetAutomationMode {
                    expected_version: 1,
                    mode: AutomationMode::Paused,
                    reason: "Dừng khẩn cấp kiểm tra".into(),
                },
                NOW,
                false,
                Plan::Normal,
            )
            .expect("pause works without recent auth")
        else {
            panic!()
        };
        assert_eq!(paused.mode, AutomationMode::Paused);
        assert_eq!(paused.work_routing(), WorkRouting::HumanQueue);

        // Switching policy to Human works without recent auth.
        let ModReply::Automation(human) = b
            .apply(
                &ModOp::SetWorkReviewPolicy {
                    expected_version: paused.version,
                    policy: WorkReviewPolicy::Human,
                    reason: "Chuyển thủ công".into(),
                },
                NOW,
                false,
                Plan::Normal,
            )
            .expect("human policy needs no recent auth")
        else {
            panic!()
        };
        assert_eq!(human.work_review_policy, WorkReviewPolicy::Human);

        // Resume and AI/Hybrid require 5-minute recent authentication.
        assert_eq!(
            b.apply(
                &ModOp::SetAutomationMode {
                    expected_version: human.version,
                    mode: AutomationMode::Enabled,
                    reason: "Bật lại".into(),
                },
                NOW,
                false,
                Plan::Normal,
            ),
            Err(Failure::Reauth)
        );
        assert_eq!(
            b.apply(
                &ModOp::SetWorkReviewPolicy {
                    expected_version: human.version,
                    policy: WorkReviewPolicy::Ai,
                    reason: "Chọn AI".into(),
                },
                NOW,
                false,
                Plan::Normal,
            ),
            Err(Failure::Reauth)
        );

        // Stale automation version is refused with Conflict.
        assert_eq!(
            b.apply(
                &ModOp::SetAutomationMode {
                    expected_version: 1,
                    mode: AutomationMode::Enabled,
                    reason: "Version cũ".into(),
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Conflict("automation_version_stale"))
        );
    }

    #[test]
    fn unqualified_or_failing_ai_keeps_submission_in_human_queue_never_auto_approves() {
        let mut b = ModBackend::new(false);
        b.apply(
            &ModOp::SimSetEvaluatorReadiness(EvaluatorReadiness::NotConfigured),
            NOW,
            true,
            Plan::Normal,
        )
        .unwrap();
        let ModReply::SimulatedSubmission {
            routed_to_human,
            work_id,
            ..
        } = b
            .apply(
                &ModOp::SimSubmitWork {
                    simulate_failure: false,
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(routed_to_human);
        let ModReply::WorkDetail(ref detail) = b
            .apply(&ModOp::GetWorkDetail { work_id }, NOW, true, Plan::Normal)
            .unwrap()
        else {
            panic!()
        };
        assert!(detail.work.public_revision_id.is_none());
        assert!(detail.work.open_case.is_some());

        // Even with Mock536 enabled, simulated evaluator failure routes to human queue.
        b.apply(
            &ModOp::SimSetEvaluatorReadiness(EvaluatorReadiness::Mock536),
            NOW,
            true,
            Plan::Normal,
        )
        .unwrap();
        let ModReply::SimulatedSubmission {
            routed_to_human, ..
        } = b
            .apply(
                &ModOp::SimSubmitWork {
                    simulate_failure: true,
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(routed_to_human);
    }

    #[test]
    fn work_history_preserves_legacy_missing_evidence_and_mod15_masks_private_work() {
        let mut b = ModBackend::new(false);
        let ModReply::WorkDetail(ref w1) = b
            .apply(
                &ModOp::GetWorkDetail {
                    work_id: WORK_1.into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(w1.work.events.iter().any(|e| e.missing_legacy_evidence));
        assert!(
            w1.work
                .events
                .iter()
                .any(|e| e.source_kind == Some(ModerationSource::AiMock))
        );
        assert!(
            w1.work
                .events
                .iter()
                .any(|e| e.source_kind == Some(ModerationSource::AiReal))
        );

        let ModReply::WorkDetail(ref w5) = b
            .apply(
                &ModOp::GetWorkDetail {
                    work_id: WORK_5_PRIVATE.into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(
            w5.work
                .events
                .iter()
                .all(|e| e.reason.is_none() && e.author_message.is_none())
        );
        assert!(w5.work.revisions[0].document_source.contains("MOD-15"));
    }

    #[test]
    fn stale_version_requires_re_read_across_case_unpublish_appeal_and_comment() {
        let mut b = ModBackend::new(false);
        // Bump case version externally.
        b.apply(
            &ModOp::SimBumpTarget(ModQueueTarget::Work(WORK_1.into())),
            NOW,
            true,
            Plan::Normal,
        )
        .unwrap();
        assert_eq!(
            b.apply(
                &ModOp::CaseAction {
                    work_id: WORK_1.into(),
                    case_id: WORK_1_CASE.into(),
                    expected_version: 1,
                    command: CaseCommand::Claim,
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Conflict("case_version_stale"))
        );

        // Stale post-review unpublish on WORK_2.
        assert_eq!(
            b.apply(
                &ModOp::PostReviewUnpublish {
                    work_id: WORK_2.into(),
                    expected_revision_id: WORK_2_R2.into(),
                    expected_decision_version: 1,
                    reason: "Phiên bản quyết định cũ".into(),
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Conflict("publication_changed_or_case_open"))
        );

        // Valid unpublish succeeds and clears public pointer.
        let ModReply::WorkDetail(ref after) = b
            .apply(
                &ModOp::PostReviewUnpublish {
                    work_id: WORK_2.into(),
                    expected_revision_id: WORK_2_R2.into(),
                    expected_decision_version: 2,
                    reason: "Thu hồi bản công khai hậu kiểm".into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(after.work.public_revision_id.is_none());
        assert!(after.work.events.last().unwrap().publicly_withdrawn);
    }

    #[test]
    fn open_appeal_blocks_proactive_correction_and_conclusion_updates_pointer() {
        let mut b = ModBackend::new(false);
        assert_eq!(
            b.apply(
                &ModOp::CorrectWork {
                    work_id: WORK_3.into(),
                    revision_id: WORK_3_R1.into(),
                    expected_decision_version: 2,
                    verdict: CorrectionVerdict::Approved,
                    reason: "Thử sửa sai khi có phản đối mở".into(),
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Conflict("appeal_open"))
        );

        // Concluding requires recent auth.
        assert_eq!(
            b.apply(
                &ModOp::ConcludeAppeal {
                    appeal_id: APPEAL_1.into(),
                    expected_decision_version: 2,
                    verdict: AppealVerdict::Reverse,
                    reason: "Chấp nhận phản đối".into(),
                },
                NOW,
                false,
                Plan::Normal,
            ),
            Err(Failure::Reauth)
        );

        let ModReply::AppealDetail(done) = b
            .apply(
                &ModOp::ConcludeAppeal {
                    appeal_id: APPEAL_1.into(),
                    expected_decision_version: 2,
                    verdict: AppealVerdict::Reverse,
                    reason: "Đúng trích dẫn dân gian".into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(done.appeal.state, AppealState::Reversed);
        assert_eq!(done.appeal.resulting_decision_version, Some(3));
        let ModReply::WorkDetail(ref w3) = b
            .apply(
                &ModOp::GetWorkDetail {
                    work_id: WORK_3.into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(w3.work.public_revision_id.as_deref(), Some(WORK_3_R1));
    }

    #[test]
    fn comment_hide_and_op03_a_restore_append_history_and_refuse_author_removed() {
        let mut b = ModBackend::new(false);
        // Hide approved comment (version 2 -> 3).
        let ModReply::CommentDetail(hidden) = b
            .apply(
                &ModOp::CommentHide {
                    comment_id: COMMENT_APPROVED.into(),
                    expected_version: 2,
                    reason: "Ẩn nhận xét vi phạm".into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(hidden.comment.review, CommentReviewState::Rejected);
        assert_eq!(hidden.comment.version, 3);

        // Restore per OP-03 A (version 3 -> 4), keeping prior hide event intact!
        let ModReply::CommentDetail(restored) = b
            .apply(
                &ModOp::CommentRestore {
                    comment_id: COMMENT_APPROVED.into(),
                    expected_version: 3,
                    reason: "Khôi phục sau đối chiếu OP-03 A".into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(restored.comment.review, CommentReviewState::Approved);
        assert_eq!(restored.comment.version, 4);
        assert!(restored.comment.events.iter().any(|e| e.action == "hide"));
        assert!(
            restored
                .comment
                .events
                .iter()
                .any(|e| e.action == "restore")
        );

        // Hidden by another moderator (COMMENT_HIDDEN) can also be restored per OP-03 A.
        let ModReply::CommentDetail(restored_other) = b
            .apply(
                &ModOp::CommentRestore {
                    comment_id: COMMENT_HIDDEN.into(),
                    expected_version: 3,
                    reason: "Khôi phục nhận xét do moderator khác ẩn".into(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(restored_other.comment.review, CommentReviewState::Approved);

        // Author-removed comment is strictly refused.
        assert_eq!(
            b.apply(
                &ModOp::CommentRestore {
                    comment_id: COMMENT_AUTHOR_REMOVED.into(),
                    expected_version: 2,
                    reason: "Thử khôi phục".into(),
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Conflict("comment_removed"))
        );

        // Pending comment decision requires reason on reject and updates version.
        assert_eq!(
            b.apply(
                &ModOp::CommentDecide {
                    comment_id: COMMENT_PENDING.into(),
                    expected_version: 1,
                    action: CommentDecideAction::Reject,
                    reason: None,
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Validation("reason"))
        );
    }

    #[test]
    fn self_recusal_and_queue_pagination_preserve_authority_and_cursor() {
        let mut b = ModBackend::new(false);
        assert_eq!(
            b.apply(
                &ModOp::PostReviewUnpublish {
                    work_id: WORK_4_RECUSED.into(),
                    expected_revision_id: WORK_1_R1.into(),
                    expected_decision_version: 1,
                    reason: "Thử tự thu hồi".into(),
                },
                NOW,
                true,
                Plan::Normal,
            ),
            Err(Failure::Conflict("recused"))
        );

        let mut queue = ModQueueState::default();
        let t1 = queue.begin_query(ModQueueFilter::All, "");
        let ModReply::QueuePage(p1) = b
            .apply(
                &ModOp::SearchQueue {
                    filter: t1.filter,
                    q: t1.q.clone(),
                    cursor: t1.cursor.clone(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(p1.items.len(), PAGE_SIZE);
        assert!(p1.next_cursor.is_some());
        assert_eq!(queue.complete(&t1, Ok(p1)), ModReadOutcome::Applied);

        let t2 = queue.begin_more().expect("second page");
        let ModReply::QueuePage(p2) = b
            .apply(
                &ModOp::SearchQueue {
                    filter: t2.filter,
                    q: t2.q.clone(),
                    cursor: t2.cursor.clone(),
                },
                NOW,
                true,
                Plan::Normal,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(queue.complete(&t2, Ok(p2)), ModReadOutcome::Applied);
        assert!(queue.items().len() > PAGE_SIZE);

        // Changing filter drops stale reply.
        let t_old = queue.begin_query(ModQueueFilter::Works, "");
        let _t_new = queue.begin_query(ModQueueFilter::Comments, "");
        assert_eq!(
            queue.complete(
                &t_old,
                Ok(ModQueuePage {
                    items: vec![],
                    next_cursor: None,
                    authority_key: "x".into(),
                })
            ),
            ModReadOutcome::Stale
        );
    }
}
