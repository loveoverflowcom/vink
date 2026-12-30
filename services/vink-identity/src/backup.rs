//! Ten independently salted, single-use look-up secrets. No fast verifier in storage.
use crate::credential::random;
use crate::password::{HashError, run_password_work};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use uuid::Uuid;

const ALPHABET: &[u8; 32] = b"23456789abcdefghijkmnpqrstuvwxyz";

fn normalize(raw: &str) -> Option<String> {
    let value: String = raw
        .chars()
        .filter(|ch| *ch != '-' && !ch.is_whitespace())
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    (value.len() == 10 && value.bytes().all(|b| ALPHABET.contains(&b))).then_some(value)
}

fn bound(account: Uuid, value: &str) -> String {
    format!("vink-recovery-v1/{account}/{value}")
}

pub(crate) async fn generate(account: Uuid) -> Result<Vec<(String, String)>, HashError> {
    run_password_work(move || {
        let mut results = Vec::with_capacity(10);
        while results.len() < 10 {
            let mut bytes = [0; 10];
            random(&mut bytes).map_err(|_| HashError)?;
            let value: String = bytes
                .iter()
                .map(|b| ALPHABET[(b & 31) as usize] as char)
                .collect();
            let display = format!("{}-{}", &value[..5], &value[5..]);
            if results.iter().any(|(code, _)| code == &display) {
                continue;
            }
            let hash = Argon2::default()
                .hash_password(bound(account, &value).as_bytes())
                .map_err(|_| HashError)?
                .to_string();
            results.push((display, hash));
        }
        Ok(results)
    })
    .await?
}

pub(crate) async fn find(
    account: Uuid,
    raw: &str,
    hashes: Vec<(Uuid, String)>,
) -> Result<Option<Uuid>, HashError> {
    let Some(value) = normalize(raw) else {
        return Ok(None);
    };
    let input = bound(account, &value);
    run_password_work(move || {
        let mut matched = None;
        for (id, hash) in hashes {
            let parsed = PasswordHash::new(&hash).map_err(|_| HashError)?;
            if Argon2::default()
                .verify_password(input.as_bytes(), &parsed)
                .is_ok()
            {
                matched = Some(id);
            }
        }
        Ok(matched)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alphabet_and_separators() {
        assert_eq!(normalize("7K2m9-\tXQ 4tR ").as_deref(), Some("7k2m9xq4tr"));
        for invalid in [
            "7k2m9xq4t",
            "7k2m9xq4t0",
            "7k2m9xq4to",
            "7k2m9xq4t1",
            "7k2m9xq4tl",
            "7k2m9_xq4tr",
        ] {
            assert!(normalize(invalid).is_none());
        }
    }
    #[tokio::test]
    async fn independent_salts_and_full_miss() {
        let id = Uuid::now_v7();
        let codes = generate(id).await.unwrap();
        assert_eq!(codes.len(), 10);
        let mut salts = std::collections::HashSet::new();
        for (display, hash) in &codes {
            assert!(normalize(display).is_some() && display.len() == 11);
            assert!(hash.starts_with("$argon2id$"));
            assert!(salts.insert(hash.split('$').nth(4).unwrap()));
        }
        let hashes = codes
            .into_iter()
            .map(|(_, h)| (Uuid::now_v7(), h))
            .collect();
        let start = std::time::Instant::now();
        assert!(find(id, "abcde-fghij", hashes).await.unwrap().is_none());
        eprintln!("ten salted verifiers, miss {:?}", start.elapsed());
    }
}
