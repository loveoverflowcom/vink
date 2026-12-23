//! Classification of `/auth` refusals and of business refusals that concern the session.
//! Copy and presentation belong to the consumer.

/// Why an `/auth` request did not succeed, as a person needs to tell the cases apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// `401 invalid_credentials` of a sign-in: never a global sign-out.
    InvalidCredentials,
    InvalidUsername,
    InvalidPassword,
    /// New password rejected locally before the server policy check.
    InvalidPasswordLength,
    UsernameTaken,
    AlreadySignedIn,
    /// An ordinary `403`: this operation is refused, the session stays.
    Forbidden,
    /// `422` on `email`: not a mailbox address.
    InvalidEmail,
    /// `422` on `code`: not six digits.
    InvalidCode,
    /// `422 code_rejected`: wrong code; the same challenge accepts another attempt.
    CodeRejected,
    /// `409 challenge_closed`: the current proof cannot be used. The reply does not identify why.
    ChallengeClosed,
    /// `409 registration_session_expired`: the 30-minute Stage 3 registration session expired or was revoked.
    RegistrationSessionExpired,
    /// `409 email_already_registered`: mailbox proven via OTP already belongs to an account.
    EmailAlreadyRegistered,
    /// `409 google_already_linked`: the target Vink account is already linked to another Google account.
    GoogleAlreadyLinked,
    RecoveryContextChanged,
    /// `403 account_disabled`.
    AccountDisabled,
    /// `403 principal_suspended`.
    Suspended,
    /// `429`, with the server's `Retry-After` seconds when it sent one.
    RateLimited {
        retry_after_seconds: Option<u32>,
    },
    /// `501 authority_not_configured`: sign-in is not open on this deployment.
    NotOpen,
    /// `503`: Identity or its directory cannot answer right now. Never "anonymous".
    Unavailable,
    /// `401`: the session ended before this request.
    Unauthenticated,
    /// `422` on `pen_name`.
    InvalidPenName,
    /// No answer. A request that changes the session may or may not have been applied.
    Network,
    Unexpected {
        status: u16,
    },
}

impl AuthError {
    /// Classifies a non-success answer of an `/auth` route from its status, error code and
    /// field. Server text is never kept.
    pub fn from_response(
        status: u16,
        code: Option<&str>,
        field: Option<&str>,
        retry_after: Option<&str>,
    ) -> Self {
        match (status, code, field) {
            (401, Some("invalid_credentials"), _) => Self::InvalidCredentials,
            (401, ..) => Self::Unauthenticated,
            (403, Some("account_disabled"), _) => Self::AccountDisabled,
            (403, Some("principal_suspended"), _) => Self::Suspended,
            (403, ..) => Self::Forbidden,
            (409, Some("recovery_context_changed"), _) => Self::RecoveryContextChanged,
            (409, Some("challenge_closed"), _) => Self::ChallengeClosed,
            (409, Some("registration_session_expired"), _) => Self::RegistrationSessionExpired,
            (409, Some("email_already_registered"), _) => Self::EmailAlreadyRegistered,
            (409, Some("google_already_linked"), _) => Self::GoogleAlreadyLinked,
            (409, Some("username_taken"), _) => Self::UsernameTaken,
            (409, Some("already_signed_in"), _) => Self::AlreadySignedIn,
            (422, Some("invalid_credentials"), _) => Self::InvalidCredentials,
            (422, Some("code_rejected" | "invalid_code"), _) => Self::CodeRejected,
            (422, Some("validation_failed"), Some("email")) => Self::InvalidEmail,
            (422, Some("validation_failed"), Some("code")) => Self::InvalidCode,
            (422, Some("validation_failed"), Some("pen_name")) => Self::InvalidPenName,
            (422, Some("validation_failed"), Some("username")) => Self::InvalidUsername,
            (422, Some("validation_failed"), Some("password")) => Self::InvalidPassword,
            (429, ..) => Self::RateLimited {
                retry_after_seconds: retry_after.and_then(retry_after_seconds),
            },
            (501, Some("authority_not_configured"), _) => Self::NotOpen,
            (503, ..) => Self::Unavailable,
            _ => Self::Unexpected { status },
        }
    }

    /// The write might have reached the server even if its acknowledgement did not reach us:
    /// reconcile with a bounded read, never roll back or replay it blindly.
    pub fn uncertain(&self) -> bool {
        matches!(
            self,
            Self::Network
                | Self::Unavailable
                | Self::Unexpected {
                    status: 0 | 200..=299 | 408 | 500..=599
                }
        )
    }
}

/// Whether an auth write that can change the session (`changes_session`) may have done so,
/// given its outcome: a success, or a failure whose result is unknown.
pub fn session_may_have_changed(changes_session: bool, error: Option<&AuthError>) -> bool {
    changes_session && error.is_none_or(AuthError::uncertain)
}

/// Whether a business refusal says the session itself changed, so the owner must re-read it:
/// `401`, or a `403` that names suspension or a disabled account. An ordinary `403` (for
/// example a self-endorsement), `409` and `429` belong to the business owner.
pub fn refusal_needs_session_check(status: u16, code: Option<&str>) -> bool {
    status == 401
        || (status == 403 && matches!(code, Some("principal_suspended" | "account_disabled")))
}

/// `Retry-After` as whole seconds (the App never sends the date form).
pub fn retry_after_seconds(value: &str) -> Option<u32> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= 6 && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/fixtures"
    );

    /// Reads only `error.code` and `error.field` of a service-owned golden envelope.
    fn classify(name: &str, status: u16, retry: Option<&str>) -> AuthError {
        let raw = std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        AuthError::from_response(
            status,
            value["error"]["code"].as_str(),
            value["error"]["field"].as_str(),
            retry,
        )
    }

    #[test]
    fn auth_refusals_follow_the_contract_fixtures() {
        for (fixture, status, error) in [
            ("error.code_rejected.json", 422, AuthError::CodeRejected),
            (
                "error.challenge_closed.json",
                409,
                AuthError::ChallengeClosed,
            ),
            (
                "error.registration_session_expired.json",
                409,
                AuthError::RegistrationSessionExpired,
            ),
            (
                "error.email_already_registered.json",
                409,
                AuthError::EmailAlreadyRegistered,
            ),
            (
                "error.google_already_linked.json",
                409,
                AuthError::GoogleAlreadyLinked,
            ),
            (
                "error.account_disabled.json",
                403,
                AuthError::AccountDisabled,
            ),
            ("error.principal_suspended.json", 403, AuthError::Suspended),
            ("error.forbidden.json", 403, AuthError::Forbidden),
            (
                "error.authority_not_configured.json",
                501,
                AuthError::NotOpen,
            ),
            (
                "error.dependency_unavailable.json",
                503,
                AuthError::Unavailable,
            ),
            (
                "error.unauthenticated.json",
                401,
                AuthError::Unauthenticated,
            ),
            (
                "error.invalid_credentials.json",
                401,
                AuthError::InvalidCredentials,
            ),
            ("error.username_taken.json", 409, AuthError::UsernameTaken),
            (
                "error.already_signed_in.json",
                409,
                AuthError::AlreadySignedIn,
            ),
        ] {
            assert_eq!(classify(fixture, status, None), error, "{fixture}");
        }
        assert_eq!(
            classify("error.rate_limited.json", 429, Some("60")),
            AuthError::RateLimited {
                retry_after_seconds: Some(60)
            }
        );
        for retry in [None, Some("Wed, 21 Oct 2026 07:28:00 GMT"), Some("1234567")] {
            assert_eq!(
                classify("error.rate_limited.json", 429, retry),
                AuthError::RateLimited {
                    retry_after_seconds: None
                }
            );
        }
        for (field, expected) in [
            ("email", AuthError::InvalidEmail),
            ("code", AuthError::InvalidCode),
            ("pen_name", AuthError::InvalidPenName),
            ("username", AuthError::InvalidUsername),
            ("password", AuthError::InvalidPassword),
        ] {
            assert_eq!(
                AuthError::from_response(422, Some("validation_failed"), Some(field), None),
                expected
            );
        }
    }

    #[test]
    fn unknown_outcomes_are_reconciled_and_definite_refusals_are_not() {
        for uncertain in [
            AuthError::Network,
            AuthError::Unavailable,
            AuthError::Unexpected { status: 0 },
            AuthError::Unexpected { status: 200 },
            AuthError::Unexpected { status: 408 },
            AuthError::Unexpected { status: 502 },
        ] {
            assert!(uncertain.uncertain(), "{uncertain:?}");
            assert!(session_may_have_changed(true, Some(&uncertain)));
            assert!(!session_may_have_changed(false, Some(&uncertain)));
        }
        for definite in [
            AuthError::InvalidCredentials,
            AuthError::UsernameTaken,
            AuthError::AlreadySignedIn,
            AuthError::Forbidden,
            AuthError::RateLimited {
                retry_after_seconds: Some(1),
            },
            AuthError::Unexpected { status: 409 },
        ] {
            assert!(!definite.uncertain(), "{definite:?}");
            assert!(!session_may_have_changed(true, Some(&definite)));
        }
        assert!(session_may_have_changed(true, None));
    }

    #[test]
    fn only_authority_refusals_ask_for_a_session_check() {
        assert!(refusal_needs_session_check(401, Some("unauthenticated")));
        assert!(refusal_needs_session_check(401, None));
        assert!(refusal_needs_session_check(
            403,
            Some("principal_suspended")
        ));
        assert!(refusal_needs_session_check(403, Some("account_disabled")));
        for (status, code) in [
            (403, Some("forbidden")),
            (403, None),
            (409, Some("version_conflict")),
            (429, Some("rate_limited")),
            (503, Some("dependency_unavailable")),
        ] {
            assert!(
                !refusal_needs_session_check(status, code),
                "{status} {code:?}"
            );
        }
    }
}
