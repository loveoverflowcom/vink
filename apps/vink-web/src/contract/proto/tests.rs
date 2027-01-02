//! Caller side of the Epic #884 PR 03 fixtures: the Web decodes each provider `.pb` fixture into
//! the same value as its JSON twin, encodes its requests into the provider's bytes, and reads a
//! typed refusal identically in both codecs.

use std::fmt::Debug;
use std::path::PathBuf;

use prost::Message;
use serde::de::DeserializeOwned;

use super::*;
use crate::contract::ApiError;
use crate::contract::wire::{
    MEDIA_TYPE_JSON, MEDIA_TYPE_PROTOBUF, WireCodec, WireDecode, WireEncode, decode_response,
};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../services/vink-app/contracts/http/v1/fixtures")
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&bytes(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn pb<T: WireDecode>(name: &str) -> T {
    decode_response::<T, T::Proto>(
        WireCodec::Protobuf,
        200,
        Some(MEDIA_TYPE_PROTOBUF),
        &bytes(name),
    )
    .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn pair<T: WireDecode + PartialEq + Debug>(json_name: &str, pb_name: &str) -> T {
    let from_pb = pb::<T>(pb_name);
    assert_eq!(from_pb, json::<T>(json_name), "{pb_name} vs {json_name}");
    from_pb
}

fn raw<P: Message + Default, T: TryFrom<P>>(name: &str) -> T
where
    T::Error: Debug,
{
    T::try_from(P::decode(bytes(name).as_slice()).unwrap()).unwrap()
}

fn request(name: &str, message: impl Message) {
    assert_eq!(
        message.encode_to_vec(),
        bytes(name),
        "{name}: the Web encodes what the provider decodes"
    );
}

#[test]
fn auth_bindings_read_and_write_the_provider_fixtures() {
    use crate::contract::{
        ChallengeSent, CompleteSignInRequest, CurrentAccount, PasswordCredentials,
        ProvisionPrincipalRequest, ProvisionedPrincipal, Registration, SessionState,
        StartSignInRequest,
    };
    for name in [
        "auth.session.active",
        "auth.session.needs_principal",
        "auth.session.active_account",
        "auth.session.active_account_notifications",
    ] {
        let from_pb: SessionState = raw::<auth_pb::SessionState, _>(&format!("{name}.pb"));
        assert_eq!(
            from_pb,
            json::<SessionState>(&format!("{name}.json")),
            "{name}"
        );
    }
    let account: CurrentAccount = raw::<auth_pb::CurrentAccount, _>("auth.session.account.pb");
    assert_eq!(account, json::<CurrentAccount>("auth.session.account.json"));
    let sent: ChallengeSent = raw::<auth_pb::ChallengeSent, _>("auth.challenge.response.pb");
    assert_eq!(sent, json::<ChallengeSent>("auth.challenge.response.json"));
    let principal: ProvisionedPrincipal =
        raw::<auth_pb::ProvisionedPrincipal, _>("auth.principal.response.pb");
    assert_eq!(
        principal,
        json::<ProvisionedPrincipal>("auth.principal.response.json")
    );
    let verified_json =
        json::<crate::contract::RegistrationVerified>("auth.registration.verified.json");
    let verified_pb = crate::contract::RegistrationVerified::from(auth_pb::RegistrationVerified {
        expires_at_rfc3339: verified_json.expires_at.clone(),
        masked_email: verified_json.masked_email.clone(),
    });
    assert_eq!(verified_pb, verified_json);
    let reg_req = SessionState::try_from(auth_pb::SessionState {
        state: auth_pb::SessionStateKind::Anonymous as i32,
        principal_id: None,
        account: None,
        registration_required: Some(auth_pb::RegistrationRequired {
            expires_at_rfc3339: verified_json.expires_at.clone(),
            masked_email: verified_json.masked_email.clone(),
        }),
        google_available: None,
    })
    .unwrap();
    assert_eq!(reg_req.state, vink_web_auth::SessionStateKind::Anonymous);
    assert_eq!(
        reg_req.registration_required,
        Some(vink_web_auth::RegistrationRequired {
            expires_at: verified_json.expires_at,
            masked_email: verified_json.masked_email,
        })
    );
    // Missing or false `google_available` hides the button; only `Some(true)` enables it.
    let guest_true = SessionState::try_from(auth_pb::SessionState {
        state: auth_pb::SessionStateKind::Anonymous as i32,
        principal_id: None,
        account: None,
        registration_required: None,
        google_available: Some(true),
    })
    .unwrap();
    assert!(guest_true.is_google_available());
    let guest_missing: SessionState = serde_json::from_str(r#"{"state":"anonymous"}"#).unwrap();
    assert!(!guest_missing.is_google_available());
    // An unknown session state is never read as anonymous.
    assert!(
        SessionState::try_from(auth_pb::SessionState {
            state: 0,
            principal_id: None,
            account: None,
            registration_required: None,
            google_available: None,
        })
        .is_err()
    );

    request(
        "auth.email_challenge.request.pb",
        auth_pb::EmailChallengeRequest::from(&json::<StartSignInRequest>(
            "auth.challenge.request.json",
        )),
    );
    request(
        "auth.complete.request.pb",
        auth_pb::CompleteSignInRequest::from(&json::<CompleteSignInRequest>(
            "auth.complete.request.json",
        )),
    );
    request(
        "auth.google.start.request.pb",
        auth_pb::GoogleSignInStartRequest::from(
            &json::<crate::contract::GoogleSignInStartRequest>("auth.google.start.request.json"),
        ),
    );
    let google_started: crate::contract::GoogleSignInStarted = pair(
        "auth.google.start.response.json",
        "auth.google.start.response.pb",
    );
    assert!(
        google_started
            .authorize_url
            .starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
    );
    request(
        "auth.login.request.email.pb",
        auth_pb::LoginRequest::from(&json::<PasswordCredentials>(
            "auth.login.request.email.json",
        )),
    );
    request(
        "auth.login.request.pb",
        auth_pb::LoginRequest::from(&json::<PasswordCredentials>("auth.login.request.json")),
    );
    request(
        "auth.register.request.password_only.pb",
        auth_pb::RegisterRequest::from(&json::<Registration>(
            "auth.register.request.password_only.json",
        )),
    );
    // The Product form binds the password to its own verified mailbox, even if
    // another tab replaced the shared HttpOnly cookie in the meantime.
    let mut registration: Registration = json("auth.register.request.password_only.json");
    registration.email = Some("trieu.nguyen@vi-du.vn".into());
    let request_body = serde_json::to_value(&registration).unwrap();
    assert_eq!(request_body["email"], "trieu.nguyen@vi-du.vn");
    assert!(request_body.get("username").is_none() && request_body.get("code").is_none());
    let wire = auth_pb::RegisterRequest::from(&registration);
    assert_eq!(wire.email.as_deref(), Some("trieu.nguyen@vi-du.vn"));
    assert!(wire.username.is_none() && wire.code.is_none());
    assert!(wire.password.as_deref() == Some(registration.password.as_str()));
    for (fixture, email, username) in [
        (
            "auth.deletion.confirm.password.request.session.pb",
            None,
            None,
        ),
        (
            "auth.deletion.confirm.password.request.email.pb",
            Some("trieu.nguyen@vi-du.vn"),
            None,
        ),
        (
            "auth.deletion.confirm.password.request.pb",
            None,
            Some("trieu_nguyen"),
        ),
    ] {
        request(
            fixture,
            auth_pb::AccountDeletionConfirmRequest::from(&crate::contract::DeletionProof {
                operation_id: "018f3c2e-0000-7000-8000-00000000d001".into(),
                method: crate::contract::DeletionMethod::Password {
                    email: email.map(str::to_owned),
                    username: username.map(str::to_owned),
                    password: "correct-horse-battery-staple".into(),
                },
            }),
        );
    }
    request(
        "auth.principal.request.pb",
        auth_pb::ProvisionPrincipalRequest::from(&json::<ProvisionPrincipalRequest>(
            "auth.principal.request.json",
        )),
    );
}

#[test]
fn deletion_receipt_decodes_both_codecs_and_rejects_unspecified_or_unknown_stages() {
    use crate::contract::{DeletionReceipt, DeletionStage};

    for (fixture, json_body, expected) in [
        (
            "auth.deletion.receipt.accepted.pb",
            r#"{"state":"accepted"}"#,
            DeletionStage::Accepted,
        ),
        (
            "auth.deletion.receipt.deleted.pb",
            r#"{"state":"deleted"}"#,
            DeletionStage::Deleted,
        ),
    ] {
        let from_pb: DeletionReceipt = raw::<auth_pb::AccountDeletionReceipt, _>(fixture);
        let from_json: DeletionReceipt = serde_json::from_str(json_body).unwrap();
        assert_eq!(from_pb, DeletionReceipt { state: expected }, "{fixture}");
        assert_eq!(from_json, from_pb, "{fixture}");
    }
    assert_ne!(DeletionStage::Accepted, DeletionStage::Deleted);

    // Protobuf: unspecified (0 / empty wire bytes) and unknown enum values fail closed.
    let empty_pb = auth_pb::AccountDeletionReceipt::decode(&[][..]).unwrap();
    assert!(DeletionReceipt::try_from(empty_pb).is_err());
    for raw_stage in [0, 3, 99, -1] {
        assert!(
            DeletionReceipt::try_from(auth_pb::AccountDeletionReceipt { state: raw_stage })
                .is_err(),
            "raw_stage={raw_stage}"
        );
    }

    // JSON: unspecified, wrong casing, wrong type, empty or unknown strings fail closed.
    for bad in [
        r#"{"state":"unspecified"}"#,
        r#"{"state":"pending"}"#,
        r#"{"state":"done"}"#,
        r#"{"state":"Accepted"}"#,
        r#"{"state":"Deleted"}"#,
        r#"{"state":""}"#,
        r#"{"state":null}"#,
        r#"{"state":1}"#,
        r#"{}"#,
        r#"null"#,
        r#""accepted""#,
    ] {
        assert!(
            serde_json::from_str::<DeletionReceipt>(bad).is_err(),
            "json={bad}"
        );
    }
}

#[test]
fn profile_and_handle_bindings_read_and_write_the_provider_fixtures() {
    use crate::contract::profile::{
        AvatarReceipt, HandleCommand, HandleIntent, HandleReceipt, OwnHandle, OwnProfile, Policies,
        SaveAvatar, SaveProfile,
    };
    use crate::contract::{AuthorResolution, ProfileWorks};

    let own = pair::<OwnProfile>("author.profile.own.json", "profile.own.pb");
    assert!(own.is_moderator);
    pair::<AvatarCatalogue>(
        "profile.avatar.catalogue.json",
        "profile.avatar.catalogue.pb",
    );
    let receipt = pb::<AvatarReceipt>("profile.avatar.receipt.pb");
    assert_eq!(
        serde_json::to_value(&receipt).unwrap(),
        serde_json::to_value(json::<AvatarReceipt>("profile.avatar.receipt.json")).unwrap()
    );

    let save: serde_json::Value = json("profile.save.request.json");
    let policies: Policies = serde_json::from_value(save["policies"].clone()).unwrap();
    let request_body = SaveProfile {
        principal_id: save["principal_id"].as_str().unwrap().into(),
        expected_version: save["expected_version"].as_i64().unwrap(),
        pen_name: save["pen_name"].as_str().unwrap().into(),
        bio: save["bio"].as_str().map(str::to_owned),
        following_visibility: None,
        confirmed_public_field: None,
        policies,
    };
    request("profile.save.request.pb", request_body.to_proto());
    // `bio: null` is an explicit clear, never an omitted field.
    let cleared = SaveProfile {
        bio: None,
        ..request_body
    };
    assert_eq!(
        cleared.to_proto().bio_change,
        Some(profile_pb::save_profile_request::BioChange::BioClear(true))
    );
    let avatar: serde_json::Value = json("profile.avatar.request.json");
    request(
        "profile.avatar.request.pb",
        SaveAvatar {
            principal_id: avatar["principal_id"].as_str().unwrap().into(),
            expected_version: avatar["expected_version"].as_i64().unwrap(),
            command_id: avatar["command_id"].as_str().unwrap().into(),
            avatar_id: avatar["avatar_id"].as_str().map(str::to_owned),
        }
        .to_proto(),
    );

    pair::<AuthorResolution>("author.profile.current.json", "profile.author.current.pb");
    let works = pair::<AuthorResolution>("author.profile.works.json", "profile.author.works.pb");
    assert!(matches!(
        works,
        AuthorResolution::Current {
            publications: Some(ProfileWorks::Page { .. }),
            ..
        }
    ));
    assert_eq!(
        pb::<AuthorResolution>("profile.author.alias.pb"),
        AuthorResolution::Alias {
            href: "/@ngay-nang".into()
        }
    );

    let handle = pb::<OwnHandle>("handle.own.pb");
    assert_eq!((handle.handle.as_str(), handle.version), ("ngay-nang", 3));
    let handle_receipt = pb::<HandleReceipt>("handle.receipt.pb");
    assert_eq!(handle_receipt.handle, "ngay-nang-moi");
    request(
        "handle.command.request.pb",
        HandleCommand {
            principal_id: "11111111-1111-4111-8111-111111111111".into(),
            command_id: handle_receipt.command_id.clone(),
            expected_version: 3,
            intent: HandleIntent::Rename,
            handle: "ngay-nang-moi".into(),
        }
        .to_proto(),
    );
}

#[test]
fn follow_bindings_read_the_provider_fixtures() {
    use crate::contract::follow::{
        FollowDirection, FollowReceipt, MembershipBatch, OwnRelationshipList,
        PublicRelationshipList, ViewerRelationship,
    };
    let following = pb::<PublicRelationshipList>("follow.public_following.page.pb");
    let PublicRelationshipList::Page {
        direction, people, ..
    } = &following
    else {
        panic!("page");
    };
    assert_eq!(*direction, FollowDirection::Following);
    assert_eq!(people.len(), 1);
    pair::<ViewerRelationship>(
        "author.relationship.me.json",
        "follow.viewer_relationship.other.pb",
    );
    assert!(matches!(
        pb::<ViewerRelationship>("follow.viewer_relationship.self.pb"),
        ViewerRelationship::SelfProfile {
            can_follow: false,
            ..
        }
    ));
    pair::<FollowReceipt>("author.follow.receipt.json", "follow.receipt.pb");
    pair::<MembershipBatch>("author.follow.membership.json", "follow.membership.pb");
    pair::<OwnRelationshipList>(
        "author.relationship.list.own.json",
        "follow.own_relationships.page.pb",
    );
}

#[test]
fn typed_refusals_read_the_same_in_both_codecs() {
    use crate::contract::profile::OwnProfile;
    for (name, status) in [
        ("error.unauthenticated", 401),
        ("error.rate_limited", 429),
        ("error.code_rejected", 422),
        ("error.challenge_closed", 409),
        ("error.google_already_linked", 409),
        ("error.invalid_credentials", 401),
        ("error.account_disabled", 403),
        ("error.already_signed_in", 409),
        ("error.username_taken", 409),
        ("error.dependency_unavailable", 503),
        ("error.principal_suspended", 403),
        ("error.authority_not_configured", 501),
        ("error.version_conflict", 409),
        ("error.revision_changed", 409),
        ("error.relationship_list_private", 403),
        ("error.profile_gone", 410),
    ] {
        let read = |codec: &str, ext: &str| {
            decode_response::<OwnProfile, profile_pb::OwnProfile>(
                WireCodec::Protobuf,
                status,
                Some(codec),
                &bytes(&format!("{name}.{ext}")),
            )
            .unwrap_err()
        };
        let from_pb = read(MEDIA_TYPE_PROTOBUF, "pb");
        assert_eq!(from_pb, read(MEDIA_TYPE_JSON, "json"), "{name}");
        assert!(!matches!(from_pb, ApiError::Network), "{name}");
    }
    // Refusals without a JSON twin still classify, never as an uncertain outcome.
    for (name, status) in [
        ("error.key_reused.pb", 422),
        ("error.handle_taken.pb", 409),
        ("error.recovery_context_changed.pb", 409),
    ] {
        let err = decode_response::<OwnProfile, profile_pb::OwnProfile>(
            WireCodec::Protobuf,
            status,
            Some(MEDIA_TYPE_PROTOBUF),
            &bytes(name),
        )
        .unwrap_err();
        assert!(!matches!(err, ApiError::Network), "{name}");
    }
}

#[test]
fn unreadable_protobuf_successes_are_uncertain_outcomes() {
    use crate::contract::AuthorResolution;
    use crate::contract::follow::{OwnRelationshipList, ViewerRelationship};
    use crate::contract::profile::OwnProfile;
    let corrupt = [0xff_u8, 0xff, 0x00];
    let empty = Vec::new();
    assert_eq!(
        decode_response::<OwnProfile, profile_pb::OwnProfile>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &corrupt,
        )
        .unwrap_err(),
        ApiError::Network
    );
    // An empty message has no oneof branch / no required policies: refused, not defaulted.
    assert_eq!(
        decode_response::<OwnProfile, profile_pb::OwnProfile>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &empty,
        )
        .unwrap_err(),
        ApiError::Network
    );
    assert_eq!(
        decode_response::<AuthorResolution, profile_pb::AuthorResolution>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &empty,
        )
        .unwrap_err(),
        ApiError::Network
    );
    assert_eq!(
        decode_response::<ViewerRelationship, follow_pb::ViewerRelationshipResponse>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &empty,
        )
        .unwrap_err(),
        ApiError::Network
    );
    // An unknown direction number fails closed.
    let bad = follow_pb::OwnRelationshipListResponse {
        state: Some(follow_pb::own_relationship_list_response::State::Restart(
            follow_pb::OwnRelationshipRestart {
                author: Some(common_pb::PublicAuthorRef::default()),
                direction: 9,
            },
        )),
    }
    .encode_to_vec();
    assert_eq!(
        decode_response::<OwnRelationshipList, follow_pb::OwnRelationshipListResponse>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &bad,
        )
        .unwrap_err(),
        ApiError::Network
    );
}
