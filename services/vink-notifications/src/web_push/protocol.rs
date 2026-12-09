//! RFC 8291 single-record framing and RFC 8292 authorization. Signing keys stay in Notifications.

use axum::http::{HeaderValue, Request, header};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    agreement, hkdf,
    rand::{SecureRandom, SystemRandom},
    signature::{self, EcdsaKeyPair, KeyPair},
};
use time::OffsetDateTime;
use url::Url;

use super::bindings::KeyWindow;
use super::queue::{Delivery, Outcome};

const RECORD_SIZE: u32 = 4096;
const MAX_PLAINTEXT: usize = 3993;
const JWT_HEADER: &str = "eyJhbGciOiJFUzI1NiIsInR5cCI6IkpXVCJ9";

struct SigningKey {
    id: String,
    key: EcdsaKeyPair,
    public: String,
}

impl SigningKey {
    fn new(window: &KeyWindow, pkcs8: &[u8]) -> Option<Self> {
        let key = EcdsaKeyPair::from_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            pkcs8,
            &SystemRandom::new(),
        )
        .ok()?;
        if key.public_key().as_ref() != window.public {
            return None;
        }
        Some(Self {
            id: window.id.clone(),
            public: URL_SAFE_NO_PAD.encode(&window.public),
            key,
        })
    }

    fn authorization(
        &self,
        endpoint: &Url,
        now: OffsetDateTime,
        contact: &str,
    ) -> Option<HeaderValue> {
        let claims = serde_json::to_vec(&serde_json::json!({
            "aud": endpoint.origin().ascii_serialization(),
            "exp": now.unix_timestamp() + 3600,
            "sub": contact,
        }))
        .ok()?;
        let input = format!("{JWT_HEADER}.{}", URL_SAFE_NO_PAD.encode(claims));
        let signature = self.key.sign(&SystemRandom::new(), input.as_bytes()).ok()?;
        let mut header = HeaderValue::from_str(&format!(
            "vapid t={input}.{}, k={}",
            URL_SAFE_NO_PAD.encode(signature.as_ref()),
            self.public
        ))
        .ok()?;
        header.set_sensitive(true);
        Some(header)
    }
}

pub(super) struct Keys {
    current: SigningKey,
    retiring: Option<SigningKey>,
    contact: String,
}

impl Keys {
    pub(super) fn new(
        current: (&KeyWindow, &[u8]),
        retiring: Option<(&KeyWindow, &[u8])>,
        contact: String,
    ) -> Option<Self> {
        let subject = Url::parse(&contact).ok()?;
        match subject.scheme() {
            "mailto" if subject.path().contains('@') => {}
            "https"
                if subject.host_str().is_some()
                    && subject.username().is_empty()
                    && subject.password().is_none()
                    && subject.fragment().is_none() => {}
            _ => return None,
        }
        Some(Self {
            contact,
            current: SigningKey::new(current.0, current.1)?,
            retiring: match retiring {
                Some((window, pkcs8)) => Some(SigningKey::new(window, pkcs8)?),
                None => None,
            },
        })
    }

    pub(super) fn request(
        &self,
        endpoint: &Url,
        delivery: &Delivery<'_>,
        ttl: u32,
        now: OffsetDateTime,
    ) -> Result<Request<Vec<u8>>, Outcome> {
        let subscription = &delivery.subscription;
        if subscription.key_id != delivery.key_id {
            return Err(Outcome::EndpointRefused);
        }
        let key = std::iter::once(&self.current)
            .chain(self.retiring.as_ref())
            .find(|key| key.id == delivery.key_id)
            .ok_or(Outcome::ProviderConfiguration)?;
        let authorization = key
            .authorization(endpoint, now, &self.contact)
            .ok_or(Outcome::ProviderConfiguration)?;
        let ciphertext = encrypt(delivery.payload, &subscription.p256dh, &subscription.auth)
            .ok_or(Outcome::MessageRejected)?;
        Request::post(&endpoint[url::Position::BeforePath..])
            .header(
                header::HOST,
                endpoint.host_str().ok_or(Outcome::EndpointRefused)?,
            )
            .header(header::AUTHORIZATION, authorization)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(header::CONTENT_ENCODING, "aes128gcm")
            .header(header::CONNECTION, "close")
            .header("ttl", ttl)
            .header("topic", delivery.topic.as_str())
            .body(ciphertext)
            .map_err(|_| Outcome::MessageRejected)
    }
}

// The RFC 8291 key schedule combines the subscription secret and the ephemeral key
// agreement. ring supplies ECDH/HKDF, while ece-native owns RFC 8188 framing and AEAD.
fn encrypt(payload: &[u8], receiver: &[u8], auth: &[u8]) -> Option<Vec<u8>> {
    if payload.len() > MAX_PLAINTEXT || receiver.len() != 65 || receiver[0] != 4 || auth.len() != 16
    {
        return None;
    }
    let random = SystemRandom::new();
    let sender = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random).ok()?;
    let public = sender.compute_public_key().ok()?;
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, receiver);
    let material = agreement::agree_ephemeral(sender, &peer, |shared| {
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, auth).extract(shared);
        let info = [b"WebPush: info\0", receiver, public.as_ref()];
        let mut ikm = [0u8; 32];
        prk.expand(&info, hkdf::HKDF_SHA256)
            .ok()?
            .fill(&mut ikm)
            .ok()?;
        Some(ikm)
    })
    .ok()??;
    let mut salt = [0u8; 16];
    random.fill(&mut salt).ok()?;
    ece_native::encrypt(
        material,
        salt,
        public.as_ref(),
        std::iter::once(payload.to_vec()),
        RECORD_SIZE,
    )
    .ok()
}

#[cfg(test)]
mod tests;
