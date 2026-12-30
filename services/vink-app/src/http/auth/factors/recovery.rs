//! No subject, handle or cancellation key in a Product response. The
//! membership check happens after the authenticated inspect, never by email.
use super::*;
use crate::identity::client::factor_recovery::{Answer as Outcome, Proofs};
use crate::persistence::moderation::recovery_admission;

const MAIL: &str = "__Host-vink_factor_recovery";

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/two-factor/recovery", get(status))
        .route("/auth/two-factor/recovery/challenges", post(challenge))
        .route("/auth/two-factor/recovery/requests", post(request))
        .route("/auth/two-factor/recovery/complete", post(complete))
        .route("/auth/two-factor/recovery/cancel", post(cancel))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct EmailProof {
    code: String,
}
impl FromProto for EmailProof {
    type Proto = pb::RecoveryCode;
    fn from_proto(p: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self { code: p.code })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cancellation {
    cancel_key: Option<String>,
}
impl FromProto for Cancellation {
    type Proto = pb::CancelRecovery;
    fn from_proto(p: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            cancel_key: p.cancel_key,
        })
    }
}

#[derive(Serialize)]
struct Window {
    outcome: &'static str,
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    ready_at: Option<OffsetDateTime>,
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    expires_at: Option<OffsetDateTime>,
}
impl ToProto for Window {
    type Proto = pb::Recovery;
    fn to_proto(&self) -> Self::Proto {
        pb::Recovery {
            outcome: self.outcome.into(),
            ready_at_rfc3339: self.ready_at.map(rfc3339),
            expires_at_rfc3339: self.expires_at.map(rfc3339),
        }
    }
}

async fn status(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    perform(
        state,
        req,
        "status",
        RateLimit {
            bucket: "factor.recovery.status",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}
async fn challenge(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    perform(
        state,
        req,
        "challenge",
        RateLimit {
            bucket: "factor.recovery.challenge",
            ..SIGN_IN_CHALLENGE
        },
    )
    .await
}
async fn request(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    perform(
        state,
        req,
        "request",
        RateLimit {
            bucket: "factor.recovery.request",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}
async fn complete(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    perform(
        state,
        req,
        "complete",
        RateLimit {
            bucket: "factor.recovery.complete",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}
async fn cancel(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    perform(
        state,
        req,
        "cancel",
        RateLimit {
            bucket: "factor.recovery.cancel",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}

async fn perform(
    state: AppState,
    req: HttpRequest,
    op: &'static str,
    limit: RateLimit,
) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    origin(&state, &parts)?;
    admit(&state, &parts, &limit).await?;
    if parts.uri.query().is_some() {
        return Err(ApiError::CodeRejected);
    }
    let headers = parts.headers.clone();
    let pending = single_cookie(&headers, PENDING).filter(|h| challenge_handle_id(h).is_some());
    let credential = single_cookie(&headers, SESSION_COOKIE).filter(|s| s.starts_with("vink_s1_"));
    let mut proof = Proofs::default();
    let client = state
        .sign_in
        .as_ref()
        .ok_or(ApiError::AuthorityNotConfigured)?;
    let mut guard = None;
    match op {
        "cancel" => {
            let c: Cancellation = wire_json(parts, body).await?;
            if let Some(key) = c.cancel_key {
                challenge_handle_id(&key).ok_or(ApiError::ChallengeClosed)?;
                proof.cancel_key = Some(key);
            } else {
                proof.credential = Some(credential.ok_or(ApiError::Unauthenticated)?)
            }
        }
        "status" => {
            if let Some(p) = pending {
                proof.pending = Some(p)
            } else {
                proof.credential = Some(credential.ok_or(ApiError::Unauthenticated)?)
            }
        }
        _ => {
            sign_in_client(&state)?;
            proof.pending = Some(pending.ok_or(ApiError::ChallengeClosed)?);
            if op != "challenge" {
                let email: EmailProof = wire_json(parts, body).await?;
                proof.code = Some(digits(&email.code)?);
                proof.challenge = Some(
                    single_cookie(&headers, MAIL)
                        .filter(|h| challenge_handle_id(h).is_some())
                        .ok_or(ApiError::CodeRejected)?,
                );
            }
            if op == "request" {
                proof.origin = Some(&state.public_origin)
            }
            let Outcome::Subject(subject) = client
                .factor_recovery(
                    "inspect",
                    Proofs {
                        pending,
                        ..Default::default()
                    },
                )
                .await
                .map_err(refusal)?
            else {
                return Err(ApiError::DependencyUnavailable);
            };
            proof.subject_id = Some(subject);
            let (tx, held) = recovery_admission(state.vink.store().pool(), subject)
                .await
                .map_err(|_| ApiError::DependencyUnavailable)?;
            if held {
                client
                    .factor_recovery(
                        "invalidate",
                        Proofs {
                            subject_id: Some(subject),
                            ..Default::default()
                        },
                    )
                    .await
                    .map_err(refusal)?;
                return Err(ApiError::ChallengeClosed);
            };
            guard = Some(tx);
        }
    }
    let outcome = client.factor_recovery(op, proof).await.map_err(refusal)?;
    if let Some(tx) = guard {
        tx.commit()
            .await
            .map_err(|_| ApiError::DependencyUnavailable)?;
    }
    let mut response = match outcome {
        Outcome::Challenge(c) => {
            let set = cookie(MAIL, &c.handle, "Strict", seconds_until(c.expires_at))
                .ok_or(ApiError::DependencyUnavailable)?;
            (
                StatusCode::ACCEPTED,
                [(header::SET_COOKIE, set)],
                Wired(ChallengeSent {
                    expires_at: c.expires_at,
                }),
            )
                .into_response()
        }
        Outcome::Active(ready, end) => Wired(Window {
            outcome: "active",
            ready_at: Some(ready),
            expires_at: Some(end),
        })
        .into_response(),
        Outcome::Absent => Wired(Window {
            outcome: "absent",
            ready_at: None,
            expires_at: None,
        })
        .into_response(),
        Outcome::Cancelled => StatusCode::NO_CONTENT.into_response(),
        Outcome::Completed => cleared(StatusCode::NO_CONTENT.into_response()),
        Outcome::Subject(_) => return Err(ApiError::DependencyUnavailable),
    };
    if matches!(op, "request" | "complete") {
        response
            .headers_mut()
            .append(header::SET_COOKIE, clear_with_same_site(MAIL, "Strict"));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::proto_fixtures::{assert_pair, json_fixture, request};
    #[test]
    fn recovery_pairs() {
        let ready = time::macros::datetime!(2027-01-08 0:00 UTC);
        assert_pair(
            "auth.recovery.active.json",
            "auth.recovery.active.pb",
            &Window {
                outcome: "active",
                ready_at: Some(ready),
                expires_at: Some(ready + time::Duration::days(7)),
            },
        );
        assert_pair(
            "auth.recovery.absent.json",
            "auth.recovery.absent.pb",
            &Window {
                outcome: "absent",
                ready_at: None,
                expires_at: None,
            },
        );
        let email: EmailProof = request(
            "auth.recovery.proof.pb",
            pb::RecoveryCode {
                code: "123456".into(),
            },
        );
        assert_eq!(
            serde_json::to_value(email).unwrap(),
            json_fixture("auth.recovery.proof.json")
        );
        let cancel: Cancellation = request(
            "auth.recovery.cancel.pb",
            pb::CancelRecovery {
                cancel_key: Some(format!("vink_c1.{}.{}", "1".repeat(32), "A".repeat(43))),
            },
        );
        assert_eq!(
            serde_json::to_value(cancel).unwrap(),
            json_fixture("auth.recovery.cancel.json")
        );
    }
}
