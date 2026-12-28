//! What a person types to name the account whose password they prove (#1357, USER-08@r3): the
//! verified email address, or the retired username until #1360 removes that variant.
//!
//! Neither form is ever printed: both inner types redact [`std::fmt::Debug`], and
//! [`RawIdentifier`] has none.

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::email_code::EmailAddress;
use crate::password::Username;

/// Separates the key of an unknown identifier from every other hash. The migration
/// `20261228000000_email_password_sign_in` computes the same value for the previous Identity.
const UNKNOWN_KEY_DOMAIN: &[u8] = b"vink-identity/sign-in-identifier/v1\0";

/// A canonical identifier. It names an account for one password check and grants nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInIdentifier {
    Email(EmailAddress),
    Username(Username),
}

impl SignInIdentifier {
    /// `None` for a value outside its policy, which can name no account.
    pub(crate) fn parse(raw: RawIdentifier<'_>) -> Option<Self> {
        match raw {
            RawIdentifier::Email(raw) => EmailAddress::parse(raw).map(Self::Email),
            RawIdentifier::Username(raw) => Username::parse(raw).ok().map(Self::Username),
        }
    }

    /// Throttle key of an identifier without an account: the text itself is not stored.
    pub(crate) fn unknown_key(&self) -> [u8; 32] {
        let canonical = match self {
            Self::Email(address) => address.as_str(),
            Self::Username(username) => username.as_str(),
        };
        let mut hasher = Sha256::new();
        hasher.update(UNKNOWN_KEY_DOMAIN);
        hasher.update(canonical.as_bytes());
        hasher.finalize().into()
    }
}

impl From<EmailAddress> for SignInIdentifier {
    fn from(address: EmailAddress) -> Self {
        Self::Email(address)
    }
}

impl From<Username> for SignInIdentifier {
    fn from(username: Username) -> Self {
        Self::Username(username)
    }
}

/// The identifier field of a request before its policy is applied.
#[derive(Clone, Copy)]
pub(crate) enum RawIdentifier<'a> {
    Email(&'a str),
    Username(&'a str),
}

/// A request named both an email and a username.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AmbiguousIdentifier;

impl<'a> RawIdentifier<'a> {
    /// At most one identifier; the caller decides whether none is allowed.
    pub(crate) fn at_most_one(
        email: Option<&'a str>,
        username: Option<&'a str>,
    ) -> Result<Option<Self>, AmbiguousIdentifier> {
        match (email, username) {
            (Some(_), Some(_)) => Err(AmbiguousIdentifier),
            (Some(email), None) => Ok(Some(Self::Email(email))),
            (None, Some(username)) => Ok(Some(Self::Username(username))),
            (None, None) => Ok(None),
        }
    }

    /// How the person signed in, for operator logs: never the value (#1360 counts the
    /// remaining username sign-ins).
    pub(crate) const fn kind(self) -> &'static str {
        match self {
            Self::Email(_) => "email",
            Self::Username(_) => "username",
        }
    }
}

/// Whose password is being proven.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordSubject {
    /// Whoever the identifier names.
    Named(SignInIdentifier),
    /// The account of a verified session. An identifier sent along must be its own.
    Session {
        account: Uuid,
        identifier: Option<SignInIdentifier>,
    },
}

impl From<SignInIdentifier> for PasswordSubject {
    fn from(identifier: SignInIdentifier) -> Self {
        Self::Named(identifier)
    }
}

impl PasswordSubject {
    pub(crate) fn identifier(&self) -> Option<&SignInIdentifier> {
        match self {
            Self::Named(identifier) => Some(identifier),
            Self::Session { identifier, .. } => identifier.as_ref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(raw: &str) -> Option<SignInIdentifier> {
        SignInIdentifier::parse(RawIdentifier::Email(raw))
    }

    #[test]
    fn a_request_names_at_most_one_identifier() {
        assert!(matches!(
            RawIdentifier::at_most_one(Some("a@vi-du.vn"), None),
            Ok(Some(RawIdentifier::Email("a@vi-du.vn")))
        ));
        assert!(matches!(
            RawIdentifier::at_most_one(None, Some("tac_gia")),
            Ok(Some(RawIdentifier::Username("tac_gia")))
        ));
        assert!(matches!(RawIdentifier::at_most_one(None, None), Ok(None)));
        assert!(RawIdentifier::at_most_one(Some("a@vi-du.vn"), Some("tac_gia")).is_err());
        // An empty value is still a sent field.
        assert!(RawIdentifier::at_most_one(Some(""), Some("")).is_err());
    }

    #[test]
    fn typed_addresses_resolve_like_the_mailbox_that_was_verified() {
        let canonical = email("viết.văn+vink@ví-dụ.vn").unwrap();
        for typed in [
            "  Viết.Văn+Vink@VÍ-DỤ.vn\t",
            // Decomposed (NFD) letters, as some keyboards send them.
            "vie\u{302}\u{301}t.va\u{306}n+vink@vi\u{301}-du\u{323}.vn",
        ] {
            assert_eq!(email(typed).unwrap(), canonical, "{typed}");
            assert_eq!(email(typed).unwrap().unknown_key(), canonical.unknown_key());
        }
        assert_ne!(
            canonical,
            email("viết.văn@ví-dụ.vn").unwrap(),
            "a +tag is another mailbox"
        );

        // 64 + 1 + 189 = 254 bytes, the longest address the contract carries.
        let domain = format!(
            "{}.{}.{}.vn",
            "a".repeat(62),
            "b".repeat(61),
            "c".repeat(61)
        );
        let longest = format!("{}@{domain}", "x".repeat(64));
        assert_eq!(longest.len(), 254);
        assert!(email(&longest).is_some());
        assert!(email(&format!("{longest}n")).is_none());
        for invalid in ["", "tac_gia", "@vi-du.vn", "a@b", "a b@vi-du.vn"] {
            assert!(email(invalid).is_none(), "{invalid:?}");
        }
    }

    #[test]
    fn identifiers_are_never_printed() {
        let address = email("dau.vet@vi-du.vn").unwrap();
        let username = SignInIdentifier::parse(RawIdentifier::Username("dau_vet")).unwrap();
        for printed in [
            format!("{address:?}"),
            format!("{username:?}"),
            format!("{:?}", PasswordSubject::Named(address.clone())),
            format!(
                "{:?}",
                PasswordSubject::Session {
                    account: Uuid::nil(),
                    identifier: Some(username),
                }
            ),
        ] {
            assert!(printed.contains("<redacted>"), "{printed}");
            assert!(!printed.contains("dau"), "{printed}");
        }
    }
}
