//! Staff member directory and the two distinct authority lifecycles.
use super::api::wire_body;
use super::auth::staff::{self, SensitiveOperation, StaffAdmin};
use super::proto::{rfc3339, vink::staff::moderation::v1 as pb};
use super::staff_emails::{self, MemberEmailStatus, ResolvedEmail};
use super::wire::{
    FromProto, ToProto, WireBody, WireBodyRejection, Wired, required, required_uuid,
};
use super::{ApiError, AppState};
use crate::application::profile::AvatarRef;
use crate::domain::discussion::moderation::GrantNote;
use crate::domain::ids::PrincipalId;
use crate::identity::{StaffPresented, presented_staff_credential};
use crate::persistence::moderation::staff as store;
use axum::{
    Router,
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
        .route("/members/{principal_id}", get(member))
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

/// Staff Admin projection of a member with on-demand email state from Identity.
/// Intentionally omits `Debug` so verified email addresses are never printed accidentally.
#[derive(Serialize)]
struct MemberDto {
    #[serde(flatten)]
    member: store::Member,
    #[serde(skip_serializing_if = "Option::is_none")]
    verified_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email_status: Option<MemberEmailStatus>,
}

impl MemberDto {
    fn with_email(member: store::Member, email: ResolvedEmail) -> Self {
        Self {
            member,
            verified_email: email.address,
            email_status: Some(email.status),
        }
    }
}

#[derive(Serialize)]
struct Page {
    items: Vec<MemberDto>,
    next_cursor: Option<String>,
}

async fn members(
    State(state): State<AppState>,
    admin: StaffAdmin,
    query: Result<Query<Search>, axum::extract::rejection::QueryRejection>,
    request: Request,
) -> Result<Wired<Page>, ApiError> {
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
    let mut rows = store::members(
        state.vink.store().pool(),
        admin.principal,
        (!email_search).then(|| q.strip_prefix('@').filter(|s| !s.is_empty()).unwrap_or(q)),
        subject.as_ref(),
        after,
        i64::from(limit) + 1,
    )
    .await?;
    let more = rows.len() > usize::from(limit);
    rows.truncate(usize::from(limit));
    let next_cursor = rows
        .last()
        .filter(|_| more)
        .map(|item| format!("{prefix}{}", item.principal_id.simple()));
    let targets: Vec<_> = rows.iter().map(|m| m.principal_id).collect();
    let mut emails =
        staff_emails::resolve_for_staff_admin(&state, &parts, admin.principal, &targets).await?;
    let items = rows
        .into_iter()
        .map(|member| {
            let email = emails
                .remove(&member.principal_id)
                .unwrap_or_else(ResolvedEmail::unavailable);
            MemberDto::with_email(member, email)
        })
        .collect();
    Ok(Wired(Page { items, next_cursor }))
}

async fn member(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Wired<MemberDto>, ApiError> {
    let (parts, _) = request.into_parts();
    let member = store::member(state.vink.store().pool(), admin.principal, principal(&raw)?)
        .await?
        .ok_or(ApiError::NotFound)?;
    let mut emails = staff_emails::resolve_for_staff_admin(
        &state,
        &parts,
        admin.principal,
        &[member.principal_id],
    )
    .await?;
    let email = emails
        .remove(&member.principal_id)
        .unwrap_or_else(ResolvedEmail::unavailable);
    Ok(Wired(MemberDto::with_email(member, email)))
}

pub(super) async fn list_groups(
    State(state): State<AppState>,
    admin: StaffAdmin,
) -> Result<Wired<Vec<store::Group>>, ApiError> {
    Ok(Wired(
        store::groups(state.vink.store().pool(), admin.principal, None).await?,
    ))
}
async fn group(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<store::Group>, ApiError> {
    let id = Uuid::parse_str(&raw).map_err(|_| ApiError::NotFound)?;
    store::groups(state.vink.store().pool(), admin.principal, Some(id))
        .await?
        .pop()
        .map(Wired)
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
    body: Result<WireBody<Term>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<AppointmentId>), ApiError> {
    let b = wire_body(body)?;
    Ok((
        StatusCode::CREATED,
        Wired(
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
    body: Result<WireBody<Term>, WireBodyRejection>,
) -> Result<Wired<AppointmentId>, ApiError> {
    let b = wire_body(body)?;
    change(
        state,
        admin,
        raw,
        b.reason,
        store::Appointment::Renew(b.expires_at),
    )
    .await
    .map(Wired)
}
async fn revoke(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
    body: Result<WireBody<Reason>, WireBodyRejection>,
) -> Result<StatusCode, ApiError> {
    let b = wire_body(body)?;
    change(state, admin, raw, b.reason, store::Appointment::Revoke).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct Seat {
    principal_id: Uuid,
    display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    avatar: Option<AvatarRef>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}
async fn seats(
    State(state): State<AppState>,
    admin: StaffAdmin,
) -> Result<Wired<Vec<Seat>>, ApiError> {
    Ok(Wired(
        store::seats(state.vink.store().pool(), admin.principal)
            .await?
            .into_iter()
            .map(|(person, created_at)| Seat {
                principal_id: person.principal_id,
                display_name: person.display_name,
                handle: person.handle,
                avatar: person.avatar,
                created_at,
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
    body: Result<WireBody<Add>, WireBodyRejection>,
) -> Result<StatusCode, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::AdminSeatChange,
        OffsetDateTime::now_utc(),
    )?;
    let b = wire_body(body)?;
    store::change_seat(
        state.vink.store().pool(),
        admin.principal,
        admin.recent_until(),
        PrincipalId::from_uuid(b.principal_id),
        reason(&b.reason)?,
        store::SeatChange::Add(
            state
                .staff
                .as_ref()
                .ok_or(ApiError::StaffIneligible)?
                .client(),
        ),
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
    let b: Remove = super::auth::wire_json(parts.clone(), body).await?;
    let reason = reason(&b.reason)?;
    let proof = if let Some(code) = b.code {
        if !b.confirm_last_seat_revocation {
            return Err(ApiError::CaseConflict("last_seat_confirmation_required"));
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

impl ToProto for MemberDto {
    type Proto = pb::Member;

    fn to_proto(&self) -> Self::Proto {
        pb::Member {
            principal_id: self.member.principal_id.to_string(),
            display_name: self.member.display_name.clone(),
            handle: self.member.handle.clone(),
            standing: self.member.standing.clone(),
            admin_seat: self.member.admin_seat,
            is_moderator: self.member.is_moderator,
            appointment_id: self.member.appointment_id.map(|id| id.to_string()),
            appointment_expires_at: self.member.appointment_expires_at.map(rfc3339),
            grant_ids: self
                .member
                .grant_ids
                .iter()
                .map(ToString::to_string)
                .collect(),
            group_ids: self
                .member
                .group_ids
                .iter()
                .map(ToString::to_string)
                .collect(),
            avatar: self.member.avatar.as_ref().map(Into::into),
            account_kind: Some(self.member.account_kind.as_str().to_owned()),
            verified_email: self.verified_email.clone(),
            email_status: self
                .email_status
                .map(|status| pb::MemberEmailStatus::from(status) as i32),
        }
    }
}

impl ToProto for Page {
    type Proto = pb::MemberPage;

    fn to_proto(&self) -> Self::Proto {
        pb::MemberPage {
            items: self.items.iter().map(ToProto::to_proto).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for store::Group {
    type Proto = pb::Group;

    fn to_proto(&self) -> Self::Proto {
        pb::Group {
            group_id: self.group_id.to_string(),
            name: self.name.clone(),
            members: self.members.iter().map(ToString::to_string).collect(),
        }
    }
}

impl ToProto for Vec<store::Group> {
    type Proto = pb::Groups;

    fn to_proto(&self) -> Self::Proto {
        pb::Groups {
            items: self.iter().map(ToProto::to_proto).collect(),
        }
    }
}

impl FromProto for Term {
    type Proto = pb::AppointmentTerm;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        let expires_at = value
            .expires_at
            .as_deref()
            .map(|value| {
                OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
            })
            .transpose()
            .map_err(|_| invalid("expires_at"))?;
        Ok(Self {
            reason: required(value.reason, "reason")?,
            expires_at,
        })
    }
}

impl FromProto for Reason {
    type Proto = pb::Reason;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            reason: required(value.reason, "reason")?,
        })
    }
}

impl ToProto for AppointmentId {
    type Proto = pb::AppointmentId;

    fn to_proto(&self) -> Self::Proto {
        pb::AppointmentId {
            grant_id: self.grant_id.to_string(),
        }
    }
}

impl ToProto for Vec<Seat> {
    type Proto = pb::Seats;

    fn to_proto(&self) -> Self::Proto {
        pb::Seats {
            items: self
                .iter()
                .map(|seat| pb::Seat {
                    principal_id: seat.principal_id.to_string(),
                    display_name: seat.display_name.clone(),
                    created_at: rfc3339(seat.created_at),
                    handle: seat.handle.clone(),
                    avatar: seat.avatar.as_ref().map(Into::into),
                })
                .collect(),
        }
    }
}

impl FromProto for Add {
    type Proto = pb::SeatAdd;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            principal_id: required_uuid(value.principal_id, "principal_id")?,
            reason: required(value.reason, "reason")?,
        })
    }
}

impl FromProto for Remove {
    type Proto = pb::SeatRemove;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            reason: required(value.reason, "reason")?,
            confirm_last_seat_revocation: value.confirm_last_seat_revocation,
            code: value.code,
        })
    }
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
        use crate::http::proto_fixtures::{assert_pair, avatar};
        let member = || store::Member {
            principal_id,
            account_kind: crate::domain::principal::PrincipalKind::Member,
            display_name: "Thành viên thử".into(),
            handle: Some("thanh-vien-thu".into()),
            avatar: Some(avatar()),
            standing: "active".into(),
            admin_seat: false,
            is_moderator: true,
            appointment_id: Some(grant_id),
            appointment_expires_at: None,
            grant_ids: vec![grant_id],
            group_ids: vec![group_id],
        };
        let member_dto = || {
            MemberDto::with_email(
                member(),
                ResolvedEmail::verified("thanh-vien-thu@example.test".into()),
            )
        };
        let group = store::Group {
            group_id,
            name: "Nhóm thử".into(),
            members: vec![principal_id],
        };
        assert_pair(
            "staff.members.page.json",
            "staff.members.page.pb",
            &Page {
                items: vec![member_dto()],
                next_cursor: None,
            },
        );
        assert_pair("staff.member.json", "staff.member.pb", &member_dto());
        assert_pair(
            "staff.member.deleted.json",
            "staff.member.deleted.pb",
            &MemberDto::with_email(
                store::Member {
                    principal_id: Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
                    account_kind: crate::domain::principal::PrincipalKind::Member,
                    display_name: crate::application::profile::DELETED_AUTHOR_LABEL.into(),
                    handle: None,
                    avatar: None,
                    standing: "deleted".into(),
                    admin_seat: false,
                    is_moderator: false,
                    appointment_id: None,
                    appointment_expires_at: None,
                    grant_ids: vec![],
                    group_ids: vec![],
                },
                ResolvedEmail::deleted(),
            ),
        );
        assert_pair(
            "staff.member.bot.json",
            "staff.member.bot.pb",
            &MemberDto::with_email(
                store::Member {
                    principal_id: Uuid::parse_str("55555555-5555-4555-8555-555555555555").unwrap(),
                    account_kind: crate::domain::principal::PrincipalKind::Bot,
                    display_name: "Gợi Chuyện".into(),
                    handle: Some("goi-chuyen-bot1".into()),
                    avatar: None,
                    standing: "active".into(),
                    admin_seat: false,
                    is_moderator: false,
                    appointment_id: None,
                    appointment_expires_at: None,
                    grant_ids: vec![],
                    group_ids: vec![],
                },
                ResolvedEmail::absent(),
            ),
        );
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
        assert_pair(
            "staff.admin_seats.json",
            "staff.admin_seats.pb",
            &vec![Seat {
                principal_id,
                display_name: "Quản trị thử".into(),
                handle: Some("quan-tri-thu".into()),
                avatar: Some(avatar()),
                created_at: time::macros::datetime!(2026-12-04 04:00 UTC),
            }],
        );
    }
}
