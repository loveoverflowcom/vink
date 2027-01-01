//! Staff-Admin-only verified email enrichment resolved on demand from Identity (#1445).
//!
//! App never persists email addresses in its PostgreSQL database. Moderator, Product API and
//! public pages never call this helper; `StaffPersonRef` remains free of email.
//! When Identity is unreachable or times out, pending entries degrade to [`MemberEmailStatus::Unavailable`]
//! so the Admin directory, profile and report screens stay usable without substituting UUIDs.

use std::collections::{HashMap, HashSet};
use std::fmt;

use axum::http::request::Parts;
use serde::Serialize;
use uuid::Uuid;

use super::proto::vink::staff::moderation::v1 as pb;
use super::{ApiError, AppState};
use crate::domain::ids::PrincipalId;
use crate::domain::principal::PrincipalKind;
use crate::identity::client::{StaffIdentityEmail, VerifiedEmailError};
use crate::identity::{StaffPresented, presented_staff_credential};
use crate::persistence::moderation::staff as store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum MemberEmailStatus {
    Verified,
    Absent,
    Deleted,
    Unavailable,
}

impl From<MemberEmailStatus> for pb::MemberEmailStatus {
    fn from(status: MemberEmailStatus) -> Self {
        match status {
            MemberEmailStatus::Verified => Self::Verified,
            MemberEmailStatus::Absent => Self::Absent,
            MemberEmailStatus::Deleted => Self::Deleted,
            MemberEmailStatus::Unavailable => Self::Unavailable,
        }
    }
}

/// Resolved email state for one principal. `Debug` redacts the address.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(super) struct ResolvedEmail {
    pub is_bot: bool,
    pub status: MemberEmailStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

impl ResolvedEmail {
    pub const fn deleted() -> Self {
        Self {
            is_bot: false,
            status: MemberEmailStatus::Deleted,
            address: None,
        }
    }

    pub const fn absent() -> Self {
        Self {
            is_bot: false,
            status: MemberEmailStatus::Absent,
            address: None,
        }
    }

    pub const fn unavailable() -> Self {
        Self {
            is_bot: false,
            status: MemberEmailStatus::Unavailable,
            address: None,
        }
    }

    pub fn verified(address: String) -> Self {
        Self {
            is_bot: false,
            status: MemberEmailStatus::Verified,
            address: Some(address),
        }
    }
}

impl fmt::Debug for ResolvedEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedEmail")
            .field("status", &self.status)
            .field("address", &self.address.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// One basis query per page, one RPC, no transaction held while waiting for Identity.
pub(super) async fn resolve_for_staff_admin(
    state: &AppState,
    parts: &Parts,
    actor: PrincipalId,
    principal_ids: &[Uuid],
) -> Result<HashMap<Uuid, ResolvedEmail>, ApiError> {
    let mut out = HashMap::with_capacity(principal_ids.len());
    if principal_ids.is_empty() {
        return Ok(out);
    }
    let basis = store::principal_email_basis(state.vink.store().pool(), principal_ids).await?;
    let mut pending = Vec::with_capacity(principal_ids.len());
    for &principal_id in principal_ids {
        match basis.get(&principal_id) {
            Some((_, standing, _)) if standing == "deleted" => {
                out.insert(principal_id, ResolvedEmail::deleted());
            }
            Some((PrincipalKind::Bot, _, _)) => {
                out.insert(
                    principal_id,
                    ResolvedEmail {
                        is_bot: true,
                        ..ResolvedEmail::absent()
                    },
                );
            }
            Some((_, _, Some(subject_id))) => {
                pending.push((principal_id, subject_id.clone()));
            }
            Some((_, _, None)) | None => {
                out.insert(principal_id, ResolvedEmail::absent());
            }
        }
    }
    if !pending.is_empty() {
        fetch_batch(state, parts, pending, &mut out).await?;
        // The Staff seat may have been revoked while the RPC was in flight.
        let mut conn = state
            .vink
            .store()
            .pool()
            .acquire()
            .await
            .map_err(|_| ApiError::DependencyUnavailable)?;
        crate::persistence::moderation_directory::admin_seat_now(
            &mut conn,
            actor,
            time::OffsetDateTime::now_utc(),
        )
        .await?
        .map_err(|_| ApiError::StaffIneligible)?;
    }
    Ok(out)
}

async fn fetch_batch(
    state: &AppState,
    parts: &Parts,
    pending: Vec<(Uuid, String)>,
    out: &mut HashMap<Uuid, ResolvedEmail>,
) -> Result<(), ApiError> {
    if pending.is_empty() {
        return Ok(());
    }
    let (StaffPresented::Cookie(cookie), Some(staff)) =
        (presented_staff_credential(parts), state.staff.as_ref())
    else {
        for (principal_id, _) in pending {
            out.insert(principal_id, ResolvedEmail::unavailable());
        }
        return Ok(());
    };
    let mut seen = HashSet::with_capacity(pending.len());
    let mut subject_ids = Vec::with_capacity(pending.len());
    for (_, subject_id) in &pending {
        if seen.insert(subject_id.as_str()) {
            subject_ids.push(subject_id.clone());
        }
    }
    match staff
        .client()
        .staff_member_emails(cookie, &subject_ids)
        .await
    {
        Ok(map) => {
            for (principal_id, subject_id) in pending {
                let resolved = match map.get(&subject_id) {
                    Some(StaffIdentityEmail::Verified(address)) => {
                        ResolvedEmail::verified(address.clone())
                    }
                    Some(StaffIdentityEmail::Deleted) => ResolvedEmail::deleted(),
                    Some(StaffIdentityEmail::Absent) => ResolvedEmail::absent(),
                    None => ResolvedEmail::unavailable(),
                };
                out.insert(principal_id, resolved);
            }
            Ok(())
        }
        Err(VerifiedEmailError::CredentialRejected) => Err(ApiError::Unauthenticated),
        Err(VerifiedEmailError::AccountDisabled) => Err(ApiError::StaffIneligible),
        Err(VerifiedEmailError::Call(err)) => {
            tracing::warn!(
                reason = ?err,
                count = subject_ids.len(),
                "staff member email batch unavailable from identity"
            );
            for (principal_id, _) in pending {
                out.insert(principal_id, ResolvedEmail::unavailable());
            }
            Ok(())
        }
    }
}
