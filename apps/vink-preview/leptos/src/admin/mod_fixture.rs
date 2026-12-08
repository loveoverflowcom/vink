//! Shared constants and initial `[Mẫu]` automation configuration for remaining Admin Preview
//! drafts (PR 05 Works policy & MOD-14 configuration, plus Feedback fixture actor constants).

use super::mod_model::{AutomationMode, AutomationState, EvaluatorReadiness, WorkReviewPolicy};

pub const OTHER_ADMIN_ID: &str = "00000003-0000-4000-8000-000000000003";
pub const MOD_GRANT_ID: &str = "44444444-4444-4444-8444-444444444444";

pub fn initial_automation(paused_scenario: bool) -> AutomationState {
    if paused_scenario {
        AutomationState {
            mode: AutomationMode::Paused,
            version: 2,
            work_review_policy: WorkReviewPolicy::Hybrid,
            evaluator_readiness: EvaluatorReadiness::NotConfigured,
        }
    } else {
        AutomationState {
            mode: AutomationMode::Enabled,
            version: 1,
            work_review_policy: WorkReviewPolicy::Hybrid,
            evaluator_readiness: EvaluatorReadiness::Mock536,
        }
    }
}
