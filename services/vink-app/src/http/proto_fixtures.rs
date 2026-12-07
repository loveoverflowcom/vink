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

/// Epic #884 PR 04: the desk, tag, publication and collection requests and the responses without
/// a typed fixture test of their own. Responses with one pin both codecs there
/// (`contract::tests`, `author_works`, `saved_works`, `appeals`).
mod desk {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::domain::document::DocumentData;
    use crate::http::contract::collections as wire;
    use crate::http::contract::{
        AppealDto, AuthorProjection, CaptureSnapshotRequest, PublicTag, Publication,
        ReaderResponse, RequestPublicRequest, SaveDraftRequest, SaveDraftTagsRequest,
        SetPrivateRequest,
    };
    use crate::http::proto::{
        OwnAppeals, ReadingContextAnswer, collections_pb, publication_pb, tags_pb, writing_pb,
    };

    const WORK: &str = "33333333-3333-4333-8333-333333333333";
    const COLLECTION: &str = "11111111-1111-4111-8111-111111111111";

    fn id(raw: &str) -> Uuid {
        Uuid::parse_str(raw).unwrap()
    }

    /// The request fixture decodes into the value its JSON twin yields.
    fn request_twin<T>(pb_name: &str, message: T::Proto)
    where
        T: FromProto + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let from_pb: T = request(pb_name, message);
        let json: T = serde_json::from_value(json_fixture(&pb_name.replace(".pb", ".json")))
            .unwrap_or_else(|e| panic!("{pb_name}: {e}"));
        assert_eq!(from_pb, json, "{pb_name}");
    }

    #[test]
    fn draft_and_tag_requests_decode_like_their_json_twins() {
        let json: SaveDraftRequest =
            serde_json::from_value(json_fixture("draft.save.request.json"))
                .expect("JSON request fixture");
        request_twin::<SaveDraftRequest>(
            "draft.save.request.pb",
            writing_pb::SaveDraftRequest {
                expected_version: Some(json.expected_version),
                title: json.title.clone(),
                document: Some(writing_pb::Document::from(&json.document)),
            },
        );
        // Vietnamese marks, combining sequences, blank lines and stanza indentation survive as
        // the exact source bytes, in NFC and NFD alike (AC-02).
        let source = "Phố cũ mưa giăng,\n\n\n    Mưa\u{0300} rơi \u{1EF9} — e\u{0301}m.\n";
        let poem: SaveDraftRequest = request(
            "draft.save.unicode.request.pb",
            writing_pb::SaveDraftRequest {
                expected_version: Some(7),
                title: Some("Khổ thơ — Mưa".into()),
                document: Some(writing_pb::Document {
                    format: "default".into(),
                    source: source.into(),
                }),
            },
        );
        assert_eq!(
            poem.document,
            DocumentData {
                format: "default".into(),
                source: source.into(),
            }
        );

        let json: SaveDraftTagsRequest =
            serde_json::from_value(json_fixture("draft.tags.put.request.json")).unwrap();
        request_twin::<SaveDraftTagsRequest>(
            "draft.tags.put.request.pb",
            tags_pb::SaveDraftTagsRequest {
                expected_version: Some(json.expected_version),
                form_choice: json
                    .form
                    .clone()
                    .map(tags_pb::save_draft_tags_request::FormChoice::FormId),
                themes: json.themes.clone(),
            },
        );

        // `POST /drafts`: an empty body is `default`; `markdown` is explicit.
        let created = writing_pb::CreateDraftRequest {
            format: Some("markdown".into()),
        };
        assert_bytes("draft.create.request.pb", &created.encode_to_vec());
        assert_eq!(
            writing_pb::CreateDraftRequest::decode(&[][..]).unwrap(),
            writing_pb::CreateDraftRequest { format: None }
        );
    }

    #[test]
    fn omitted_fields_are_refusals_and_clears_are_explicit() {
        use tags_pb::save_draft_tags_request::FormChoice;
        let tags = tags_pb::SaveDraftTagsRequest {
            expected_version: Some(4),
            form_choice: Some(FormChoice::FormClear(true)),
            themes: vec![],
        };
        let cleared = SaveDraftTagsRequest::from_proto(tags.clone()).unwrap();
        assert_eq!((cleared.form, cleared.themes.len()), (None, 0));
        for (bad, field) in [
            (
                tags_pb::SaveDraftTagsRequest {
                    form_choice: None,
                    ..tags.clone()
                },
                "form",
            ),
            (
                tags_pb::SaveDraftTagsRequest {
                    form_choice: Some(FormChoice::FormClear(false)),
                    ..tags.clone()
                },
                "form",
            ),
            (
                tags_pb::SaveDraftTagsRequest {
                    expected_version: None,
                    ..tags.clone()
                },
                "expected_version",
            ),
        ] {
            assert!(
                matches!(SaveDraftTagsRequest::from_proto(bad), Err(ApiError::Validation { field: f, .. }) if f == field),
                "{field}"
            );
        }
        let draft = writing_pb::SaveDraftRequest {
            expected_version: Some(3),
            title: None,
            document: Some(writing_pb::Document {
                format: "markdown".into(),
                source: "# Mưa".into(),
            }),
        };
        // A markdown save omits the title; the version and document are never implied.
        assert_eq!(
            SaveDraftRequest::from_proto(draft.clone()).unwrap().title,
            None
        );
        for (bad, field) in [
            (
                writing_pb::SaveDraftRequest {
                    expected_version: None,
                    ..draft.clone()
                },
                "expected_version",
            ),
            (
                writing_pb::SaveDraftRequest {
                    document: None,
                    ..draft.clone()
                },
                "document",
            ),
        ] {
            assert!(
                matches!(SaveDraftRequest::from_proto(bad), Err(ApiError::Validation { field: f, .. }) if f == field),
                "{field}"
            );
        }
        let capture = publication_pb::CaptureSnapshotRequest {
            command_key: Some("k".into()),
            expected_draft_version: Some(0),
            expected_metadata_version: None,
        };
        assert!(matches!(
            CaptureSnapshotRequest::from_proto(capture),
            Err(ApiError::Validation {
                field: "expected_metadata_version",
                ..
            })
        ));
        for command in [
            collections_pb::CommandRequest { command: None },
            collections_pb::CommandRequest {
                command: Some(collections_pb::command_request::Command::Add(
                    collections_pb::WorkCommand {
                        work_id: Some("not-a-uuid".into()),
                    },
                )),
            },
        ] {
            assert!(matches!(
                wire::CommandRequest::from_proto(command),
                Err(ApiError::Validation { .. })
            ));
        }
    }

    #[test]
    fn publication_commands_decode_like_their_json_twins() {
        let json: CaptureSnapshotRequest =
            serde_json::from_value(json_fixture("snapshot.capture.request.json")).unwrap();
        request_twin::<CaptureSnapshotRequest>(
            "snapshot.capture.request.pb",
            publication_pb::CaptureSnapshotRequest {
                command_key: Some(json.command_key.clone()),
                expected_draft_version: Some(json.expected_draft_version),
                expected_metadata_version: Some(json.expected_metadata_version),
            },
        );
        let json: RequestPublicRequest =
            serde_json::from_value(json_fixture("publication.request_public.request.json"))
                .unwrap();
        request_twin::<RequestPublicRequest>(
            "publication.request_public.request.pb",
            publication_pb::RequestPublicRequest {
                command_key: Some(json.command_key.clone()),
                revision_id: Some(json.revision_id.clone()),
                expected_generation: Some(json.expected_generation),
            },
        );
        for name in [
            "publication.set_private.request.pb",
            "publication.delete.request.pb",
        ] {
            let json: SetPrivateRequest =
                serde_json::from_value(json_fixture(&name.replace(".pb", ".json"))).unwrap();
            request_twin::<SetPrivateRequest>(
                name,
                publication_pb::AudienceCommandRequest {
                    command_key: Some(json.command_key.clone()),
                    expected_generation: Some(json.expected_generation),
                },
            );
        }
        assert_bytes(
            "appeal.file.request.pb",
            &publication_pb::FileAppealRequest {
                expected_decision_version: Some(2),
                author_reason: Some("Xin xem lại đoạn đã gửi.".into()),
            }
            .encode_to_vec(),
        );
    }

    fn appeal() -> AppealDto {
        AppealDto {
            id: "0192f400-0000-7000-8000-000000000099".into(),
            work_id: "0192f400-0000-7000-8000-000000000010".into(),
            revision_id: "0192f400-0000-7000-8000-000000000011".into(),
            decision_version: 2,
            state: "open".into(),
            notice: "not_sent",
            resolution_reason: None,
            author_reason: None,
            resulting_decision_version: None,
            created_at: datetime!(2026-11-12 00:00 UTC),
        }
    }

    #[test]
    fn reader_controls_and_appeals_have_protobuf_fixtures() {
        let tag = |n: u8, facet: &'static str, label: &str, slug: &str| PublicTag {
            tag_id: format!("a0000000-0000-4000-8000-0000000000{n:02}"),
            facet,
            label: label.into(),
            slug: slug.into(),
        };
        assert_pb(
            "reader.published.pb",
            &ReaderResponse::Published(Publication {
                work_id: WORK.into(),
                revision_id: "44444444-4444-4444-8444-444444444444".into(),
                title: "Mưa trên phố cũ".into(),
                author_display_name: "Nhật Ánh".into(),
                author: AuthorProjection::Linked(crate::application::handle::AuthorRef::new(
                    "Nhật Ánh".into(),
                    "ngay-nang".into(),
                )),
                published_at: datetime!(2026-10-30 08:00 UTC),
                document: DocumentData {
                    format: "default".into(),
                    source: "Phố cũ mưa giăng sợi mỏng,\n\n    mái ngói rêu xanh.\n".into(),
                },
                tags: vec![tag(1, "form", "Thơ", "thơ")],
                child_tags: vec![],
            }),
        );
        assert_pb(
            "reader.review_withdrawn.pb",
            &ReaderResponse::ReviewWithdrawn {
                work_id: WORK.into(),
                author_name: "Nhật Ánh".into(),
            },
        );
        assert_pb(
            "reader.author_deleted.pb",
            &ReaderResponse::AuthorDeleted {
                work_id: WORK.into(),
            },
        );
        let json = json_fixture("appeal.open.json");
        assert_eq!(serde_json::to_value(appeal()).unwrap(), json);
        assert_pb("appeal.own.pb", &OwnAppeals(vec![appeal()]));
    }

    fn summary(name: &str) -> wire::Summary {
        wire::Summary {
            collection_id: id(COLLECTION),
            name: name.into(),
            description: None,
        }
    }

    #[test]
    fn collection_messages_have_protobuf_fixtures() {
        let json: wire::MetadataInput = serde_json::from_value(serde_json::json!({
            "name": "Vệt mưa",
            "description": "Những bài viết về mưa."
        }))
        .unwrap();
        let from_pb: wire::MetadataInput = request(
            "collections.create.request.pb",
            collections_pb::Metadata {
                name: Some(json.name.clone()),
                description: json.description.clone(),
            },
        );
        assert_eq!(
            (from_pb.name, from_pb.description),
            (json.name, json.description)
        );
        let reorder: wire::CommandRequest = request(
            "collections.command.reorder.pb",
            collections_pb::CommandRequest {
                command: Some(collections_pb::command_request::Command::Reorder(
                    collections_pb::ReorderCommand {
                        expected_order_version: Some(3),
                        work_ids: vec![WORK.into(), "44444444-4444-4444-8444-444444444444".into()],
                    },
                )),
            },
        );
        assert!(matches!(
            reorder,
            wire::CommandRequest::Reorder {
                expected_order_version: 3,
                ref work_ids,
            } if work_ids.len() == 2
        ));
        assert_pb(
            "collections.receipt.pb",
            &wire::CommandReceipt {
                collection_id: id(COLLECTION),
                applied: true,
            },
        );
        assert_pb(
            "collections.owner-list.pb",
            &wire::Page {
                items: vec![summary("Vệt mưa")],
                next_cursor: Some("c1".into()),
            },
        );
        assert_pb(
            "collections.owner-detail.pb",
            &wire::OwnerCollection {
                summary: summary("Vệt mưa"),
                requested_audience: wire::RequestedAudience::Public,
                review: wire::ReviewState::Pending,
                metadata_version: 2,
                order_version: 3,
                members: vec![
                    wire::OwnerMember {
                        work_id: id(WORK),
                        available: true,
                        title: Some("Mưa cuối ngày".into()),
                    },
                    wire::OwnerMember {
                        work_id: id("44444444-4444-4444-8444-444444444444"),
                        available: false,
                        title: None,
                    },
                ],
            },
        );
        let page: wire::PublicCollection =
            serde_json::from_value(json_fixture("collections.public-page.json")).unwrap();
        assert_pair(
            "collections.public-page.json",
            "collections.public-page.pb",
            &page,
        );
        assert_pb(
            "collections.listing-page.pb",
            &wire::Page {
                items: vec![wire::PublicListing {
                    summary: summary("Vệt mưa"),
                    readable_count: 1,
                }],
                next_cursor: None,
            },
        );
        assert_pb(
            "collections.context.pb",
            &ReadingContextAnswer(Some(wire::ReadingContext {
                summary: summary("Vệt mưa"),
                position: 2,
                readable_count: 3,
                previous_work_id: Some(id(WORK)),
                next_work_id: None,
            })),
        );
        // JSON `null` is the empty message: no `context`, and no bytes on the wire.
        assert!(
            ReadingContextAnswer(None)
                .to_proto()
                .encode_to_vec()
                .is_empty()
        );
    }
}
