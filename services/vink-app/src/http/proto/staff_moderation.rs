//! Explicit projections of operational Staff DTOs.

use super::rfc3339;
use super::vink::staff::moderation::v1 as pb;
use crate::application::moderation::StaffPerson;
use crate::http::ApiError;
use crate::http::contract::{
    AutomationStateDto, SetAutomationModeReq, StaffAuditPageDto, StaffSystemStatusDto,
};
use crate::http::wire::{FromProto, ToProto, required};

impl FromProto for SetAutomationModeReq {
    type Proto = pb::AutomationChange;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        use pb::automation_change::Change;
        let invalid = |field| ApiError::Validation {
            field,
            message: format!("invalid {field}"),
        };
        let (mode, work_review_policy) = match required(value.change, "mode")? {
            Change::Mode(raw) => {
                let mode = match pb::AutomationMode::try_from(raw) {
                    Ok(pb::AutomationMode::Enabled) => "enabled",
                    Ok(pb::AutomationMode::Paused) => "paused",
                    _ => return Err(invalid("mode")),
                };
                (Some(mode.into()), None)
            }
            Change::WorkReviewPolicy(raw) => {
                let policy = match pb::WorkReviewPolicy::try_from(raw) {
                    Ok(pb::WorkReviewPolicy::Ai) => "ai",
                    Ok(pb::WorkReviewPolicy::Human) => "human",
                    Ok(pb::WorkReviewPolicy::Hybrid) => "hybrid",
                    _ => return Err(invalid("work_review_policy")),
                };
                (None, Some(policy.into()))
            }
        };
        Ok(Self {
            expected_version: required(value.expected_version, "expected_version")?,
            mode,
            work_review_policy,
            reason: value.reason,
        })
    }
}

impl ToProto for AutomationStateDto {
    type Proto = pb::AutomationState;

    fn to_proto(&self) -> Self::Proto {
        pb::AutomationState {
            mode: self.mode.into(),
            version: self.version,
            work_review_policy: self.work_review_policy.into(),
            evaluator_readiness: self.evaluator_readiness.into(),
            work_routing: self.work_routing.into(),
        }
    }
}

impl From<&StaffPerson> for pb::StaffPersonRef {
    fn from(person: &StaffPerson) -> Self {
        Self {
            principal_id: person.principal_id.to_string(),
            display_name: person.display_name.clone(),
            handle: person.handle.clone(),
            avatar: person.avatar.as_ref().map(Into::into),
            standing: person.standing.clone(),
        }
    }
}

impl ToProto for StaffAuditPageDto {
    type Proto = pb::AuditPage;

    fn to_proto(&self) -> Self::Proto {
        pb::AuditPage {
            items: self
                .items
                .iter()
                .map(|item| pb::AuditEvent {
                    occurred_at: rfc3339(item.occurred_at),
                    actor_id: item.actor_id.clone(),
                    action_kind: item.action_kind.clone(),
                    target_type: item.target_type.clone(),
                    target_id: item.target_id.clone(),
                    related_id: item.related_id.clone(),
                    result: item.result.clone(),
                    actor: item.actor.as_ref().map(Into::into),
                    actor_role: item.actor_role.clone(),
                    target_person: item.target_person.as_ref().map(Into::into),
                })
                .collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for StaffSystemStatusDto {
    type Proto = pb::SystemStatus;

    fn to_proto(&self) -> Self::Proto {
        pb::SystemStatus {
            automation: Some(self.automation.to_proto()),
            outbox_dead_count: self.outbox_dead_count,
            staff: Some(pb::StaffPosture {
                sign_in_enabled: self.staff.sign_in_enabled,
                reauthentication_window_seconds: self.staff.reauthentication_window_seconds,
            }),
        }
    }
}
