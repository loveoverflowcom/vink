//! Username and password policy and Argon2id hashing (ACC-03, O-12).
//!
//! # Policy O-12 (@r2 confirmed; @r3 proposed PENDING)
//! - **Username:** 3–30 characters, ASCII alphanumeric (`a–z`, `0–9`), underscore (`_`), dot (`.`).
//!   Case-insensitive (stored canonical lowercase). Never exposed publicly.
//! - **Password (new credentials, O-12@r3 proposed per NIST SP 800-63B-4):** normalized to
//!   Unicode NFKC, then 15–128 characters where each Unicode code point counts as one character.
//!   A Vietnamese letter typed precomposed or with combining marks therefore counts once and
//!   hashes identically. No mandatory character class rules (length over arbitrary complexity).
//!   Common/trivially weak passwords are rejected. Raw input above [`MAX_PASSWORD_INPUT_BYTES`] is
//!   rejected before normalization.
//! - **Legacy sign-in compatibility:** [`verify_sign_in`] still verifies existing O-12@r2
//!   (10–128 NFKC code points) and pre-O-12@r2 (10–128 raw UTF-8 bytes) credentials so existing
//!   accounts are not locked out.
//! - **Hashing:** Argon2id with random salt and PHC-formatted output.
//!   Dummy verification on missing usernames to mitigate timing side-channels.
//!
//! Secrets and usernames are never printed in clear: [`fmt::Debug`] prints `<redacted>`.

use std::fmt;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;
use unicode_normalization::UnicodeNormalization;

pub(crate) const MIN_USERNAME_LEN: usize = 3;
pub(crate) const MAX_USERNAME_LEN: usize = 30;
/// Minimum length for newly created/reset passwords (NIST SP 800-63B-4; O-12@r3 PENDING).
pub(crate) const MIN_PASSWORD_LEN: usize = 15;
/// Historical O-12@r2 minimum retained only for verifying existing credentials at sign-in.
pub(crate) const LEGACY_MIN_PASSWORD_LEN: usize = 10;
pub(crate) const MAX_PASSWORD_LEN: usize = 128;
/// Upper bound on the raw request field before normalization. It leaves room for decomposed
/// input (several code points per character) while keeping Argon2 input and NFKC work bounded.
pub(crate) const MAX_PASSWORD_INPUT_BYTES: usize = 4096;

/// A canonical username adhering to policy O-12.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Username(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsernameError {
    TooShort,
    TooLong,
    InvalidCharacter,
}

impl Username {
    pub fn parse(raw: &str) -> Result<Self, UsernameError> {
        let trimmed = raw.trim();
        let bytes = trimmed.as_bytes();
        if bytes.len() < MIN_USERNAME_LEN {
            return Err(UsernameError::TooShort);
        }
        if bytes.len() > MAX_USERNAME_LEN {
            return Err(UsernameError::TooLong);
        }
        let mut canonical = String::with_capacity(bytes.len());
        for &b in bytes {
            match b {
                b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' => canonical.push(b as char),
                b'A'..=b'Z' => canonical.push((b + 32) as char),
                _ => return Err(UsernameError::InvalidCharacter),
            }
        }
        Ok(Self(canonical))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Username {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Username(<redacted>)")
    }
}

/// A plaintext password, NFKC-normalized and validated against character length bounds.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordError {
    TooShort,
    TooLong,
    TooCommon,
}

/// Curated baseline denylist of widely breached or trivially weak passwords (≥ 15 chars),
/// complemented by structural checks for single-character repetitions and simple keyboard/digit
/// runs. Checked after NFKC + lowercase folding; never blocks sign-in for existing hashes.
const COMMON_PASSWORDS: &[&str] = &[
    "passwordpassword",
    "password1234567",
    "password12345678",
    "password123456789",
    "123456789012345",
    "1234567890123456",
    "12345678901234567890",
    "012345678901234",
    "0123456789012345",
    "qwertyuiopasdfg",
    "qwertyuiopasdfgh",
    "qwertyuiopasdfghjkl",
    "qwertyuiop12345",
    "qwertyuiop123456",
    "qwerty123456789",
    "qwerty1234567890",
    "iloveyouiloveyou",
    "adminadminadmin",
    "administrator123",
    "welcome12345678",
    "letmein12345678",
    "abc123456789012",
    "abcdefghijklmno",
    "abcdefghijklmnop",
    "abcdefghijklmnopqrstuvwxyz",
    "matkhau12345678",
    "matkhau123456789",
    "matkhaumatkhau1",
    "vinkvinkvinkvink",
    "vietnam12345678",
    "vietnam123456789",
    "khongcomatkhau1",
];

fn is_common_or_trivial(normalized: &str) -> bool {
    let folded: String = normalized.trim().to_lowercase();
    if folded.is_empty() {
        return true;
    }
    if COMMON_PASSWORDS.contains(&folded.as_str()) {
        return true;
    }
    let mut chars = folded.chars();
    let Some(first) = chars.next() else {
        return true;
    };
    if chars.all(|c| c == first) {
        return true;
    }
    // Reject pure ascending or descending monotonic ASCII sequences (e.g. "012345678901234" or "fedcba...").
    let bytes = folded.as_bytes();
    if bytes.is_ascii() && bytes.len() >= MIN_PASSWORD_LEN {
        let asc = bytes
            .windows(2)
            .all(|w| w[1] == w[0].wrapping_add(1) || (w[0] == b'9' && w[1] == b'0'));
        let desc = bytes
            .windows(2)
            .all(|w| w[0] == w[1].wrapping_add(1) || (w[0] == b'0' && w[1] == b'9'));
        if asc || desc {
            return true;
        }
    }
    false
}

impl Password {
    /// Parses and validates a newly chosen password (registration or password reset).
    pub fn parse(raw: &str) -> Result<Self, PasswordError> {
        let normalized = Self::normalize_with_min(raw, MIN_PASSWORD_LEN)?;
        if is_common_or_trivial(&normalized) {
            return Err(PasswordError::TooCommon);
        }
        Ok(Self(normalized))
    }

    /// Parses a password for sign-in verification only: accepts historical O-12@r2 10–128
    /// character passwords without rejecting common passwords so existing accounts keep access.
    pub(crate) fn parse_for_sign_in(raw: &str) -> Result<Self, PasswordError> {
        let normalized = Self::normalize_with_min(raw, LEGACY_MIN_PASSWORD_LEN)?;
        Ok(Self(normalized))
    }

    fn normalize_with_min(raw: &str, min_len: usize) -> Result<String, PasswordError> {
        if raw.len() > MAX_PASSWORD_INPUT_BYTES {
            return Err(PasswordError::TooLong);
        }
        let normalized: String = raw.nfkc().collect();
        let len = normalized.chars().count();
        if len < min_len {
            return Err(PasswordError::TooShort);
        }
        if len > MAX_PASSWORD_LEN {
            return Err(PasswordError::TooLong);
        }
        Ok(normalized)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(<redacted>)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashError;

// Each Argon2 operation uses about 19 MiB. Bound concurrent work across all password RPCs.
static PASSWORD_WORK: Semaphore = Semaphore::const_new(4);

async fn run_password_work<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, HashError> {
    let permit = PASSWORD_WORK.acquire().await.map_err(|_| HashError)?;
    tokio::task::spawn_blocking(move || {
        // A request may time out while its blocking task is still running.
        let _permit = permit;
        work()
    })
    .await
    .map_err(|_| HashError)
}

pub(crate) async fn hash_credential(password: Password) -> Result<String, HashError> {
    run_password_work(move || hash_password(&password)).await?
}

/// Hashes a password using Argon2id with a fresh random salt.
pub fn hash_password(password: &Password) -> Result<String, HashError> {
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.expose().as_bytes())
        .map_err(|_| HashError)?;
    Ok(hash.to_string())
}

/// Verifies a password against a stored PHC Argon2id hash.
pub(crate) fn verify_password(stored_hash: &str, password: &Password) -> bool {
    verify_raw(stored_hash, password.expose())
}

fn verify_raw(stored_hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Fixed valid PHC Argon2id hash used for constant-time dummy verification
/// when a username is not found.
const DUMMY_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$eW91cmR1bW15c2FsdA$7B9Wf2ZcT28eQx2W+Xm7O3n0gQx9G5Y2vX7Z1p4B0k0";

/// Check O-12@r3 / O-12@r2 credentials (10–128 NFKC chars) and the raw 10–128 byte hashes
/// written before NFKC normalization. Legacy inputs can only match an existing hash; new
/// credentials always go through [`Password::parse`] (15–128 NFKC chars, non-common).
/// For a given input, run the same candidate checks against a missing username's dummy hash.
pub(crate) async fn verify_sign_in(hash: Option<String>, raw: &str) -> Result<bool, HashError> {
    let raw = if raw.len() <= MAX_PASSWORD_INPUT_BYTES {
        raw.to_owned()
    } else {
        String::new()
    };
    run_password_work(move || {
        let normalized = Password::parse_for_sign_in(&raw).ok();
        let legacy = (LEGACY_MIN_PASSWORD_LEN..=MAX_PASSWORD_LEN).contains(&raw.len())
            && normalized
                .as_ref()
                .is_none_or(|value| value.expose() != raw);
        let candidate_hash = hash.as_deref().unwrap_or(DUMMY_HASH);
        let normalized_match = normalized
            .as_ref()
            .is_some_and(|value| verify_password(candidate_hash, value));
        let legacy_match = legacy && verify_raw(candidate_hash, &raw);
        if normalized.is_none() && !legacy {
            let _ = verify_raw(DUMMY_HASH, "dummy-passphrase");
        }
        hash.is_some() && (normalized_match || legacy_match)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_policy_validation() {
        assert_eq!(Username::parse("abc").unwrap().as_str(), "abc");
        assert_eq!(
            Username::parse("User_01.Dev").unwrap().as_str(),
            "user_01.dev"
        );
        assert_eq!(
            Username::parse("  name_123  ").unwrap().as_str(),
            "name_123"
        );
        assert_eq!(Username::parse("ab"), Err(UsernameError::TooShort));
        let too_long = "a".repeat(31);
        assert_eq!(Username::parse(&too_long), Err(UsernameError::TooLong));
        assert_eq!(
            Username::parse("user-name"),
            Err(UsernameError::InvalidCharacter)
        );
        assert_eq!(
            Username::parse("user@name"),
            Err(UsernameError::InvalidCharacter)
        );
        assert_eq!(
            Username::parse("user name"),
            Err(UsernameError::InvalidCharacter)
        );
        assert_eq!(
            Username::parse("người_dùng"),
            Err(UsernameError::InvalidCharacter)
        );
    }

    #[test]
    fn password_policy_validation() {
        assert!(Password::parse("mùa-hạ-bên-hiên").is_ok());
        assert!(Password::parse("a-very-strong-passphrase").is_ok());
        assert_eq!(
            Password::parse("12345678901234"),
            Err(PasswordError::TooShort)
        );
        assert_eq!(Password::parse("short-pass"), Err(PasswordError::TooShort));
        assert_eq!(
            Password::parse("123456789012345"),
            Err(PasswordError::TooCommon)
        );
        assert_eq!(
            Password::parse("password12345678"),
            Err(PasswordError::TooCommon)
        );
        assert_eq!(
            Password::parse("aaaaaaaaaaaaaaa"),
            Err(PasswordError::TooCommon)
        );
        assert_eq!(
            Password::parse("               "),
            Err(PasswordError::TooCommon)
        );
        let too_long = format!("{}a", "x9".repeat(64));
        assert_eq!(Password::parse(&too_long), Err(PasswordError::TooLong));
        let max_valid = "x9".repeat(64);
        assert_eq!(max_valid.chars().count(), 128);
        assert!(Password::parse(&max_valid).is_ok());
    }

    #[test]
    fn password_length_counts_characters_after_nfkc() {
        // Fourteen Vietnamese letters: 14 characters (> 28 bytes precomposed), so still too short.
        let precomposed = "mậtkhẩubìnhyên";
        assert_eq!(precomposed.chars().count(), 14);
        assert!(precomposed.len() >= 15);
        assert_eq!(Password::parse(precomposed), Err(PasswordError::TooShort));
        // Fifteen letters typed with combining marks count as fifteen and match the precomposed form.
        let fifteen = "mậtkhẩubìnhyên9";
        let decomposed: String = fifteen.nfd().collect();
        assert!(decomposed.chars().count() > 15);
        let from_nfd = Password::parse(&decomposed).unwrap();
        let from_nfc = Password::parse(fifteen).unwrap();
        assert_eq!(from_nfd.expose(), from_nfc.expose());
        let hash = hash_password(&from_nfc).unwrap();
        assert!(verify_password(&hash, &from_nfd));
        // 128 multi-byte characters are allowed; byte length no longer decides.
        let max_vn = "ệa".repeat(64);
        assert!(Password::parse(&max_vn).is_ok());
        assert_eq!(
            Password::parse(&format!("{max_vn}ệ")),
            Err(PasswordError::TooLong)
        );
        // Compatibility forms fold (full-width digits become ASCII digits).
        assert_eq!(
            Password::parse("１３５７９２４６８０１３５７９")
                .unwrap()
                .expose(),
            "135792468013579"
        );
        assert_eq!(
            Password::parse(&"a".repeat(MAX_PASSWORD_INPUT_BYTES + 1)),
            Err(PasswordError::TooLong)
        );
    }

    #[tokio::test]
    async fn legacy_ten_character_passwords_still_verify_on_sign_in() {
        let legacy = Password::parse_for_sign_in("mậtkhẩuđẹp").unwrap();
        let hash = hash_password(&legacy).unwrap();
        assert!(
            verify_sign_in(Some(hash.clone()), "mậtkhẩuđẹp")
                .await
                .unwrap()
        );
        let nfd: String = "mậtkhẩuđẹp".nfd().collect();
        assert!(verify_sign_in(Some(hash.clone()), &nfd).await.unwrap());
        assert!(!verify_sign_in(Some(hash), "mậtkhẩusai").await.unwrap());
    }

    #[test]
    fn hashing_and_verification() {
        let pass = Password::parse("correct-horse-battery-staple").unwrap();
        let wrong = Password::parse("incorrect-horse-battery-staple").unwrap();
        let hash = hash_password(&pass).expect("hash success");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password(&hash, &pass));
        assert!(!verify_password(&hash, &wrong));
        assert!(!verify_password("invalid_phc_string", &pass));
    }

    #[test]
    fn redaction() {
        let user = Username::parse("secret_user").unwrap();
        let pass = Password::parse("secret_password_123").unwrap();
        assert_eq!(format!("{user:?}"), "Username(<redacted>)");
        assert_eq!(format!("{pass:?}"), "Password(<redacted>)");
    }
}
