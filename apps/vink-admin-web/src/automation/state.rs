//! Pure projections of automated moderation (MOD-14, USER-05). No DOM, no HTTP: the App decides
//! every value shown here and every change applied.

use serde::Serialize;

use crate::api::{self, Automation, EvaluatorReadiness, WorkReviewPolicy};
use crate::ask::Ask;

/// What the Admin asked the App to change. The emergency switch (MOD-14) and the Works review
/// policy are separate commands on the same versioned record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationIntent {
    /// MOD-14 emergency stop: admissible throughout an active Staff session.
    Pause,
    /// Resuming the evaluator is sensitive (#747 Q14).
    Resume,
    Policy(WorkReviewPolicy),
}

impl AutomationIntent {
    /// Mirrors `AutomationChange::requires_reauthentication` in `services/vink-app`. The App
    /// decides again; this only tells the Admin what to expect before confirming.
    pub const fn requires_step_up(self) -> bool {
        matches!(
            self,
            Self::Resume | Self::Policy(WorkReviewPolicy::Ai | WorkReviewPolicy::Hybrid)
        )
    }

    /// Whether the intent would still change `current`. A repeated command is refused by the
    /// App as unchanged; the Admin never sends one.
    pub fn changes(self, current: &Automation) -> bool {
        match self {
            Self::Pause => current.mode != "paused",
            Self::Resume => current.mode != "enabled",
            Self::Policy(policy) => current.work_review_policy != Some(policy),
        }
    }

    /// After a step-up, the confirmed command is sent once only when the record is still the
    /// version the Admin confirmed against and the change still applies.
    pub fn still_applies(self, expected_version: i64, latest: &Automation) -> bool {
        latest.version == expected_version && self.changes(latest)
    }

    /// What the Admin signs in again for.
    pub fn task(self) -> String {
        match self {
            Self::Policy(policy) => format!("{}: {}", self.ask().task(), policy_label(policy)),
            _ => self.ask().task(),
        }
    }

    pub const fn ask(self) -> Ask {
        match self {
            Self::Pause => Ask::PauseAutomation,
            Self::Resume => Ask::ResumeAutomation,
            Self::Policy(_) => Ask::ReviewPolicy,
        }
    }

    pub fn success_message(self) -> String {
        match self {
            Self::Pause => "Đã dừng tự động duyệt.".into(),
            Self::Resume => "Đã chạy lại tự động duyệt.".into(),
            Self::Policy(policy) => {
                format!("Đã đổi chế độ duyệt sang “{}”.", policy_label(policy))
            }
        }
    }
}

/// The body of `POST /staff/moderation/automation/mode`: exactly one of `mode` or
/// `work_review_policy`, the version the Admin saw, and the reason that goes into the audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutomationCommand {
    #[serde(skip)]
    pub intent: AutomationIntent,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    work_review_policy: Option<WorkReviewPolicy>,
    pub expected_version: i64,
    pub reason: String,
}

impl AutomationCommand {
    pub fn new(intent: AutomationIntent, expected_version: i64, reason: String) -> Self {
        let (mode, work_review_policy) = match intent {
            AutomationIntent::Pause => (Some("paused"), None),
            AutomationIntent::Resume => (Some("enabled"), None),
            AutomationIntent::Policy(policy) => (None, Some(policy)),
        };
        Self {
            intent,
            mode,
            work_review_policy,
            expected_version,
            reason,
        }
    }

    pub async fn send(&self) -> Result<Automation, api::Failure> {
        api::request_typed(
            &api::proto::operations::STAFF_MODERATION_AUTOMATION_MODE,
            Some(self),
        )
        .await
    }
}

impl api::proto::Encode for AutomationCommand {
    fn encode(&self) -> Vec<u8> {
        use api::proto::moderation::{
            AutomationChange, AutomationMode, WorkReviewPolicy as Policy, automation_change::Change,
        };
        use prost::Message;

        let change = match self.intent {
            AutomationIntent::Pause => Change::Mode(AutomationMode::Paused as i32),
            AutomationIntent::Resume => Change::Mode(AutomationMode::Enabled as i32),
            AutomationIntent::Policy(policy) => Change::WorkReviewPolicy(match policy {
                WorkReviewPolicy::Ai => Policy::Ai,
                WorkReviewPolicy::Human => Policy::Human,
                WorkReviewPolicy::Hybrid => Policy::Hybrid,
            } as i32),
        };
        AutomationChange {
            expected_version: Some(self.expected_version),
            change: Some(change),
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

pub const POLICIES: [WorkReviewPolicy; 3] = [
    WorkReviewPolicy::Ai,
    WorkReviewPolicy::Human,
    WorkReviewPolicy::Hybrid,
];

pub const fn policy_key(policy: WorkReviewPolicy) -> &'static str {
    match policy {
        WorkReviewPolicy::Ai => "ai",
        WorkReviewPolicy::Human => "human",
        WorkReviewPolicy::Hybrid => "hybrid",
    }
}

pub fn parse_policy(raw: &str) -> Option<WorkReviewPolicy> {
    POLICIES.into_iter().find(|p| policy_key(*p) == raw)
}

pub const fn policy_label(policy: WorkReviewPolicy) -> &'static str {
    match policy {
        WorkReviewPolicy::Ai => "AI",
        WorkReviewPolicy::Human => "Thủ công",
        WorkReviewPolicy::Hybrid => "Kết hợp",
    }
}

pub const fn policy_help(policy: WorkReviewPolicy) -> &'static str {
    match policy {
        WorkReviewPolicy::Ai => "AI quyết định, trừ bài AI chưa chắc chắn.",
        WorkReviewPolicy::Human => "Người duyệt xem mọi bài.",
        WorkReviewPolicy::Hybrid => "AI xét trước, người duyệt xem bài cần xem thêm.",
    }
}

pub const fn readiness_key(readiness: Option<EvaluatorReadiness>) -> &'static str {
    match readiness {
        Some(EvaluatorReadiness::NotConfigured) => "not_configured",
        Some(EvaluatorReadiness::Mock536) => "mock_#536",
        Some(EvaluatorReadiness::OpenAiUnqualified) => "openai_moderation_unqualified",
        Some(EvaluatorReadiness::Qualified182) => "qualified_#182",
        None => "unknown",
    }
}

/// What the policy's own explanation does not say about new works right now. Mock #536 is never
/// described as real AI, the opt-in OpenAI evaluator never as qualified (#182, MOD-06), and a
/// value the App did not send stays unknown.
pub fn review_note(automation: &Automation) -> Option<&'static str> {
    if automation.mode != "enabled" {
        return (automation.mode != "paused")
            .then_some("Chưa rõ tự động duyệt đang chạy hay dừng.");
    }
    if automation.work_review_policy == Some(WorkReviewPolicy::Human) {
        return None;
    }
    if automation.work_routing.as_deref() == Some("human_queue") {
        return Some("AI chưa sẵn sàng, bài mới chờ người duyệt.");
    }
    match automation.evaluator_readiness {
        Some(EvaluatorReadiness::Mock536) => Some("Đang dùng AI giả lập, không phải AI thật."),
        Some(EvaluatorReadiness::OpenAiUnqualified) => {
            Some("AI thật, chưa qua bộ đánh giá tiếng Việt.")
        }
        Some(EvaluatorReadiness::Qualified182) => None,
        Some(EvaluatorReadiness::NotConfigured) | None => {
            Some("Chưa rõ AI có đang xét bài mới hay không.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn automation(mode: &str, version: i64, policy: WorkReviewPolicy) -> Automation {
        Automation {
            mode: mode.into(),
            version,
            work_review_policy: Some(policy),
            evaluator_readiness: Some(EvaluatorReadiness::NotConfigured),
            work_routing: Some("human_queue".into()),
        }
    }

    #[test]
    fn step_up_matches_the_app_and_pause_never_waits() {
        assert!(!AutomationIntent::Pause.requires_step_up());
        assert!(!AutomationIntent::Policy(WorkReviewPolicy::Human).requires_step_up());
        assert!(AutomationIntent::Resume.requires_step_up());
        assert!(AutomationIntent::Policy(WorkReviewPolicy::Ai).requires_step_up());
        assert!(AutomationIntent::Policy(WorkReviewPolicy::Hybrid).requires_step_up());
    }

    #[test]
    fn a_confirmed_change_is_resent_only_on_the_same_version_while_it_still_applies() {
        let paused = automation("paused", 4, WorkReviewPolicy::Hybrid);
        assert!(AutomationIntent::Resume.still_applies(4, &paused));
        assert!(!AutomationIntent::Resume.still_applies(3, &paused));
        let enabled = automation("enabled", 4, WorkReviewPolicy::Hybrid);
        assert!(!AutomationIntent::Resume.still_applies(4, &enabled));
        assert!(!AutomationIntent::Policy(WorkReviewPolicy::Hybrid).changes(&enabled));
        assert!(AutomationIntent::Policy(WorkReviewPolicy::Ai).changes(&enabled));
        assert!(AutomationIntent::Pause.changes(&enabled));
    }

    #[test]
    fn commands_match_provider_fixtures() {
        use api::proto::Encode;
        let fixtures = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../services/vink-app/contracts/http/v1/fixtures"
        );
        for (name, intent, reason) in [
            (
                "staff.automation.pause.request",
                AutomationIntent::Pause,
                "Dừng khẩn cấp",
            ),
            (
                "staff.automation.policy.request",
                AutomationIntent::Policy(WorkReviewPolicy::Human),
                "Thanh tra thủ công",
            ),
        ] {
            let command = AutomationCommand::new(intent, 1, reason.into());
            let json: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(format!("{fixtures}/{name}.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(serde_json::to_value(&command).unwrap(), json, "{name}");
            assert_eq!(
                command.encode(),
                std::fs::read(format!("{fixtures}/{name}.pb")).unwrap(),
                "{name}"
            );
        }
    }

    #[test]
    fn review_note_says_who_reviews_new_works_and_never_overstates_the_evaluator() {
        let mut state = automation("enabled", 2, WorkReviewPolicy::Hybrid);
        state.work_routing = Some("human_queue".into());
        assert!(review_note(&state).unwrap().contains("chờ người duyệt"));
        state.work_review_policy = Some(WorkReviewPolicy::Human);
        assert_eq!(review_note(&state), None);

        state.work_review_policy = Some(WorkReviewPolicy::Hybrid);
        state.work_routing = Some("scripted_mock".into());
        state.evaluator_readiness = Some(EvaluatorReadiness::Mock536);
        assert!(review_note(&state).unwrap().contains("không phải AI thật"));
        state.work_routing = Some("openai_moderation".into());
        state.evaluator_readiness = Some(EvaluatorReadiness::OpenAiUnqualified);
        assert!(
            review_note(&state)
                .unwrap()
                .contains("chưa qua bộ đánh giá")
        );
        state.evaluator_readiness = None;
        assert!(review_note(&state).unwrap().starts_with("Chưa rõ"));

        // The paused card has its own sentence; a mode this build does not know stays unknown.
        state.mode = "paused".into();
        assert_eq!(review_note(&state), None);
        state.mode = "draining".into();
        assert!(review_note(&state).unwrap().starts_with("Chưa rõ"));
    }
}
