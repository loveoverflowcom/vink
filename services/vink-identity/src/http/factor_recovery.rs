//! Trusted App protocol. Only inspect may disclose a subject to the App.
//! Reject mixed proof families before entering a transaction.
use super::*;
use crate::contract::{FactorRecoveryRequest as Input, RecoveryOperation::*};
use crate::outcome::FactorRecovery as Answer;
use crate::proto::{format_rfc3339 as stamp, opt_bounded, opt_uuid, req_credential};
use rpc_pb::{FactorRecoveryRequest as Wire, FactorRecoveryResponse as Output};

impl TryFrom<Wire> for Input {
    type Error = ContractError;
    fn try_from(v: Wire) -> Result<Self, Self::Error> {
        Ok(Self {
            operation: serde_json::from_value(Value::String(v.operation))
                .map_err(|_| ContractError::MalformedRequest)?,
            pending: opt_bounded(v.pending)?,
            credential: v.credential.map(|s| req_credential(Some(s))).transpose()?,
            challenge: opt_bounded(v.challenge)?,
            code: opt_bounded(v.code)?,
            cancel_key: opt_bounded(v.cancel_key)?,
            subject_id: opt_uuid(v.subject_id)?,
            origin: opt_bounded(v.origin)?,
        })
    }
}

fn valid(r: &Input) -> bool {
    let fields = (
        r.pending.is_some(),
        r.credential.is_some(),
        r.cancel_key.is_some(),
    );
    let pending = (true, false, false);
    let session = (false, true, false);
    let subject = r.subject_id.is_some_and(|s| !s.is_nil());
    let write = matches!(r.operation, Request | Complete);
    if r.challenge.is_some() != write
        || r.code.is_some() != write
        || r.subject_id.is_some()
            != matches!(r.operation, Request | Complete | Challenge | Invalidate)
        || r.origin.is_some() != (r.operation == Request)
    {
        return false;
    }
    match r.operation {
        Inspect => fields == pending,
        Challenge | Request | Complete => fields == pending && subject,
        Invalidate => fields == (false, false, false) && subject,
        Cancel => fields == session || fields == (false, false, true),
        Status => fields == session || fields == pending,
    }
}

pub(super) async fn perform(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let req: Input = wire::read_body_with_limit::<Input, Wire, _>(
            &headers,
            body,
            MAX_PASSWORD_BODY_BYTES,
            TryInto::try_into,
        )
        .await?;
        if !valid(&req) {
            return Err(ContractError::MalformedRequest);
        }
        encode(format, state.inner.authority.factor_recovery(&req).await?)
    })
    .await
}

fn encode(format: wire::WireFormat, answer: Answer) -> Result<Response, ContractError> {
    let mut p = Output::default();
    p.outcome = match answer {
        Answer::Subject(id) => {
            p.subject_id = Some(id.to_string());
            "subject"
        }
        Answer::Challenge(h, e) => {
            p.challenge = Some(h.encode());
            p.expires_at_rfc3339 = Some(stamp(e));
            "challenge"
        }
        Answer::Active {
            ready_at,
            expires_at,
        } => {
            p.ready_at_rfc3339 = Some(stamp(ready_at));
            p.expires_at_rfc3339 = Some(stamp(expires_at));
            "active"
        }
        Answer::Absent => "absent",
        Answer::Completed => "completed",
        Answer::Cancelled => "cancelled",
        Answer::Invalid => return Err(ContractError::InvalidCode),
        Answer::Closed => return Err(ContractError::ChallengeClosed),
        Answer::Throttled => return Err(ContractError::RateLimited),
    }
    .to_owned();
    let mut json = json!({"outcome":p.outcome,"subject_id":p.subject_id,"challenge":p.challenge,"ready_at":p.ready_at_rfc3339,"expires_at":p.expires_at_rfc3339});
    json.as_object_mut()
        .expect("object")
        .retain(|_, v| !v.is_null());
    Ok(wire::encode_success(StatusCode::OK, format, &json, |_| p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::factors::tests::golden;
    use prost::Message;
    #[test]
    fn recovery_contract() {
        let id = "00000000-0000-4000-8000-000000000001";
        let handle = format!("vink_c1.{}.{}", "1".repeat(32), "A".repeat(43));
        let date = "2027-01-08T00:00:00Z";
        let end = "2027-01-15T00:00:00Z";
        for operation in [
            "inspect",
            "challenge",
            "request",
            "status",
            "complete",
            "cancel",
            "invalidate",
        ] {
            let mut j = json!({"operation":operation});
            let mut w = Wire {
                operation: operation.into(),
                ..Default::default()
            };
            if !matches!(operation, "cancel" | "invalidate") {
                w.pending = Some(handle.clone());
                j["pending"] = json!(handle)
            }
            if matches!(
                operation,
                "challenge" | "request" | "complete" | "invalidate"
            ) {
                w.subject_id = Some(id.into());
                j["subject_id"] = json!(id)
            }
            if matches!(operation, "request" | "complete") {
                w.challenge = Some(handle.clone());
                w.code = Some("123456".into());
                j["challenge"] = json!(handle);
                j["code"] = json!("123456")
            }
            if operation == "request" {
                w.origin = Some("https://vink.test".into());
                j["origin"] = json!("https://vink.test")
            }
            if operation == "cancel" {
                w.cancel_key = Some(handle.clone());
                j["cancel_key"] = json!(handle)
            }
            assert!(valid(&serde_json::from_value(j.clone()).unwrap()));
            assert!(valid(&w.clone().try_into().unwrap()));
            assert!(!format!("{w:?}").contains("vink_c1"));
            golden(&format!("recovery.{operation}"), j, &w.encode_to_vec());
        }
        for (name, outcome) in [
            ("subject", "subject"),
            ("issued", "challenge"),
            ("active", "active"),
            ("absent", "absent"),
            ("completed", "completed"),
            ("cancelled", "cancelled"),
        ] {
            let mut w = Output {
                outcome: outcome.into(),
                ..Default::default()
            };
            let mut j = json!({"outcome":outcome});
            match outcome {
                "subject" => {
                    w.subject_id = Some(id.into());
                    j["subject_id"] = json!(id)
                }
                "challenge" => {
                    w.challenge = Some(handle.clone());
                    w.expires_at_rfc3339 = Some(date.into());
                    j["challenge"] = json!(handle);
                    j["expires_at"] = json!(date)
                }
                "active" => {
                    w.ready_at_rfc3339 = Some(date.into());
                    w.expires_at_rfc3339 = Some(end.into());
                    j["ready_at"] = json!(date);
                    j["expires_at"] = json!(end)
                }
                _ => {}
            }
            golden(&format!("recovery.{name}"), j, &w.encode_to_vec());
        }
    }
}
