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
    async fn recovery_call(
        &self,
        path: &str,
        payload: serde_json::Value,
        expected: StatusCode,
    ) -> Result<Vec<u8>, RecoveryError> {
        let (status, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                path,
                payload.to_string().into_bytes(),
            )
            .await
            .map_err(RecoveryError::Call)?;
        if status == expected {
            return Ok(bytes.to_vec());
        }
        Err(match (status.as_u16(), error_code(&bytes).as_str()) {
            (422, "invalid_email") => RecoveryError::Email,
            (422, "invalid_password") => RecoveryError::Password,
            (422, "invalid_code") => RecoveryError::Code,
            (409, "challenge_closed") => RecoveryError::Closed,
            (429, "rate_limited") => RecoveryError::Limit,
            _ => RecoveryError::Call(error_for(status, &bytes)),
        })
    }

    pub async fn start_recovery(
        &self,
        email: &str,
        previous: Option<&str>,
    ) -> Result<IssuedChallenge, RecoveryError> {
        let bytes = self
            .recovery_call(
                "/identity/v1/password/reset/challenges",
                serde_json::json!({"email":email,"previous":previous}),
                StatusCode::ACCEPTED,
            )
            .await?;
        let wire: WireChallenge = serde_json::from_slice(&bytes)
            .map_err(|_| RecoveryError::Call(CallError::Unavailable(Failure::MalformedResponse)))?;
        Ok(IssuedChallenge {
            handle: wire.challenge,
            expires_at: wire.expires_at,
        })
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
            "challenge":handle,"code":code,"password":password,"operation_id":operation}),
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
        let bytes = self
            .recovery_call(
                "/identity/v1/password/reset/status",
                serde_json::json!({
            "challenge":handle,"operation_id":operation}),
                StatusCode::OK,
            )
            .await?;
        serde_json::from_slice(&bytes)
            .map_err(|_| RecoveryError::Call(CallError::Unavailable(Failure::MalformedResponse)))
    }
}
