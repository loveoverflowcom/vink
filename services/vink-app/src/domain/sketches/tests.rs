use super::*;
use serde_json::{Value, json};

const SAMPLE: &[u8] = include_bytes!("../../../tests/fixtures/sketch.json");

#[test]
fn unicode_is_preserved_and_digest_binds_order_and_metadata() {
    let sample = Revision::parse(SAMPLE).unwrap();
    assert_eq!(sample.opening(), "Do\u{300}ng thử\n  02\n\n03");
    let mut value: Value = serde_json::from_slice(SAMPLE).unwrap();
    let digest = |v: &Value| {
        Revision::parse(&serde_json::to_vec(v).unwrap())
            .unwrap()
            .digest()
    };
    assert_eq!(sample.digest(), digest(&value));
    value["slug"] = json!("changed");
    assert_ne!(sample.digest(), digest(&value));
    value["tags"]
        .as_array_mut()
        .unwrap()
        .push(json!(Uuid::from_u128(3)));
    let before = digest(&value);
    value["tags"].as_array_mut().unwrap().reverse();
    assert_ne!(before, digest(&value));
}

#[test]
fn reject_malformed_or_unsafe_inputs() {
    let sample: Value = serde_json::from_slice(SAMPLE).unwrap();
    let tag = sample["tags"][0].clone();
    for (path, bad) in [
        ("/revision", json!(0)),
        ("/title", json!("x".repeat(121))),
        ("/description", json!("x".repeat(201))),
        ("/slug", json!("../no")),
        ("/document/schema_version", json!(2)),
        ("/document/frames/1/id", json!("f1")),
        ("/document/frames/0/blocks/0/voice", json!("other")),
        ("/document/frames/0/blocks/0/source", Value::Null),
        ("/document/frames/0/blocks/0/source", json!("missing")),
        ("/document/frames/0/blocks/0/text", json!("x".repeat(601))),
        ("/document/frames/1/blocks", json!([])),
        ("/document/frames", json!([])),
        ("/document/sources/0/url", json!("javascript:alert(1)")),
        ("/document/sources/0/credit", json!("<strong>text</strong>")),
        ("/document/ending", json!([])),
        ("/document/ending/kind", json!("read_sketch")),
        ("/document/ending/text", json!(" ")),
        ("/document/ai_assistance", json!("<img>")),
        ("/tags", json!([])),
        ("/tags", json!([tag, tag])),
        (
            "/tags",
            json!((1..=5).map(Uuid::from_u128).collect::<Vec<_>>()),
        ),
    ] {
        let mut v = sample.clone();
        *v.pointer_mut(path).unwrap() = bad;
        assert!(
            Revision::parse(&serde_json::to_vec(&v).unwrap()).is_err(),
            "{path}"
        );
    }
    let mut bad = sample.clone();
    bad["document"].as_object_mut().unwrap().remove("ending");
    assert!(Revision::parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    let mut bad = sample;
    bad["document"]["ending"]["url"] = json!("https://example.org");
    assert!(Revision::parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    assert!(Revision::parse(&[0xff]).is_err());
    let mut too_long = SAMPLE.to_vec();
    too_long.resize(MAX_BYTES + 1, b' ');
    assert!(Revision::parse(&too_long).is_err());
}

#[test]
fn approvals_are_bound_to_the_current_pointer_and_submission() {
    let mut approval = Approval {
        id: Uuid::from_u128(1),
        revision: 2,
        digest: "hash".into(),
        replaces: Pointer::Public(1),
    };
    assert_eq!(
        approval.decide(2, "hash", Pointer::Public(1), 6),
        Ok(Decision::Publish)
    );
    assert_eq!(
        approval.decide(2, "hash", Pointer::Public(2), 6),
        Ok(Decision::AlreadyPublic)
    );
    assert!(approval.decide(2, "wrong", Pointer::Public(1), 1).is_err());
    assert!(approval.decide(3, "hash", Pointer::Public(1), 1).is_err());
    assert!(
        approval
            .decide(2, "hash", Pointer::Withdrawn(1), 0)
            .is_err()
    );
    approval.replaces = Pointer::Withdrawn(1);
    assert!(
        approval
            .decide(2, "hash", Pointer::Withdrawn(1), 6)
            .is_err()
    );
    assert_eq!(
        approval.decide(2, "hash", Pointer::Withdrawn(1), 5),
        Ok(Decision::Publish)
    );
}
