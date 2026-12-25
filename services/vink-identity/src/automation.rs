//! Automation credentials (#1279): the token a program presents and the limits of issuing one.
//! Pure policy; the rows live in [`crate::accounts`]. A token is never a session: it has its own
//! prefix and hash domain, belongs to an automation subject rather than an account, and is
//! accepted only by a verification that asks for `automation`.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::email_code::{RandomUnavailable, random};

/// The authority of every automation subject. It differs from the native account authority, so
/// a program's subject can never be read as a person's.
pub const AUTHORITY: &str = "vink-automation";

const TOKEN_PREFIX: &str = "vink_a1_";
const SECRET_BYTES: usize = 32;

/// Unrevoked, unexpired tokens one subject may hold at once (Q3).
pub const MAX_ACTIVE_TOKENS: i64 = 2;

/// An opaque automation token: 256 random bits. Only its hash is stored; the value exists in the
/// output of the command that issues it and wherever the operator puts it.
#[derive(Clone, PartialEq, Eq)]
pub struct AutomationToken([u8; SECRET_BYTES]);

impl AutomationToken {
    pub fn generate() -> Result<Self, RandomUnavailable> {
        let mut secret = [0; SECRET_BYTES];
        random(&mut secret)?;
        Ok(Self(secret))
    }

    /// Exactly `vink_a1_<base64url>`; nothing is trimmed, so a value pasted with extra
    /// whitespace is not a token.
    pub fn parse(raw: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD
            .decode(raw.strip_prefix(TOKEN_PREFIX)?)
            .ok()?;
        Some(Self(bytes.try_into().ok()?))
    }

    /// The value handed to the operator exactly once.
    pub fn encode(&self) -> String {
        format!("{TOKEN_PREFIX}{}", URL_SAFE_NO_PAD.encode(self.0))
    }

    /// Lookup key in `automation_tokens.token_hash`, in its own domain: no session row can be
    /// matched by a token, nor a token row by a session credential.
    pub fn hash(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"vink-identity/automation-token/v1\0");
        hasher.update(self.0);
        hasher.finalize().into()
    }
}

impl fmt::Debug for AutomationToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AutomationToken(<redacted>)")
    }
}

/// Absolute lifetime of a token in whole days (Q3): 30 by default, 1 to 90. Never renewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenLifetime(u16);

impl TokenLifetime {
    pub const MAX_DAYS: u16 = 90;

    pub fn from_days(days: u16) -> Option<Self> {
        (1..=Self::MAX_DAYS).contains(&days).then_some(Self(days))
    }

    pub const fn days(self) -> u16 {
        self.0
    }

    pub fn seconds(self) -> f64 {
        f64::from(self.0) * 86_400.0
    }
}

impl Default for TokenLifetime {
    fn default() -> Self {
        Self(30)
    }
}

/// The operator's name for a subject or a token, shown by `list`: 1 to 100 characters on one
/// line. A value that carries a token is refused, so a paste mistake cannot store one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label(String);

impl Label {
    pub const MAX_CHARS: usize = 100;

    pub fn parse(raw: &str) -> Option<Self> {
        let label = raw.trim();
        let fits = (1..=Self::MAX_CHARS).contains(&label.chars().count());
        (fits && !label.chars().any(char::is_control) && !label.contains(TOKEN_PREFIX))
            .then(|| Self(label.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_round_trips_only_in_its_exact_form() {
        let token = AutomationToken::generate().unwrap();
        let encoded = token.encode();
        assert!(encoded.starts_with("vink_a1_"));
        assert_eq!(AutomationToken::parse(&encoded), Some(token.clone()));
        assert_ne!(AutomationToken::generate().unwrap(), token);
        assert!(!format!("{token:?}").contains(&encoded[TOKEN_PREFIX.len()..]));
        for bad in [
            String::new(),
            TOKEN_PREFIX.into(),
            format!(" {encoded}"),
            format!("{encoded} "),
            format!("{encoded}\n"),
            format!("{encoded}A"),
            encoded[..encoded.len() - 1].into(),
            encoded.replacen("vink_a1_", "vink_s1_", 1),
            encoded.replacen("vink_a1_", "VINK_A1_", 1),
            encoded[TOKEN_PREFIX.len()..].into(),
        ] {
            assert_eq!(AutomationToken::parse(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_token_hashes_in_its_own_domain() {
        use crate::email_code::{SessionCredential, SessionPurpose};
        let session = SessionCredential::generate(SessionPurpose::Product).unwrap();
        let same_secret = session.encode().replacen("vink_s1_", TOKEN_PREFIX, 1);
        let token = AutomationToken::parse(&same_secret).unwrap();
        assert_ne!(token.hash(), session.hash());
        assert_eq!(SessionCredential::parse(&same_secret), None);
    }

    #[test]
    fn lifetime_is_thirty_days_unless_asked_and_never_above_ninety() {
        assert_eq!(TokenLifetime::default().days(), 30);
        assert_eq!(TokenLifetime::from_days(1).unwrap().seconds(), 86_400.0);
        assert_eq!(TokenLifetime::from_days(90).unwrap().days(), 90);
        for bad in [0, 91, u16::MAX] {
            assert_eq!(TokenLifetime::from_days(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_label_is_one_short_line_without_a_token() {
        assert_eq!(
            Label::parse("  bot kiểm duyệt ").unwrap().as_str(),
            "bot kiểm duyệt"
        );
        assert!(Label::parse(&"ế".repeat(Label::MAX_CHARS)).is_some());
        let pasted = format!("máy A {}", AutomationToken::generate().unwrap().encode());
        for bad in [
            "",
            "   ",
            "hai\ndòng",
            "\u{1b}[2J",
            &"a".repeat(Label::MAX_CHARS + 1),
            &pasted,
        ] {
            assert_eq!(Label::parse(bad), None, "{bad:?}");
        }
    }
}
