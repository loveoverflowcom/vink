use super::*;
use crate::web_push::bindings::Subscription;
use serde_json::Value;
use time::{Duration, macros::datetime};
use web_push_native::{Auth, decrypt, p256::SecretKey};

const NOW: OffsetDateTime = datetime!(2026-12-09 10:05 UTC);

fn signing_window(id: &str) -> (KeyWindow, ring::pkcs8::Document) {
    let rng = SystemRandom::new();
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    let pair = EcdsaKeyPair::from_pkcs8(
        &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
        pkcs8.as_ref(),
        &rng,
    )
    .unwrap();
    let window = KeyWindow {
        id: id.into(),
        public: pair.public_key().as_ref().to_vec(),
        opens: NOW,
        closes: NOW + Duration::days(1),
    };
    (window, pkcs8)
}

fn base64(input: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(input).unwrap()
}

#[test]
fn receiver_decrypts_rfc_8291_and_worker_emits_a_single_interoperable_record() {
    let receiver =
        SecretKey::from_slice(&base64("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94")).unwrap();
    let public = base64(concat!(
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx",
        "aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"
    ));
    let auth = base64("BTBZMqHH6r4Tts7J_aSIgg");
    let auth_array = Auth::try_from(auth.as_slice()).unwrap();
    let rfc_record = base64(concat!(
        "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml",
        "mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT",
        "pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
    ));
    assert_eq!(
        decrypt(rfc_record, &receiver, &auth_array).unwrap(),
        b"When I grow up, I want to be a watermelon"
    );
    for payload in [br#"{"v":1}"#.to_vec(), vec![42; MAX_PLAINTEXT]] {
        let encrypted = encrypt(&payload, &public, &auth).unwrap();
        let rs = u32::from_be_bytes(encrypted[16..20].try_into().unwrap());
        assert_eq!(encrypted[20], 65);
        assert_eq!(encrypted[21], 4);
        assert_eq!(encrypted.len(), 86 + payload.len() + 17);
        assert!(encrypted.len() <= 4096 && encrypted.len() - 86 < rs as usize);
        assert_eq!(decrypt(encrypted, &receiver, &auth_array).unwrap(), payload);
    }
    assert!(encrypt(&vec![42; MAX_PLAINTEXT + 1], &public, &auth).is_none());
    assert!(encrypt(b"x", &[4; 65], &auth).is_none());
    assert!(encrypt(b"x", &public, &auth[..15]).is_none());
}

#[test]
fn vapid_claims_and_signature_use_the_pinned_slot_after_admission_closes() {
    let (current, current_der) = signing_window("current");
    let (retiring, retiring_der) = signing_window("retiring");
    let contact = "mailto:fixture@example.invalid";
    assert!(Keys::new((&current, retiring_der.as_ref()), None, contact.into()).is_none());
    let keys = Keys::new(
        (&current, current_der.as_ref()),
        Some((&retiring, retiring_der.as_ref())),
        contact.into(),
    )
    .unwrap();
    let endpoint = Url::parse("https://fixture.invalid/opaque-path?opaque=query").unwrap();
    let send_at = NOW + Duration::days(2);
    for window in [&current, &retiring] {
        let mut delivery = Delivery {
            subscription: Subscription {
                endpoint: endpoint.to_string(),
                p256dh: current.public.clone(),
                auth: vec![5; 16],
                expires_at: None,
                key_id: window.id.clone(),
            },
            key_id: &window.id,
            ttl_seconds: 40,
            topic: "sample-topic".into(),
            payload: br#"{"v":1}"#,
        };
        let request = keys
            .request(&endpoint, &delivery, 39, send_at)
            .unwrap_or_else(|_| panic!("fixture request refused"));
        assert_eq!(request.uri(), "/opaque-path?opaque=query");
        assert_eq!(request.headers()["host"], "fixture.invalid");
        assert_eq!(request.headers()["content-encoding"], "aes128gcm");
        assert_eq!(request.headers()["ttl"], "39");
        assert_eq!(request.headers()["topic"], "sample-topic");
        let authorization = &request.headers()[header::AUTHORIZATION];
        assert!(authorization.is_sensitive());
        let (jwt, public) = authorization
            .to_str()
            .unwrap()
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(base64(public), window.public);
        let (signed, signature) = jwt.rsplit_once('.').unwrap();
        signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, &window.public)
            .verify(signed.as_bytes(), &base64(signature))
            .unwrap();
        let (protected, claims) = signed.split_once('.').unwrap();
        let protected: Value = serde_json::from_slice(&base64(protected)).unwrap();
        let claims: Value = serde_json::from_slice(&base64(claims)).unwrap();
        assert_eq!(protected["alg"], "ES256");
        assert_eq!(claims["aud"], "https://fixture.invalid");
        assert_eq!(claims["exp"], send_at.unix_timestamp() + 3600);
        assert_eq!(claims["sub"], contact);
        delivery.subscription.key_id = "wrong-version".into();
        assert!(matches!(
            keys.request(&endpoint, &delivery, 40, send_at),
            Err(Outcome::EndpointRefused)
        ));
    }
}
