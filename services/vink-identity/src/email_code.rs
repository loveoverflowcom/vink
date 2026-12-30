//! Pure policy of the native email-code authority (D-05/S-03 spike): address normalisation,
//! one-time codes, registration tokens, email-code challenge verifiers and the decision for one
//! code attempt. Shared credential types (`SessionPurpose`, `SessionCredential`, `ChallengeHandle`
//! and OS randomness) live in [`crate::credential`]. No I/O except the operating system's random
//! generator.
//!
//! The authority proves *control of a mailbox* when the person signs in. That is the assurance of
//! a password account with email reset, without a password to store or reuse; it is not an
//! authenticator in the NIST SP 800-63B sense (email "SHALL NOT be used for out-of-band
//! authentication"). Phishing-resistant factors (passkeys) are a later, separate credential type
//! on the same account. See `docs/domains/accounts/authentication-authority.md`.
//!
//! Secrets never reach `Debug`, logs or error messages: every secret type prints `<redacted>`.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use time::Duration;
use unicode_normalization::UnicodeNormalization;

use crate::credential::{ChallengeHandle, RandomUnavailable, SessionPurpose, random};

const SECRET_BYTES: usize = 32;
const CODE_DIGITS: usize = 6;
/// Short-lived (30m fixed) registration session token issued after proving mailbox ownership.
/// Separate prefix and hash domain from Product (`vink_s1_`) and Staff (`vink_t1_`) sessions so it
/// can never authenticate a Product or Staff request.
const REGISTRATION_SESSION_PREFIX: &str = "vink_r1_";
const EMAIL_CODE_DOMAIN: &[u8] = b"vink-identity/email-code/v1\0";
const RESET_HANDLE_DOMAIN: &[u8] = b"vink-identity/reset-handle/v1\0";

/// Limits of the spike. Values follow the cited guidance where one exists (NIST SP 800-63B-4:
/// 30 days overall at AAL1; at least 64 bits of session secret) and are otherwise provisional.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub challenge_ttl: Duration,
    /// Absolute lifetime of a single-use external OAuth sign-in transaction (max 10m in schema).
    pub external_sign_in_ttl: Duration,
    /// Absolute lifetime of a verified-email registration session (Stage 2 → Stage 3); never sliding.
    pub registration_session_ttl: Duration,
    /// Wrong codes allowed per challenge; the next wrong code closes it.
    pub max_attempts: i32,
    /// Challenges per address within [`Policy::throttle_window`], any purpose except the Staff
    /// second factor, which has its own ceiling.
    pub max_challenges_per_window: i64,
    /// Staff second-factor codes per account within [`Policy::throttle_window`] (#747 Q14). A code
    /// is mailed only after the password verified, and sensitive operations need a sign-in within
    /// five minutes, so the shared per-address ceiling (3) would refuse an ordinary working
    /// session. Proposed value, pending review with the Staff security parameters.
    pub max_staff_codes_per_window: i64,
    pub throttle_window: Duration,
    /// Verified email changes an account may start within [`Policy::account_window`].
    pub max_email_changes_per_window: i64,
    pub account_window: Duration,
    /// Challenges across all addresses within [`Policy::global_window`]: a ceiling on mail volume
    /// (and cost) when requests rotate addresses and networks. Operators tune it
    /// (`VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT`); reaching it refuses new codes for everyone, which
    /// is the intended degradation under a flood.
    pub max_challenges_globally: i64,
    pub global_window: Duration,
    /// Absolute Product session lifetime; there is no sliding renewal.
    pub session_ttl: Duration,
    /// Absolute Staff session lifetime (#747 Q14: shorter than Product, chosen by the owner on
    /// 02/12/2026 as eight hours). No sliding renewal; signing in again issues a new session.
    pub staff_session_ttl: Duration,
}

impl Policy {
    /// The absolute lifetime of a session issued for `purpose`.
    pub const fn session_ttl_for(&self, purpose: SessionPurpose) -> Duration {
        match purpose {
            SessionPurpose::Product => self.session_ttl,
            SessionPurpose::Staff => self.staff_session_ttl,
        }
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            challenge_ttl: Duration::minutes(10),
            external_sign_in_ttl: Duration::minutes(10),
            registration_session_ttl: Duration::minutes(30),
            max_attempts: 5,
            max_challenges_per_window: 3,
            max_staff_codes_per_window: 10,
            throttle_window: Duration::minutes(15),
            max_email_changes_per_window: 3,
            account_window: Duration::hours(1),
            max_challenges_globally: 200,
            global_window: Duration::minutes(10),
            session_ttl: Duration::days(30),
            staff_session_ttl: Duration::hours(8),
        }
    }
}

/// A mailbox address normalised for comparison: trimmed, NFC, lower case. It is a login handle
/// and a delivery target, never an identity key (the subject is the account id).
#[derive(Clone, PartialEq, Eq)]
pub struct EmailAddress(String);

impl EmailAddress {
    /// Accepts `local@domain` with a non-empty local part (≤ 64 bytes), a dotted domain without
    /// empty labels (≤ 253 bytes), no whitespace or control characters and ≤ 254 bytes in total.
    /// Provider-specific rewriting (dots, `+tags`) is not applied: two spellings are two mailboxes.
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized: String = raw.trim().to_lowercase().nfc().collect();
        if normalized.len() > 254
            || normalized
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return None;
        }
        let (local, domain) = normalized.split_once('@')?;
        let labels_ok = domain.split('.').count() >= 2
            && domain
                .split('.')
                .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'));
        let valid = !local.is_empty()
            && local.len() <= 64
            && !domain.contains('@')
            && domain.len() <= 253
            && labels_ok;
        valid.then_some(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for EmailAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EmailAddress(<redacted>)")
    }
}

/// A six-digit one-time code as the person typed it.
#[derive(Clone, PartialEq, Eq)]
pub struct Code([u8; CODE_DIGITS]);

impl Code {
    /// Exactly six ASCII digits; the App strips spaces before sending.
    pub fn parse(raw: &str) -> Option<Self> {
        let bytes = raw.as_bytes();
        (bytes.len() == CODE_DIGITS && bytes.iter().all(u8::is_ascii_digit)).then(|| {
            let mut code = [0; CODE_DIGITS];
            code.copy_from_slice(bytes);
            Self(code)
        })
    }

    /// Uniform over 000000–999999 (rejection sampling, no modulo bias).
    pub(crate) fn generate() -> Result<Self, RandomUnavailable> {
        const RANGE: u32 = 1_000_000;
        let limit = u32::MAX - (u32::MAX % RANGE);
        loop {
            let mut raw = [0u8; 4];
            random(&mut raw)?;
            let value = u32::from_le_bytes(raw);
            if value < limit {
                let text = format!("{:06}", value % RANGE);
                return Ok(Self::parse(&text).expect("six digits"));
            }
        }
    }

    /// The digits, for the mail body only.
    pub fn expose(&self) -> &str {
        std::str::from_utf8(&self.0).expect("ASCII digits")
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Code(<redacted>)")
    }
}

/// The stored verifier for `code` under `handle`'s secret.
pub(crate) fn code_hash(handle: &ChallengeHandle, code: &Code) -> [u8; 32] {
    handle.hash_in_domain(EMAIL_CODE_DOMAIN, &code.0)
}

/// Constant-time comparison of `code` under `handle`'s secret with a stored verifier.
pub(crate) fn code_matches(handle: &ChallengeHandle, code: &Code, stored: &[u8]) -> bool {
    handle.matches_in_domain(EMAIL_CODE_DOMAIN, &code.0, stored)
}

/// Separate verifier for browser-bound resend and receipt reads, without an OTP.
pub(crate) fn recovery_hash(handle: &ChallengeHandle) -> [u8; 32] {
    handle.hash_in_domain(RESET_HANDLE_DOMAIN, &[])
}

/// An opaque 256-bit registration session token issued after proving mailbox control (Stage 2 or
/// email-code sign-in for a brand-new address). Bound to one verified email, fixed 30-minute
/// absolute expiry, and authorized *only* to complete account registration — never parsed or
/// accepted by [`crate::credential::SessionCredential`].
#[derive(Clone, PartialEq, Eq)]
pub struct RegistrationToken([u8; SECRET_BYTES]);

impl RegistrationToken {
    pub(crate) fn generate() -> Result<Self, RandomUnavailable> {
        let mut secret = [0; SECRET_BYTES];
        random(&mut secret)?;
        Ok(Self(secret))
    }

    /// `vink_r1_<base64url>`; anything else (including Product/Staff session credentials) is rejected.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD
            .decode(raw.strip_prefix(REGISTRATION_SESSION_PREFIX)?)
            .ok()?;
        Some(Self(bytes.try_into().ok()?))
    }

    pub(crate) fn encode(&self) -> String {
        format!(
            "{REGISTRATION_SESSION_PREFIX}{}",
            URL_SAFE_NO_PAD.encode(self.0)
        )
    }

    /// Lookup key in `registration_sessions.token_hash`, isolated by its own hash domain.
    pub(crate) fn hash(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"vink-identity/registration-session/v1\0");
        hasher.update(self.0);
        hasher.finalize().into()
    }
}

impl fmt::Debug for RegistrationToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RegistrationToken(<redacted>)")
    }
}

/// The stored state of a challenge when a code arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChallengeState {
    pub consumed: bool,
    pub expired: bool,
    pub failed_attempts: i32,
}

/// Decision for one attempt. `Accept` consumes the challenge; `Wrong` records a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Attempt {
    Accept,
    /// Wrong code; `closes` when this failure uses the last allowed attempt.
    Wrong {
        closes: bool,
    },
    /// Expired, consumed or out of attempts: nothing is recorded and the person must restart.
    Closed,
}

/// A closed challenge never accepts, even with the right code; a consumed one is never reused.
pub(crate) fn decide_attempt(
    state: ChallengeState,
    code_matches: bool,
    policy: &Policy,
) -> Attempt {
    if state.consumed || state.expired || state.failed_attempts >= policy.max_attempts {
        Attempt::Closed
    } else if code_matches {
        Attempt::Accept
    } else {
        Attempt::Wrong {
            closes: state.failed_attempts + 1 >= policy.max_attempts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credential::SessionCredential;
    use uuid::Uuid;

    #[test]
    fn addresses_are_normalised_but_not_rewritten() {
        let a = EmailAddress::parse("  Tac.Gia+Tho@Vi-Du.VN ").unwrap();
        assert_eq!(a.as_str(), "tac.gia+tho@vi-du.vn");
        // NFC: a decomposed "ư" + combining hook equals the precomposed spelling.
        let composed = EmailAddress::parse("người@ví-dụ.vn").unwrap();
        let decomposed =
            EmailAddress::parse("ngu\u{031b}o\u{031b}\u{0300}i@vi\u{0301}-du\u{0323}.vn");
        assert_eq!(Some(composed.clone()), decomposed);
        // Provider-specific rewriting is not applied.
        assert_ne!(
            EmailAddress::parse("tacgia@vi-du.vn"),
            EmailAddress::parse("tac.gia@vi-du.vn")
        );
        assert!(!format!("{composed:?}").contains("người"));
        for bad in [
            "",
            "khong-co-a-cong",
            "@vi-du.vn",
            "a@",
            "a@localhost",
            "a@b..vn",
            "a@-b.vn",
            "a b@vi-du.vn",
            "a@b@vi-du.vn",
            "a\u{0007}@vi-du.vn",
            &format!("{}@vi-du.vn", "a".repeat(65)),
            &format!("a@{}.vn", "b".repeat(254)),
        ] {
            assert_eq!(EmailAddress::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn codes_are_six_digits_and_uniformly_spread() {
        for bad in ["", "12345", "1234567", "12345a", "١٢٣٤٥٦", " 123456"] {
            assert_eq!(Code::parse(bad), None, "{bad:?}");
        }
        let mut first_digit = [0u32; 10];
        for _ in 0..5_000 {
            let code = Code::generate().unwrap();
            assert_eq!(Code::parse(code.expose()), Some(code.clone()));
            first_digit[usize::from(code.0[0] - b'0')] += 1;
        }
        // A coarse sanity bound (expected 500 each), not a statistical proof of uniformity.
        assert!(
            first_digit.iter().all(|n| (300..700).contains(n)),
            "{first_digit:?}"
        );
        assert_eq!(
            format!("{:?}", Code::parse("123456").unwrap()),
            "Code(<redacted>)"
        );
    }

    #[test]
    fn code_verifiers_bind_code_to_handle_secret_and_stay_distinct_from_recovery_hash() {
        let handle = ChallengeHandle::generate(Uuid::now_v7()).unwrap();
        let code = Code::parse("042917").unwrap();
        let stored = code_hash(&handle, &code);
        assert!(code_matches(&handle, &code, &stored));
        assert!(!code_matches(
            &handle,
            &Code::parse("042918").unwrap(),
            &stored
        ));
        assert!(!code_matches(&handle, &code, &stored[..31]));
        assert_ne!(recovery_hash(&handle), stored);
        // Same id and code, different secret: the stored verifier does not match.
        let other = ChallengeHandle::generate(handle.id).unwrap();
        assert!(!code_matches(&other, &code, &stored));
    }

    #[test]
    fn registration_tokens_have_their_own_prefix_and_hash_domain() {
        let token = RegistrationToken::generate().unwrap();
        let encoded = token.encode();
        assert!(encoded.starts_with("vink_r1_"));
        assert_eq!(encoded.len(), "vink_r1_".len() + 43);
        assert_eq!(RegistrationToken::parse(&encoded), Some(token.clone()));
        assert_eq!(SessionCredential::parse(&encoded), None);
        let forged_product = encoded.replacen("vink_r1_", "vink_s1_", 1);
        let product = SessionCredential::parse(&forged_product).unwrap();
        assert_ne!(product.hash(), token.hash());
        assert_eq!(RegistrationToken::parse(&forged_product), None);
        assert!(!format!("{token:?}").contains(&encoded[8..]));
        for bad in [
            "",
            "vink_r1_",
            &encoded[..encoded.len() - 1],
            &encoded.replace("vink_r1_", "vink_t1_"),
        ] {
            assert_eq!(RegistrationToken::parse(bad), None, "{bad:?}");
        }
    }

    /// Every reachable state × answer within the attempt bound (a finite exhaustive check).
    #[test]
    fn attempts_never_accept_a_closed_challenge_and_close_on_the_last_failure() {
        let policy = Policy::default();
        for consumed in [false, true] {
            for expired in [false, true] {
                for failed_attempts in 0..=policy.max_attempts + 1 {
                    for code_matches in [false, true] {
                        let state = ChallengeState {
                            consumed,
                            expired,
                            failed_attempts,
                        };
                        let decision = decide_attempt(state, code_matches, &policy);
                        let open = !consumed && !expired && failed_attempts < policy.max_attempts;
                        match decision {
                            Attempt::Accept => assert!(open && code_matches, "{state:?}"),
                            Attempt::Wrong { closes } => {
                                assert!(open && !code_matches, "{state:?}");
                                assert_eq!(closes, failed_attempts + 1 == policy.max_attempts);
                            }
                            Attempt::Closed => assert!(!open, "{state:?}"),
                        }
                    }
                }
            }
        }
    }
}
