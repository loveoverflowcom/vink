//! Username and password policy and Argon2id hashing (ACC-03, O-12).
//!
//! # New passwords under O-12@r5 and existing username credentials
//! - **Username:** 3–30 characters, ASCII alphanumeric (`a–z`, `0–9`), underscore (`_`), dot (`.`).
//!   Case-insensitive (stored canonical lowercase). Never exposed publicly.
//! - **Password (new credentials):** normalized to Unicode NFKC, then 10–128 characters where
//!   each Unicode code point counts as one character.
//!   A Vietnamese letter typed precomposed or with combining marks therefore counts once and
//!   hashes identically. No mandatory character class rules (length over arbitrary complexity).
//!   Common/trivially weak passwords are rejected. Raw input above [`MAX_PASSWORD_INPUT_BYTES`] is
//!   rejected before normalization.
//! - **Sign-in compatibility:** [`verify_sign_in`] skips the common-password check and still
//!   verifies pre-O-12@r2 (10–128 raw UTF-8 bytes) credentials, so existing accounts are not
//!   locked out.
//! - **Hashing:** Argon2id with random salt and PHC-formatted output.
//!   Dummy verification on unknown identifiers to mitigate timing side-channels.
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
/// Minimum length for newly created/reset passwords (O-12@r5).
pub(crate) const MIN_PASSWORD_LEN: usize = 10;
/// Shortest stored credential sign-in still verifies. Kept apart from [`MIN_PASSWORD_LEN`] so a
/// later change to the rule for new passwords cannot lock out existing accounts.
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

/// Curated baseline denylist of widely breached or trivially weak passwords, complemented by
/// structural checks for single-character repetitions and simple keyboard/digit runs. Checked
/// after NFKC, trimming and lowercase folding; never blocks sign-in for existing hashes.
const COMMON_PASSWORDS: &[&str] = &[
    // Shorter than the minimum: reachable once spaces pad them to ten characters.
    "password",
    "password1",
    "passw0rd",
    "p@ssw0rd",
    "p@ssword",
    "qwerty",
    "qwerty123",
    "iloveyou",
    "admin",
    "admin123",
    "welcome",
    "letmein",
    "abc123",
    "abcd1234",
    "abcd@1234",
    "1q2w3e4r",
    "1qaz2wsx",
    "matkhau",
    "matkhau1",
    "matkhau@1",
    "mậtkhẩu",
    "mật khẩu",
    "vietnam",
    "anhyeuem",
    "emyeuanh",
    "xinchao",
    // Ten characters and longer.
    "password12",
    "password123",
    "password1234",
    "password12345",
    "password123456",
    "password123!",
    "password1!",
    "password@1",
    "password@123",
    "password2024",
    "password2025",
    "password2026",
    "passw0rd123",
    "p@ssw0rd123",
    "p@ssword123",
    "p@ssw0rd1!",
    "p@ssw0rd123!",
    "p@ssw0rd@123",
    "mypassword",
    "mypassword1",
    "mypassword123",
    "changeme123",
    "qwertyuiop",
    "qwertyuiop1",
    "qwertyuiop12",
    "qwertyuiop123",
    "qwertyuiop1234",
    "qwertyuiop[]",
    "qwerty1234",
    "qwerty@123",
    "qwerty12345",
    "qwerty123456",
    "qwerty1234567",
    "qwerty12345678",
    "qwertyqwerty",
    "asdfghjkl;",
    "asdfghjkl1",
    "asdfghjkl123",
    "asdfasdfasdf",
    "zxcvbnm123",
    "1q2w3e4r5t",
    "1q2w3e4r5t6y",
    "1q2w3e4r5t6y7u",
    "q1w2e3r4t5",
    "q1w2e3r4t5y6",
    "1qaz2wsx3edc",
    "1qazxsw23edc",
    "qazwsxedc1",
    "qazwsxedc123",
    "qazwsxedcrfv",
    "zaq12wsxcde3",
    "1111122222",
    "1111100000",
    "1122334455",
    "112233445566",
    "1212121212",
    "121212121212",
    "1231231231",
    "123123123123",
    "123123123a",
    "1234512345",
    "123456123456",
    "1234554321",
    "123454321a",
    "12345678910",
    "1234567891011",
    "123456789a",
    "1234567890a",
    "123456789abc",
    "123456789q",
    "1234567890q",
    "123456789qwe",
    "12345qwert",
    "123456qwerty",
    "147258369a",
    "1472583690",
    "147258369147",
    "7894561230",
    "789456123a",
    "9876543210a",
    "987654321a",
    "0123456789a",
    "a123456789",
    "a1234567890",
    "aa123456789",
    "abc1234567",
    "abc12345678",
    "abc123456789",
    "abc1234567890",
    "abc@123456",
    "abcd123456",
    "abcd1234567",
    "abcd12345678",
    "abcd123456789",
    "abcde12345",
    "abcdef1234",
    "abcdef123456",
    "abcabcabc123",
    "iloveyou12",
    "iloveyou123",
    "iloveyou1234",
    "iloveyou123456",
    "iloveyou520",
    "administrator",
    "admin12345",
    "admin@1234",
    "admin@123456",
    "admin123456",
    "admin1234567",
    "admin12345678",
    "admin123456789",
    "adminadmin",
    "adminadmin123",
    "welcome123",
    "welcome@123",
    "welcome1234",
    "welcome12345",
    "welcome123456",
    "letmein123",
    "letmein1234",
    "letmein12345",
    "letmein123456",
    "football123",
    "baseball123",
    "basketball",
    "superman123",
    "princess123",
    "sunshine123",
    "dragon12345",
    "monkey12345",
    "michael123",
    "facebook123",
    "google12345",
    "matkhau123",
    "matkhau1234",
    "matkhau12345",
    "matkhau123456",
    "matkhau1234567",
    "matkhau123!",
    "matkhau@123",
    "matkhau2025",
    "matkhau2026",
    "matkhaumoi",
    "matkhaumoi1",
    "matkhaumoi123",
    "matkhaucuatoi",
    "matkhaumatkhau",
    "mậtkhẩu123",
    "mậtkhẩu1234",
    "mậtkhẩu12345",
    "mậtkhẩu123456",
    "mật khẩu 123",
    "mật khẩu của tôi",
    "khongcomatkhau",
    "khongbiet123",
    "khongbiet1",
    "vietnam123",
    "vietnam1234",
    "vietnam12345",
    "vietnam123456",
    "vietnam1234567",
    "vietnam@123",
    "vietnamvodich",
    "vietnamvietnam",
    "anhyeuem123",
    "anhyeuem1234",
    "anhyeuem12345",
    "anhyeuem123456",
    "emyeuanh123",
    "emyeuanh123456",
    "yeuemnhieu",
    "yeuanhnhieu",
    "anhyeuemnhieu",
    "anhnhoem123",
    "toiyeuvietnam",
    "toiyeuem123",
    "hanoi12345",
    "hanoi123456",
    "saigon12345",
    "saigon123456",
    "nguyen12345",
    "nguyen123456",
    "xinchao123",
    "xinchao1234",
    "xinchao12345",
    "vinkvink123",
    "vinkvinkvink",
    "vink123456",
    "vink12345678",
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
    // Reject pure ascending or descending monotonic ASCII sequences (e.g. "1234567890" or
    // "fedcba..."). The caller has already checked the length, and trimming may have shortened
    // `folded`, so "123456789 " is still a run.
    let bytes = folded.as_bytes();
    if bytes.is_ascii() {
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

    /// Parses a password for sign-in verification only: accepts 10–128 characters without
    /// rejecting common passwords so existing accounts keep access.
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

pub(crate) async fn run_password_work<T: Send + 'static>(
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
    #[cfg(test)]
    ARGON2_RUNS.lock().unwrap().push(password.to_owned());
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Every password checked by this test process. Tests run side by side, so each counts its own.
#[cfg(test)]
static ARGON2_RUNS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// How many Argon2 checks ran for `password`, which no other test may use.
#[cfg(test)]
pub(crate) fn argon2_runs(password: &str) -> usize {
    let runs = ARGON2_RUNS.lock().unwrap();
    runs.iter().filter(|run| *run == password).count()
}

/// Fixed valid PHC Argon2id hash used for constant-time dummy verification
/// when no account or no password answers to the identifier.
const DUMMY_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$eW91cmR1bW15c2FsdA$7B9Wf2ZcT28eQx2W+Xm7O3n0gQx9G5Y2vX7Z1p4B0k0";

/// Check normalized credentials (10–128 NFKC chars) and the raw 10–128 byte hashes written before
/// NFKC normalization. Legacy inputs can only match an existing hash; new credentials always go
/// through [`Password::parse`] (10–128 NFKC chars, non-common).
/// For a given input, run the same candidate checks against the dummy hash when there is none.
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

    /// #1357 AC-05: an account without a password costs exactly what a wrong password costs.
    #[tokio::test]
    async fn a_missing_hash_costs_the_same_argon2_checks_as_a_wrong_password() {
        let stored = hash_password(&Password::parse("mat-khau-da-luu-2026").unwrap()).unwrap();
        for (raw, normalized, checks) in [
            ("do-chi-phi-thuong-2026", "do-chi-phi-thuong-2026", 1),
            // A full-width digit also tries the raw bytes a hash from before NFKC may hold.
            ("do-chi-phi-２０２６", "do-chi-phi-2026", 2),
        ] {
            let count = || {
                argon2_runs(raw)
                    + if raw == normalized {
                        0
                    } else {
                        argon2_runs(normalized)
                    }
            };
            assert!(!verify_sign_in(Some(stored.clone()), raw).await.unwrap());
            assert_eq!(count(), checks, "{raw}");
            assert!(!verify_sign_in(None, raw).await.unwrap());
            assert_eq!(count(), 2 * checks, "{raw}");
        }
    }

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
        assert_eq!(Password::parse("nine-char"), Err(PasswordError::TooShort));
        assert!(Password::parse("ten-chars!").is_ok());
        // Length is checked first: a common password below the minimum is reported as short.
        assert_eq!(Password::parse("123456789"), Err(PasswordError::TooShort));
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
    fn common_passwords_of_ten_to_fourteen_characters_are_rejected() {
        for raw in [
            "password123",
            "Password123",
            "ｐａｓｓｗｏｒｄ１２３",
            "qwertyuiop",
            "matkhau123",
            "mậtkhẩu123",
            "1q2w3e4r5t",
            "vietnam123456",
            "vietnam1234567",
            " matkhau123 ",
            // Structural checks at the new minimum.
            "1234567890",
            "0987654321",
            "9876543210",
            "abcdefghij",
            "jihgfedcba",
            "aaaaaaaaaa",
            "          ",
            // Nine digits padded to ten characters are still a run, and a padded word a word.
            "123456789 ",
            " 987654321",
            "password  ",
            "  iloveyou",
            "Mật khẩu  ",
            // The symbol-and-digit forms of listed words.
            "Password1!",
            "Password@123",
            "P@ssw0rd1!",
            "Abc@123456",
            "Qwerty@123",
        ] {
            assert_eq!(
                Password::parse(raw),
                Err(PasswordError::TooCommon),
                "{raw:?}"
            );
        }
        // A run inside a longer phrase is not a pure run.
        assert!(Password::parse("sen-123456").is_ok());
        // Spaces count as characters (O-12@r5): padding alone does not refuse a password.
        assert!(Password::parse("sen-hồng  ").is_ok());
    }

    #[test]
    fn common_password_entries_are_reachable() {
        for (index, entry) in COMMON_PASSWORDS.iter().enumerate() {
            let folded: String = entry.nfkc().collect::<String>().to_lowercase();
            assert_eq!(*entry, folded.trim(), "entries are compared after folding");
            let padded = format!("{entry:<MIN_PASSWORD_LEN$}");
            assert_eq!(
                Password::parse(&padded),
                Err(PasswordError::TooCommon),
                "{padded:?}"
            );
            assert!(!COMMON_PASSWORDS[..index].contains(entry), "{entry} twice");
        }
    }

    #[test]
    fn password_length_counts_characters_after_nfkc() {
        // Nine Vietnamese letters: more than ten bytes, but still too short.
        let nine = "hiênnhàmẹ";
        assert_eq!(nine.chars().count(), 9);
        assert!(nine.len() >= 10);
        assert_eq!(Password::parse(nine), Err(PasswordError::TooShort));
        // Ten letters typed with combining marks count as ten and match the precomposed form.
        let ten = "hiênnhàmẹ9";
        assert_eq!(ten.chars().count(), 10);
        let decomposed: String = ten.nfd().collect();
        assert!(decomposed.chars().count() > 10);
        let from_nfd = Password::parse(&decomposed).unwrap();
        let from_nfc = Password::parse(ten).unwrap();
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
    async fn stored_passwords_now_refused_for_new_accounts_still_sign_in() {
        // Stored before the entry joined the denylist.
        assert_eq!(Password::parse("matkhau123"), Err(PasswordError::TooCommon));
        let stored = Password::parse_for_sign_in("matkhau123").unwrap();
        let hash = hash_password(&stored).unwrap();
        assert!(verify_sign_in(Some(hash), "matkhau123").await.unwrap());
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
