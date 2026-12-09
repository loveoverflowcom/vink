use prost::Message;
use serde::Deserialize;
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

fn authority() -> Option<pb::WebPushAuthority> {
    Some(pb::WebPushAuthority {
        environment: "fixture".into(),
        installation_ref: "installation-fixture".into(),
        session_fence_ref: "session-fence-fixture".into(),
    })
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
        vapid_key: available.then(|| pb::WebPushVapidKey {
            version: "key-fixture-v1".into(),
            public_key: bytes(KEY),
        }),
        installation_revision: "installation-revision-1".into(),
        binding: available.then(|| binding(true)),
    }
}

fn command(operation: &str) -> Option<pb::WebPushCommand> {
    Some(pb::WebPushCommand {
        contract_version: 1,
        command_key: format!("command-{operation}"),
        authority: authority(),
        expected_installation_revision: "installation-revision-1".into(),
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
    })
}

#[test]
fn gateway_and_service_match_private_wire() {
    golden(
        include_bytes!("../fixtures/web-push.config.request.pb"),
        pb::WebPushConfigRequest {
            contract_version: 1,
            authority: authority(),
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
            }),
        },
    );
    let old_count =
        pb::CountResponse::decode(include_bytes!("../fixtures/count.response.pb").as_slice())
            .unwrap();
    assert_eq!(old_count.status, "fresh");
    let unknown = pb::WebPushConfig::decode([8, 1, 16, 99].as_slice()).unwrap();
    assert!(pb::WebPushCapability::try_from(unknown.capability).is_err());
    assert!(unknown.vapid_key.is_none());
}

// Contract model, exercised by both parties. The runtime owns these decisions in a later slice.
fn private_outcome(input: &Value) -> (u64, Option<&'static str>) {
    let text = |field| input[field].as_str();
    let number = |field| input[field].as_u64();
    match () {
        _ if text("peer").is_some() => (401, Some("caller_unauthenticated")),
        _ if text("socket").is_some() => (404, Some("unknown_route")),
        _ if text("session").is_some() => (401, Some("caller_unauthenticated")),
        _ if number("body_bytes").is_some_and(|size| size > 4096) => {
            (413, Some("payload_too_large"))
        }
        _ if number("version").is_some_and(|version| version != 1) => {
            (422, Some("push_unsupported_version"))
        }
        _ if text("environment").is_some() => (422, Some("push_scope_mismatch")),
        _ if text("owner").is_some() => (404, Some("push_binding_not_found")),
        _ if text("generation").is_some() || text("revision").is_some() => {
            (409, Some("push_binding_changed"))
        }
        _ if text("capability") == Some("recovering") => (503, Some("recovering")),
        _ if text("duplicate") == Some("changed") => (422, Some("idempotency_key_reused")),
        _ if text("duplicate") == Some("exact") => (200, None),
        _ if text("key_version").is_some() => (409, Some("push_vapid_version_mismatch")),
        _ if text("endpoint").is_some() => (409, Some("push_subscription_conflict")),
        _ if number("active_installations").is_some_and(|count| count >= 8) => {
            (429, Some("push_quota_exceeded"))
        }
        _ => (200, None),
    }
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/web-push.contract.json")).unwrap()
}

#[test]
fn rpc_admission_matches_synthetic_contract() {
    for case in fixture()["cases"].as_array().unwrap() {
        let expected = (case["status"].as_u64().unwrap(), case["code"].as_str());
        let actual = private_outcome(&case["input"]);
        assert_eq!(actual, expected, "{}", case["id"]);
        if let Some(code) = actual.1 {
            let refusal = common::ErrorEnvelope {
                error: Some(common::ErrorBody {
                    code: code.into(),
                    message: "Yêu cầu push bị từ chối.".into(),
                }),
            };
            let decoded =
                common::ErrorEnvelope::decode(refusal.encode_to_vec().as_slice()).unwrap();
            assert_eq!(decoded, refusal);
        }
    }
}

#[derive(Deserialize)]
struct Change {
    recipient: String,
    version: u64,
    signal: bool,
}

#[derive(Deserialize)]
struct Binding {
    owner: String,
    generation: String,
    #[serde(default)]
    activation_seq: u64,
    #[serde(default)]
    activation_time: u64,
    active: Option<bool>,
    authority: Option<bool>,
    expires_at: Option<u64>,
}

#[derive(Deserialize)]
struct Scenario {
    id: String,
    changes: Vec<Change>,
    bindings: Vec<Binding>,
    options: Options,
    deliveries: Vec<String>,
}

#[derive(Deserialize)]
struct Options {
    #[serde(default)]
    replayed: bool,
    #[serde(default)]
    duplicate: bool,
    now: Option<u64>,
    epoch: Option<u64>,
}

fn modeled_deliveries(scenario: &Scenario) -> Vec<String> {
    const EVENT_TIME: u64 = 100;
    let now = scenario.options.now.unwrap_or(101);
    if scenario.options.replayed
        || scenario.options.duplicate
        || scenario.options.epoch.unwrap_or(1) != 1
        || now >= EVENT_TIME + 300
    {
        return Vec::new();
    }
    scenario
        .changes
        .iter()
        .filter(|change| change.signal)
        .flat_map(|change| {
            scenario
                .bindings
                .iter()
                .filter(move |binding| {
                    binding.owner == change.recipient
                        && binding.active.unwrap_or(true)
                        && binding.authority.unwrap_or(true)
                        && binding.activation_seq < change.version
                        && binding.activation_time < EVENT_TIME
                        && binding.expires_at.is_none_or(|expiry| now < expiry)
                })
                .map(move |binding| {
                    format!(
                        "{}:{}:{}",
                        change.recipient, change.version, binding.generation
                    )
                })
        })
        .collect()
}

#[test]
fn recipient_and_binding_lifecycle_scenarios() {
    let cases: Vec<Scenario> = serde_json::from_value(fixture()["lifecycle"].clone()).unwrap();
    for case in cases {
        assert_eq!(modeled_deliveries(&case), case.deliveries, "{}", case.id);
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
struct DecisionIdentity {
    environment: String,
    recipient: String,
    work_id: String,
    revision_id: String,
    decision_version: u64,
}

#[derive(Deserialize)]
struct DecisionCandidate {
    event_id: String,
    role: DecisionRole,
    decision: Option<DecisionIdentity>,
    signal_version: u64,
    #[serde(default)]
    state: CandidateState,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum DecisionRole {
    Ordinary,
    Upheld,
    Reversed,
    Filing,
    FilingRetry,
    AutoClose,
    Reaffirmation,
}

#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum CandidateState {
    #[default]
    Live,
    Replay,
    Recovery,
    Stale,
    Conflict,
    Rollback,
}

#[derive(Debug, Deserialize, PartialEq)]
struct DecisionIntent {
    decision: DecisionIdentity,
    signal_version: u64,
}

#[derive(Deserialize)]
struct DecisionScenario {
    id: String,
    inputs: Vec<DecisionCandidate>,
    intents: Vec<DecisionIntent>,
}

// Model the transaction's uniqueness rule in either arrival order. PostgreSQL concurrency,
// producer authority, commit atomicity and delivery are outside this fixture's boundary.
fn modeled_decision_intents(inputs: Vec<DecisionCandidate>) -> Vec<DecisionIntent> {
    use std::collections::BTreeSet;

    let mut receipts = BTreeSet::new();
    let mut decisions = BTreeSet::new();
    let mut intents = Vec::new();
    for candidate in inputs {
        if candidate.state != CandidateState::Live
            || !matches!(
                candidate.role,
                DecisionRole::Ordinary | DecisionRole::Upheld | DecisionRole::Reversed
            )
        {
            continue;
        }
        let decision = candidate
            .decision
            .expect("eligible work decision has a result version");
        if receipts.insert((decision.environment.clone(), candidate.event_id))
            && decisions.insert(decision.clone())
        {
            intents.push(DecisionIntent {
                decision,
                signal_version: candidate.signal_version,
            });
        }
    }
    intents
}

#[test]
fn appeal_and_ordinary_decisions_share_one_push_intent_identity() {
    let scenarios: Vec<DecisionScenario> =
        serde_json::from_str(include_str!("../fixtures/web-push.decision-intents.json")).unwrap();
    for scenario in scenarios {
        assert_eq!(
            modeled_decision_intents(scenario.inputs),
            scenario.intents,
            "{}",
            scenario.id
        );
    }
}

#[derive(Deserialize)]
struct KeyWindow {
    version: String,
    opens_day: u32,
    closes_day: u32,
}

impl KeyWindow {
    fn admits_at(&self, day: u32) -> bool {
        self.opens_day <= day && day < self.closes_day && self.closes_day - self.opens_day <= 28
    }
}

#[derive(Deserialize)]
struct KeyAttempt {
    posted_key: String,
    provider_restricted_key: Option<String>,
    tombstone_until_day: Option<u32>,
    explicit_opt_in: bool,
}

#[derive(Deserialize)]
struct ExistingBinding {
    pinned_key: String,
    provider_restricted_key: String,
}

#[derive(Deserialize)]
struct KeyScenario {
    id: String,
    now_day: u32,
    admission_key: Option<KeyWindow>,
    provider_qualified: Option<bool>,
    authority_ready: Option<bool>,
    attempt: KeyAttempt,
    other_binding: ExistingBinding,
    expected: KeyOutcome,
}

#[derive(Debug, Deserialize, PartialEq)]
struct KeyOutcome {
    admission: String,
    binding_key: Option<String>,
    target_delivery: Delivery,
    other_delivery: Delivery,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Delivery {
    Skipped,
    Delivered,
    Refused,
}

// The fixture supplies the provider-side subscription restriction independently of the request.
// This model never infers that restriction from a client field or tries a second signing key.
fn fake_restricted_delivery(pinned_key: &str, provider_key: Option<&str>) -> Delivery {
    if provider_key == Some(pinned_key) {
        Delivery::Delivered
    } else {
        Delivery::Refused
    }
}

fn modeled_admission(scenario: &KeyScenario) -> Result<&str, &'static str> {
    let eligible_key = scenario
        .admission_key
        .as_ref()
        .filter(|key| key.admits_at(scenario.now_day))
        .ok_or("unavailable")?;
    if !scenario.attempt.explicit_opt_in {
        return Err("opt_in_required");
    }
    if scenario.attempt.posted_key != eligible_key.version {
        return Err("key_version_mismatch");
    }
    if scenario
        .attempt
        .tombstone_until_day
        .is_some_and(|until| scenario.now_day < until)
    {
        return Err("subscription_conflict");
    }
    Ok(&eligible_key.version)
}

fn modeled_key_lifecycle(scenario: &KeyScenario) -> KeyOutcome {
    let ready =
        scenario.provider_qualified.unwrap_or(true) && scenario.authority_ready.unwrap_or(true);
    let admitted = if ready {
        modeled_admission(scenario)
    } else {
        Err("unavailable")
    };
    KeyOutcome {
        admission: admitted
            .as_ref()
            .map(|_| "accepted")
            .unwrap_or_else(|code| *code)
            .into(),
        binding_key: admitted.ok().map(str::to_owned),
        target_delivery: admitted.ok().map_or(Delivery::Skipped, |key| {
            fake_restricted_delivery(key, scenario.attempt.provider_restricted_key.as_deref())
        }),
        other_delivery: if ready {
            fake_restricted_delivery(
                &scenario.other_binding.pinned_key,
                Some(&scenario.other_binding.provider_restricted_key),
            )
        } else {
            Delivery::Skipped
        },
    }
}

#[test]
fn retention_expiry_and_key_rollover_isolate_binding_recovery() {
    let scenarios: Vec<KeyScenario> =
        serde_json::from_str(include_str!("../fixtures/web-push.key-lifecycle.json")).unwrap();
    for scenario in scenarios {
        assert_eq!(
            modeled_key_lifecycle(&scenario),
            scenario.expected,
            "{}",
            scenario.id
        );
    }
}
