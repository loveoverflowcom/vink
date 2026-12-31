//! Product second factor. No challenge supplied by a request body can choose a ceremony.
use super::*;
mod recovery;
#[cfg(test)]
mod tests;
pub(super) use crate::http::proto::vink::product::factor::v1 as pb;
pub(super) use crate::identity::client::factors::Proof;
use crate::identity::{
    SessionPurpose,
    client::{
        IssuedChallenge,
        factors::{Answer, Error, METHODS, Request},
    },
};
use axum::extract::Request as HttpRequest;

const PENDING: &str = "__Host-vink_second_factor";
const MANAGEMENT: &str = "__Host-vink_factor_verification";

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .merge(recovery::routes())
        .route("/auth/two-factor", get(status))
        .route("/auth/two-factor/verification/challenges", post(challenge))
        .route("/auth/two-factor/setup", post(setup).delete(cancel_setup))
        .route("/auth/two-factor/setup/confirm", post(confirm))
        .route("/auth/two-factor/disable", post(disable))
        .route(
            "/auth/two-factor/recovery-codes/regenerate",
            post(regenerate),
        )
        .route("/auth/two-factor/sign-in/complete", post(complete))
        .route("/auth/two-factor/sign-in", axum::routing::delete(cancel))
}

#[derive(Serialize)]
struct Required {
    outcome: &'static str,
    methods: [&'static str; 2],
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}
impl ToProto for Required {
    type Proto = pb::Required;
    fn to_proto(&self) -> Self::Proto {
        pb::Required {
            outcome: self.outcome.into(),
            methods: self.methods.map(String::from).to_vec(),
            expires_at_rfc3339: rfc3339(self.expires_at),
        }
    }
}

pub(super) fn pending_cookie(challenge: &IssuedChallenge) -> Result<HeaderValue, ApiError> {
    cookie(
        PENDING,
        &challenge.handle,
        "Strict",
        seconds_until(challenge.expires_at),
    )
    .ok_or(ApiError::DependencyUnavailable)
}

pub(super) fn pending(challenge: IssuedChallenge, clear_email: bool) -> Result<Response, ApiError> {
    let mut response = (
        StatusCode::ACCEPTED,
        [(header::SET_COOKIE, pending_cookie(&challenge)?)],
        Wired(Required {
            outcome: "second_factor_required",
            methods: METHODS,
            expires_at: challenge.expires_at,
        }),
    )
        .into_response();
    if clear_email {
        response
            .headers_mut()
            .append(header::SET_COOKIE, clear(CHALLENGE_COOKIE));
    }
    Ok(response)
}

#[derive(Serialize)]
struct Status {
    #[serde(with = "time::serde::rfc3339::option")]
    enabled_at: Option<OffsetDateTime>,
    remaining: u32,
    has_password: bool,
    setup_available: bool,
}
impl ToProto for Status {
    type Proto = pb::Status;
    fn to_proto(&self) -> Self::Proto {
        pb::Status {
            enabled_at_rfc3339: self.enabled_at.map(rfc3339),
            remaining: Some(self.remaining),
            has_password: Some(self.has_password),
            setup_available: Some(self.setup_available),
        }
    }
}
#[derive(Serialize)]
struct Setup {
    key: String,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}
impl ToProto for Setup {
    type Proto = pb::Setup;
    fn to_proto(&self) -> Self::Proto {
        pb::Setup {
            key: self.key.clone(),
            expires_at_rfc3339: rfc3339(self.expires_at),
        }
    }
}
#[derive(Serialize)]
struct Codes {
    recovery_codes: Vec<String>,
}
impl ToProto for Codes {
    type Proto = pb::Codes;
    fn to_proto(&self) -> Self::Proto {
        pb::Codes {
            recovery_codes: self.recovery_codes.clone(),
        }
    }
}
impl From<pb::Proof> for Proof {
    fn from(v: pb::Proof) -> Self {
        Self {
            method: v.method,
            code: v.code,
        }
    }
}
impl FromProto for Proof {
    type Proto = pb::Proof;
    fn from_proto(v: Self::Proto) -> Result<Self, ApiError> {
        Ok(v.into())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManagementProof {
    password: Option<String>,
    email_code: Option<String>,
    factor: Option<Proof>,
}
impl FromProto for ManagementProof {
    type Proto = pb::ManagementProof;
    fn from_proto(v: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            password: v.password,
            email_code: v.email_code,
            factor: v.factor.map(Into::into),
        })
    }
}

fn digits(code: &str) -> Result<String, ApiError> {
    let digits: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()) {
        Ok(digits)
    } else {
        Err(ApiError::CodeRejected)
    }
}

pub(super) fn normalize(proof: Proof) -> Result<Proof, ApiError> {
    let code = match proof.method.as_str() {
        "totp" => digits(&proof.code)?,
        "recovery_code" => {
            let code: String = proof
                .code
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if code.len() != 10
                || !code
                    .bytes()
                    .all(|b| b"23456789abcdefghijkmnpqrstuvwxyz".contains(&b))
            {
                return Err(ApiError::CodeRejected);
            }
            format!("{}-{}", &code[..5], &code[5..])
        }
        _ => return Err(ApiError::CodeRejected),
    };
    Ok(Proof { code, ..proof })
}

pub(super) fn refusal(e: Error) -> ApiError {
    match e {
        Error::Unsupported => ApiError::NotFound,
        Error::Invalid => ApiError::CodeRejected,
        Error::Used => ApiError::CaseConflict("already_used"),
        Error::Closed => ApiError::ChallengeClosed,
        Error::Limited => ApiError::RateLimited {
            retry_after_seconds: None,
        },
        Error::Unauthorized => ApiError::Unauthenticated,
        Error::Call(e) => unavailable(e),
    }
}

/// A write carries exactly the Product origin. A read may omit it, because browsers send no
/// `Origin` on a same-origin `GET`; a foreign or repeated one is refused on every method.
fn origin(state: &AppState, parts: &Parts) -> Result<(), ApiError> {
    let mut origins = parts.headers.get_all(header::ORIGIN).iter();
    let allowed = match origins.next() {
        Some(v) => v.to_str().ok() == Some(state.public_origin.as_ref()),
        None => parts.method.is_safe(),
    };
    if !allowed || origins.next().is_some() {
        return Err(ApiError::Forbidden);
    }
    if parts.headers.contains_key(header::AUTHORIZATION) {
        return Err(ApiError::Unauthenticated);
    }
    Ok(())
}

async fn manage(
    state: AppState,
    req: HttpRequest,
    operation: &'static str,
    limit: RateLimit,
) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    origin(&state, &parts)?;
    if matches!(operation, "setup" | "confirm") && !state.two_factor_setup {
        return Err(ApiError::NotFound);
    }
    let client = state
        .sign_in
        .as_ref()
        .ok_or(ApiError::AuthorityNotConfigured)?;
    admit(&state, &parts, &limit).await?;
    let credential = presented_credential(&parts)
        .filter(|v| !v.starts_with(crate::identity::AUTOMATION_TOKEN_PREFIX))
        .ok_or(ApiError::Unauthenticated)?
        .to_owned();
    let mut request = Request {
        credential: Some(&credential),
        ..Default::default()
    };
    let headers = parts.headers.clone();
    let mut action = operation;
    match operation {
        "setup" | "disable" | "regenerate" => {
            let proof: ManagementProof = wire_json(parts, body).await?;
            match (proof.password, proof.email_code) {
                (Some(password), None) if (1..=4096).contains(&password.len()) => {
                    request.password = Some(password)
                }
                (None, Some(code)) => {
                    request.challenge =
                        Some(single_cookie(&headers, MANAGEMENT).ok_or(ApiError::ChallengeClosed)?);
                    request.code = Some(digits(&code)?);
                }
                _ => return Err(ApiError::CodeRejected),
            }
            request.factor = proof.factor.map(normalize).transpose()?;
            if operation == "setup" {
                action = if request.factor.is_some() {
                    "rotate"
                } else {
                    "begin"
                };
            } else if request.factor.is_none() {
                return Err(ApiError::CodeRejected);
            }
        }
        "confirm" => {
            let proof: CompleteSignInRequest = wire_json(parts, body).await?;
            request.code = Some(digits(&proof.code)?);
        }
        _ => {}
    }
    // Identity verifies this credential as Product and locks it again before committing.
    let answer = client
        .factor(action, SessionPurpose::Product, request)
        .await
        .map_err(refusal)?;
    let mut response = match answer {
        Answer::Status {
            enabled_at,
            remaining,
            has_password,
        } => Wired(Status {
            enabled_at,
            remaining,
            has_password,
            setup_available: state.two_factor_setup,
        })
        .into_response(),
        Answer::Setup { key, expires_at } => Wired(Setup { key, expires_at }).into_response(),
        Answer::Codes(recovery_codes) => Wired(Codes { recovery_codes }).into_response(),
        Answer::Completed => StatusCode::NO_CONTENT.into_response(),
        Answer::Challenge(challenge) => {
            let set = cookie(
                MANAGEMENT,
                &challenge.handle,
                "Strict",
                seconds_until(challenge.expires_at),
            )
            .ok_or(ApiError::DependencyUnavailable)?;
            (
                StatusCode::ACCEPTED,
                [(header::SET_COOKIE, set)],
                Wired(ChallengeSent {
                    expires_at: challenge.expires_at,
                }),
            )
                .into_response()
        }
        Answer::Authenticated(_) => return Err(ApiError::DependencyUnavailable),
    };
    if operation != "email_challenge"
        && operation != "status"
        && single_cookie(&headers, MANAGEMENT).is_some()
    {
        response.headers_mut().append(
            header::SET_COOKIE,
            clear_with_same_site(MANAGEMENT, "Strict"),
        );
    }
    Ok(response)
}

async fn status(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "status",
        RateLimit {
            bucket: "factor.status",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}
async fn challenge(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "email_challenge",
        RateLimit {
            bucket: "factor.email",
            ..SIGN_IN_CHALLENGE
        },
    )
    .await
}
async fn setup(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "setup",
        RateLimit {
            bucket: "factor.setup",
            ..PASSWORD_LOGIN
        },
    )
    .await
}
async fn confirm(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "confirm",
        RateLimit {
            bucket: "factor.confirm",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}
async fn cancel_setup(
    State(state): State<AppState>,
    req: HttpRequest,
) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "cancel_setup",
        RateLimit {
            bucket: "factor.cancel_setup",
            ..SIGN_IN_COMPLETE
        },
    )
    .await
}
async fn disable(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "disable",
        RateLimit {
            bucket: "factor.disable",
            ..PASSWORD_LOGIN
        },
    )
    .await
}
async fn regenerate(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    manage(
        state,
        req,
        "regenerate",
        RateLimit {
            bucket: "factor.regenerate",
            ..PASSWORD_LOGIN
        },
    )
    .await
}

fn cleared(mut response: Response) -> Response {
    response
        .headers_mut()
        .append(header::SET_COOKIE, clear_with_same_site(PENDING, "Strict"));
    response
}

/// A successful logout must also invalidate a first-step proof, even when it was
/// obtained from Google and there is no Product session yet.
pub(super) async fn cancel_for_logout(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<Option<&'static str>, ApiError> {
    let Some(handle) = single_cookie(headers, PENDING) else {
        return Ok(None);
    };
    if challenge_handle_id(handle).is_some() {
        let client = state
            .sign_in
            .as_ref()
            .ok_or(ApiError::AuthorityNotConfigured)?;
        let request = Request {
            challenge: Some(handle),
            ..Default::default()
        };
        match client
            .factor("cancel", SessionPurpose::Product, request)
            .await
        {
            Ok(Answer::Completed) | Err(Error::Closed | Error::Unsupported) => {}
            Err(e) => return Err(refusal(e)),
            _ => return Err(ApiError::DependencyUnavailable),
        }
    }
    Ok(Some(PENDING))
}

async fn finish(state: AppState, req: HttpRequest, cancel: bool) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    origin(&state, &parts)?;
    let client = sign_in_client(&state)?;
    let (operation, bucket) = if cancel {
        ("cancel", "factor.cancel")
    } else {
        ("complete", "factor.complete")
    };
    admit(
        &state,
        &parts,
        &RateLimit {
            bucket,
            ..SIGN_IN_COMPLETE
        },
    )
    .await?;
    let headers = parts.headers.clone();
    let Some(handle) =
        single_cookie(&headers, PENDING).filter(|s| challenge_handle_id(s).is_some())
    else {
        return Ok(cleared(ApiError::ChallengeClosed.into_response()));
    };
    if !cancel && cookie_values(&headers, SESSION_COOKIE).nth(1).is_some() {
        return Err(ApiError::Unauthenticated);
    }
    let factor = if cancel {
        None
    } else {
        Some(normalize(wire_json(parts, body).await?)?)
    };
    let req = Request {
        challenge: Some(handle),
        factor,
        ..Default::default()
    };
    match client.factor(operation, SessionPurpose::Product, req).await {
        Ok(Answer::Completed) => Ok(cleared(StatusCode::NO_CONTENT.into_response())),
        Ok(Answer::Authenticated(session)) => {
            let previous = single_cookie(&headers, SESSION_COOKIE).map(str::to_owned);
            let response =
                establish_session(&state, client, session, previous, Exchange::SecondFactor)
                    .await
                    .unwrap_or_else(IntoResponse::into_response);
            Ok(cleared(response))
        }
        Ok(_) => Err(ApiError::DependencyUnavailable),
        Err(Error::Closed) => Ok(cleared(ApiError::ChallengeClosed.into_response())),
        Err(e) => Err(refusal(e)),
    }
}
async fn complete(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    finish(state, req, false).await
}
async fn cancel(State(state): State<AppState>, req: HttpRequest) -> Result<Response, ApiError> {
    finish(state, req, true).await
}
