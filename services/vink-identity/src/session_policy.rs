//! Pure session issuance policy: given an account id, target [`SessionPurpose`] and the
//! [`AuthenticationProof`] satisfied in the current flow, decides whether a session may be issued.
//!
//! This module performs no I/O and depends only on [`crate::credential`]. It encodes the rules in
//! force today; slice 02 (#1467) adds second-factor variants without changing any caller's ability
//! to bypass this gate.
//!
//! [`SessionGrant`] has private fields and cannot be constructed outside this module:
//! ```compile_fail
//! use uuid::Uuid;
//! use vink_identity::credential::SessionPurpose;
//! use vink_identity::session_policy::{
//!     AuthenticationProof, SessionDecision, SessionGrant, decide_session_issuance,
//! };
//! let _forged = SessionGrant {
//!     account_id: Uuid::from_u128(1),
//!     purpose: SessionPurpose::Product,
//! };
//! ```
//!
//! [`SessionGrant`] is move-only (not `Clone` or `Copy`) so one decision authorizes one insert:
//! ```compile_fail
//! use uuid::Uuid;
//! use vink_identity::credential::SessionPurpose;
//! use vink_identity::session_policy::{
//!     AuthenticationProof, SessionDecision, SessionGrant, decide_session_issuance,
//! };
//! let account_id = Uuid::from_u128(1);
//! let SessionDecision::Issue(grant) = decide_session_issuance(
//!     account_id,
//!     SessionPurpose::Product,
//!     AuthenticationProof::Password,
//! ) else {
//!     panic!("expected grant");
//! };
//! let _first: SessionGrant = grant;
//! let _second: SessionGrant = grant;
//! ```
//!
//! Lawful twin (stable rustdoc ignores `compile_fail` error codes):
//! ```
//! use uuid::Uuid;
//! use vink_identity::credential::SessionPurpose;
//! use vink_identity::session_policy::{
//!     AuthenticationProof, SessionDecision, SessionGrant, decide_session_issuance,
//! };
//! let account_id = Uuid::from_u128(1);
//! let SessionDecision::Issue(grant) = decide_session_issuance(
//!     account_id,
//!     SessionPurpose::Product,
//!     AuthenticationProof::Password,
//! ) else {
//!     panic!("expected grant");
//! };
//! let grant: SessionGrant = grant;
//! assert_eq!(grant.account_id(), account_id);
//! assert_eq!(grant.purpose(), SessionPurpose::Product);
//! ```

use uuid::Uuid;

use crate::credential::SessionPurpose;

/// Evidence satisfied by an authentication flow before asking to issue a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuthenticationProof {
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
}

impl AuthenticationProof {
    pub const ALL: [Self; 6] = [
        Self::NewlyCreatedAccount,
        Self::Password,
        Self::EmailCode,
        Self::LinkedExternalIdentity,
        Self::ExternalIdentityLinkedWithEmailCode,
        Self::PasswordAndStaffEmailCode,
    ];
}

/// Single-use authorization to insert one row into `sessions`. Only
/// [`decide_session_issuance`] constructs this value.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct SessionGrant {
    account_id: Uuid,
    purpose: SessionPurpose,
}

impl SessionGrant {
    pub const fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub const fn purpose(&self) -> SessionPurpose {
        self.purpose
    }
}

/// Why [`decide_session_issuance`] refused to authorize a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPolicyRejection {
    NilAccountId,
    ProofNotAllowedForPurpose,
}

/// Outcome of evaluating [`decide_session_issuance`]. Callers must match exhaustively.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum SessionDecision {
    Issue(SessionGrant),
    Denied(SessionPolicyRejection),
}

/// Decides whether `proof` authorizes issuing a session for `(account_id, purpose)`.
#[must_use]
pub fn decide_session_issuance(
    account_id: Uuid,
    purpose: SessionPurpose,
    proof: AuthenticationProof,
) -> SessionDecision {
    if account_id.is_nil() {
        return SessionDecision::Denied(SessionPolicyRejection::NilAccountId);
    }

    match (purpose, proof) {
        (SessionPurpose::Product, AuthenticationProof::NewlyCreatedAccount)
        | (SessionPurpose::Product, AuthenticationProof::Password)
        | (SessionPurpose::Product, AuthenticationProof::EmailCode)
        | (SessionPurpose::Product, AuthenticationProof::LinkedExternalIdentity)
        | (SessionPurpose::Product, AuthenticationProof::ExternalIdentityLinkedWithEmailCode)
        | (SessionPurpose::Staff, AuthenticationProof::PasswordAndStaffEmailCode) => {
            SessionDecision::Issue(SessionGrant {
                account_id,
                purpose,
            })
        }
        (SessionPurpose::Product, AuthenticationProof::PasswordAndStaffEmailCode)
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

        let cases = [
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
                    assert_eq!(grant.account_id(), account_id);
                    assert_eq!(grant.purpose(), purpose);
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
