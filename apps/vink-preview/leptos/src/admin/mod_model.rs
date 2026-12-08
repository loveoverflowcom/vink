//! Pure domain & read-model state for the remaining PR 05 Works policy & MOD-14 configuration
//! draft in Preview (#882). Moderation queues, cases, appeals, comments, post-review and history
//! have graduated to `apps/vink-admin` (#880).

use super::backend::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkReviewPolicy {
    Ai,
    Human,
    Hybrid,
}

impl WorkReviewPolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Human => "human",
            Self::Hybrid => "hybrid",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ai => "AI",
            Self::Human => "Thủ công",
            Self::Hybrid => "Kết hợp (Hybrid)",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ai" => Some(Self::Ai),
            "human" => Some(Self::Human),
            "hybrid" => Some(Self::Hybrid),
            _ => None,
        }
    }

    pub const fn requires_reauth(self) -> bool {
        matches!(self, Self::Ai | Self::Hybrid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomationMode {
    Enabled,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluatorReadiness {
    NotConfigured,
    Mock536,
}

impl EvaluatorReadiness {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotConfigured => "Chưa đạt điều kiện đánh giá tiếng Việt (#182 / MOD-06)",
            Self::Mock536 => "Mock bootstrap #536 (chỉ thử nghiệm, không phải AI thật)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkRouting {
    HumanQueue,
    ScriptedMock,
}

impl WorkRouting {
    pub const fn label(self) -> &'static str {
        match self {
            Self::HumanQueue => "Hàng chờ người duyệt (human_queue)",
            Self::ScriptedMock => "Mock duyệt mặc định #536 (scripted_mock)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomationState {
    pub mode: AutomationMode,
    pub version: i64,
    pub work_review_policy: WorkReviewPolicy,
    pub evaluator_readiness: EvaluatorReadiness,
}

impl AutomationState {
    pub const fn work_routing(self) -> WorkRouting {
        match (self.mode, self.work_review_policy, self.evaluator_readiness) {
            (AutomationMode::Paused, _, _)
            | (_, WorkReviewPolicy::Human, _)
            | (_, _, EvaluatorReadiness::NotConfigured) => WorkRouting::HumanQueue,
            (
                AutomationMode::Enabled,
                WorkReviewPolicy::Ai | WorkReviewPolicy::Hybrid,
                EvaluatorReadiness::Mock536,
            ) => WorkRouting::ScriptedMock,
        }
    }
}

/// Single in-flight write gate for Moderation & AI automation configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModWriteArea {
    Automation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModWriteTicket {
    seq: u64,
    pub area: ModWriteArea,
    pub subject: Id,
}

#[derive(Debug, Default)]
pub struct ModInFlight {
    next: u64,
    open: Option<ModWriteTicket>,
}

impl ModInFlight {
    pub fn begin(&mut self, area: ModWriteArea, subject: &str) -> Option<ModWriteTicket> {
        if self.open.is_some() {
            return None;
        }
        self.next += 1;
        let ticket = ModWriteTicket {
            seq: self.next,
            area,
            subject: subject.into(),
        };
        self.open = Some(ticket.clone());
        Some(ticket)
    }

    pub fn busy_in(&self, area: ModWriteArea) -> bool {
        self.open.as_ref().is_some_and(|t| t.area == area)
    }

    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    pub fn finish(&mut self, ticket: &ModWriteTicket) -> bool {
        if self.open.as_ref() == Some(ticket) {
            self.open = None;
            true
        } else {
            false
        }
    }
}

/// `DecisionReason` (`services/vink-app/src/domain/moderation.rs`): 1–240 chars, one line.
pub const MAX_DECISION_REASON: usize = 240;

pub fn decision_reason_error(raw: &str) -> Option<&'static str> {
    let text = raw.trim();
    if text.is_empty() {
        Some("Nhập lý do; lý do được ghi vào lịch sử kiểm duyệt.")
    } else if text.chars().count() > MAX_DECISION_REASON {
        Some("Lý do tối đa 240 ký tự.")
    } else if text.chars().any(char::is_control) {
        Some("Lý do chỉ gồm một dòng, không chứa ký tự điều khiển.")
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModOp {
    GetAutomation,
    SetAutomationMode {
        expected_version: i64,
        mode: AutomationMode,
        reason: String,
    },
    SetWorkReviewPolicy {
        expected_version: i64,
        policy: WorkReviewPolicy,
        reason: String,
    },
    SimSetEvaluatorReadiness(EvaluatorReadiness),
    SimSubmitWork {
        simulate_failure: bool,
    },
}

impl ModOp {
    pub fn is_read(&self) -> bool {
        matches!(self, Self::GetAutomation)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModReply {
    Automation(AutomationState),
    SimulatedSubmission {
        automation: AutomationState,
        routed_to_human: bool,
        summary: String,
    },
}
