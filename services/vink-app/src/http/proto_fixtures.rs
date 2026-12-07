//! Golden Protobuf fixtures of the Product operations migrated in Epic #884 PR 03.
//!
//! Each response fixture is the provider's encoding of a value whose JSON form equals the JSON
//! fixture of the same operation, so both codecs are pinned to one value. Request fixtures decode
//! into the same input the JSON request fixture yields. `VINK_BLESS_PROTO=1` rewrites the `.pb`
//! files from the provider (the Web test then decodes them independently).

use std::path::PathBuf;

use prost::Message;
use serde::Serialize;
use serde_json::Value;

use super::ApiError;
use super::proto::common_pb;
use super::wire::{FromProto, ToProto};

pub(crate) fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("contracts/http/v1/fixtures")
}

fn bless() -> bool {
    std::env::var_os("VINK_BLESS_PROTO").is_some_and(|v| v == "1")
}

pub(crate) fn json_fixture(name: &str) -> Value {
    let path = dir().join(name);
    serde_json::from_slice(&std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap()
}

/// Asserts (or blesses) the exact bytes of one Protobuf fixture.
pub(crate) fn assert_bytes(name: &str, bytes: &[u8]) {
    let path = dir().join(name);
    if bless() {
        std::fs::write(&path, bytes).unwrap();
        return;
    }
    let golden = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(bytes, golden.as_slice(), "{name} drifted from the provider");
}

/// The provider's Protobuf encoding of `value` is the golden fixture.
pub(crate) fn assert_pb<T: ToProto>(name: &str, value: &T) {
    assert_bytes(name, &value.to_proto().encode_to_vec());
}

/// Both codecs of one response value: the JSON fixture and the Protobuf fixture.
pub(crate) fn assert_pair<T: Serialize + ToProto>(json: &str, pb: &str, value: &T) {
    assert_eq!(
        serde_json::to_value(value).unwrap(),
        json_fixture(json),
        "{json}"
    );
    assert_pb(pb, value);
}

/// A typed refusal in Protobuf, the same envelope the JSON fixture carries.
pub(crate) fn assert_error(name: &str, error: ApiError) {
    let envelope = error.envelope();
    let json_name = name.replace(".pb", ".json");
    if dir().join(&json_name).is_file() {
        assert_eq!(
            serde_json::to_value(&envelope).unwrap(),
            json_fixture(&json_name),
            "{json_name}"
        );
    }
    assert_bytes(
        name,
        &common_pb::ErrorEnvelope::from(&envelope).encode_to_vec(),
    );
}

/// Blesses a request fixture from its message literal and decodes it like the provider does.
pub(crate) fn request<T: FromProto>(name: &str, message: T::Proto) -> T {
    let bytes = message.encode_to_vec();
    assert_bytes(name, &bytes);
    super::wire::decode_proto::<T>(&bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

mod product {
    use uuid::Uuid;

    use super::*;
    use crate::application::follow::{
        FollowObserved, FollowReceiptView, FollowToken, MembershipBatch, MembershipItem,
        OwnRelationshipList, OwnRelationshipPerson, PublicRelationshipList, PublicRelationships,
        ViewerRelationship,
    };
    use crate::application::handle::{AuthorRef, HandleCommand, HandleReceipt, OwnHandle};
    use crate::application::profile::{
        AvatarPicker, AvatarReceipt, OwnProfile, ProfileWorks, SaveAvatar, SaveProfile,
        avatar_choices,
    };
    use crate::domain::follow::FollowDirection;
    use crate::domain::handle::Intent;
    use crate::domain::profile::{ProfilePolicies, Visibility};
    use crate::http::proto::{AvatarCatalogue, common_pb, follow_pb, profile_pb};

    const PRINCIPAL: &str = "11111111-1111-4111-8111-111111111111";

    fn v(visibility: Visibility) -> i32 {
        common_pb::Visibility::from(visibility) as i32
    }

    fn fixture_policies() -> ProfilePolicies {
        ProfilePolicies {
            bio: Visibility::Owner,
            ..ProfilePolicies::default()
        }
    }

    fn own_profile(version: i64, picker: AvatarPicker, is_moderator: bool) -> OwnProfile {
        OwnProfile {
            is_moderator,
            avatar_picker: picker,
            principal_id: PRINCIPAL.parse().unwrap(),
            pen_name: "Nhật Ánh".into(),
            handle: "ngay-nang".into(),
            handle_setup_complete: true,
            remaining_handle_changes: 1,
            profile_version: version,
            bio: Some("Một dòng riêng".into()),
            policies: fixture_policies(),
        }
    }

    #[test]
    fn profile_codecs_share_one_value() {
        assert_pair(
            "author.profile.own.json",
            "profile.own.pb",
            &own_profile(3, AvatarPicker::default(), true),
        );

        let save: SaveProfile = request(
            "profile.save.request.pb",
            profile_pb::SaveProfileRequest {
                principal_id: Some(PRINCIPAL.into()),
                expected_version: Some(2),
                pen_name: Some("Nhật Ánh".into()),
                bio_change: Some(profile_pb::save_profile_request::BioChange::BioText(
                    "Một dòng riêng".into(),
                )),
                following_visibility: None,
                policies: Some(profile_pb::ProfilePolicies::from(&fixture_policies())),
            },
        );
        let json: SaveProfile = serde_json::from_value(json_fixture("profile.save.request.json"))
            .expect("JSON request fixture");
        assert_eq!(
            (
                save.principal_id,
                save.expected_version,
                &save.pen_name,
                &save.bio,
                save.following_visibility,
                save.policies
            ),
            (
                json.principal_id,
                json.expected_version,
                &json.pen_name,
                &json.bio,
                json.following_visibility,
                json.policies
            )
        );

        let avatar: SaveAvatar = request(
            "profile.avatar.request.pb",
            profile_pb::SaveAvatarRequest {
                principal_id: Some(PRINCIPAL.into()),
                expected_version: Some(3),
                command_id: Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into()),
                avatar_change: Some(profile_pb::save_avatar_request::AvatarChange::AvatarId(
                    "literary-fountain-nib".into(),
                )),
            },
        );
        let json: SaveAvatar = serde_json::from_value(json_fixture("profile.avatar.request.json"))
            .expect("JSON request fixture");
        assert_eq!(
            (
                avatar.principal_id,
                avatar.expected_version,
                avatar.command_id,
                &avatar.avatar_id
            ),
            (
                json.principal_id,
                json.expected_version,
                json.command_id,
                &json.avatar_id
            )
        );

        let choices = avatar_choices();
        let current = choices
            .iter()
            .find(|choice| Some(choice.image.id.as_str()) == avatar.avatar_id.as_deref())
            .cloned()
            .unwrap();
        assert_pair(
            "profile.avatar.catalogue.json",
            "profile.avatar.catalogue.pb",
            &AvatarCatalogue(choices),
        );
        assert_pair(
            "profile.avatar.receipt.json",
            "profile.avatar.receipt.pb",
            &AvatarReceipt {
                command_id: avatar.command_id,
                accepted_version: 4,
                profile: own_profile(
                    4,
                    AvatarPicker {
                        current: Some(current),
                        has_selection: true,
                        legacy_notice: false,
                    },
                    false,
                ),
            },
        );
    }

    #[test]
    fn explicit_clear_and_missing_fields_are_distinct_in_profile_commands() {
        use profile_pb::save_avatar_request::AvatarChange;
        use profile_pb::save_profile_request::BioChange;
        let base = profile_pb::SaveProfileRequest {
            principal_id: Some(PRINCIPAL.into()),
            expected_version: Some(2),
            pen_name: Some("Nhật Ánh".into()),
            bio_change: Some(BioChange::BioClear(true)),
            following_visibility: None,
            policies: Some(profile_pb::ProfilePolicies::from(&fixture_policies())),
        };
        let cleared = SaveProfile::from_proto(base.clone()).unwrap();
        assert_eq!(cleared.bio, None);
        for (bad, field) in [
            (
                profile_pb::SaveProfileRequest {
                    bio_change: None,
                    ..base.clone()
                },
                "bio",
            ),
            (
                profile_pb::SaveProfileRequest {
                    bio_change: Some(BioChange::BioClear(false)),
                    ..base.clone()
                },
                "bio",
            ),
            (
                profile_pb::SaveProfileRequest {
                    expected_version: None,
                    ..base.clone()
                },
                "expected_version",
            ),
            (
                profile_pb::SaveProfileRequest {
                    policies: Some(profile_pb::ProfilePolicies {
                        bio: 0,
                        ..profile_pb::ProfilePolicies::from(&fixture_policies())
                    }),
                    ..base.clone()
                },
                "policies",
            ),
            (
                profile_pb::SaveProfileRequest {
                    following_visibility: Some(9),
                    ..base.clone()
                },
                "following_visibility",
            ),
        ] {
            match SaveProfile::from_proto(bad) {
                Err(ApiError::Validation { field: got, .. }) => assert_eq!(got, field),
                other => panic!("{field}: {other:?}"),
            }
        }
        // Absent following policies keep the JSON default: owner only.
        let defaulted = SaveProfile::from_proto(profile_pb::SaveProfileRequest {
            policies: Some(profile_pb::ProfilePolicies {
                following_list: None,
                following_count: None,
                ..profile_pb::ProfilePolicies::from(&ProfilePolicies {
                    following_list: Visibility::Everyone,
                    ..fixture_policies()
                })
            }),
            ..base
        })
        .unwrap();
        assert_eq!(defaulted.policies.following_list, Visibility::Owner);
        assert_eq!(v(Visibility::Owner), common_pb::Visibility::Self_ as i32);

        let avatar = profile_pb::SaveAvatarRequest {
            principal_id: Some(PRINCIPAL.into()),
            expected_version: Some(3),
            command_id: Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into()),
            avatar_change: Some(AvatarChange::AvatarClear(true)),
        };
        assert_eq!(
            SaveAvatar::from_proto(avatar.clone()).unwrap().avatar_id,
            None
        );
        assert!(
            SaveAvatar::from_proto(profile_pb::SaveAvatarRequest {
                avatar_change: None,
                ..avatar.clone()
            })
            .is_err()
        );
        assert!(
            SaveAvatar::from_proto(profile_pb::SaveAvatarRequest {
                command_id: Some("not-a-uuid".into()),
                ..avatar
            })
            .is_err()
        );
    }

    #[test]
    fn author_resolution_codecs_share_one_value() {
        use crate::application::catalog::PublicTag;
        use crate::application::handle::Resolution;
        use crate::application::profile::ProfileWork;
        use time::macros::datetime;

        assert_pair(
            "author.profile.current.json",
            "profile.author.current.pb",
            &Resolution::Current {
                is_moderator: false,
                author: AuthorRef::new("Nhật Ánh".into(), "ngay-nang".into()),
                bio: None,
                publications: ProfileWorks::Page {
                    works: vec![],
                    next_cursor: None,
                },
                has_public_works: false,
                relationships: Box::new(PublicRelationships {
                    followers_count: Some(0),
                    following_count: None,
                    followers_href: Some("/@ngay-nang/nguoi-theo-doi".into()),
                    following_href: None,
                }),
            },
        );
        let tag = |id: &str, facet: &'static str, label: &str, slug: &str| PublicTag {
            tag_id: id.into(),
            facet,
            label: label.into(),
            slug: slug.into(),
        };
        assert_pair(
            "author.profile.works.json",
            "profile.author.works.pb",
            &Resolution::Current {
                is_moderator: true,
                author: AuthorRef::new("Lê Thu".into(), "le-thu".into()),
                bio: None,
                publications: ProfileWorks::Page {
                    works: vec![
                        ProfileWork {
                            work_id: "33333333-3333-4333-8333-000000000001".parse().unwrap(),
                            title: "Mưa tháng Bảy".into(),
                            excerpt: Some(
                                "Trời ngả chiều qua mái ngói cũ.\nGió về chậm qua hiên.".into(),
                            ),
                            first_published_at: Some(datetime!(2026-10-29 08:00 UTC)),
                            tags: vec![
                                tag(
                                    "a0000000-0000-4000-8000-000000000001",
                                    "form",
                                    "Tản văn",
                                    "tản-văn",
                                ),
                                tag(
                                    "a0000000-0000-4000-8000-000000000011",
                                    "theme",
                                    "Ký ức",
                                    "ký-ức",
                                ),
                            ],
                        },
                        ProfileWork {
                            work_id: "33333333-3333-4333-8333-000000000002".parse().unwrap(),
                            title: "Những lá thư không gửi".into(),
                            excerpt: None,
                            first_published_at: None,
                            tags: vec![],
                        },
                    ],
                    next_cursor: None,
                },
                has_public_works: true,
                relationships: Box::default(),
            },
        );
        assert_pb(
            "profile.author.alias.pb",
            &Resolution::Alias {
                href: "/@ngay-nang".into(),
            },
        );
    }

    #[test]
    fn handle_codecs_share_one_value() {
        let command_id: Uuid = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".parse().unwrap();
        assert_pb(
            "handle.own.pb",
            &OwnHandle {
                principal_id: PRINCIPAL.parse().unwrap(),
                pen_name: "Nhật Ánh".into(),
                handle: "ngay-nang".into(),
                setup_complete: true,
                remaining_changes: 1,
                version: 3,
                aliases: vec!["nhat-anh".into()],
                has_public_works: true,
            },
        );
        let command: HandleCommand = request(
            "handle.command.request.pb",
            profile_pb::HandleCommand {
                principal_id: Some(PRINCIPAL.into()),
                command_id: Some(command_id.to_string()),
                expected_version: Some(3),
                intent: profile_pb::HandleIntent::Rename as i32,
                handle: Some("ngay-nang-moi".into()),
            },
        );
        let json: HandleCommand = serde_json::from_value(serde_json::json!({
            "principal_id": PRINCIPAL,
            "command_id": command_id,
            "expected_version": 3,
            "intent": "rename",
            "handle": "ngay-nang-moi",
        }))
        .unwrap();
        assert_eq!(
            (
                command.principal_id,
                command.command_id,
                command.expected_version,
                command.intent,
                &command.handle
            ),
            (
                json.principal_id,
                json.command_id,
                json.expected_version,
                json.intent,
                &json.handle
            )
        );
        assert_eq!(command.intent, Intent::Rename);
        for intent in [0, 7] {
            assert!(
                HandleCommand::from_proto(profile_pb::HandleCommand {
                    principal_id: Some(PRINCIPAL.into()),
                    command_id: Some(command_id.to_string()),
                    expected_version: Some(3),
                    intent,
                    handle: Some("ngay-nang-moi".into()),
                })
                .is_err(),
                "intent {intent} must fail closed"
            );
        }
        assert_pb(
            "handle.receipt.pb",
            &HandleReceipt {
                command_id,
                accepted_version: 4,
                handle: "ngay-nang-moi".into(),
                remaining_changes: 0,
            },
        );
    }

    fn an() -> AuthorRef {
        AuthorRef::new("An".into(), "an-may-27".into())
    }

    fn binh() -> AuthorRef {
        AuthorRef::new("Bình".into(), "binh-yen".into())
    }

    #[test]
    fn follow_reads_codecs_share_one_value() {
        assert_pb(
            "follow.public_following.page.pb",
            &PublicRelationshipList::Page {
                author: an(),
                direction: FollowDirection::Following,
                count: Some(1),
                people: vec![binh()],
                next_cursor: None,
            },
        );
        assert_pair(
            "author.relationship.me.json",
            "follow.viewer_relationship.other.pb",
            &ViewerRelationship::Other {
                target_handle: "an-may-27".into(),
                can_follow: true,
                following: true,
                mutual: false,
                pair_version: 1,
                accepted_order: 1,
            },
        );
        assert_pb(
            "follow.viewer_relationship.self.pb",
            &ViewerRelationship::SelfProfile {
                target_handle: "an-may-27".into(),
                can_follow: false,
                own_relationships: crate::application::follow::OwnRelationshipsSummary {
                    followers_count: 2,
                    following_count: 1,
                    following_visibility: Visibility::Owner,
                    followers_href: "/@an-may-27/nguoi-theo-doi".into(),
                    following_href: "/@an-may-27/dang-theo-doi".into(),
                },
            },
        );
        assert_pair(
            "author.follow.receipt.json",
            "follow.receipt.pb",
            &FollowReceiptView {
                command_id: "0192f3a1-0000-7000-8000-000000000294".parse().unwrap(),
                target_handle: "an-may-27".into(),
                expected_order: 0,
                desired_following: true,
                committed: FollowToken {
                    following: true,
                    pair_version: 1,
                    accepted_order: 1,
                },
                observed: FollowObserved {
                    target_handle: "an-may-27".into(),
                    following: false,
                    mutual: false,
                    pair_version: 2,
                    accepted_order: 2,
                },
            },
        );
        assert_pair(
            "author.follow.membership.json",
            "follow.membership.pb",
            &MembershipBatch {
                items: vec![MembershipItem {
                    handle: "an-may-27".into(),
                    following: true,
                    mutual: false,
                    pair_version: 1,
                    accepted_order: 1,
                }],
            },
        );
        assert_pair(
            "author.relationship.list.own.json",
            "follow.own_relationships.page.pb",
            &OwnRelationshipList::Page {
                author: an(),
                direction: FollowDirection::Following,
                count: 1,
                people: vec![OwnRelationshipPerson {
                    author: binh(),
                    mutual: true,
                }],
                next_cursor: None,
            },
        );
        // Same direction mapping as the pilot's public lists.
        assert_eq!(
            follow_pb::FollowDirection::from(FollowDirection::Following) as i32,
            follow_pb::FollowDirection::Following as i32
        );
    }

    #[test]
    fn shared_refusals_match_both_codecs() {
        use crate::domain::ids::RevisionId;
        for (name, error) in [
            ("error.unauthenticated.pb", ApiError::Unauthenticated),
            (
                "error.rate_limited.pb",
                ApiError::RateLimited {
                    retry_after_seconds: Some(60),
                },
            ),
            ("error.code_rejected.pb", ApiError::CodeRejected),
            ("error.challenge_closed.pb", ApiError::ChallengeClosed),
            ("error.invalid_credentials.pb", ApiError::InvalidCredentials),
            ("error.account_disabled.pb", ApiError::AccountDisabled),
            ("error.already_signed_in.pb", ApiError::AlreadySignedIn),
            ("error.username_taken.pb", ApiError::UsernameTaken),
            (
                "error.dependency_unavailable.pb",
                ApiError::DependencyUnavailable,
            ),
            ("error.principal_suspended.pb", ApiError::PrincipalSuspended),
            (
                "error.authority_not_configured.pb",
                ApiError::AuthorityNotConfigured,
            ),
            (
                "error.recovery_context_changed.pb",
                ApiError::RecoveryContextChanged,
            ),
            (
                "error.version_conflict.pb",
                ApiError::VersionConflict { current_version: 5 },
            ),
            ("error.key_reused.pb", ApiError::KeyReused),
            (
                "error.handle_taken.pb",
                ApiError::HandleRefused("handle_taken"),
            ),
            (
                "error.revision_changed.pb",
                ApiError::RevisionChanged {
                    published: RevisionId::parse("0192f3a1-0000-7000-8000-000000000045").unwrap(),
                },
            ),
        ] {
            assert_error(name, error);
        }
    }
}
