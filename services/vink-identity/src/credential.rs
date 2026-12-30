//! Shared credential primitives for the native Identity authority: the authority name,
//! [`SessionPurpose`], [`SessionCredential`], [`ChallengeHandle`] and operating-system randomness.
//!
//! This module depends on no other module in `vink-identity` and performs no I/O except reading
//! randomness from the operating system. Secrets never reach `Debug`, logs or error messages:
//! every secret type prints `<redacted>`.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

/// The authority identifier in every subject this service issues. It names the native account
/// system, not a factor: a later passkey or password on the same account keeps the same subject.
pub(crate) const AUTHORITY: &str = "vink-identity";

const SECRET_BYTES: usize = 32;
const SESSION_PREFIX: &str = "vink_s1_";
/// Staff credentials (#744) carry another prefix *and* hash domain: a verifier written before
/// purposes existed strips only `vink_s1_`, and even a `vink_s1_` + staff secret forgery hashes
/// into the product domain, which matches no stored staff row.
const STAFF_SESSION_PREFIX: &str = "vink_t1_";
const CHALLENGE_PREFIX: &str = "vink_c1.";

/// The one surface a session is issued for (#744). Fixed at issuance, stored with the session
/// and encoded in the credential's prefix and hash domain, so a credential is never valid for
/// another purpose and a verifier that predates purposes cannot match a `staff` credential.
/// It names an entrance, never a role: who may act there is the App's decision on every request.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionPurpose {
    /// The product surface, also the default when the v1 caller omits the purpose.
    #[default]
    Product,
    /// Platform administration (the Staff entrance).
    Staff,
}

impl SessionPurpose {
    pub(crate) const ALL: [Self; 2] = [Self::Product, Self::Staff];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Staff => "staff",
        }
    }
}

/// Fills `buf` from the operating system. An error means no secret can be made: callers answer
/// "unavailable", never a weaker value.
pub(crate) fn random(buf: &mut [u8]) -> Result<(), RandomUnavailable> {
    getrandom::fill(buf).map_err(|_| RandomUnavailable)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomUnavailable;

/// What the requesting client keeps between asking for a challenge and answering it: the challenge
/// id and a secret that only the client holds. Higher modules compute domain-separated verifiers
/// through [`Self::hash_in_domain`] and [`Self::matches_in_domain`] without reading the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct ChallengeHandle {
    pub id: Uuid,
    secret: [u8; SECRET_BYTES],
}

impl ChallengeHandle {
    pub(crate) fn for_cancellation(id: Uuid, secret: [u8; SECRET_BYTES]) -> Self {
        Self { id, secret }
    }

    pub fn generate(id: Uuid) -> Result<Self, RandomUnavailable> {
        let mut secret = [0; SECRET_BYTES];
        random(&mut secret)?;
        Ok(Self { id, secret })
    }

    /// `vink_c1.<uuid simple>.<base64url secret>`; anything else is not a handle.
    pub fn parse(raw: &str) -> Option<Self> {
        let rest = raw.strip_prefix(CHALLENGE_PREFIX)?;
        let (id, secret) = rest.split_once('.')?;
        if id.len() != 32 {
            return None;
        }
        let id = Uuid::try_parse(id).ok()?;
        let bytes = URL_SAFE_NO_PAD.decode(secret).ok()?;
        let secret: [u8; SECRET_BYTES] = bytes.try_into().ok()?;
        Some(Self { id, secret })
    }

    pub fn encode(&self) -> String {
        format!(
            "{CHALLENGE_PREFIX}{}.{}",
            self.id.simple(),
            URL_SAFE_NO_PAD.encode(self.secret)
        )
    }

    /// Computes `SHA-256(domain || secret || payload)` without exposing the raw secret.
    pub(crate) fn hash_in_domain(&self, domain: &[u8], payload: &[u8]) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(domain);
        hasher.update(self.secret);
        hasher.update(payload);
        hasher.finalize().into()
    }

    /// Constant-time comparison against a stored verifier in `domain`.
    pub(crate) fn matches_in_domain(&self, domain: &[u8], payload: &[u8], stored: &[u8]) -> bool {
        stored.len() == 32 && bool::from(self.hash_in_domain(domain, payload).ct_eq(stored))
    }
}

impl fmt::Debug for ChallengeHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChallengeHandle(<redacted>)")
    }
}

/// An opaque session credential: 256 random bits for one [`SessionPurpose`]. Only its hash is
/// stored; the value exists in the response that issues it and in the client's HttpOnly cookie or
/// secure storage.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionCredential {
    purpose: SessionPurpose,
    secret: [u8; SECRET_BYTES],
}

impl SessionCredential {
    pub fn generate(purpose: SessionPurpose) -> Result<Self, RandomUnavailable> {
        let mut secret = [0; SECRET_BYTES];
        random(&mut secret)?;
        Ok(Self { purpose, secret })
    }

    const fn prefix(purpose: SessionPurpose) -> &'static str {
        match purpose {
            SessionPurpose::Product => SESSION_PREFIX,
            SessionPurpose::Staff => STAFF_SESSION_PREFIX,
        }
    }

    /// `vink_s1_<base64url>` (product) or `vink_t1_<base64url>` (staff); any other string is not
    /// a credential this authority issued.
    pub fn parse(raw: &str) -> Option<Self> {
        SessionPurpose::ALL.into_iter().find_map(|purpose| {
            let bytes = URL_SAFE_NO_PAD
                .decode(raw.strip_prefix(Self::prefix(purpose))?)
                .ok()?;
            Some(Self {
                purpose,
                secret: bytes.try_into().ok()?,
            })
        })
    }

    pub const fn purpose(&self) -> SessionPurpose {
        self.purpose
    }

    /// The value handed to the caller exactly once.
    pub fn encode(&self) -> String {
        format!(
            "{}{}",
            Self::prefix(self.purpose),
            URL_SAFE_NO_PAD.encode(self.secret)
        )
    }

    /// Lookup key in `sessions.token_hash`. The input has 256 bits of entropy, so an unsalted
    /// hash is not guessable; it keeps a database leak from yielding usable credentials. The
    /// domain separates purposes: the product domain is the one every earlier binary uses.
    pub fn hash(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(match self.purpose {
            SessionPurpose::Product => b"vink-identity/session/v1\0".as_slice(),
            SessionPurpose::Staff => b"vink-identity/staff-session/v1\0".as_slice(),
        });
        hasher.update(self.secret);
        hasher.finalize().into()
    }
}

impl fmt::Debug for SessionCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionCredential(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_round_trip_and_hash_in_separate_domains() {
        let handle = ChallengeHandle::generate(Uuid::now_v7()).unwrap();
        let encoded = handle.encode();
        assert_eq!(ChallengeHandle::parse(&encoded), Some(handle.clone()));
        let domain_a = b"vink-identity/test-a/v1\0";
        let domain_b = b"vink-identity/test-b/v1\0";
        let payload = b"042917";
        let stored = handle.hash_in_domain(domain_a, payload);
        assert!(handle.matches_in_domain(domain_a, payload, &stored));
        assert!(!handle.matches_in_domain(domain_a, b"042918", &stored));
        assert!(!handle.matches_in_domain(domain_b, payload, &stored));
        assert!(!handle.matches_in_domain(domain_a, payload, &stored[..31]));
        // Same id and payload, different secret: the stored verifier does not match.
        let other = ChallengeHandle::generate(handle.id).unwrap();
        assert!(!other.matches_in_domain(domain_a, payload, &stored));
        let secret_text = encoded.rsplit('.').next().unwrap();
        assert!(!format!("{handle:?}").contains(secret_text));
        for bad in [
            "",
            "vink_c1.",
            &encoded.replace("vink_c1.", "vink_c2."),
            &format!("{encoded}x"),
            &encoded[..encoded.len() - 2],
            &format!("vink_c1.{}.{}", handle.id.hyphenated(), secret_text),
        ] {
            assert_eq!(ChallengeHandle::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn session_credentials_are_opaque_and_hashed() {
        let credential = SessionCredential::generate(SessionPurpose::Product).unwrap();
        let encoded = credential.encode();
        assert!(encoded.starts_with("vink_s1_"));
        assert_eq!(encoded.len(), "vink_s1_".len() + 43);
        assert_eq!(SessionCredential::parse(&encoded), Some(credential.clone()));
        assert_ne!(
            credential.hash(),
            SessionCredential::generate(SessionPurpose::Product)
                .unwrap()
                .hash()
        );
        assert!(!format!("{credential:?}").contains(&encoded[8..]));
        for bad in [
            "",
            "fixture-credential-accepted",
            "vink_s1_",
            &encoded[..encoded.len() - 1],
            &encoded.replace("vink_s1_", "vink_s2_"),
        ] {
            assert_eq!(SessionCredential::parse(bad), None, "{bad:?}");
        }
    }

    /// #744 AC-11: the purpose is part of the credential. A legacy verifier strips only
    /// `vink_s1_` and hashes in the product domain, so neither the staff credential nor a
    /// prefix-swapped forgery of it can match the stored staff hash.
    #[test]
    fn staff_credentials_have_their_own_prefix_and_hash_domain() {
        let staff = SessionCredential::generate(SessionPurpose::Staff).unwrap();
        let encoded = staff.encode();
        assert!(encoded.starts_with("vink_t1_"));
        assert_eq!(encoded.len(), "vink_t1_".len() + 43);
        let parsed = SessionCredential::parse(&encoded).unwrap();
        assert_eq!(parsed.purpose(), SessionPurpose::Staff);
        assert_eq!(parsed.hash(), staff.hash());
        let swapped = SessionCredential::parse(&encoded.replacen("vink_t1_", "vink_s1_", 1))
            .expect("same secret, product prefix");
        assert_eq!(swapped.purpose(), SessionPurpose::Product);
        assert_ne!(swapped.hash(), staff.hash());
        let legacy_hash = |secret: &str| -> [u8; 32] {
            let bytes = URL_SAFE_NO_PAD.decode(secret).unwrap();
            let mut hasher = Sha256::new();
            hasher.update(b"vink-identity/session/v1\0");
            hasher.update(bytes);
            hasher.finalize().into()
        };
        assert!(encoded.strip_prefix("vink_s1_").is_none());
        assert_ne!(legacy_hash(&encoded["vink_t1_".len()..]), staff.hash());
        assert_eq!(
            legacy_hash(&swapped.encode()["vink_s1_".len()..]),
            swapped.hash(),
            "product hashing is unchanged for every session issued before #744"
        );
        assert!(!format!("{staff:?}").contains(&encoded[8..]));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecondMethod {
    Totp,
    RecoveryCode,
}

impl SecondMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::Totp => "totp",
            Self::RecoveryCode => "recovery_code",
        }
    }
}
