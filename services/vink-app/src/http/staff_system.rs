//! Staff-only operational reads. No records carry free-form text from audit sources.

use axum::extract::{Query, State, rejection::QueryRejection};
use axum::{Router, routing::get};
use serde::Deserialize;

use super::auth::staff::REAUTHENTICATION_WINDOW;
use super::contract::{
    AutomationStateDto, StaffAuditEventDto, StaffAuditPageDto, StaffConfigPostureDto,
    StaffSystemStatusDto,
};
use super::wire::Wired;
use super::{ApiError, AppState, StaffAdmin};
use crate::domain::moderation::system_audit::{AuditFilters, AuditQuery};
use crate::persistence::moderation::system;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/system/audit", get(audit))
        .route("/system/status", get(status))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditParams {
    actor: Option<String>,
    action_kind: Option<String>,
    target_type: Option<String>,
    from: Option<String>,
    until: Option<String>,
    limit: Option<String>,
    cursor: Option<String>,
}

async fn audit(
    State(state): State<AppState>,
    admin: StaffAdmin,
    params: Result<Query<AuditParams>, QueryRejection>,
) -> Result<Wired<StaffAuditPageDto>, ApiError> {
    let Query(params) = params.map_err(|_| ApiError::Validation {
        field: "query",
        message: "invalid audit query".into(),
    })?;
    let page = AuditQuery::parse(
        admin.principal,
        AuditFilters {
            actor: params.actor.as_deref(),
            action_kind: params.action_kind.as_deref(),
            target_type: params.target_type.as_deref(),
            from: params.from.as_deref(),
            until: params.until.as_deref(),
            limit: params.limit.as_deref(),
            cursor: params.cursor.as_deref(),
        },
    )
    .map_err(|field| ApiError::Validation {
        field,
        message: "invalid audit filter or cursor".into(),
    })?;
    let (mut rows, people) =
        system::audit(state.vink.store().pool(), admin.principal, &page).await?;
    let has_next = rows.len() > page.limit;
    rows.truncate(page.limit);
    let next_cursor = rows
        .last()
        .filter(|_| has_next)
        .map(|row| page.cursor_after(row.position()));
    Ok(Wired(StaffAuditPageDto {
        items: rows
            .into_iter()
            .map(|row| StaffAuditEventDto {
                occurred_at: row.occurred_at,
                actor_id: row.actor_id.map(|id| id.to_string()),
                actor: people.get(row.actor_id),
                actor_role: row.actor_role,
                action_kind: row.action_kind,
                target_type: row.target_type,
                target_id: row.target_id.map(|id| id.to_string()),
                related_id: row.related_id.map(|id| id.to_string()),
                target_person: people.get(row.person_id),
                result: row.result,
            })
            .collect(),
        next_cursor,
    }))
}

async fn status(
    State(state): State<AppState>,
    admin: StaffAdmin,
) -> Result<Wired<StaffSystemStatusDto>, ApiError> {
    let store = state.vink.store();
    let (automation, outbox_dead_count) = system::status(store.pool(), admin.principal).await?;
    Ok(Wired(StaffSystemStatusDto {
        automation: AutomationStateDto::new(automation, store.evaluator()),
        outbox_dead_count,
        staff: StaffConfigPostureDto {
            sign_in_enabled: state
                .staff
                .as_ref()
                .is_some_and(|staff| staff.sign_in_enabled()),
            reauthentication_window_seconds: REAUTHENTICATION_WINDOW.whole_seconds(),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::proto_fixtures::{assert_pair, person};

    #[test]
    fn audit_page_names_the_actor_in_both_codecs() {
        let actor = "44444444-4444-4444-8444-444444444444";
        assert_pair(
            "staff.system.audit.json",
            "staff.system.audit.pb",
            &StaffAuditPageDto {
                items: vec![StaffAuditEventDto {
                    occurred_at: time::macros::datetime!(2026-12-04 10:00 UTC),
                    actor_id: Some(actor.into()),
                    actor: Some(person(actor, "Quản trị thử", "quan-tri-thu", None)),
                    actor_role: Some("admin".into()),
                    action_kind: "work_policy_changed".into(),
                    target_type: "automation".into(),
                    target_id: None,
                    related_id: None,
                    target_person: None,
                    result: Some("human".into()),
                }],
                next_cursor: None,
            },
        );
    }
}
