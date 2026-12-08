//! Pure synchronous fixture "App" for the remaining PR 05 Works policy & MOD-14 configuration
//! draft in Preview (#882). Moderation queues, cases, appeals and comments graduated to
//! `apps/vink-admin` (#880).

use super::backend::{Failure, Id, Plan};
use super::mod_fixture;
use super::mod_model::*;

pub struct ModBackend {
    pub automation: AutomationState,
    next_seq: u32,
}

impl ModBackend {
    pub fn new(paused_scenario: bool) -> Self {
        Self {
            automation: mod_fixture::initial_automation(paused_scenario),
            next_seq: 500,
        }
    }

    fn fresh_uuid(&mut self, prefix: u32) -> Id {
        self.next_seq += 1;
        format!("{prefix:08x}-0000-4000-8000-{:012x}", self.next_seq)
    }

    pub fn compete(&mut self, request: &ModOp, _now: i64) {
        if matches!(
            request,
            ModOp::SetAutomationMode { .. } | ModOp::SetWorkReviewPolicy { .. }
        ) {
            self.automation.version += 1;
        }
    }

    pub fn apply(
        &mut self,
        request: &ModOp,
        _now: i64,
        recent_ok: bool,
        _plan: Plan,
    ) -> Result<ModReply, Failure> {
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
            ModOp::SimSubmitWork { simulate_failure } => self.sim_submit(*simulate_failure),
        }
    }

    fn sim_submit(&mut self, simulate_failure: bool) -> Result<ModReply, Failure> {
        let wid = self.fresh_uuid(0x0192_f500);

        let route_code = if self.automation.mode == AutomationMode::Paused {
            Some("automation_paused")
        } else if self.automation.work_review_policy == WorkReviewPolicy::Human {
            Some("human_policy")
        } else if simulate_failure {
            Some("retries_exhausted")
        } else if self.automation.evaluator_readiness == EvaluatorReadiness::NotConfigured {
            Some("evaluator_not_configured")
        } else {
            None
        };

        if let Some(code) = route_code {
            Ok(ModReply::SimulatedSubmission {
                automation: self.automation,
                routed_to_human: true,
                summary: format!(
                    "[Mẫu] Gửi bài {wid} → mở ca hàng chờ người duyệt (origin={code}). Không tự duyệt (MOD-06/MOD-14)."
                ),
            })
        } else {
            Ok(ModReply::SimulatedSubmission {
                automation: self.automation,
                routed_to_human: false,
                summary: format!(
                    "[Mẫu] Gửi bài {wid} → định tuyến qua Mock bootstrap #536 (`scripted_mock`, không phải AI thật)."
                ),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::fixture::NOW;

    #[test]
    fn mod14_emergency_stop_runs_without_reauth_while_resume_and_ai_policy_require_it() {
        let mut b = ModBackend::new(false);
        let ModReply::Automation(paused) = b
            .apply(
                &ModOp::SetAutomationMode {
                    expected_version: 1,
                    mode: AutomationMode::Paused,
                    reason: "Dừng khẩn cấp kiểm tra chất lượng".into(),
                },
                NOW,
                false,
                Plan::Normal,
            )
            .expect("MOD-14 emergency stop runs without recent 5-min reauth")
        else {
            panic!()
        };
        assert_eq!(paused.mode, AutomationMode::Paused);
        assert_eq!(paused.work_routing(), WorkRouting::HumanQueue);

        assert_eq!(
            b.apply(
                &ModOp::SetAutomationMode {
                    expected_version: 2,
                    mode: AutomationMode::Enabled,
                    reason: "Bật lại sau kiểm tra".into(),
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
                    expected_version: 2,
                    policy: WorkReviewPolicy::Ai,
                    reason: "Chuyển chế độ AI".into(),
                },
                NOW,
                false,
                Plan::Normal,
            ),
            Err(Failure::Reauth)
        );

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
            routed_to_human, ..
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
}
