//! V1 factor operations share an additive pending outcome across login methods.
//! Serialize only at this private, no-store boundary.
use super::*;
use crate::contract::{FactorInput, FactorRequest};
use crate::outcome::{FactorOutcome as Answer, PendingFactor};
use crate::proto::{format_rfc3339 as timestamp, opt_bounded, req_credential};
use rpc_pb as pb;

impl TryFrom<pb::FactorInput> for FactorInput {
    type Error = ContractError;
    fn try_from(v: pb::FactorInput) -> Result<Self, Self::Error> {
        Ok(Self {
            method: serde_json::from_value(Value::String(v.method))
                .map_err(|_| ContractError::MalformedRequest)?,
            code: v
                .code
                .try_into()
                .map_err(|_| ContractError::MalformedRequest)?,
        })
    }
}
impl TryFrom<pb::FactorRequest> for FactorRequest {
    type Error = ContractError;
    fn try_from(v: pb::FactorRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            operation: serde_json::from_value(Value::String(v.operation))
                .map_err(|_| ContractError::MalformedRequest)?,
            credential: v.credential.map(|s| req_credential(Some(s))).transpose()?,
            password: opt_bounded(v.password)?,
            challenge: opt_bounded(v.challenge)?,
            code: opt_bounded(v.code)?,
            factor: v.factor.map(TryInto::try_into).transpose()?,
        })
    }
}

pub(super) fn verified(answer: &VerifyCredentialResponse) -> pb::FactorVerificationResponse {
    let mut result = pb::FactorVerificationResponse::default();
    match answer {
        VerifyCredentialResponse::Authenticated {
            subject,
            authenticated_at,
            session,
        } => {
            result.authenticated = Some(pb::FactorVerified {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: timestamp(*authenticated_at),
                session: session.as_ref().map(|s| pb::FactorSessionFacts {
                    id: s.id.clone(),
                    expires_at_rfc3339: timestamp(s.expires_at),
                    purpose: s.purpose.map(|p| pb::SessionPurpose::from(p) as i32),
                    second_factor: s.second_factor.clone(),
                }),
            })
        }
        VerifyCredentialResponse::Rejected { reason } => {
            result.rejected = Some(pb::VerifyCredentialRejected {
                reason: reason.map(|r| pb::CredentialRejection::from(r) as i32),
            })
        }
    }
    result
}

pub(super) fn required(
    format: wire::WireFormat,
    p: PendingFactor,
    purpose: SessionPurpose,
) -> Response {
    let pending = pb::PendingFactor {
        challenge: p.handle.encode(),
        expires_at_rfc3339: timestamp(p.expires_at),
        methods: vec!["totp".into(), "recovery_code".into()],
        purpose: pb::SessionPurpose::from(purpose) as i32,
    };
    let json = json!({"outcome":"second_factor_required","challenge":pending.challenge,"expires_at":pending.expires_at_rfc3339,"methods":pending.methods,"purpose":purpose});
    wire::encode_success(StatusCode::OK, format, &json, |_| {
        pb::PendingFactorResponse {
            second_factor_required: Some(pending),
        }
    })
}

pub(super) async fn perform(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let req: FactorRequest = wire::read_body_with_limit::<FactorRequest, pb::FactorRequest, _>(
            &headers,
            body,
            MAX_PASSWORD_BODY_BYTES,
            TryInto::try_into,
        )
        .await?;
        let result = state.inner.authority.factor_request(&req).await?;
        encode(format, result)
    })
    .await
}

fn encode(format: wire::WireFormat, result: Answer) -> Result<Response, ContractError> {
    let mut pb = pb::FactorResponse::default();
    let mut json = json!({});
    let outcome = match result {
        Answer::Status {
            enabled_at,
            remaining,
            has_password,
        } => {
            pb.enabled_at_rfc3339 = enabled_at.map(timestamp);
            pb.remaining = Some(remaining);
            pb.has_password = Some(has_password);
            json = json!({"enabled_at":pb.enabled_at_rfc3339,"remaining":remaining,"has_password":has_password});
            "status"
        }
        Answer::Setup { key, expires_at } => {
            pb.key = Some(key);
            pb.expires_at_rfc3339 = Some(timestamp(expires_at));
            json = json!({"key":pb.key,"expires_at":pb.expires_at_rfc3339});
            "setup"
        }
        Answer::Codes(codes) => {
            pb.recovery_codes = codes;
            json = json!({"recovery_codes":pb.recovery_codes});
            "codes"
        }
        Answer::Challenge(handle, expires) => {
            pb.challenge = Some(handle.encode());
            pb.expires_at_rfc3339 = Some(timestamp(expires));
            json = json!({"challenge":pb.challenge,"expires_at":pb.expires_at_rfc3339});
            "challenge"
        }
        Answer::SignedIn {
            session,
            first,
            second,
            remaining,
        } => {
            let subject = subject(session.account_id);
            let issued = issued_session(&session);
            let first = match first.as_str() {
                "staff" => "password",
                "google_link" => "google",
                s => s,
            };
            pb.factors = vec![first.into(), second.label().into()];
            pb.subject = Some((&subject).into());
            pb.authenticated_at_rfc3339 = Some(timestamp(session.authenticated_at));
            pb.session = Some((&issued).into());
            pb.remaining = Some(remaining);
            json = json!({"subject":subject,"authenticated_at":pb.authenticated_at_rfc3339,"session":issued,"factors":pb.factors,"remaining":remaining});
            "authenticated"
        }
        Answer::Completed => "completed",
        Answer::Reused => "already_used",
        Answer::Invalid => return Err(ContractError::InvalidCode),
        Answer::Unauthorized => return Err(ContractError::CredentialRejected),
        Answer::Closed => return Err(ContractError::ChallengeClosed),
        Answer::Throttled => return Err(ContractError::RateLimited),
    };
    pb.outcome = outcome.to_owned();
    json["outcome"] = json!(outcome);
    Ok(wire::encode_success(StatusCode::OK, format, &json, |_| pb))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::credential::{SecondMethod, SessionCredential};
    use http_body_util::BodyExt;
    use prost::Message;
    use uuid::Uuid;
    use wire::WireFormat::{Json, Protobuf};

    pub(in crate::http) fn golden(name: &str, json: Value, pb: &[u8]) {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/rpc/v1/fixtures");
        let j = path.join(format!("factor.{name}.json"));
        let p = path.join(format!("factor.{name}.pb"));
        if std::env::var_os("VINK_WRITE_PB_FIXTURES").is_some() {
            std::fs::write(
                &j,
                format!("{}\n", serde_json::to_string_pretty(&json).unwrap()),
            )
            .unwrap();
            std::fs::write(&p, pb).unwrap();
        }
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(j).unwrap()).unwrap(),
            json
        );
        assert!(!pb.is_empty());
        assert_eq!(std::fs::read(p).unwrap(), pb);
    }

    async fn body(res: Response) -> Vec<u8> {
        assert_eq!(res.headers()["cache-control"], "no-store");
        res.into_body().collect().await.unwrap().to_bytes().to_vec()
    }

    #[tokio::test]
    async fn golden_factor_contract() {
        let handle = ChallengeHandle::parse(&format!(
            "vink_c1.{}.{}",
            Uuid::from_u128(1).simple(),
            "A".repeat(43)
        ))
        .unwrap();
        let now = time::macros::datetime!(2026-12-30 11:00 UTC);
        let req = pb::FactorRequest {
            operation: "complete".into(),
            challenge: Some(handle.encode()),
            factor: Some(pb::FactorInput {
                method: "recovery_code".into(),
                code: "abcde-fghij".into(),
            }),
            ..Default::default()
        };
        let canonical = json!({"operation":"complete","challenge":handle.encode(),"factor":{"method":"recovery_code","code":"abcde-fghij"}});
        golden("request", canonical.clone(), &req.encode_to_vec());
        let input: FactorRequest = serde_json::from_value(canonical).unwrap();
        let decoded: FactorRequest = req.clone().try_into().unwrap();
        assert_eq!(input.operation, decoded.operation);
        let display = format!("{req:?} {input:?} {decoded:?}");
        assert!(!display.contains("abcde") && !display.contains("vink_c1"));
        let callback = pb::GoogleCompleteRequest {
            handle: Some(handle.encode()),
            state: Some("private-state".into()),
            result: Some(pb::google_complete_request::Result::Code(
                "private-code".into(),
            )),
        };
        assert_eq!(format!("{callback:?}"), "GoogleCompleteRequest(<redacted>)");
        let pending = |fmt| {
            required(
                fmt,
                PendingFactor {
                    handle: handle.clone(),
                    expires_at: now,
                },
                SessionPurpose::Product,
            )
        };
        let bytes = body(pending(Protobuf)).await;
        golden(
            "required",
            serde_json::from_slice(&body(pending(Json)).await).unwrap(),
            &bytes,
        );
        assert!(
            pb::PendingFactorResponse::decode(bytes.as_slice())
                .unwrap()
                .second_factor_required
                .is_some()
        );
        assert!(
            pb::SignInPasswordResponse::decode(bytes.as_slice())
                .unwrap()
                .outcome
                .is_none()
        );
        assert!(
            pb::SignInResponse::decode(bytes.as_slice())
                .unwrap()
                .outcome
                .is_none()
        );
        assert!(
            pb::GoogleCompleteResponse::decode(bytes.as_slice())
                .unwrap()
                .outcome
                .is_none()
        );
        assert!(
            pb::GoogleLinkCompleteResponse::decode(bytes.as_slice())
                .unwrap()
                .outcome
                .is_none()
        );
        for name in [
            "response",
            "setup",
            "codes",
            "status",
            "challenge",
            "authenticated",
            "used",
        ] {
            let result = || match name {
                "setup" => Answer::Setup {
                    key: "BASE32FIXTURE".into(),
                    expires_at: now,
                },
                "codes" => Answer::Codes(
                    (0..10)
                        .map(|i| format!("abcde-fghi{}", char::from(b'a' + i)))
                        .collect(),
                ),
                "status" => Answer::Status {
                    enabled_at: Some(now),
                    remaining: 3,
                    has_password: true,
                },
                "challenge" => Answer::Challenge(handle.clone(), now),
                "authenticated" => Answer::SignedIn {
                    first: "password".into(),
                    second: SecondMethod::RecoveryCode,
                    remaining: 2,
                    session: NewSession {
                        account_id: Uuid::from_u128(1),
                        session_id: Uuid::from_u128(2),
                        credential: SessionCredential::parse(&format!(
                            "vink_s1_{}",
                            "A".repeat(43)
                        ))
                        .unwrap(),
                        authenticated_at: now,
                        expires_at: now + time::Duration::days(30),
                    },
                },
                "used" => Answer::Reused,
                _ => Answer::Completed,
            };
            let json: Value =
                serde_json::from_slice(&body(encode(Json, result()).unwrap()).await).unwrap();
            let pb = body(encode(Protobuf, result()).unwrap()).await;
            let decoded = pb::FactorResponse::decode(pb.as_slice()).unwrap();
            assert_eq!(decoded.outcome, json["outcome"]);
            assert_eq!(format!("{decoded:?}"), "FactorResponse(<redacted>)");
            golden(name, json, &pb);
        }
        let verify:VerifyCredentialResponse=serde_json::from_value(json!({
            "outcome":"authenticated","subject":{"authority":"vink-identity","id":Uuid::from_u128(1)},
            "authenticated_at":timestamp(now),"session":{"id":Uuid::from_u128(2),"purpose":"product","second_factor":"recovery_code","expires_at":timestamp(now+time::Duration::days(30))}
        })).unwrap();
        let bytes = verified(&verify).encode_to_vec();
        assert!(
            pb::VerifyCredentialResponse::decode(bytes.as_slice())
                .unwrap()
                .outcome
                .is_some()
        );
        golden("verify", serde_json::to_value(verify).unwrap(), &bytes);
    }
}
