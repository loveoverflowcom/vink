//! Pure policy for external OAuth/OIDC sign-in providers (PR 2, #1241 / VDR-AUTH-GOOGLE-SIGN-IN@r1):
//! provider identifiers, case-sensitive provider subjects, browser-bound sign-in handles, OAuth
//! state/nonce/PKCE secrets, and the Rule-4 mailbox-authority decision.
//!
//! No I/O except the operating system's random generator. Secrets, provider subjects and emails
//! never reach `Debug`, logs or error messages.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::credential::{RandomUnavailable, random};
use crate::email_code::EmailAddress;

const SECRET_BYTES: usize = 32;
const HANDLE_PREFIX: &str = "vink_g1.";

/// External identity providers accepted by Identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalProvider {
    Google,
}

impl ExternalProvider {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "google" => Some(Self::Google),
            _ => None,
        }
    }

    /// Domain-separated SHA-256 digest of `(provider, subject)` for unlink audit/revocation
    /// fences, avoiding retention of raw `provider_subject` after unlinking.
    pub fn subject_hash(self, subject: &ProviderSubject) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"vink-identity/external-subject/v1\0");
        hasher.update(self.as_str().as_bytes());
        hasher.update(b"\0");
        hasher.update(subject.as_str().as_bytes());
        hasher.finalize().into()
    }
}

/// Case-sensitive external provider subject (`sub`), 1..=255 printable ASCII bytes, verbatim.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ProviderSubject(String);

impl ProviderSubject {
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() || raw.len() > 255 || !raw.bytes().all(|b| b.is_ascii_graphic()) {
            return None;
        }
        Some(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ProviderSubject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProviderSubject(<redacted>)")
    }
}

/// Browser-bound handle of one single-use external sign-in transaction (`external_sign_ins`).
/// The database stores only `SHA-256(domain, secret)`, so neither a leaked row nor a leaked
/// OAuth `state` parameter can finish a sign-in from another browser.
#[derive(Clone, PartialEq, Eq)]
pub struct ExternalSignInHandle {
    pub id: Uuid,
    secret: [u8; SECRET_BYTES],
}

impl ExternalSignInHandle {
    pub fn generate(id: Uuid) -> Result<Self, RandomUnavailable> {
        let mut secret = [0; SECRET_BYTES];
        random(&mut secret)?;
        Ok(Self { id, secret })
    }

    /// `vink_g1.<uuid simple>.<base64url secret>`; any other string is rejected.
    pub fn parse(raw: &str) -> Option<Self> {
        let rest = raw.strip_prefix(HANDLE_PREFIX)?;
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
            "{HANDLE_PREFIX}{}.{}",
            self.id.simple(),
            URL_SAFE_NO_PAD.encode(self.secret)
        )
    }

    pub fn browser_hash(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"vink-identity/external-sign-in-browser/v1\0");
        hasher.update(self.secret);
        hasher.finalize().into()
    }
}

impl fmt::Debug for ExternalSignInHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExternalSignInHandle")
            .field("id", &self.id)
            .field("secret", &"<redacted>")
            .finish()
    }
}

/// Domain-separated hash of an OAuth `state` parameter stored in `external_sign_ins.state_hash`.
pub fn hash_oauth_state(raw_state: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"vink-identity/external-sign-in-state/v1\0");
    hasher.update(raw_state.as_bytes());
    hasher.finalize().into()
}

/// 256-bit random OAuth `state` parameter (base64url without padding).
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthState(String);

impl OAuthState {
    pub fn generate() -> Result<Self, RandomUnavailable> {
        let mut raw = [0u8; SECRET_BYTES];
        random(&mut raw)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(raw)))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn hash(&self) -> [u8; 32] {
        hash_oauth_state(&self.0)
    }
}

impl fmt::Debug for OAuthState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OAuthState(<redacted>)")
    }
}

/// 256-bit random OIDC `nonce` parameter (base64url without padding).
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthNonce(String);

impl OAuthNonce {
    pub fn generate() -> Result<Self, RandomUnavailable> {
        let mut raw = [0u8; SECRET_BYTES];
        random(&mut raw)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(raw)))
    }

    pub(crate) fn from_stored(raw: String) -> Self {
        Self(raw)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for OAuthNonce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OAuthNonce(<redacted>)")
    }
}

/// 256-bit random RFC 7636 PKCE verifier (43 base64url characters, `S256` challenge).
#[derive(Clone, PartialEq, Eq)]
pub struct PkceVerifier(String);

impl PkceVerifier {
    pub fn generate() -> Result<Self, RandomUnavailable> {
        let mut raw = [0u8; SECRET_BYTES];
        random(&mut raw)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(raw)))
    }

    pub(crate) fn from_stored(raw: String) -> Self {
        Self(raw)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    /// `BASE64URL(SHA256(ASCII(verifier)))` for `code_challenge_method=S256`.
    pub fn s256_challenge(&self) -> String {
        let digest = Sha256::digest(self.0.as_bytes());
        URL_SAFE_NO_PAD.encode(digest)
    }
}

impl fmt::Debug for PkceVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PkceVerifier(<redacted>)")
    }
}

/// Claims extracted from a signature-, issuer-, audience-, nonce- and expiry-verified ID token.
/// Passed into T2 (`AccountStore::complete_external_sign_in`).
#[derive(Clone, PartialEq, Eq)]
pub struct VerifiedExternalClaims {
    pub provider: ExternalProvider,
    pub subject: ProviderSubject,
    /// Parsed mailbox from the verified ID token. Optional because Rule 1 (already-linked `sub`)
    /// signs into the linked account without examining the email claim.
    pub email: Option<EmailAddress>,
    /// Must be JSON boolean `true` for Rules 2–5.
    pub email_verified: bool,
    /// Google Workspace `hd` claim from the verified ID token, if present.
    pub hosted_domain: Option<String>,
}

impl fmt::Debug for VerifiedExternalClaims {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedExternalClaims")
            .field("provider", &self.provider)
            .field("subject", &"<redacted>")
            .field("has_email", &self.email.is_some())
            .field("email_verified", &self.email_verified)
            .field("has_hosted_domain", &self.hosted_domain.is_some())
            .finish()
    }
}

/// Rule 4 (`docs/domains/accounts/google-sign-in.md` §2): Google has direct mailbox authority
/// only for exact `gmail.com` addresses or Google Workspace domains explicitly attested by a
/// valid `hd` claim matching the mailbox domain in the signed ID token. Third-party mailboxes,
/// missing/empty/mismatched `hd` and non-`gmail.com` consumer domains fall through to Rule 5
/// (`google_sign_up` email OTP).
pub fn is_google_authoritative_email(email: &EmailAddress, hosted_domain: Option<&str>) -> bool {
    let Some((_, domain)) = email.as_str().split_once('@') else {
        return false;
    };
    if domain == "gmail.com" {
        return true;
    }
    let Some(raw_hd) = hosted_domain else {
        return false;
    };
    let Some(hd) = normalize_hosted_domain(raw_hd) else {
        return false;
    };
    hd != "gmail.com" && hd == domain
}

fn normalize_hosted_domain(raw: &str) -> Option<String> {
    if raw.is_empty()
        || raw.len() > 253
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
        || raw.contains('@')
    {
        return None;
    }
    let normalized: String = raw.to_lowercase().nfc().collect();
    if normalized.len() > 253 {
        return None;
    }
    let labels_ok = normalized.split('.').count() >= 2
        && normalized
            .split('.')
            .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'));
    labels_ok.then_some(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_subject_is_case_sensitive_ascii_and_redacted() {
        let a = ProviderSubject::parse("109876543210987654321").unwrap();
        let upper = ProviderSubject::parse("SubABC").unwrap();
        let lower = ProviderSubject::parse("subabc").unwrap();
        assert_ne!(upper, lower);
        assert_ne!(
            ExternalProvider::Google.subject_hash(&upper),
            ExternalProvider::Google.subject_hash(&lower)
        );
        assert_eq!(format!("{a:?}"), "ProviderSubject(<redacted>)");
        assert!(ProviderSubject::parse(&"x".repeat(255)).is_some());
        for bad in [
            "",
            "has space",
            "has\nnewline",
            "has\0nul",
            "tiếng-việt",
            &"x".repeat(256),
        ] {
            assert_eq!(ProviderSubject::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn sign_in_handle_round_trips_and_never_collides_with_challenge_handles() {
        let handle = ExternalSignInHandle::generate(Uuid::now_v7()).unwrap();
        let encoded = handle.encode();
        assert!(encoded.starts_with("vink_g1."));
        assert_eq!(ExternalSignInHandle::parse(&encoded), Some(handle.clone()));
        assert_eq!(crate::credential::ChallengeHandle::parse(&encoded), None);
        let secret_part = encoded.rsplit('.').next().unwrap();
        assert!(!format!("{handle:?}").contains(secret_part));
        let other = ExternalSignInHandle::generate(handle.id).unwrap();
        assert_ne!(handle.browser_hash(), other.browser_hash());
        for bad in [
            "",
            "vink_g1.",
            &encoded.replace("vink_g1.", "vink_c1."),
            &format!("{encoded}x"),
            &encoded[..encoded.len() - 2],
        ] {
            assert_eq!(ExternalSignInHandle::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn oauth_secrets_and_pkce_challenge_are_redacted() {
        let state = OAuthState::generate().unwrap();
        let nonce = OAuthNonce::generate().unwrap();
        let verifier = PkceVerifier::generate().unwrap();
        assert_eq!(state.expose().len(), 43);
        assert_eq!(nonce.expose().len(), 43);
        assert_eq!(verifier.expose().len(), 43);
        assert_eq!(verifier.s256_challenge().len(), 43);
        assert_ne!(verifier.s256_challenge(), verifier.expose());
        assert_eq!(hash_oauth_state(state.expose()), state.hash());
        assert!(!format!("{state:?}").contains(state.expose()));
        assert!(!format!("{nonce:?}").contains(nonce.expose()));
        assert!(!format!("{verifier:?}").contains(verifier.expose()));
    }

    #[test]
    fn google_email_authority_accepts_only_exact_gmail_or_matching_workspace_hd() {
        let mail = |s: &str| EmailAddress::parse(s).unwrap();
        assert!(is_google_authoritative_email(
            &mail("tac.gia+1@gmail.com"),
            None
        ));
        assert!(is_google_authoritative_email(
            &mail("bien.tap@toa-soan.vn"),
            Some("toa-soan.vn")
        ));
        assert!(is_google_authoritative_email(
            &mail("bien.tap@toa-soan.vn"),
            Some("TOA-SOAN.VN")
        ));
        // Empty, missing, invalid or mismatched `hd` must require OTP (Rule 5).
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@yahoo.com"),
            None
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@toa-soan.vn"),
            Some("")
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@toa-soan.vn"),
            Some("   ")
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@toa-soan.vn"),
            Some("khac.vn")
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@yahoo.com"),
            Some("gmail.com")
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@fakegmail.com"),
            None
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@sub.gmail.com"),
            None
        ));
        assert!(!is_google_authoritative_email(
            &mail("ban.doc@googlemail.com"),
            None
        ));
    }
}
