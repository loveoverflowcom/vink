//! Staff member directory and the two distinct authority lifecycles.
use super::auth::staff::{self, SensitiveOperation, StaffAdmin};
use super::{ApiError, AppState};
use crate::domain::discussion::moderation::GrantNote;
use crate::domain::ids::PrincipalId;
use crate::identity::{StaffPresented, presented_staff_credential};
use crate::persistence::moderation::staff as store;
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::StatusCode,
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/members", get(members))
        .route("/moderation/groups/{group_id}", get(group))
        .route(
            "/members/{principal_id}/moderator",
            post(appoint).patch(renew).delete(revoke),
        )
        .route("/admin-seats", get(seats).post(add_seat))
        .route("/admin-seats/{principal_id}", delete(remove_seat))
        .route(
            "/admin-seats/{principal_id}/reauth",
            post(staff::start_last_seat),
        )
}

fn invalid(field: &'static str) -> ApiError {
    ApiError::Validation {
        field,
        message: format!("invalid {field}"),
    }
}
fn principal(raw: &str) -> Result<PrincipalId, ApiError> {
    PrincipalId::parse(raw).ok_or(ApiError::NotFound)
}
fn reason(raw: &str) -> Result<GrantNote, ApiError> {
    GrantNote::parse(raw).ok_or_else(|| invalid("reason"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    #[serde(default)]
    q: String,
    cursor: Option<String>,
    limit: Option<u8>,
}
#[derive(Serialize)]
struct Page {
    items: Vec<store::Member>,
    next_cursor: Option<String>,
}

async fn members(
    State(state): State<AppState>,
    admin: StaffAdmin,
    query: Result<Query<Search>, axum::extract::rejection::QueryRejection>,
    request: Request,
) -> Result<Json<Page>, ApiError> {
    let Query(search) = query.map_err(|_| invalid("query"))?;
    let q = search.q.trim();
    let limit = search.limit.unwrap_or(30);
    if !(1..=100).contains(&limit) {
        return Err(invalid("limit"));
    }
    if q.len() > 254 || q.chars().any(char::is_control) {
        return Err(invalid("q"));
    }
    let mut scope = Sha256::new();
    scope.update(b"staff-members-v1");
    scope.update(admin.principal.as_uuid().as_bytes());
    scope.update([limit]);
    scope.update(q.as_bytes());
    let mut prefix: String = scope
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    prefix.push('.');
    let after = search
        .cursor
        .as_deref()
        .map(|raw| {
            raw.strip_prefix(&prefix)
                .and_then(|id| Uuid::parse_str(id).ok())
                .ok_or_else(|| invalid("cursor"))
        })
        .transpose()?;
    let (parts, _) = request.into_parts();
    let email_search = q.contains('@') && !q.starts_with('@');
    let subject = if email_search {
        let StaffPresented::Cookie(cookie) = presented_staff_credential(&parts) else {
            return Err(ApiError::Unauthenticated);
        };
        state
            .staff
            .as_ref()
            .ok_or(ApiError::StaffIneligible)?
            .client()
            .staff_member_by_email(cookie, q)
            .await
            .map_err(|error| match error {
                crate::identity::client::VerifiedEmailError::CredentialRejected => {
                    ApiError::Unauthenticated
                }
                crate::identity::client::VerifiedEmailError::AccountDisabled => {
                    ApiError::StaffIneligible
                }
                crate::identity::client::VerifiedEmailError::Call(_) => {
                    ApiError::DependencyUnavailable
                }
            })?
    } else {
        None
    };
    let mut items = store::members(
        state.vink.store().pool(),
        admin.principal,
        (!email_search).then(|| q.strip_prefix('@').filter(|s| !s.is_empty()).unwrap_or(q)),
        subject.as_ref(),
        after,
        i64::from(limit) + 1,
    )
    .await?;
    let more = items.len() > usize::from(limit);
    items.truncate(usize::from(limit));
    let next_cursor = items
        .last()
        .filter(|_| more)
        .map(|item| format!("{prefix}{}", item.principal_id.simple()));
    Ok(Json(Page { items, next_cursor }))
}

pub(super) async fn list_groups(
    State(state): State<AppState>,
    admin: StaffAdmin,
) -> Result<Json<Vec<store::Group>>, ApiError> {
    Ok(Json(
        store::groups(state.vink.store().pool(), admin.principal, None).await?,
    ))
}
async fn group(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Json<store::Group>, ApiError> {
    let id = Uuid::parse_str(&raw).map_err(|_| ApiError::NotFound)?;
    store::groups(state.vink.store().pool(), admin.principal, Some(id))
        .await?
        .pop()
        .map(Json)
        .ok_or(ApiError::NotFound)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Term {
    reason: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    expires_at: Option<OffsetDateTime>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reason {
    reason: String,
}
#[derive(Serialize)]
struct AppointmentId {
    grant_id: Uuid,
}

async fn change(
    state: AppState,
    admin: StaffAdmin,
    raw: String,
    why: String,
    change: store::Appointment,
) -> Result<AppointmentId, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::GrantChange,
        OffsetDateTime::now_utc(),
    )?;
    let grant_id = store::change_appointment(
        state.vink.store().pool(),
        admin.principal,
        admin.recent_until(),
        principal(&raw)?,
        reason(&why)?,
        change,
    )
    .await?;
    Ok(AppointmentId { grant_id })
}
async fn appoint(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
    body: Result<Json<Term>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<AppointmentId>), ApiError> {
    let b = super::api::json_body(body)?;
    Ok((
        StatusCode::CREATED,
        Json(
            change(
                state,
                admin,
                raw,
                b.reason,
                store::Appointment::Appoint(b.expires_at),
            )
            .await?,
        ),
    ))
}
async fn renew(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
    body: Result<Json<Term>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<AppointmentId>, ApiError> {
    let b = super::api::json_body(body)?;
    change(
        state,
        admin,
        raw,
        b.reason,
        store::Appointment::Renew(b.expires_at),
    )
    .await
    .map(Json)
}
async fn revoke(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
    body: Result<Json<Reason>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let b = super::api::json_body(body)?;
    change(state, admin, raw, b.reason, store::Appointment::Revoke).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct Seat {
    principal_id: Uuid,
    display_name: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}
async fn seats(
    State(state): State<AppState>,
    admin: StaffAdmin,
) -> Result<Json<Vec<Seat>>, ApiError> {
    Ok(Json(
        store::seats(state.vink.store().pool(), admin.principal)
            .await?
            .into_iter()
            .map(|s| Seat {
                principal_id: s.principal_id.as_uuid(),
                display_name: s.display_name,
                created_at: s.created_at,
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    principal_id: Uuid,
    reason: String,
}
async fn add_seat(
    State(state): State<AppState>,
    admin: StaffAdmin,
    body: Result<Json<Add>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::AdminSeatChange,
        OffsetDateTime::now_utc(),
    )?;
    let b = super::api::json_body(body)?;
    store::change_seat(
        state.vink.store().pool(),
        admin.principal,
        admin.recent_until(),
        PrincipalId::from_uuid(b.principal_id),
        reason(&b.reason)?,
        store::SeatChange::Add,
    )
    .await?;
    Ok(StatusCode::CREATED)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    reason: String,
    #[serde(default)]
    confirm_last_seat_revocation: bool,
    code: Option<String>,
}
async fn remove_seat(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
    request: Request,
) -> Result<StatusCode, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::AdminSeatChange,
        OffsetDateTime::now_utc(),
    )?;
    let target = principal(&raw)?;
    let (parts, body) = request.into_parts();
    let session = staff::staff_digest(&parts)?;
    let b: Remove = super::auth::json(parts.clone(), body).await?;
    let reason = reason(&b.reason)?;
    let proof = if let Some(code) = b.code {
        if !b.confirm_last_seat_revocation {
            return Err(ApiError::CaseConflict("last_seat_confirmation_required"));
        }
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("code"));
        }
        Some(staff::last_seat_proof(&state, admin, target, &session, &parts, &code).await?)
    } else {
        None
    };
    store::change_seat(
        state.vink.store().pool(),
        admin.principal,
        admin.recent_until(),
        target,
        reason,
        store::SeatChange::Remove {
            confirmed: b.confirm_last_seat_revocation,
            session_digest: session,
            proof,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, to_value};

    #[test]
    fn staff_authority_resource_fixtures_match_provider() {
        fn fixture(name: &str) -> Value {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("contracts/http/v1/fixtures")
                .join(name);
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        }
        let refusal = ApiError::CaseConflict("last_seat_confirmation_required").envelope();
        assert_eq!(
            to_value(refusal).unwrap(),
            fixture("error.last_seat_confirmation_required.json")
        );
        let principal_id = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
        let group_id = Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap();
        let grant_id = Uuid::parse_str("44444444-4444-4444-8444-444444444444").unwrap();
        let page = Page {
            items: vec![store::Member {
                principal_id,
                display_name: "Thành viên thử".into(),
                handle: Some("thanh-vien-thu".into()),
                standing: "active".into(),
                admin_seat: false,
                is_moderator: true,
                appointment_id: Some(grant_id),
                appointment_expires_at: None,
                grant_ids: vec![grant_id],
                group_ids: vec![group_id],
            }],
            next_cursor: None,
        };
        let group = store::Group {
            group_id,
            name: "Nhóm thử".into(),
            members: vec![principal_id],
        };
        assert_eq!(to_value(page).unwrap(), fixture("staff.members.page.json"));
        assert_eq!(
            to_value(&group).unwrap(),
            fixture("staff.moderation.group.json")
        );
        assert_eq!(
            to_value([group]).unwrap(),
            fixture("staff.moderation.groups.json")
        );
        assert_eq!(
            to_value(AppointmentId { grant_id }).unwrap(),
            fixture("staff.moderator.appointed.json")
        );
        let created_at = time::macros::datetime!(2026-12-04 04:00 UTC);
        assert_eq!(
            to_value([Seat {
                principal_id,
                display_name: "Quản trị thử".into(),
                created_at
            }])
            .unwrap(),
            fixture("staff.admin_seats.json")
        );
    }
}
