//! Recovery is an independent RPC. It can never return a login credential.
use super::factors::Error;
use super::*;
use crate::application::ports::StoreError;
use crate::persistence::moderation::RecoveryInvalidator;
use rpc_pb::{FactorRecoveryRequest as Wire, FactorRecoveryResponse as Output};

const BAD: CallError = CallError::Unavailable(Failure::MalformedResponse);

#[derive(Default, Serialize)]
pub(crate) struct Proofs<'a> {
    pub pending: Option<&'a str>,
    pub credential: Option<&'a str>,
    pub challenge: Option<&'a str>,
    pub code: Option<String>,
    pub cancel_key: Option<String>,
    pub subject_id: Option<Uuid>,
    pub origin: Option<&'a str>,
}

pub(crate) enum Answer {
    Subject(Uuid),
    Challenge(IssuedChallenge),
    Active(OffsetDateTime, OffsetDateTime),
    Absent,
    Cancelled,
    Completed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    outcome: String,
    subject_id: Option<String>,
    challenge: Option<String>,
    ready_at: Option<String>,
    expires_at: Option<String>,
}

fn decode(op: &str, media: Option<RpcCodec>, bytes: &[u8]) -> Result<Answer, CallError> {
    let response: Response = match media.ok_or(BAD)? {
        RpcCodec::Json => serde_json::from_slice(bytes).map_err(|_| BAD)?,
        RpcCodec::Protobuf => {
            let p = Output::decode(bytes).map_err(|_| BAD)?;
            Response {
                outcome: p.outcome,
                subject_id: p.subject_id,
                challenge: p.challenge,
                ready_at: p.ready_at_rfc3339,
                expires_at: p.expires_at_rfc3339,
            }
        }
    };
    let now = OffsetDateTime::now_utc();
    match (
        op,
        response.outcome.as_str(),
        response.subject_id,
        response.challenge,
        response.ready_at,
        response.expires_at,
    ) {
        ("inspect", "subject", Some(id), None, None, None) => {
            let id = Uuid::try_parse(&id).map_err(|_| BAD)?;
            if id.is_nil() {
                return Err(BAD);
            }
            Ok(Answer::Subject(id))
        }
        ("challenge", "challenge", None, Some(handle), None, Some(end)) => {
            let expires_at = rfc3339(&end).ok_or(BAD)?;
            if challenge_handle_id(&handle).is_none()
                || expires_at <= now
                || expires_at > now + time::Duration::minutes(5)
            {
                return Err(BAD);
            }
            Ok(Answer::Challenge(IssuedChallenge { handle, expires_at }))
        }
        ("request" | "status", "active", None, None, Some(start), Some(end)) => {
            let ready = rfc3339(&start).ok_or(BAD)?;
            let expires = rfc3339(&end).ok_or(BAD)?;
            if expires <= now
                || ready > now + time::Duration::days(7)
                || expires - ready != time::Duration::days(7)
            {
                return Err(BAD);
            }
            Ok(Answer::Active(ready, expires))
        }
        ("status", "absent", None, None, None, None) => Ok(Answer::Absent),
        ("invalidate" | "cancel", "cancelled", None, None, None, None) => Ok(Answer::Cancelled),
        ("complete", "completed", None, None, None, None) => Ok(Answer::Completed),
        _ => Err(BAD),
    }
}

impl IdentityClient {
    pub(crate) async fn factor_recovery(
        &self,
        operation: &'static str,
        r: Proofs<'_>,
    ) -> Result<Answer, Error> {
        let mut json = serde_json::to_value(&r).map_err(|_| BAD)?;
        json["operation"] = operation.into();
        json.as_object_mut()
            .expect("recovery object")
            .retain(|_, v| !v.is_null());
        let body = self.encode_body(
            json,
            Wire {
                operation: operation.into(),
                pending: r.pending.map(str::to_owned),
                credential: r.credential.map(str::to_owned),
                challenge: r.challenge.map(str::to_owned),
                code: r.code,
                cancel_key: r.cancel_key,
                subject_id: r.subject_id.map(|id| id.to_string()),
                origin: r.origin.map(str::to_owned),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/second-factor/recovery",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(
                match (status.as_u16(), error_code(media, &bytes).as_str()) {
                    (422, "invalid_code") => Error::Invalid,
                    (409, "challenge_closed") => Error::Closed,
                    (429, "rate_limited") => Error::Limited,
                    _ => Error::Call(error_for(status, media, &bytes)),
                },
            );
        }
        Ok(decode(operation, media, &bytes)?)
    }
}

impl RecoveryInvalidator for IdentityClient {
    fn invalidate(&self, subject: Uuid) -> crate::persistence::moderation::InvalidateFuture<'_> {
        Box::pin(async move {
            match self
                .factor_recovery(
                    "invalidate",
                    Proofs {
                        subject_id: Some(subject),
                        ..Default::default()
                    },
                )
                .await
            {
                Ok(Answer::Cancelled) => Ok(()),
                _ => Err(StoreError::Unavailable(
                    "cannot invalidate pending recovery".into(),
                )),
            }
        })
    }
}
