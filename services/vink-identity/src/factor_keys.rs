//! Versioned key ring for TOTP seeds. Invalid configuration disables key operations,
//! never the requirement to present a second factor.
use crate::credential::random;
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use std::{
    collections::BTreeMap,
    fmt,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use uuid::Uuid;

pub(crate) const CANCEL_DOMAIN: &[u8] = b"vink/identity/factor-recovery/cancel/v1\0";

#[derive(Default, Clone)]
pub struct FactorKeys(std::sync::Arc<BTreeMap<i32, [u8; 32]>>);
impl fmt::Debug for FactorKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FactorKeys(<redacted>)")
    }
}
impl FactorKeys {
    pub fn load(path: &Path) -> Option<Self> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file()
            || meta.mode() & 0o7777 != 0o600
            || meta.uid() != rustix::process::geteuid().as_raw()
            || meta.len() > 16384
        {
            return None;
        }
        let mut body = String::new();
        file.take(16385).read_to_string(&mut body).ok()?;
        if body.len() > 16384 {
            return None;
        }
        let mut keys = BTreeMap::new();
        for line in body.lines() {
            let (version, key) = line.split_once(':')?;
            let version: i32 = version.parse().ok()?;
            let raw: [u8; 32] = data_encoding::BASE64
                .decode(key.as_bytes())
                .ok()?
                .try_into()
                .ok()?;
            if version < 1 || keys.insert(version, raw).is_some() {
                return None;
            }
        }
        (!keys.is_empty()).then_some(Self(keys.into()))
    }
    // Stable across retries of the same notice. Neither the bearer nor a
    // reversible copy goes into the database, including the outbox.
    pub(crate) fn cancellation(
        &self,
        version: i32,
        id: Uuid,
    ) -> Option<crate::credential::ChallengeHandle> {
        use ring::hkdf::{HKDF_SHA256, Salt};
        let key = Salt::new(HKDF_SHA256, b"vink/identity/recovery-cancel/v1")
            .extract(self.0.get(&version)?);
        let mut secret = [0; 32];
        key.expand(&[id.as_bytes()], HKDF_SHA256)
            .ok()?
            .fill(&mut secret)
            .ok()?;
        Some(crate::credential::ChallengeHandle::for_cancellation(
            id, secret,
        ))
    }
    fn key(&self, version: i32) -> Option<LessSafeKey> {
        Some(LessSafeKey::new(
            UnboundKey::new(&aead::AES_256_GCM, self.0.get(&version)?).ok()?,
        ))
    }
    fn aad(account: Uuid, generation: Uuid, version: i32, pending: bool) -> Aad<Vec<u8>> {
        Aad::from(format!("vink/totp/v1/{account}/{generation}/{version}/{pending}").into_bytes())
    }
    pub(crate) fn seal(
        &self,
        account: Uuid,
        generation: Uuid,
        pending: bool,
        seed: &[u8; 20],
    ) -> Option<(i32, Vec<u8>)> {
        let version = *self.0.keys().next_back()?;
        let mut nonce = [0; 12];
        random(&mut nonce).ok()?;
        let mut data = seed.to_vec();
        self.key(version)?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Self::aad(account, generation, version, pending),
                &mut data,
            )
            .ok()?;
        Some((version, [nonce.as_slice(), &data].concat()))
    }
    pub(crate) fn open(
        &self,
        account: Uuid,
        generation: Uuid,
        pending: bool,
        version: i32,
        data: &[u8],
    ) -> Option<[u8; 20]> {
        let nonce = Nonce::try_assume_unique_for_key(data.get(..12)?).ok()?;
        let mut encrypted = data[12..].to_vec();
        self.key(version)?
            .open_in_place(
                nonce,
                Self::aad(account, generation, version, pending),
                &mut encrypted,
            )
            .ok()?
            .try_into()
            .ok()
    }
}
