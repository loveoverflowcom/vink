//! The additive tag 4 must be inspected before decoding any legacy login response.
//! The credential, challenge and one-time secrets have no Debug representation here.
use super::*;
use serde_json::json;

const BAD: CallError = CallError::Unavailable(Failure::MalformedResponse);
pub(crate) const METHODS: [&str; 2] = ["totp", "recovery_code"];

pub(super) fn check_verified_method(method: Option<&str>) -> Result<(), CallError> {
    if method.is_some_and(|name| !METHODS.contains(&name)) {
        return Err(BAD);
    }
    Ok(())
}

pub(super) fn pending(
    media: Option<RpcCodec>,
    bytes: &[u8],
    purpose: SessionPurpose,
) -> Result<Option<IssuedChallenge>, CallError> {
    let (handle, expiry, methods, echoed) = match media.ok_or(BAD)? {
        RpcCodec::Protobuf => {
            let Some(p) = rpc_pb::PendingFactorResponse::decode(bytes)
                .map_err(|_| BAD)?
                .second_factor_required
            else {
                return Ok(None);
            };
            (
                p.challenge,
                p.expires_at_rfc3339,
                p.methods,
                decode_proto_purpose(p.purpose).ok_or(BAD)?.to_owned(),
            )
        }
        RpcCodec::Json => {
            #[derive(Deserialize)]
            struct Marker {
                outcome: String,
                methods: Option<Vec<String>>,
                purpose: Option<String>,
            }
            let marker: Marker = serde_json::from_slice(bytes).map_err(|_| BAD)?;
            if marker.outcome != "second_factor_required" {
                return Ok(None);
            }
            if marker.methods.is_none()
                && marker.purpose.is_none()
                && purpose == SessionPurpose::Staff
            {
                // Before TOTP, only Staff password returned an email challenge.
                return Ok(None);
            }
            #[derive(Deserialize)]
            struct Pending {
                #[serde(rename = "outcome")]
                _outcome: String,
                challenge: String,
                expires_at: String,
                methods: Vec<String>,
                purpose: String,
            }
            let p: Pending = serde_json::from_slice(bytes).map_err(|_| BAD)?;
            (p.challenge, p.expires_at, p.methods, p.purpose)
        }
    };
    let expires_at = rfc3339(&expiry).ok_or(BAD)?;
    let now = OffsetDateTime::now_utc();
    if echoed != purpose.as_str()
        || methods.len() != 2
        || !METHODS.iter().all(|m| methods.iter().any(|n| n == m))
        || challenge_handle_id(&handle).is_none()
        || expires_at <= now
        || expires_at > now + time::Duration::minutes(5)
    {
        return Err(BAD);
    }
    Ok(Some(IssuedChallenge { handle, expires_at }))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Proof {
    pub method: String,
    pub code: String,
}

impl From<Proof> for rpc_pb::FactorInput {
    fn from(p: Proof) -> Self {
        Self {
            method: p.method,
            code: p.code,
        }
    }
}

#[derive(Default)]
pub(crate) struct Request<'a> {
    pub credential: Option<&'a str>,
    pub password: Option<String>,
    pub code: Option<String>,
    pub challenge: Option<&'a str>,
    pub factor: Option<Proof>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Unsupported,
    Invalid,
    Used,
    Closed,
    Limited,
    Unauthorized,
    Call(CallError),
}
impl From<CallError> for Error {
    fn from(e: CallError) -> Self {
        Self::Call(e)
    }
}

pub(crate) enum Answer {
    Status {
        enabled_at: Option<OffsetDateTime>,
        remaining: u32,
        has_password: bool,
    },
    Challenge(IssuedChallenge),
    Setup {
        key: String,
        expires_at: OffsetDateTime,
    },
    Codes(Vec<String>),
    Completed,
    Authenticated(IssuedSession),
}

#[derive(Deserialize)]
struct WireAnswer {
    outcome: String,
    key: Option<String>,
    expires_at: Option<String>,
    #[serde(default)]
    recovery_codes: Vec<String>,
    enabled_at: Option<String>,
    remaining: Option<i64>,
    has_password: Option<bool>,
    challenge: Option<String>,
    subject: Option<WireSubject>,
    authenticated_at: Option<String>,
    session: Option<WireIssuedSession>,
    #[serde(default)]
    factors: Vec<String>,
}

fn decode(media: Option<RpcCodec>, bytes: &[u8]) -> Result<WireAnswer, CallError> {
    match media.ok_or(BAD)? {
        RpcCodec::Json => serde_json::from_slice(bytes).map_err(|_| BAD),
        RpcCodec::Protobuf => {
            let p = rpc_pb::FactorResponse::decode(bytes).map_err(|_| BAD)?;
            Ok(WireAnswer {
                outcome: p.outcome,
                key: p.key,
                expires_at: p.expires_at_rfc3339,
                recovery_codes: p.recovery_codes,
                enabled_at: p.enabled_at_rfc3339,
                remaining: p.remaining,
                has_password: p.has_password,
                challenge: p.challenge,
                subject: p.subject.map(|s| WireSubject {
                    authority: s.authority,
                    id: s.id,
                }),
                authenticated_at: p.authenticated_at_rfc3339,
                session: p
                    .session
                    .map(|s| wire_issued_session_from_proto(s).ok_or(BAD))
                    .transpose()?,
                factors: p.factors,
            })
        }
    }
}

fn valid_factors(purpose: SessionPurpose, factors: &[String], submitted: Option<&str>) -> bool {
    let [first, second] = factors else {
        return false;
    };
    (match purpose {
        SessionPurpose::Product => matches!(first.as_str(), "password" | "email_code" | "google"),
        SessionPurpose::Staff => first == "password",
        SessionPurpose::Automation => false,
    }) && METHODS.contains(&second.as_str())
        && Some(second.as_str()) == submitted
}

impl IdentityClient {
    pub(crate) async fn factor(
        &self,
        operation: &'static str,
        purpose: SessionPurpose,
        r: Request<'_>,
    ) -> Result<Answer, Error> {
        purpose.require_session()?;
        let mut json = json!({"operation":operation,"credential":r.credential,"password":r.password,"challenge":r.challenge,"code":r.code,"factor":r.factor});
        json.as_object_mut()
            .expect("factor object")
            .retain(|_, v| !v.is_null());
        let method = r.factor.as_ref().map(|p| p.method.clone());
        let body = self.encode_body(
            json,
            rpc_pb::FactorRequest {
                operation: operation.into(),
                credential: r.credential.map(str::to_owned),
                password: r.password,
                challenge: r.challenge.map(str::to_owned),
                code: r.code,
                factor: r.factor.map(Into::into),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/second-factor",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(
                match (status.as_u16(), error_code(media, &bytes).as_str()) {
                    (404, _) => Error::Unsupported,
                    (422, "invalid_code") => Error::Invalid,
                    (409, "challenge_closed") => Error::Closed,
                    (429, "rate_limited") => Error::Limited,
                    (403, "credential_rejected") => Error::Unauthorized,
                    _ => Error::Call(error_for(status, media, &bytes)),
                },
            );
        }
        let a = decode(media, &bytes)?;
        let now = OffsetDateTime::now_utc();
        if let Some(session) = a.session {
            if operation != "complete"
                || a.outcome != "authenticated"
                || !valid_factors(purpose, &a.factors, method.as_deref())
                || session.expires_at <= now
                || session.purpose.as_deref() != Some(purpose.as_str())
                || !super::super::acceptable(&session.credential)
                || session
                    .credential
                    .starts_with(crate::identity::AUTOMATION_TOKEN_PREFIX)
                || !a.remaining.is_some_and(|n| (0..=10).contains(&n))
                || !a.subject.as_ref().is_some_and(|s| {
                    s.authority == "vink-identity"
                        && Uuid::try_parse(&s.id).is_ok_and(|id| !id.is_nil())
                })
                || !a
                    .authenticated_at
                    .as_deref()
                    .and_then(rfc3339)
                    .is_some_and(|t| {
                        t <= now && t >= now - time::Duration::minutes(5) && t < session.expires_at
                    })
            {
                let cleanup = match session.purpose.as_deref() {
                    Some("staff") => SessionPurpose::Staff,
                    Some("product") => SessionPurpose::Product,
                    _ => purpose,
                };
                let _ = self.revoke_for(&session.credential, cleanup).await;
                return Err(CallError::Unavailable(Failure::FactorsUnconfirmed).into());
            }
            return Ok(Answer::Authenticated(
                self.accept_issued(purpose, a.subject.ok_or(BAD)?, session)
                    .await?,
            ));
        }
        let expiry = || {
            a.expires_at
                .as_deref()
                .and_then(rfc3339)
                .filter(|t| *t > now)
                .ok_or(BAD)
        };
        match (operation, a.outcome.as_str()) {
            ("status", "status") => Ok(Answer::Status {
                enabled_at: a
                    .enabled_at
                    .as_deref()
                    .map(|s| rfc3339(s).ok_or(BAD))
                    .transpose()?,
                remaining: a.remaining.filter(|n| (0..=10).contains(n)).ok_or(BAD)? as u32,
                has_password: a.has_password.ok_or(BAD)?,
            }),
            ("email_challenge", "challenge") => Ok(Answer::Challenge(IssuedChallenge {
                handle: a
                    .challenge
                    .filter(|s| challenge_handle_id(s).is_some())
                    .ok_or(BAD)?,
                expires_at: expiry()?,
            })),
            ("begin" | "rotate", "setup") => Ok(Answer::Setup {
                key: a
                    .key
                    .filter(|k| {
                        k.len() == 32
                            && k.bytes()
                                .all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b))
                    })
                    .ok_or(BAD)?,
                expires_at: expiry()?,
            }),
            ("confirm" | "regenerate", "codes")
                if a.recovery_codes.len() == 10
                    && a.recovery_codes.iter().enumerate().all(|(i, code)| {
                        code.len() == 11
                            && code.bytes().enumerate().all(|(n, b)| {
                                if n == 5 {
                                    b == b'-'
                                } else {
                                    b"23456789abcdefghijkmnpqrstuvwxyz".contains(&b)
                                }
                            })
                            && !a.recovery_codes[..i].contains(code)
                    }) =>
            {
                Ok(Answer::Codes(a.recovery_codes))
            }
            ("confirm" | "cancel_setup" | "disable" | "cancel", "completed") => {
                Ok(Answer::Completed)
            }
            (_, "already_used") => Err(Error::Used),
            _ => Err(BAD.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn factor_session_requires_exactly_the_requested_proofs() {
        use SessionPurpose::{Automation, Product, Staff};
        for (purpose, methods, sent, valid) in [
            (Staff, vec!["password", "totp"], "totp", true),
            (
                Staff,
                vec!["password", "recovery_code"],
                "recovery_code",
                true,
            ),
            (Staff, vec!["password", "recovery_code"], "totp", false),
            (Staff, vec!["password"], "totp", false),
            (Staff, vec!["totp"], "totp", false),
            (
                Staff,
                vec!["password", "totp", "recovery_code"],
                "totp",
                false,
            ),
            (Staff, vec!["email_code", "totp"], "totp", false),
            (Staff, vec!["google", "totp"], "totp", false),
            (Staff, vec!["password", "unknown"], "unknown", false),
            (Staff, vec!["password", "email_code"], "email_code", false),
            (Product, vec!["google", "totp"], "totp", true),
            (
                Product,
                vec!["email_code", "recovery_code"],
                "recovery_code",
                true,
            ),
            (Automation, vec!["password", "totp"], "totp", false),
        ] {
            let factors = methods.iter().map(|m| m.to_string()).collect::<Vec<_>>();
            assert_eq!(
                valid_factors(purpose, &factors, Some(sent)),
                valid,
                "{methods:?}"
            );
        }
    }
}
