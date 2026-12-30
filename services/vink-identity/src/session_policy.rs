use uuid::Uuid;

use crate::credential::{SecondMethod, SessionPurpose};

/// Evidence satisfied by an authentication flow before asking to issue a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum AuthenticationProof {
    /// A brand-new account created in the current transaction (cannot yet hold a second factor).
    NewlyCreatedAccount,
    /// An existing account whose password verified.
    Password,
    /// An existing account whose sign-in email code verified.
    EmailCode,
    /// An existing account signed in via an already-linked external identity.
    LinkedExternalIdentity,
    /// An existing account linked to a new external identity after verifying its mailbox code.
    ExternalIdentityLinkedWithEmailCode,
    /// An existing account whose password and bound Staff email code both verified.
    PasswordAndStaffEmailCode,
    ProductWithFactor(SecondMethod),
    StaffWithFactor(SecondMethod),
}

#[cfg(test)]
impl AuthenticationProof {
    const ALL: [Self; 10] = [
        Self::NewlyCreatedAccount,
        Self::Password,
        Self::EmailCode,
        Self::LinkedExternalIdentity,
        Self::ExternalIdentityLinkedWithEmailCode,
        Self::PasswordAndStaffEmailCode,
        Self::ProductWithFactor(SecondMethod::Totp),
        Self::ProductWithFactor(SecondMethod::RecoveryCode),
        Self::StaffWithFactor(SecondMethod::Totp),
        Self::StaffWithFactor(SecondMethod::RecoveryCode),
    ];
}

/// Single-use authorization to insert one row into `sessions`. Only
/// [`decide_session_issuance`] constructs this value.
///
/// Compile the actual policy as a sibling, so even `pub(crate)` fields would fail this check.
/// A caller cannot construct a grant from an account and a purpose:
/// ```compile_fail
/// # use vink_identity::credential;
/// # mod session_policy { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/session_policy.rs")); }
/// # fn main() {
/// use uuid::Uuid;
/// use vink_identity::credential::SessionPurpose;
/// use session_policy::SessionGrant;
/// let _forged = SessionGrant {
///     account_id: Uuid::from_u128(1),
///     purpose: SessionPurpose::Product,
///     second: None,
/// };
/// # }
/// ```
///
/// [`SessionGrant`] is move-only (not `Clone` or `Copy`) so one decision authorizes one insert:
/// ```compile_fail
/// # use vink_identity::credential;
/// # mod session_policy { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/session_policy.rs")); }
/// # fn main() {
/// use uuid::Uuid;
/// use vink_identity::credential::SessionPurpose;
/// use session_policy::{
///     AuthenticationProof, SessionDecision, SessionGrant, decide_session_issuance,
/// };
/// let account_id = Uuid::from_u128(1);
/// let SessionDecision::Issue(grant) = decide_session_issuance(
///     account_id,
///     SessionPurpose::Product,
///     AuthenticationProof::Password,
/// ) else {
///     panic!("expected grant");
/// };
/// let _first: SessionGrant = grant;
/// let _second: SessionGrant = grant;
/// # }
/// ```
///
/// The authorization cannot be duplicated or decoded from caller-controlled data:
/// ```compile_fail
/// # use vink_identity::credential;
/// # mod session_policy { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/session_policy.rs")); }
/// # fn main() {
/// use session_policy::SessionGrant;
/// fn require_clone<T: Clone>() {}
/// require_clone::<SessionGrant>();
/// # }
/// ```
/// ```compile_fail
/// # use vink_identity::credential;
/// # mod session_policy { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/session_policy.rs")); }
/// # fn main() {
/// use session_policy::SessionGrant;
/// let _ = serde_json::from_str::<SessionGrant>("{}");
/// # }
/// ```
///
/// Lawful twin (stable rustdoc ignores `compile_fail` error codes):
/// ```
/// # use vink_identity::credential;
/// # mod session_policy { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/session_policy.rs")); }
/// # fn main() {
/// use uuid::Uuid;
/// use vink_identity::credential::SessionPurpose;
/// use session_policy::{
///     AuthenticationProof, SessionDecision, SessionGrant, decide_session_issuance,
/// };
/// let account_id = Uuid::from_u128(1);
/// let SessionDecision::Issue(grant) = decide_session_issuance(
///     account_id,
///     SessionPurpose::Product,
///     AuthenticationProof::Password,
/// ) else {
///     panic!("expected grant");
/// };
/// let grant: SessionGrant = grant;
/// assert_eq!(grant.into_parts(), (account_id, SessionPurpose::Product));
/// # }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub(crate) struct SessionGrant {
    account_id: Uuid,
    purpose: SessionPurpose,
    second: Option<&'static str>,
}

impl SessionGrant {
    pub(crate) fn second(&self) -> Option<&'static str> {
        self.second
    }
    pub(crate) fn into_parts(self) -> (Uuid, SessionPurpose) {
        (self.account_id, self.purpose)
    }
}

/// Why [`decide_session_issuance`] refused to authorize a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionPolicyRejection {
    NilAccountId,
    ProofNotAllowedForPurpose,
}

/// Outcome of evaluating [`decide_session_issuance`]. Callers must match exhaustively.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub(crate) enum SessionDecision {
    Issue(SessionGrant),
    Denied(SessionPolicyRejection),
}

/// Decides whether `proof` authorizes issuing a session for `(account_id, purpose)`.
pub(crate) fn decide_session_issuance(
    account_id: Uuid,
    purpose: SessionPurpose,
    proof: AuthenticationProof,
) -> SessionDecision {
    if account_id.is_nil() {
        return SessionDecision::Denied(SessionPolicyRejection::NilAccountId);
    }

    match (purpose, proof) {
        (SessionPurpose::Product, AuthenticationProof::ProductWithFactor(_))
        | (SessionPurpose::Staff, AuthenticationProof::StaffWithFactor(_))
        | (SessionPurpose::Product, AuthenticationProof::NewlyCreatedAccount)
        | (SessionPurpose::Product, AuthenticationProof::Password)
        | (SessionPurpose::Product, AuthenticationProof::EmailCode)
        | (SessionPurpose::Product, AuthenticationProof::LinkedExternalIdentity)
        | (SessionPurpose::Product, AuthenticationProof::ExternalIdentityLinkedWithEmailCode)
        | (SessionPurpose::Staff, AuthenticationProof::PasswordAndStaffEmailCode) => {
            SessionDecision::Issue(SessionGrant {
                account_id,
                purpose,
                second: match proof {
                    AuthenticationProof::ProductWithFactor(method)
                    | AuthenticationProof::StaffWithFactor(method) => Some(method.label()),
                    AuthenticationProof::PasswordAndStaffEmailCode => Some("email_code"),
                    _ => None,
                },
            })
        }
        (SessionPurpose::Staff, AuthenticationProof::ProductWithFactor(_))
        | (SessionPurpose::Product, AuthenticationProof::StaffWithFactor(_))
        | (SessionPurpose::Product, AuthenticationProof::PasswordAndStaffEmailCode)
        | (SessionPurpose::Staff, AuthenticationProof::NewlyCreatedAccount)
        | (SessionPurpose::Staff, AuthenticationProof::Password)
        | (SessionPurpose::Staff, AuthenticationProof::EmailCode)
        | (SessionPurpose::Staff, AuthenticationProof::LinkedExternalIdentity)
        | (SessionPurpose::Staff, AuthenticationProof::ExternalIdentityLinkedWithEmailCode) => {
            SessionDecision::Denied(SessionPolicyRejection::ProofNotAllowedForPurpose)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_covers_every_purpose_and_proof_combination() {
        use AuthenticationProof::{
            EmailCode, ExternalIdentityLinkedWithEmailCode, LinkedExternalIdentity,
            NewlyCreatedAccount, Password, PasswordAndStaffEmailCode,
        };
        use SessionPurpose::{Product, Staff};

        let mut cases = vec![
            (Product, NewlyCreatedAccount, true),
            (Product, Password, true),
            (Product, EmailCode, true),
            (Product, LinkedExternalIdentity, true),
            (Product, ExternalIdentityLinkedWithEmailCode, true),
            (Product, PasswordAndStaffEmailCode, false),
            (Staff, NewlyCreatedAccount, false),
            (Staff, Password, false),
            (Staff, EmailCode, false),
            (Staff, LinkedExternalIdentity, false),
            (Staff, ExternalIdentityLinkedWithEmailCode, false),
            (Staff, PasswordAndStaffEmailCode, true),
        ];

        for method in [SecondMethod::Totp, SecondMethod::RecoveryCode] {
            for purpose in [Product, Staff] {
                cases.push((
                    purpose,
                    AuthenticationProof::ProductWithFactor(method),
                    purpose == Product,
                ));
                cases.push((
                    purpose,
                    AuthenticationProof::StaffWithFactor(method),
                    purpose == Staff,
                ));
            }
        }
        assert_eq!(
            cases.len(),
            SessionPurpose::ALL.len() * AuthenticationProof::ALL.len()
        );
        for purpose in SessionPurpose::ALL {
            for proof in AuthenticationProof::ALL {
                assert!(
                    cases.iter().any(|&(p, pr, _)| p == purpose && pr == proof),
                    "missing case for ({purpose:?}, {proof:?})"
                );
            }
        }

        let account_id = Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001);
        for (purpose, proof, allowed) in cases {
            match decide_session_issuance(account_id, purpose, proof) {
                SessionDecision::Issue(grant) => {
                    assert!(allowed, "expected denial for ({purpose:?}, {proof:?})");
                    assert_eq!(grant.into_parts(), (account_id, purpose));
                }
                SessionDecision::Denied(reason) => {
                    assert!(!allowed, "expected grant for ({purpose:?}, {proof:?})");
                    assert_eq!(reason, SessionPolicyRejection::ProofNotAllowedForPurpose);
                }
            }
        }
    }

    #[test]
    fn nil_account_id_is_rejected_for_every_purpose_and_proof() {
        for purpose in SessionPurpose::ALL {
            for proof in AuthenticationProof::ALL {
                assert_eq!(
                    decide_session_issuance(Uuid::nil(), purpose, proof),
                    SessionDecision::Denied(SessionPolicyRejection::NilAccountId),
                    "({purpose:?}, {proof:?})"
                );
            }
        }
    }
}
