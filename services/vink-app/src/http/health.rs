//! Liveness answers "is the process serving HTTP"; readiness answers "can it serve Vink data":
//! the database answers and its history equals the embedded migrations (`pending_migrations`
//! and `diverged` are both not ready) and its restore fence is open (#691 AC-06).

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::AppState;
use crate::domain::moderation::automation::EvaluatorReadiness;
use crate::identity::client::{Authority, CallError};
use crate::persistence::{SchemaState, recovery, role_is_privileged, schema_state};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
}

async fn live() -> Json<Value> {
    Json(json!({ "status": "live" }))
}

/// Integrations that do not exist yet are reported as such, never as healthy.
/// `ai_moderation` names the configured evaluator only: the worker owns the key and the calls.
pub fn integrations(identity: &str, evaluator: EvaluatorReadiness) -> Value {
    json!({
        "ai_moderation": match evaluator {
            EvaluatorReadiness::OpenAiUnqualified => evaluator.as_str(),
            EvaluatorReadiness::NotConfigured | EvaluatorReadiness::Mock536 => "not_implemented",
        },
        "jobs": "none",
        "identity": identity,
    })
}

/// The Identity process as the App sees it. Informational: readiness does not depend on it,
/// because public reading must keep working while Identity is down.
async fn identity_status(state: &AppState) -> &'static str {
    let Some(client) = &state.identity_probe else {
        return "not_configured";
    };
    match tokio::time::timeout(Duration::from_secs(1), client.authority()).await {
        Ok(Ok(Authority::NotConfigured)) | Ok(Err(CallError::NoAuthority)) => "no_authority",
        Ok(Ok(Authority::Available)) => "available",
        Ok(Err(CallError::Unavailable(_))) | Err(_) => "unavailable",
    }
}

async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let pool = state
        .readiness_pool
        .as_ref()
        .unwrap_or_else(|| state.vink.store().pool());
    let probe = tokio::time::timeout(Duration::from_secs(5), async {
        Ok::<_, sqlx::Error>((schema_state(pool).await?, role_is_privileged(pool).await?))
    })
    .await;
    let (schema, privileged) = match probe {
        Ok(Ok((schema, privileged))) => (Some(schema), Some(privileged)),
        Ok(Err(_)) | Err(_) => (None, None),
    };
    // #691 AC-06: a restored copy that may predate a deletion is never ready.
    let recovery = if schema == Some(SchemaState::Current) {
        match tokio::time::timeout(Duration::from_secs(5), recovery::fence(pool)).await {
            Ok(Ok(fence)) => fence.label(),
            Ok(Err(_)) | Err(_) => "unknown",
        }
    } else {
        "unknown"
    };
    let role_ok = privileged == Some(false) || !state.require_restricted_role;
    let ready = schema == Some(SchemaState::Current) && role_ok && recovery == "open";
    let role = match privileged {
        Some(false) => "restricted",
        Some(true) => "privileged",
        None => "unknown",
    };
    let (database, schema) = match schema {
        Some(schema) => ("ok", schema.label()),
        None => ("unavailable", "unknown"),
    };
    let identity = identity_status(&state).await;
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(json!({
            "status": if ready { "ready" } else { "not_ready" },
            "checks": { "database": database, "schema": schema, "role": role, "recovery": recovery },
            "integrations": integrations(identity, state.vink.store().evaluator()),
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_moderation_names_only_a_configured_provider() {
        let label = |evaluator| integrations("available", evaluator)["ai_moderation"].clone();
        for none in [
            EvaluatorReadiness::NotConfigured,
            EvaluatorReadiness::Mock536,
        ] {
            assert_eq!(label(none), "not_implemented");
        }
        assert_eq!(
            label(EvaluatorReadiness::OpenAiUnqualified),
            "openai_moderation_unqualified"
        );
    }
}
