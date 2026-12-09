use prost::Message;
use serde_json::Value;

const KEY: &str = "046b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c2964fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";
const SUBSCRIPTION_KEY: &str = "047cf27b188d034f7e8a52380304b51ac3c08969e277f21b35a60b48fc4766997807775510db8ed040293d9ac69f7430dbba7dade63ce982299e04b79d227873d1";
const EXPIRY: &str = "2026-12-10T12:00:00Z";

fn bytes(hex: &str) -> Vec<u8> {
    let (pairs, remainder) = hex.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty(), "fixture hex must have an even length");
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn golden<M: Message + Default + PartialEq + std::fmt::Debug>(fixture: &[u8], message: M) {
    assert_eq!(message.encode_to_vec(), fixture);
    assert_eq!(M::decode(fixture).unwrap(), message);
}

fn binding(active: bool) -> pb::WebPushBinding {
    pb::WebPushBinding {
        generation: if active {
            "generation-2"
        } else {
            "generation-3"
        }
        .into(),
        state: if active {
            pb::WebPushBindingState::Active
        } else {
            pb::WebPushBindingState::Revoked
        } as i32,
        expires_at_rfc3339: active.then(|| EXPIRY.into()),
    }
}

fn config(available: bool) -> pb::WebPushConfig {
    pb::WebPushConfig {
        contract_version: 1,
        capability: if available {
            pb::WebPushCapability::Available
        } else {
            pb::WebPushCapability::Disabled
        } as i32,
        environment: "fixture".into(),
        vapid_key: available.then(|| pb::WebPushVapidKey {
            version: "key-fixture-v1".into(),
            public_key: bytes(KEY),
        }),
        service_worker_path: "/vink-service-worker.js".into(),
        service_worker_scope: "/".into(),
        installation_scope: Some("scope-fixture".into()),
        binding: available.then(|| binding(true)),
    }
}

fn command(operation: &str) -> Option<pb::WebPushCommand> {
    Some(pb::WebPushCommand {
        contract_version: 1,
        command_key: format!("command-{operation}"),
        installation_scope: "scope-fixture".into(),
        expected_binding_generation: (operation != "register").then(|| "generation-1".into()),
    })
}

fn subscription(suffix: &str) -> Option<pb::WebPushSubscription> {
    Some(pb::WebPushSubscription {
        endpoint: format!("https://push.invalid/synthetic-{suffix}"),
        p256dh: bytes(SUBSCRIPTION_KEY),
        auth: vec![42; 16],
        expires_at_rfc3339: Some(EXPIRY.into()),
        vapid_key_version: "key-fixture-v1".into(),
        service_worker_scope: "/".into(),
    })
}

#[test]
fn provider_and_consumer_match_product_wire() {
    golden(
        include_bytes!("../fixtures/web-push.config.request.pb"),
        pb::WebPushConfigRequest {
            contract_version: 1,
        },
    );
    golden(
        include_bytes!("../fixtures/web-push.config.available.pb"),
        config(true),
    );
    golden(
        include_bytes!("../fixtures/web-push.config.disabled.pb"),
        config(false),
    );
    golden(
        include_bytes!("../fixtures/web-push.binding.active.pb"),
        binding(true),
    );
    golden(
        include_bytes!("../fixtures/web-push.binding.revoked.pb"),
        binding(false),
    );
    golden(
        include_bytes!("../fixtures/web-push.register.request.pb"),
        pb::WebPushRegisterRequest {
            command: command("register"),
            subscription: subscription("01"),
        },
    );
    golden(
        include_bytes!("../fixtures/web-push.update.request.pb"),
        pb::WebPushUpdateRequest {
            command: command("update"),
            subscription: subscription("02"),
        },
    );
    golden(
        include_bytes!("../fixtures/web-push.revoke.request.pb"),
        pb::WebPushRevokeRequest {
            command: command("revoke"),
        },
    );
    golden(
        include_bytes!("../fixtures/web-push.refused.pb"),
        common::ErrorEnvelope {
            error: Some(common::ErrorBody {
                code: "push_binding_not_found".into(),
                message: "Không tìm thấy đăng ký push.".into(),
                ..Default::default()
            }),
        },
    );
    // An old Protobuf decoder may preserve no information about a new enum value.
    let unknown = pb::WebPushConfig::decode([8, 1, 16, 99].as_slice()).unwrap();
    assert!(pb::WebPushCapability::try_from(unknown.capability).is_err());
    assert!(unknown.vapid_key.is_none());
    let legacy = pb::NotificationCount::decode(
        include_bytes!("../fixtures/notifications.count.fresh.pb").as_slice(),
    )
    .unwrap();
    assert!(matches!(
        legacy.freshness,
        Some(pb::notification_count::Freshness::Fresh(_))
    ));
}

// Contract model, exercised by both parties. No Axum handler, DB or network is involved.
fn product_outcome(input: &Value) -> (u64, Option<&'static str>) {
    let text = |field| input[field].as_str();
    let number = |field| input[field].as_u64();
    let revoke = text("operation") == Some("revoke");
    match () {
        _ if text("origin").is_some() => (403, Some("forbidden")),
        _ if text("actor").is_some() || text("scope").is_some() => (401, Some("unauthenticated")),
        _ if number("body_bytes").is_some_and(|size| size > 4096) => {
            (413, Some("payload_too_large"))
        }
        _ if number("version").is_some_and(|version| version != 1) => {
            (422, Some("push_unsupported_version"))
        }
        _ if text("worker_scope").is_some_and(|scope| scope != "/") => {
            (422, Some("push_scope_mismatch"))
        }
        _ if text("owner").is_some() => (404, Some("push_binding_not_found")),
        _ if text("generation").is_some() => (409, Some("push_binding_changed")),
        _ if text("duplicate") == Some("changed") => (422, Some("idempotency_key_reused")),
        _ if text("duplicate") == Some("exact") => (200, None),
        _ if !revoke && text("capability").is_some() => (503, Some("push_unavailable")),
        _ if !revoke && text("key_version").is_some() => (409, Some("push_vapid_version_mismatch")),
        _ if !revoke && text("endpoint").is_some() => (409, Some("push_subscription_conflict")),
        _ if !revoke && number("active_installations").is_some_and(|count| count >= 8) => {
            (429, Some("push_quota_exceeded"))
        }
        _ => (200, None),
    }
}

#[test]
fn product_admission_matches_synthetic_contract() {
    let fixture: Value =
        serde_json::from_str(include_str!("../fixtures/web-push.contract.json")).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let expected = (case["status"].as_u64().unwrap(), case["code"].as_str());
        let actual = product_outcome(&case["input"]);
        assert_eq!(actual, expected, "{}", case["id"]);
        if let Some(code) = actual.1 {
            let refusal = common::ErrorEnvelope {
                error: Some(common::ErrorBody {
                    code: code.into(),
                    message: "Yêu cầu push bị từ chối.".into(),
                    ..Default::default()
                }),
            };
            let decoded =
                common::ErrorEnvelope::decode(refusal.encode_to_vec().as_slice()).unwrap();
            assert_eq!(decoded, refusal);
        }
    }
}
