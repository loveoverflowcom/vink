use super::*;
use crate::http::proto_fixtures::{assert_error, assert_pair, json_fixture, request};
use time::macros::datetime;

#[test]
fn factor_wire_pairs_and_input_normalization() {
    let expires_at = datetime!(2027-01-20 10:30 UTC);
    assert_pair(
        "auth.factor.required.json",
        "auth.factor.required.pb",
        &Required {
            outcome: "second_factor_required",
            methods: METHODS,
            expires_at,
        },
    );
    assert_pair(
        "auth.factor.status.json",
        "auth.factor.status.pb",
        &Status {
            enabled_at: Some(expires_at),
            remaining: 0,
            has_password: true,
            setup_available: false,
        },
    );
    assert_pair(
        "auth.factor.setup.json",
        "auth.factor.setup.pb",
        &Setup {
            key: "A".repeat(32),
            expires_at,
        },
    );
    assert_pair(
        "auth.factor.codes.json",
        "auth.factor.codes.pb",
        &Codes {
            recovery_codes: ("abcdefghij")
                .chars()
                .map(|x| format!("abcde-fghi{x}"))
                .collect(),
        },
    );
    assert_error("error.already_used.pb", refusal(Error::Used));
    let proof = || pb::Proof {
        method: "recovery_code".into(),
        code: "abcde-fghij".into(),
    };
    let decoded: Proof = request("auth.factor.proof.pb", proof());
    assert!(serde_json::to_value(decoded).unwrap() == json_fixture("auth.factor.proof.json"));
    for (name, password, email_code, factor) in [
        ("enroll", Some("fixture-only"), None, None),
        ("management", Some("fixture-only"), None, Some(proof())),
        ("email", None, Some("123456"), None),
    ] {
        let decoded: ManagementProof = request(
            &format!("auth.factor.{name}.pb"),
            pb::ManagementProof {
                password: password.map(Into::into),
                email_code: email_code.map(Into::into),
                factor,
            },
        );
        let expected: ManagementProof =
            serde_json::from_value(json_fixture(&format!("auth.factor.{name}.json"))).unwrap();
        assert!(
            decoded.password == expected.password
                && decoded.email_code == expected.email_code
                && serde_json::to_value(decoded.factor).unwrap()
                    == serde_json::to_value(expected.factor).unwrap()
        );
    }
    let deletion: deletion::Confirm = request(
        "auth.factor.deletion.pb",
        pb::DeletionRequest {
            factor: Some(proof()),
            method: Some(pb::deletion_request::Method::Password(
                auth_pb::AccountDeletionPasswordProof {
                    password: Some("fixture-only".into()),
                    operation_id: Some("018f3c2e-0000-7000-8000-00000000d001".into()),
                    ..Default::default()
                },
            )),
        },
    );
    let expected =
        serde_json::from_value::<deletion::Confirm>(json_fixture("auth.factor.deletion.json"))
            .unwrap();
    for value in [expected, deletion] {
        assert!(
            matches!(value,deletion::Confirm::Password{factor:Some(Proof{method,code}),password,..} if method=="recovery_code" && code=="abcde-fghij" && password=="fixture-only")
        );
    }
    for (method, raw, expected) in [
        ("totp", "12 34 56", Some("123456")),
        ("totp", "abcdef", None),
        ("totp", "12345", None),
        ("recovery_code", "ABCde - FgHij", Some("abcde-fghij")),
        ("recovery_code", "123456", None),
        ("recovery_code", "abcde-fghi0", None),
        ("email_code", "123456", None),
    ] {
        assert!(
            normalize(Proof {
                method: method.into(),
                code: raw.into()
            })
            .ok()
            .map(|p| p.code)
            .as_deref()
                == expected
        );
    }
}
