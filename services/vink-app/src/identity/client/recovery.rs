use super::*;

pub enum RecoveryError {
    Email,
    Password,
    Code,
    Closed,
    Limit,
    Call(CallError),
}

impl IdentityClient {
    async fn recovery_call<P: Message>(
        &self,
        path: &str,
        payload: serde_json::Value,
        proto: P,
        expected: StatusCode,
    ) -> Result<(Option<RpcCodec>, Vec<u8>), RecoveryError> {
        let body = self
            .encode_body(payload, proto)
            .map_err(RecoveryError::Call)?;
        let (status, media, bytes) = self
            .call_within(self.write_timeout, Method::POST, path, body)
            .await
            .map_err(RecoveryError::Call)?;
        if status == expected {
            return Ok((media, bytes.to_vec()));
        }
        Err(
            match (status.as_u16(), error_code(media, &bytes).as_str()) {
                (422, "invalid_email") => RecoveryError::Email,
                (422, "invalid_password") => RecoveryError::Password,
                (422, "invalid_code") => RecoveryError::Code,
                (409, "challenge_closed") => RecoveryError::Closed,
                (429, "rate_limited") => RecoveryError::Limit,
                _ => RecoveryError::Call(error_for(status, media, &bytes)),
            },
        )
    }

    pub async fn start_recovery(
        &self,
        email: &str,
        previous: Option<&str>,
    ) -> Result<IssuedChallenge, RecoveryError> {
        let (media, bytes) = self
            .recovery_call(
                "/identity/v1/password/reset/challenges",
                serde_json::json!({"email": email, "previous": previous}),
                rpc_pb::PasswordResetChallengeRequest {
                    email: Some(email.to_owned()),
                    previous: previous.map(str::to_owned),
                },
                StatusCode::ACCEPTED,
            )
            .await?;
        decode_challenge(media, &bytes).map_err(RecoveryError::Call)
    }

    pub async fn complete_recovery(
        &self,
        handle: &str,
        code: &str,
        password: &str,
        operation: Uuid,
    ) -> Result<(), RecoveryError> {
        self.recovery_call(
            "/identity/v1/password/reset/complete",
            serde_json::json!({
                "challenge": handle,
                "code": code,
                "password": password,
                "operation_id": operation
            }),
            rpc_pb::PasswordResetCompleteRequest {
                challenge: Some(handle.to_owned()),
                code: Some(code.to_owned()),
                password: Some(password.to_owned()),
                operation_id: Some(operation.to_string()),
            },
            StatusCode::NO_CONTENT,
        )
        .await?;
        Ok(())
    }

    pub async fn recovery_status(
        &self,
        handle: &str,
        operation: Uuid,
    ) -> Result<bool, RecoveryError> {
        let (media, bytes) = self
            .recovery_call(
                "/identity/v1/password/reset/status",
                serde_json::json!({
                    "challenge": handle,
                    "operation_id": operation
                }),
                rpc_pb::PasswordResetStatusRequest {
                    challenge: Some(handle.to_owned()),
                    operation_id: Some(operation.to_string()),
                },
                StatusCode::OK,
            )
            .await?;
        let malformed = || RecoveryError::Call(CallError::Unavailable(Failure::MalformedResponse));
        match media.ok_or_else(malformed)? {
            RpcCodec::Json => serde_json::from_slice(&bytes).map_err(|_| malformed()),
            RpcCodec::Protobuf => rpc_pb::PasswordResetStatusResponse::decode(bytes.as_slice())
                .map(|pb| pb.completed)
                .map_err(|_| malformed()),
        }
    }
}
