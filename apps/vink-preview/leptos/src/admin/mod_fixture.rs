//! Shared constants and initial `[Mẫu]` automation configuration for remaining Admin Preview
//! drafts (PR 05 Works policy & MOD-14 configuration).

use super::mod_model::{AutomationMode, AutomationState, EvaluatorReadiness, WorkReviewPolicy};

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
