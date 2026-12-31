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

pub(crate) fn avatar() -> crate::application::profile::AvatarRef {
    crate::application::profile::AvatarRef {
        id: "mau".into(),
        url_128: "/_h/0123456789abcdef/avatars/mau-128.webp".into(),
        url_256: "/_h/0123456789abcdef/avatars/mau-256.webp".into(),
    }
}

/// Someone a Staff fixture names, active and with an address.
pub(crate) fn person(
    id: &str,
    name: &str,
    handle: &str,
    avatar: Option<crate::application::profile::AvatarRef>,
) -> crate::application::moderation::StaffPerson {
    crate::application::moderation::StaffPerson::new(
        uuid::Uuid::parse_str(id).unwrap(),
        name.into(),
        Some(handle.into()),
        avatar,
        "active".into(),
    )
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
                confirmed_public_field: None,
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
            confirmed_public_field: None,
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
                            stats: None,
                        },
                        ProfileWork {
                            work_id: "33333333-3333-4333-8333-000000000002".parse().unwrap(),
                            title: "Những lá thư không gửi".into(),
                            excerpt: None,
                            first_published_at: None,
                            tags: vec![],
                            stats: None,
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
                title: None,
                document: Some(writing_pb::Document {
                    format: "markdown".into(),
                    source: source.into(),
                }),
            },
        );
        assert_eq!(
            poem.document,
            DocumentData {
                format: "markdown".into(),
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

        request_twin::<crate::http::contract::CreateDraftRequest>(
            "draft.create.request.pb",
            writing_pb::CreateDraftRequest {
                expected_author: None,
                work_id: WORK.into(),
                document: Some(writing_pb::Document {
                    format: "markdown".into(),
                    source: "# Mưa trên phố cũ".into(),
                }),
            },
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
        for name in [
            "publication.request_public.request.pb",
            "publication.request_public.bot.request.pb",
        ] {
            let json: RequestPublicRequest =
                serde_json::from_value(json_fixture(&name.replace(".pb", ".json"))).unwrap();
            request_twin::<RequestPublicRequest>(
                name,
                publication_pb::RequestPublicRequest {
                    review_level: json.review_level.clone(),
                    command_key: Some(json.command_key.clone()),
                    revision_id: Some(json.revision_id.clone()),
                    expected_generation: Some(json.expected_generation),
                },
            );
        }
        for name in [
            "publication.set_private.request.pb",
            "publication.delete.request.pb",
        ] {
            let json: SetPrivateRequest =
                serde_json::from_value(json_fixture(&name.replace(".pb", ".json"))).unwrap();
            request_twin::<SetPrivateRequest>(
                name,
                publication_pb::AudienceCommandRequest {
                    draft_version: None,
                    draft_generation: None,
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
    fn reader_images_match_both_codecs() {
        let link = crate::domain::work_image::LinkedImage {
            asset: crate::domain::ids::AssetId::from_uuid(id(
                "019b8000-0000-7000-8000-000000000001",
            )),
            width: 1240,
            height: 1754,
            bytes: 100452,
        };
        let mut work = Publication {
            images: vec![],
            work_id: WORK.into(),
            revision_id: "44444444-4444-4444-8444-444444444444".into(),
            title: "Mưa".into(),
            author_display_name: "Nhật Ánh".into(),
            author: AuthorProjection::Unavailable {
                label: "Nhật Ánh".into(),
                account_kind: None,
            },
            published_at: datetime!(2026-10-30 08:00 UTC),
            document: DocumentData {
                format: "markdown".into(),
                source: format!(
                    "# Mưa\n\n![Phố cũ](vink-media:{})\n\nMưa giăng.",
                    link.asset
                ),
            },
            tags: vec![],
            child_tags: vec![],
        };
        let size = |work: &Publication| {
            let value = ReaderResponse::Published(work.clone());
            (
                serde_json::to_vec(&value).unwrap().len(),
                value.to_proto().encoded_len(),
            )
        };
        let before = size(&work);
        work.images.push((&link).into());
        let after = size(&work);
        println!("reader JSON/Protobuf bytes, same source: {before:?} -> {after:?}");
        assert_pair(
            "reader.images.json",
            "reader.images.pb",
            &ReaderResponse::Published(work),
        );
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
            images: Vec::new(),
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
                    format: "markdown".into(),
                    source: "# Mưa trên phố cũ\n\nPhố cũ mưa giăng sợi mỏng,\nmái ngói rêu xanh.\n\nThơ.\n".into(),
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
                account_kind: None,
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
        let set_audience: wire::CommandRequest = request(
            "collections.command.set_audience.pb",
            collections_pb::CommandRequest {
                command: Some(collections_pb::command_request::Command::SetAudience(
                    collections_pb::SetAudienceCommand {
                        expected_metadata_version: Some(2),
                        audience: Some("public".into()),
                    },
                )),
            },
        );
        assert!(matches!(
            set_audience,
            wire::CommandRequest::SetAudience {
                expected_metadata_version: 2,
                audience: wire::CollectionAudience::Public,
            }
        ));
        let edit: wire::CommandRequest = request(
            "collections.command.edit.pb",
            collections_pb::CommandRequest {
                command: Some(collections_pb::command_request::Command::Edit(
                    collections_pb::EditCommand {
                        expected_metadata_version: Some(2),
                        name: Some("Vệt mưa".into()),
                        description: Some("Những bài viết về mưa.".into()),
                        expected_audience: Some("public".into()),
                    },
                )),
            },
        );
        assert!(matches!(
            edit,
            wire::CommandRequest::Edit {
                expected_metadata_version: 2,
                expected_audience: Some(wire::CollectionAudience::Public),
                ..
            }
        ));
        // Retired oneof tags 6 (`request_public`) and 7 (`make_private`) decode as empty `command`
        // and are refused with `validation_failed` on `command`.
        for raw_field in [
            // field 6, length-delimited empty message (RequestPublicCommand {})
            [0x32, 0x00].as_slice(),
            // field 7, length-delimited empty message (BareCommand {})
            [0x3a, 0x00].as_slice(),
        ] {
            let err = crate::http::wire::decode_proto::<wire::CommandRequest>(raw_field)
                .expect_err("retired collection command tag must be refused");
            assert!(matches!(
                err,
                crate::http::ApiError::Validation {
                    field: "command",
                    ..
                }
            ));
        }
        // `EditCommand` without `expected_audience` is refused so stale tabs cannot publish edits.
        let legacy_edit = collections_pb::CommandRequest {
            command: Some(collections_pb::command_request::Command::Edit(
                collections_pb::EditCommand {
                    expected_metadata_version: Some(1),
                    name: Some("Tên".into()),
                    description: None,
                    expected_audience: None,
                },
            )),
        }
        .encode_to_vec();
        let err = crate::http::wire::decode_proto::<wire::CommandRequest>(&legacy_edit)
            .expect_err("edit without expected_audience must be refused");
        assert!(matches!(
            err,
            crate::http::ApiError::Validation {
                field: "expected_audience",
                ..
            }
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
                items: vec![wire::OwnerListing {
                    summary: summary("Vệt mưa"),
                    member_count: 2,
                }],
                next_cursor: Some("c1".into()),
            },
        );
        assert_pb(
            "collections.owner-detail.pb",
            &wire::OwnerCollection {
                summary: summary("Vệt mưa"),
                audience: wire::CollectionAudience::Public,
                metadata_version: 2,
                order_version: 3,
                members: vec![
                    wire::OwnerMember {
                        work_id: id(WORK),
                        available: true,
                        title: Some("Mưa cuối ngày".into()),
                        status: Some(wire::MemberStatus::Pending),
                    },
                    wire::OwnerMember {
                        work_id: id("44444444-4444-4444-8444-444444444444"),
                        available: false,
                        title: None,
                        status: None,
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

mod community {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::application::author_discovery::AuthorPage;
    use crate::application::handle::AuthorRef;
    use crate::application::reputation::{BoardPage, BoardValue, CurrentScore, Entry, RatingRank};
    use crate::domain::discussion::body::CommentFormat;
    use crate::domain::document::DocumentData;
    use crate::domain::endorsement::EndorsementState;
    use crate::http::contract::{
        AddNoteReq, AuthorProjection, CaseDetailDto, CaseExpectedVersionReq, CaseOpenedDto,
        CaseStatusDto, CaseSummaryDto, CommentAuthor, CommentEndorsementRequest,
        CommentEndorsementSummary, CommentOwnEndorsement, CommentView1, CommentsSettings,
        CommentsSettingsRequest, ConcludeOutcomeDto, ConcludeReq, DiscussionPage,
        EndorsementStateView, EndorsementSummaryList, EndorsementSummaryView,
        EndorsementWriteResponse, ModerationActionDto, ModerationDecisionRequest,
        ModerationDecisionResponse, ModerationQueueResponse, NoteRecordDto, OwnCommentList,
        OwnCommentView, OwnEndorsementList, OwnEndorsementState, OwnPlacementView, PublicComment,
        PublicDiscussionPage, PublicReplyList, PublicRootThread, PublicRootView, PublicTag,
        QueueEntry, RemovedCommentResponse, ReplyList, ReplyTo, RootThread, RootView,
        SubmitCommentRequest, SubmittedCommentResponse, TagFilterView, TagRef, TagView, WorkCard,
        WorkEndorsementRequest, WorkEndorsementSummary, WorkFilters, WorkList,
    };
    use crate::http::feed::FeedResponse;
    use crate::http::moderation::{
        CommentPostReviewDto, PostCommentRequest, UnpublishRequest, UnpublishedWork,
        WorkPostReviewDto,
    };
    use crate::http::moderation_queue::QueuePage;
    use crate::http::proto::{
        WorkModerationQueue, discovery_pb, discussion_pb, endorsement_pb, moderation_pb, reports_pb,
    };
    use crate::http::reports::{
        DetailDto, Kind as ReportKind, Outcome as ReportOutcome, QueueDto, ReportReceipt,
        ResolutionDto, ResolveRequest, SubmitRequest, SummaryDto,
    };
    use crate::http::reputation::Withheld as ReputationWithheld;
    use crate::http::work_views::RecordWorkViewRequest;

    const WORK: &str = "33333333-3333-4333-8333-333333333333";
    const REVISION: &str = "44444444-4444-4444-8444-444444444444";
    const VIEWER: &str = "11111111-1111-4111-8111-111111111111";

    fn unavailable(label: &str) -> AuthorProjection {
        AuthorProjection::Unavailable {
            label: label.into(),
            account_kind: None,
        }
    }

    fn comment_author(label: &str, is_moderator: bool) -> CommentAuthor {
        CommentAuthor {
            attribution: unavailable(label),
            is_moderator: Some(is_moderator),
        }
    }

    fn pub_tag(n: u8, facet: &'static str, label: &str, slug: &str) -> PublicTag {
        PublicTag {
            tag_id: format!("a0000000-0000-4000-8000-0000000000{n:02}"),
            facet,
            label: label.into(),
            slug: slug.into(),
        }
    }

    fn sample_work_card(is_moderator: bool) -> WorkCard {
        let author = if is_moderator {
            let mut a = AuthorRef::new(
                "Tác giả mẫu (dữ liệu phát triển)".into(),
                "tac-gia-mau".into(),
            );
            a.is_moderator = Some(true);
            AuthorProjection::Linked(a)
        } else {
            unavailable("Tác giả mẫu (dữ liệu phát triển)")
        };
        WorkCard {
            work_id: WORK.into(),
            title: "[Mẫu] Mưa trên phố cũ".into(),
            excerpt: Some("Mưa rơi nhẹ qua phố cũ.".into()),
            author_display_name: "Tác giả mẫu (dữ liệu phát triển)".into(),
            author,
            published_at: datetime!(2026-10-30 08:00 UTC),
            first_published_at: Some(datetime!(2026-10-29 08:00 UTC)),
            tags: vec![],
            child_tags: vec![],
            stats: None,
        }
    }

    #[test]
    fn discovery_feed_work_views_and_reputation_have_protobuf_fixtures() {
        assert_pair(
            "authors.search.json",
            "authors.search.pb",
            &AuthorPage {
                authors: vec![AuthorRef::new("Nhật Ánh".into(), "ngay-nang".into())],
                next_cursor: Some("authors-v1.0123456789abcdef.ngay-nang".into()),
            },
        );
        assert_pair(
            "works.list.json",
            "works.list.pb",
            &WorkList {
                works: vec![sample_work_card(false)],
                filters: WorkFilters {
                    q: None,
                    tags: vec![],
                },
                next_cursor: None,
            },
        );
        let mut le_thu = AuthorRef::new("Lê Thu".into(), "le-thu".into());
        le_thu.is_moderator = Some(true);
        assert_pair(
            "works.search.json",
            "works.search.pb",
            &WorkList {
                works: vec![
                    WorkCard {
                        work_id: "33333333-3333-4333-8333-000000000001".into(),
                        title: "Mưa tháng Bảy".into(),
                        excerpt: Some("Trời ngả chiều qua mái ngói cũ.".into()),
                        author_display_name: "Lê Thu".into(),
                        author: AuthorProjection::Linked(le_thu),
                        published_at: datetime!(2026-10-30 08:00 UTC),
                        first_published_at: None,
                        tags: vec![
                            pub_tag(1, "form", "Tản văn", "tản-văn"),
                            pub_tag(11, "theme", "Ký ức", "ký-ức"),
                        ],
                        child_tags: vec![],
                        stats: None,
                    },
                    WorkCard {
                        work_id: "33333333-3333-4333-8333-000000000002".into(),
                        title: "Mùa mưa ở phố cũ".into(),
                        excerpt: None,
                        author_display_name: "Lê Thu".into(),
                        author: unavailable("Lê Thu"),
                        published_at: datetime!(2026-10-30 06:30 UTC),
                        first_published_at: None,
                        tags: vec![pub_tag(11, "theme", "Ký ức", "ký-ức")],
                        child_tags: vec![],
                        stats: None,
                    },
                ],
                filters: WorkFilters {
                    q: Some("mưa".into()),
                    tags: vec![TagFilterView {
                        requested: "hồi-ức".into(),
                        resolution: "redirect",
                        tag: Some(TagView {
                            tag_id: "a0000000-0000-4000-8000-000000000011".into(),
                            facet: "theme",
                            label: "Ký ức".into(),
                            slug: "ký-ức".into(),
                            description: Some(
                                "Những điều đã qua còn ở lại trong người viết.".into(),
                            ),
                            status: "active",
                            successor: None,
                            parent: None,
                        }),
                    }],
                },
                next_cursor: Some(
                    "0200065f08ecf32a00333333333333433383330000000000022474fcd91a280fda".into(),
                ),
            },
        );
        assert_pair(
            "works.search.children.json",
            "works.search.children.pb",
            &WorkList {
                works: vec![WorkCard {
                    work_id: "33333333-3333-4333-8333-000000000003".into(),
                    title: "Bếp lửa".into(),
                    excerpt: None,
                    author_display_name: "Lê Thu".into(),
                    author: unavailable("Lê Thu"),
                    published_at: datetime!(2026-10-30 08:00 UTC),
                    first_published_at: None,
                    tags: vec![
                        pub_tag(1, "form", "Tản văn", "tản-văn"),
                        pub_tag(11, "theme", "Ký ức", "ký-ức"),
                    ],
                    child_tags: vec![
                        pub_tag(21, "theme", "Tình mẹ", "tình-mẹ"),
                        pub_tag(31, "theme", "Tuổi thơ", "tuổi-thơ"),
                    ],
                    stats: None,
                }],
                filters: WorkFilters {
                    q: None,
                    tags: vec![TagFilterView {
                        requested: "tình-mẹ".into(),
                        resolution: "canonical",
                        tag: Some(TagView {
                            tag_id: "a0000000-0000-4000-8000-000000000021".into(),
                            facet: "theme",
                            label: "Tình mẹ".into(),
                            slug: "tình-mẹ".into(),
                            description: None,
                            status: "active",
                            successor: None,
                            parent: Some(TagRef {
                                tag_id: "a0000000-0000-4000-8000-000000000012".into(),
                                label: "Gia đình".into(),
                                slug: "gia-đình".into(),
                            }),
                        }),
                    }],
                },
                next_cursor: None,
            },
        );
        assert_pair(
            "works.search.unmatched.json",
            "works.search.unmatched.pb",
            &WorkList {
                works: vec![],
                filters: WorkFilters {
                    q: None,
                    tags: vec![
                        TagFilterView {
                            requested: "đô-thị".into(),
                            resolution: "retired",
                            tag: Some(TagView {
                                tag_id: "a0000000-0000-4000-8000-000000000013".into(),
                                facet: "theme",
                                label: "Đô thị".into(),
                                slug: "đô-thị".into(),
                                description: None,
                                status: "retired",
                                successor: Some(TagRef {
                                    tag_id: "a0000000-0000-4000-8000-000000000014".into(),
                                    label: "Mùa".into(),
                                    slug: "mùa".into(),
                                }),
                                parent: None,
                            }),
                        },
                        TagFilterView {
                            requested: "không-có".into(),
                            resolution: "not_found",
                            tag: None,
                        },
                    ],
                },
                next_cursor: None,
            },
        );
        let viewer: Uuid = VIEWER.parse().unwrap();
        assert_pair(
            "following-feed.page.json",
            "following-feed.page.pb",
            &FeedResponse::Page {
                viewer,
                has_following: true,
                works: vec![sample_work_card(false)],
                retained: vec![],
                next_cursor: None,
            },
        );
        assert_pair(
            "following-feed.checked.json",
            "following-feed.checked.pb",
            &FeedResponse::Checked {
                viewer,
                retained: vec![sample_work_card(true)],
            },
        );
        assert_pair(
            "following-feed.restart.json",
            "following-feed.restart.pb",
            &FeedResponse::Restart,
        );
        let view_req: RecordWorkViewRequest = request(
            "work_views.record.request.pb",
            discovery_pb::RecordWorkViewRequest {
                event_id: Some("0193a000-0000-7000-8000-000000000001".into()),
            },
        );
        assert_eq!(view_req.event_id, "0193a000-0000-7000-8000-000000000001");
        assert!(
            super::super::wire::decode_proto::<RecordWorkViewRequest>(
                &discovery_pb::RecordWorkViewRequest { event_id: None }.encode_to_vec()
            )
            .is_err()
        );

        assert_pair(
            "reputation-score.json",
            "reputation-score.pb",
            &CurrentScore {
                state: "ready",
                score: 1000,
                formula_version: 1,
                as_of: datetime!(2026-11-29 00:00 UTC),
                rating_rank: RatingRank::Unavailable,
            },
        );
        assert_pair(
            "reputation-rating.json",
            "reputation-rating.pb",
            &BoardPage {
                snapshot: "6489f2d58ac36d47dd0957777cba2f621c71d7375143bcb2749dfe34180538d8".into(),
                board: "rating",
                calendar: "week",
                period: 2968,
                generation: 1,
                version: 0,
                formula_version: 1,
                eligibility_policy_version: 1,
                metric_version: 1,
                correction_revision: 0,
                as_of: datetime!(2026-11-29 00:00 UTC),
                period_ends_at: datetime!(2026-11-29 17:00 UTC),
                coverage: "complete",
                entries: vec![Entry {
                    handle: "test-00000000000000000000000000000001".into(),
                    pen_name: "Tác giả 1".into(),
                    avatar: None,
                    value: BoardValue::Rating { score: 1010 },
                }],
                next_cursor: Some(
                    "6489f2d58ac36d47dd0957777cba2f621c71d7375143bcb2749dfe34180538d8~1".into(),
                ),
            },
        );
        assert_pair(
            "reputation-growth.json",
            "reputation-growth.pb",
            &BoardPage {
                snapshot: "7c72371642a859c661b4582942123951c0a9963eb77829f705ef851b66985bd3".into(),
                board: "growth",
                calendar: "week",
                period: 2968,
                generation: 1,
                version: 0,
                formula_version: 1,
                eligibility_policy_version: 1,
                metric_version: 1,
                correction_revision: 0,
                as_of: datetime!(2026-11-29 00:00 UTC),
                period_ends_at: datetime!(2026-11-29 17:00 UTC),
                coverage: "complete",
                entries: vec![Entry {
                    handle: "test-00000000000000000000000000000005".into(),
                    pen_name: "Tác giả 5".into(),
                    avatar: None,
                    value: BoardValue::Growth {
                        growth_tenths: 72,
                        score: Some(1000),
                    },
                }],
                next_cursor: None,
            },
        );
        assert_pb(
            "reputation.withheld.disabled.pb",
            &ReputationWithheld { state: "disabled" },
        );
        assert_pb(
            "reputation.withheld.not_found.pb",
            &ReputationWithheld { state: "not_found" },
        );
        assert_pb(
            "reputation.withheld.stale_cursor.pb",
            &ReputationWithheld {
                state: "stale_cursor",
            },
        );
    }

    #[test]
    fn discussion_messages_and_refusals_have_protobuf_fixtures() {
        let t = datetime!(2026-11-03 08:00 UTC);
        let c_id = |n: u8| format!("0192f3a1-0000-7000-8000-0000000000{n:02}");
        let minh_reply = ReplyTo::Reply {
            comment_id: c_id(2),
            author_display_name: "Minh".into(),
            author: unavailable("Minh"),
        };
        assert_pair(
            "discussion.get.json",
            "discussion.get.pb",
            &DiscussionPage {
                work_id: WORK.into(),
                settings: CommentsSettings {
                    comments_open: true,
                    generation: 1,
                },
                viewer_is_work_author: false,
                roots: vec![
                    RootThread {
                        root: RootView::Comment {
                            comment: CommentView1 {
                                comment_id: c_id(1),
                                visibility: "public",
                                author_display_name: "Lan Anh".into(),
                                author: comment_author("Lan Anh", true),
                                body_format: CommentFormat::Plain,
                                body: "Khổ cuối đọc mà nghe mưa thật 🌧️".into(),
                                created_at: t,
                                reply_to: None,
                                can_remove: false,
                                rejection_reason: None,
                            },
                        },
                        public_replies: 4,
                        preview: vec![
                            CommentView1 {
                                comment_id: c_id(2),
                                visibility: "public",
                                author_display_name: "Minh".into(),
                                author: comment_author("Minh", false),
                                body_format: CommentFormat::Plain,
                                body: "Mình thích nhịp lục bát ở đây.".into(),
                                created_at: t,
                                reply_to: Some(ReplyTo::Root),
                                can_remove: false,
                                rejection_reason: None,
                            },
                            CommentView1 {
                                comment_id: c_id(3),
                                visibility: "public",
                                author_display_name: "Hà".into(),
                                author: comment_author("Hà", false),
                                body_format: CommentFormat::Plain,
                                body: "Đồng ý,\nnhất là câu “mái ngói rêu xanh”.".into(),
                                created_at: t,
                                reply_to: Some(minh_reply.clone()),
                                can_remove: false,
                                rejection_reason: None,
                            },
                            CommentView1 {
                                comment_id: c_id(4),
                                visibility: "own_pending",
                                author_display_name: "Bạn đọc".into(),
                                author: comment_author("Bạn đọc", false),
                                body_format: CommentFormat::Plain,
                                body: "Cảm ơn hai bạn 👩‍💻".into(),
                                created_at: t,
                                reply_to: Some(ReplyTo::Unavailable),
                                can_remove: true,
                                rejection_reason: None,
                            },
                        ],
                        preview_next_cursor: Some(
                            "c1.1793692800000000.0192f3a1000070008000000000000004".into(),
                        ),
                    },
                    RootThread {
                        root: RootView::Anchor {
                            comment_id: c_id(6),
                            created_at: t,
                        },
                        public_replies: 1,
                        preview: vec![CommentView1 {
                            comment_id: c_id(7),
                            visibility: "public",
                            author_display_name: "Minh".into(),
                            author: comment_author("Minh", false),
                            body_format: CommentFormat::Plain,
                            body: "Vẫn muốn giữ đoạn này.".into(),
                            created_at: t,
                            reply_to: Some(ReplyTo::Root),
                            can_remove: false,
                            rejection_reason: None,
                        }],
                        preview_next_cursor: None,
                    },
                ],
                next_cursor: Some("c1.1793692800000000.0192f3a1000070008000000000000006".into()),
            },
        );
        let public_root_1 = PublicRootThread {
            root: PublicRootView::Comment {
                comment: PublicComment {
                    comment_id: c_id(1),
                    author_display_name: "Lan Anh".into(),
                    author: comment_author("Lan Anh", true),
                    body_format: CommentFormat::Plain,
                    body: "Khổ cuối đọc mà nghe mưa thật 🌧️".into(),
                    created_at: t,
                    reply_to: None,
                },
            },
            public_replies: 4,
            preview: vec![
                PublicComment {
                    comment_id: c_id(2),
                    author_display_name: "Minh".into(),
                    author: comment_author("Minh", false),
                    body_format: CommentFormat::Plain,
                    body: "Mình thích nhịp lục bát ở đây.".into(),
                    created_at: t,
                    reply_to: Some(ReplyTo::Root),
                },
                PublicComment {
                    comment_id: c_id(3),
                    author_display_name: "Hà".into(),
                    author: comment_author("Hà", false),
                    body_format: CommentFormat::Plain,
                    body: "Đồng ý,\nnhất là câu “mái ngói rêu xanh”.".into(),
                    created_at: t,
                    reply_to: Some(minh_reply.clone()),
                },
                PublicComment {
                    comment_id: c_id(5),
                    author_display_name: "Lan Anh".into(),
                    author: comment_author("Lan Anh", true),
                    body_format: CommentFormat::Plain,
                    body: "Đọc lại vẫn thấy hay.".into(),
                    created_at: t,
                    reply_to: Some(ReplyTo::Unavailable),
                },
            ],
            preview_next_cursor: Some(
                "c1.1793692800000000.0192f3a1000070008000000000000005".into(),
            ),
        };
        assert_pb("discussion.public.linked.pb", &public_root_1);
        assert_pair(
            "discussion.public.get.json",
            "discussion.public.get.pb",
            &PublicDiscussionPage {
                work_id: WORK.into(),
                settings: CommentsSettings {
                    comments_open: true,
                    generation: 1,
                },
                roots: vec![
                    public_root_1,
                    PublicRootThread {
                        root: PublicRootView::Anchor {
                            comment_id: c_id(6),
                            created_at: t,
                        },
                        public_replies: 1,
                        preview: vec![PublicComment {
                            comment_id: c_id(7),
                            author_display_name: "Minh".into(),
                            author: comment_author("Minh", false),
                            body_format: CommentFormat::Plain,
                            body: "Vẫn muốn giữ đoạn này.".into(),
                            created_at: t,
                            reply_to: Some(ReplyTo::Root),
                        }],
                        preview_next_cursor: None,
                    },
                ],
                next_cursor: Some("c1.1793692800000000.0192f3a1000070008000000000000006".into()),
            },
        );
        assert_pair(
            "discussion.public.replies.json",
            "discussion.public.replies.pb",
            &PublicReplyList {
                replies: vec![PublicComment {
                    comment_id: c_id(8),
                    author_display_name: "Minh".into(),
                    author: comment_author("Minh", false),
                    body_format: CommentFormat::Plain,
                    body: "Câu này gợi nhớ phố cũ.".into(),
                    created_at: t,
                    reply_to: Some(ReplyTo::Reply {
                        comment_id: c_id(5),
                        author_display_name: "Lan Anh".into(),
                        author: unavailable("Lan Anh"),
                    }),
                }],
                next_cursor: Some("c1.1793692800000000.0192f3a1000070008000000000000008".into()),
            },
        );
        assert_pair(
            "discussion.replies.json",
            "discussion.replies.pb",
            &ReplyList {
                replies: vec![
                    CommentView1 {
                        comment_id: c_id(5),
                        visibility: "public",
                        author_display_name: "Lan Anh".into(),
                        author: comment_author("Lan Anh", true),
                        body_format: CommentFormat::Plain,
                        body: "Đọc lại vẫn thấy hay.".into(),
                        created_at: t,
                        reply_to: Some(ReplyTo::Root),
                        can_remove: false,
                        rejection_reason: None,
                    },
                    CommentView1 {
                        comment_id: c_id(9),
                        visibility: "own_rejected",
                        author_display_name: "Bạn đọc".into(),
                        author: comment_author("Bạn đọc", false),
                        body_format: CommentFormat::Plain,
                        body: "Tác giả thật là anh X ở phố Y.".into(),
                        created_at: t,
                        reply_to: Some(ReplyTo::Root),
                        can_remove: true,
                        rejection_reason: Some(
                            "Bình luận nêu danh tính đời thực của người khác. Hãy viết lại mà không kèm tên hoặc địa chỉ.".into(),
                        ),
                    },
                ],
                next_cursor: None,
            },
        );
        assert_pair(
            "discussion.me.get.json",
            "discussion.me.get.pb",
            &OwnCommentList {
                work_id: WORK.into(),
                comments: vec![
                    OwnCommentView {
                        comment_id: c_id(10),
                        status: "pending",
                        body_format: CommentFormat::Plain,
                        body: Some("Một góc nhìn khác về khổ hai.".into()),
                        created_at: t,
                        placement: OwnPlacementView::Root,
                        rejection_reason: None,
                        can_remove: true,
                    },
                    OwnCommentView {
                        comment_id: c_id(11),
                        status: "pending",
                        body_format: CommentFormat::Plain,
                        body: Some("Mình vẫn nhớ đoạn này.".into()),
                        created_at: t,
                        placement: OwnPlacementView::Reply {
                            root_id: c_id(6),
                            root_listed: false,
                            reply_to: ReplyTo::Root,
                        },
                        rejection_reason: None,
                        can_remove: true,
                    },
                    OwnCommentView {
                        comment_id: c_id(12),
                        status: "rejected",
                        body_format: CommentFormat::Plain,
                        body: Some("Tác giả thật là anh X ở phố Y.".into()),
                        created_at: t,
                        placement: OwnPlacementView::Reply {
                            root_id: c_id(1),
                            root_listed: true,
                            reply_to: minh_reply,
                        },
                        rejection_reason: Some(
                            "Bình luận nêu danh tính đời thực của người khác. Hãy viết lại mà không kèm tên hoặc địa chỉ.".into(),
                        ),
                        can_remove: true,
                    },
                ],
                next_cursor: Some("o1.1793692800000000.0192f3a1000070008000000000000012".into()),
            },
        );
        assert_pair(
            "discussion.me.ids.json",
            "discussion.me.ids.pb",
            &OwnCommentList {
                work_id: WORK.into(),
                comments: vec![
                    OwnCommentView {
                        comment_id: c_id(4),
                        status: "approved",
                        body_format: CommentFormat::Plain,
                        body: Some("Cảm ơn hai bạn".into()),
                        created_at: t,
                        placement: OwnPlacementView::Root,
                        rejection_reason: None,
                        can_remove: true,
                    },
                    OwnCommentView {
                        comment_id: c_id(9),
                        status: "removed",
                        body_format: CommentFormat::Plain,
                        body: None,
                        created_at: t,
                        placement: OwnPlacementView::Root,
                        rejection_reason: None,
                        can_remove: false,
                    },
                ],
                next_cursor: None,
            },
        );
        let submit_json: SubmitCommentRequest =
            serde_json::from_value(json_fixture("discussion.comment.submit.request.json")).unwrap();
        let submit_pb: SubmitCommentRequest = request(
            "discussion.comment.submit.request.pb",
            discussion_pb::SubmitCommentRequest {
                target_id: submit_json.target_id.clone(),
                body_format: Some(submit_json.body_format.as_str().into()),
                body: Some(submit_json.body.clone()),
                command_key: Some(submit_json.command_key.clone()),
            },
        );
        assert_eq!(submit_pb, submit_json);
        assert_pair(
            "discussion.comment.submit.response.json",
            "discussion.comment.submit.response.pb",
            &SubmittedCommentResponse {
                comment_id: c_id(8),
                status: "pending",
                replayed: false,
            },
        );
        assert_pair(
            "discussion.comment.remove.response.json",
            "discussion.comment.remove.response.pb",
            &RemovedCommentResponse {
                comment_id: c_id(8),
                status: "removed",
            },
        );
        let settings_json: CommentsSettingsRequest =
            serde_json::from_value(json_fixture("discussion.settings.request.json")).unwrap();
        let settings_pb: CommentsSettingsRequest = request(
            "discussion.settings.request.pb",
            discussion_pb::CommentsSettingsRequest {
                expected_generation: Some(settings_json.expected_generation),
                comments_open: Some(settings_json.comments_open),
            },
        );
        assert_eq!(settings_pb, settings_json);
        assert_pair(
            "discussion.settings.response.json",
            "discussion.settings.response.pb",
            &CommentsSettings {
                comments_open: false,
                generation: 2,
            },
        );
        for (name, error) in [
            (
                "error.validation_failed.pb",
                ApiError::Validation {
                    field: "document",
                    message: "document: line 2 contains a control or Unicode line/paragraph separator character".into(),
                },
            ),
            ("error.forbidden.pb", ApiError::Forbidden),
            ("error.comments_closed.pb", ApiError::CommentsClosed),
            ("error.target_unavailable.pb", ApiError::TargetUnavailable),
            ("error.idempotency_key_reused.pb", ApiError::KeyReused),
            ("error.not_comment_writer.pb", ApiError::NotCommentWriter),
            (
                "error.discussion_conflict.pb",
                ApiError::DiscussionConflict { current_version: 3 },
            ),
        ] {
            assert_error(name, error);
        }
    }

    #[test]
    fn endorsement_messages_and_refusals_have_protobuf_fixtures() {
        let c_id = |n: u8| format!("0192f3a1-0000-7000-8000-0000000000{n:02}");
        assert_pair(
            "endorsements.get.json",
            "endorsements.get.pb",
            &EndorsementSummaryList {
                work_id: WORK.into(),
                work: WorkEndorsementSummary {
                    status: "available",
                    count: Some(12),
                    revision_id: REVISION.into(),
                },
                comments: vec![
                    CommentEndorsementSummary {
                        comment_id: c_id(1),
                        status: "available",
                        count: Some(3),
                    },
                    CommentEndorsementSummary {
                        comment_id: c_id(2),
                        status: "available",
                        count: Some(0),
                    },
                    CommentEndorsementSummary {
                        comment_id: c_id(9),
                        status: "unavailable",
                        count: None,
                    },
                ],
            },
        );
        assert_pair(
            "endorsements.me.get.json",
            "endorsements.me.get.pb",
            &OwnEndorsementList {
                work_id: WORK.into(),
                revision_id: REVISION.into(),
                work: OwnEndorsementState {
                    state: "selected",
                    version: Some(2),
                    order: Some(3),
                    can_endorse: true,
                    blocked_reason: None,
                },
                comments: vec![
                    CommentOwnEndorsement {
                        comment_id: c_id(1),
                        own: OwnEndorsementState {
                            state: "not_selected",
                            version: Some(1),
                            order: Some(1),
                            can_endorse: true,
                            blocked_reason: None,
                        },
                    },
                    CommentOwnEndorsement {
                        comment_id: c_id(5),
                        own: OwnEndorsementState {
                            state: "not_selected",
                            version: Some(1),
                            order: Some(1),
                            can_endorse: false,
                            blocked_reason: Some("own_content"),
                        },
                    },
                    CommentOwnEndorsement {
                        comment_id: c_id(9),
                        own: OwnEndorsementState {
                            state: "unavailable",
                            version: None,
                            order: None,
                            can_endorse: false,
                            blocked_reason: None,
                        },
                    },
                ],
            },
        );
        let work_req_json: WorkEndorsementRequest =
            serde_json::from_value(json_fixture("endorsement.work.put.request.json")).unwrap();
        let work_req_pb: WorkEndorsementRequest = request(
            "endorsement.work.put.request.pb",
            endorsement_pb::WorkEndorsementRequest {
                command_key: Some(work_req_json.command_key.clone()),
                expected_order: Some(work_req_json.expected_order),
                endorsed: Some(work_req_json.endorsed),
                revision_id: Some(work_req_json.revision_id.clone()),
            },
        );
        assert_eq!(work_req_pb, work_req_json);
        assert_pair(
            "endorsement.work.put.response.json",
            "endorsement.work.put.response.pb",
            &EndorsementWriteResponse {
                work_id: WORK.into(),
                revision_id: Some(REVISION.into()),
                comment_id: None,
                outcome: "accepted",
                endorsement: EndorsementStateView {
                    selected: true,
                    version: 2,
                    order: 2,
                },
                committed: None,
                summary: EndorsementSummaryView {
                    status: "available",
                    count: Some(12),
                },
            },
        );
        let comment_req_json: CommentEndorsementRequest =
            serde_json::from_value(json_fixture("endorsement.comment.put.request.json")).unwrap();
        let comment_req_pb: CommentEndorsementRequest = request(
            "endorsement.comment.put.request.pb",
            endorsement_pb::CommentEndorsementRequest {
                command_key: Some(comment_req_json.command_key.clone()),
                expected_order: Some(comment_req_json.expected_order),
                endorsed: Some(comment_req_json.endorsed),
            },
        );
        assert_eq!(comment_req_pb, comment_req_json);
        assert_pair(
            "endorsement.comment.put.response.json",
            "endorsement.comment.put.response.pb",
            &EndorsementWriteResponse {
                work_id: WORK.into(),
                revision_id: None,
                comment_id: Some(c_id(2)),
                outcome: "replayed",
                endorsement: EndorsementStateView {
                    selected: true,
                    version: 4,
                    order: 5,
                },
                committed: Some(EndorsementStateView {
                    selected: false,
                    version: 3,
                    order: 4,
                }),
                summary: EndorsementSummaryView {
                    status: "available",
                    count: Some(7),
                },
            },
        );
        for (name, error) in [
            (
                "error.endorsement_conflict.pb",
                ApiError::EndorsementConflict {
                    observed: EndorsementState::restore(false, 3, 4).unwrap(),
                },
            ),
            (
                "error.endorsement_key_reused.pb",
                ApiError::EndorsementKeyReused,
            ),
            (
                "error.endorsement_not_permitted.pb",
                ApiError::EndorsementNotPermitted,
            ),
            ("error.self_endorsement.pb", ApiError::SelfEndorsement),
        ] {
            assert_error(name, error);
        }
    }

    #[test]
    fn product_moderation_and_reports_have_protobuf_fixtures() {
        assert_pair(
            "moderation.work.post_review.json",
            "moderation.work.post_review.pb",
            &WorkPostReviewDto {
                expected_revision_id: "0192f3a1-0000-7000-8000-0000000000b1".into(),
                expected_decision_version: 2,
            },
        );
        let unpublish_json: UnpublishRequest =
            serde_json::from_value(json_fixture("moderation.unpublish.request.json")).unwrap();
        let unpublish_pb: UnpublishRequest = request(
            "moderation.unpublish.request.pb",
            moderation_pb::UnpublishWorkRequest {
                reason_kind: None,
                expected_revision_id: Some(unpublish_json.expected_revision_id.clone()),
                expected_decision_version: Some(unpublish_json.expected_decision_version),
                reason: unpublish_json.reason.clone(),
            },
        );
        assert_eq!(unpublish_pb.reason_kind, None);
        assert_eq!(unpublish_json.reason_kind, None);
        assert_eq!(
            (
                unpublish_pb.expected_revision_id,
                unpublish_pb.expected_decision_version,
                unpublish_pb.reason
            ),
            (
                unpublish_json.expected_revision_id,
                unpublish_json.expected_decision_version,
                unpublish_json.reason
            )
        );
        assert_pair(
            "moderation.unpublish.response.json",
            "moderation.unpublish.response.pb",
            &UnpublishedWork {
                work_id: "0192f3a1-0000-7000-8000-000000000001".into(),
                revision_id: "0192f3a1-0000-7000-8000-0000000000b1".into(),
                decision_version: 3,
            },
        );
        assert_pair(
            "moderation.comment.post_review.json",
            "moderation.comment.post_review.pb",
            &CommentPostReviewDto {
                expected_version: 2,
            },
        );
        for (req_json, req_pb, resp_json, resp_pb, review, version) in [
            (
                "moderation.hide.request.json",
                "moderation.hide.request.pb",
                "moderation.hide.response.json",
                "moderation.hide.response.pb",
                "rejected",
                3,
            ),
            (
                "moderation.restore.request.json",
                "moderation.restore.request.pb",
                "moderation.restore.response.json",
                "moderation.restore.response.pb",
                "approved",
                4,
            ),
        ] {
            let j: PostCommentRequest = serde_json::from_value(json_fixture(req_json)).unwrap();
            let p: PostCommentRequest = request(
                req_pb,
                moderation_pb::PostCommentReviewRequest {
                    expected_version: Some(j.expected_version),
                    reason: j.reason.clone(),
                },
            );
            assert_eq!(
                (p.expected_version, p.reason),
                (j.expected_version, j.reason)
            );
            assert_pair(
                resp_json,
                resp_pb,
                &ModerationDecisionResponse {
                    comment_id: "0192f3a1-0000-7000-8000-000000000010".into(),
                    review,
                    removed: false,
                    version,
                },
            );
        }

        let case_summary = CaseSummaryDto {
            title: Some("[Mẫu] Hàng chờ ỹ ỷ".into()),
            id: "00000000-0000-4000-8000-000000000001".into(),
            subject_kind: "work_revision".into(),
            work_id: WORK.into(),
            revision_id: Some(REVISION.into()),
            decision_version: 1,
            origin: "automation_paused".into(),
            version: 1,
            state: "queued".into(),
            claimed_by: None,
            created_at: datetime!(2026-11-16 00:00 UTC),
            author_name: "Nhật Ánh".into(),
            avatar: None,
            excerpt: Some("Phố cũ mưa giăng sợi mỏng.".into()),
            review_level: "moderator",
            author_kind: "bot",
            author_standing: None,
        };
        assert_pb(
            "moderation.works.queue.pb",
            &WorkModerationQueue(vec![case_summary.clone()]),
        );
        let authority_key =
            "a6c44c5cdbf908e42a9fb66ac4ccd51bdda9044d84ff33d8d9df1c679b8fb3fd".to_owned();
        assert_pair(
            "moderation.works.page.json",
            "moderation.works.page.pb",
            &QueuePage {
                authority_key: authority_key.clone(),
                items: vec![case_summary.clone()],
                next_cursor: Some("015169954d9374e69ad2529bcdf44fdf9408bcb80d06e2260700ae75655247e1c5000660597580e00000000000000040008000000000000001".into()),
            },
        );
        assert_pair(
            "moderation.works.end.json",
            "moderation.works.end.pb",
            &QueuePage {
                authority_key: authority_key.clone(),
                items: vec![case_summary.clone()],
                next_cursor: None,
            },
        );
        // Only the Staff entrance carries the author's standing, including the array route.
        let staff_summary = CaseSummaryDto {
            author_standing: Some("suspended"),
            ..case_summary
        };
        assert_pb(
            "staff.moderation.works.queue.pb",
            &WorkModerationQueue(vec![staff_summary.clone()]),
        );
        assert_pair(
            "staff.moderation.works.page.json",
            "staff.moderation.works.page.pb",
            &QueuePage {
                authority_key: authority_key.clone(),
                items: vec![staff_summary],
                next_cursor: None,
            },
        );
        assert_pair(
            "moderation.queue.empty.json",
            "moderation.queue.empty.pb",
            &QueuePage::<CaseSummaryDto> {
                authority_key,
                items: vec![],
                next_cursor: None,
            },
        );
        assert_pb(
            "moderation.work_case.opened.pb",
            &CaseOpenedDto {
                case_id: "00000000-0000-4000-8000-000000000001".into(),
                version: 1,
            },
        );
        let case_detail = CaseDetailDto {
            review_level: "moderator",
            author_kind: "bot",
            author_standing: None,
            images: vec![],
            viewer_is_admin: false,
            id: "00000000-0000-4000-8000-000000000001".into(),
            subject_kind: "work_revision".into(),
            work_id: WORK.into(),
            revision_id: Some(REVISION.into()),
            content_digest: Some("sha256:abcd".into()),
            title: Some("Mưa trên phố cũ".into()),
            document: Some(DocumentData {
                format: "default".into(),
                source: "Phố cũ mưa giăng sợi mỏng.".into(),
            }),
            author_id: VIEWER.into(),
            author_name: "Nhật Ánh".into(),
            avatar: Some(super::avatar()),
            decision_version: 1,
            origin: "automation_paused".into(),
            version: 2,
            state: "claimed".into(),
            claimed_by: Some("22222222-2222-4222-8222-222222222222".into()),
            notes: vec![NoteRecordDto {
                id: "00000000-0000-4000-8000-000000000099".into(),
                author_id: "22222222-2222-4222-8222-222222222222".into(),
                note: "Đã đọc qua bản nộp.".into(),
                created_at: datetime!(2026-11-16 00:05 UTC),
            }],
            created_at: datetime!(2026-11-16 00:00 UTC),
        };
        assert_pair(
            "moderation.work_case.detail.json",
            "moderation.work_case.detail.pb",
            &case_detail,
        );
        assert_pair(
            "staff.moderation.work_case.detail.json",
            "staff.moderation.work_case.detail.pb",
            &CaseDetailDto {
                author_standing: Some("suspended"),
                viewer_is_admin: true,
                ..case_detail
            },
        );
        let expected_v: CaseExpectedVersionReq = request(
            "moderation.work_case.expected_version.request.pb",
            moderation_pb::CaseExpectedVersionRequest {
                expected_version: Some(1),
            },
        );
        assert_eq!(expected_v.expected_version, 1);
        let note_req: AddNoteReq = request(
            "moderation.work_case.note.request.pb",
            moderation_pb::AddCaseNoteRequest {
                expected_version: Some(2),
                note: Some("Cần đối chiếu nguồn trích dẫn.".into()),
            },
        );
        assert_eq!(note_req.expected_version, 2);
        assert_pb(
            "moderation.work_case.status.pb",
            &CaseStatusDto {
                status: "ok",
                version: 2,
            },
        );
        let conclude_req: ConcludeReq = request(
            "moderation.work_case.conclude.request.pb",
            moderation_pb::ConcludeCaseRequest {
                reason_kind: None,
                expected_version: Some(2),
                verdict: Some("rejected".into()),
                reason: Some("Cần xem lại chính sách".into()),
            },
        );
        assert_eq!(conclude_req.verdict, "rejected");
        assert_eq!(conclude_req.reason_kind, None);
        assert_pb(
            "moderation.work_case.conclude.response.pb",
            &ConcludeOutcomeDto {
                status: "ok",
                verdict: "rejected".into(),
            },
        );
        assert_pair(
            "moderation.queue.json",
            "moderation.queue.pb",
            &ModerationQueueResponse {
                pending_total: 7,
                items: vec![
                    QueueEntry {
                        comment_id: "0192f3a1-0000-7000-8000-000000000010".into(),
                        work_id: WORK.into(),
                        work_title: Some("[Mẫu] Mưa trên phố cũ".into()),
                        kind: "root",
                        author_display_name: "Minh".into(),
                        body_format: CommentFormat::Plain,
                        body_text: "Đoạn hai hơi dài, nhưng khổ cuối rất đẹp.".into(),
                        body: "Đoạn hai hơi dài, nhưng khổ cuối rất đẹp.".into(),
                        avatar: Some(super::avatar()),
                        created_at: datetime!(2026-11-03 08:00 UTC),
                        version: 1,
                        can_decide: true,
                    },
                    QueueEntry {
                        comment_id: "0192f3a1-0000-7000-8000-000000000011".into(),
                        work_id: WORK.into(),
                        work_title: Some("[Mẫu] Mưa trên phố cũ".into()),
                        kind: "reply",
                        author_display_name: "Lan".into(),
                        body_format: CommentFormat::Plain,
                        body_text: "Mình cũng thấy vậy.".into(),
                        body: "Mình cũng thấy vậy.".into(),
                        avatar: None,
                        created_at: datetime!(2026-11-03 08:00 UTC),
                        version: 1,
                        can_decide: true,
                    },
                ],
                next_cursor: Some("c1.1793692800000000.0192f3a1000070008000000000000011".into()),
            },
        );
        let decision_json: ModerationDecisionRequest =
            serde_json::from_value(json_fixture("moderation.decision.request.json")).unwrap();
        let decision_pb: ModerationDecisionRequest = request(
            "moderation.decision.request.pb",
            moderation_pb::ModerationDecisionRequest {
                expected_version: Some(decision_json.expected_version),
                action: moderation_pb::ModerationAction::Reject as i32,
                reason: decision_json.reason.clone(),
            },
        );
        assert_eq!(decision_pb, decision_json);
        assert_eq!(decision_pb.action, ModerationActionDto::Reject);
        assert_pair(
            "moderation.decision.response.json",
            "moderation.decision.response.pb",
            &ModerationDecisionResponse {
                comment_id: "0192f3a1-0000-7000-8000-000000000010".into(),
                review: "rejected",
                removed: false,
                version: 2,
            },
        );

        // Reports.
        let report_id: Uuid = "a0000000-0000-7000-8000-000000000001".parse().unwrap();
        let comment_report_id: Uuid = "a0000000-0000-7000-8000-000000000003".parse().unwrap();
        for (json_name, pb_name, pb_kind) in [
            (
                "reports.submit.work.json",
                "reports.submit.work.pb",
                reports_pb::ReportKind::ContentWork,
            ),
            (
                "reports.submit.comment.json",
                "reports.submit.comment.pb",
                reports_pb::ReportKind::ContentComment,
            ),
            (
                "reports.submit.feedback.json",
                "reports.submit.feedback.pb",
                reports_pb::ReportKind::AccountPrivacyTech,
            ),
        ] {
            let j: SubmitRequest = serde_json::from_value(json_fixture(json_name)).unwrap();
            let p: SubmitRequest = request(
                pb_name,
                reports_pb::SubmitReportRequest {
                    kind: pb_kind as i32,
                    target_id: j.target_id.map(|id| id.to_string()),
                    reason: Some(j.reason.clone()),
                    details: j.details.clone(),
                    command_key: Some(j.command_key.clone()),
                },
            );
            assert!(matches!(
                (pb_kind, &p.kind),
                (reports_pb::ReportKind::ContentWork, ReportKind::ContentWork)
                    | (
                        reports_pb::ReportKind::ContentComment,
                        ReportKind::ContentComment
                    )
                    | (
                        reports_pb::ReportKind::AccountPrivacyTech,
                        ReportKind::AccountPrivacyTech
                    )
            ));
            assert_eq!(p.target_id, j.target_id);
            assert_eq!(p.reason, j.reason);
            assert_eq!(p.details, j.details);
            assert_eq!(p.command_key, j.command_key);
        }
        assert_pair(
            "reports.receipt.json",
            "reports.receipt.pb",
            &ReportReceipt { report_id },
        );
        let work_summary = SummaryDto {
            report_id,
            kind: "content_work".into(),
            work_id: Some(WORK.parse().unwrap()),
            revision_id: Some(REVISION.parse().unwrap()),
            comment_id: None,
            observed_version: Some(2),
            reason: "spam".into(),
            status: "open".into(),
            version: 1,
            created_at: datetime!(2026-12-04 12:00 UTC),
            target: None,
        };
        assert_pair(
            "reports.product.detail.json",
            "reports.product.detail.pb",
            &DetailDto {
                report: work_summary,
                staff: None,
            },
        );
        assert_pair(
            "reports.product.page.json",
            "reports.product.page.pb",
            &QueueDto {
                items: vec![SummaryDto {
                    report_id: comment_report_id,
                    kind: "content_comment".into(),
                    work_id: Some(WORK.parse().unwrap()),
                    revision_id: None,
                    comment_id: Some("55555555-5555-4555-8555-555555555555".parse().unwrap()),
                    observed_version: Some(2),
                    reason: "harassment".into(),
                    status: "open".into(),
                    version: 1,
                    created_at: datetime!(2026-12-04 12:00 UTC),
                    target: None,
                }],
                next_cursor: Some(comment_report_id),
            },
        );
        let resolve_json: ResolveRequest =
            serde_json::from_value(json_fixture("reports.resolve.request.json")).unwrap();
        let resolve_pb: ResolveRequest = request(
            "reports.resolve.request.pb",
            reports_pb::ResolveReportRequest {
                expected_version: Some(resolve_json.expected_version),
                disposition: reports_pb::ReportDisposition::Escalated as i32,
                reason: Some(resolve_json.reason.clone()),
                related_decision_version: resolve_json.related_decision_version,
            },
        );
        assert!(matches!(resolve_pb.disposition, ReportOutcome::Escalated));
        assert_eq!(resolve_pb.expected_version, resolve_json.expected_version);
        assert_eq!(resolve_pb.reason, resolve_json.reason);
        assert_pair(
            "reports.resolve.response.json",
            "reports.resolve.response.pb",
            &ResolutionDto {
                report_id,
                status: "escalated",
                version: 2,
            },
        );

        for (name, error) in [
            ("error.not_moderator.pb", ApiError::NotModerator),
            ("error.moderator_recused.pb", ApiError::ModeratorRecused),
            (
                "error.moderation_conflict.pb",
                ApiError::ModerationConflict { current_version: 2 },
            ),
            (
                "error.author_suspended.pb",
                ApiError::CaseConflict("author_suspended"),
            ),
            ("error.comment_removed.pb", ApiError::CommentRemoved),
            (
                "error.reports_rate_limited.pb",
                ApiError::ReportRateLimited(5),
            ),
            (
                "error.report_key_reused.pb",
                ApiError::CaseConflict("idempotency_key_reused"),
            ),
            (
                "error.report_version_stale.pb",
                ApiError::CaseConflict("report_version_stale"),
            ),
            (
                "error.report_decision_mismatch.pb",
                ApiError::CaseConflict("report_decision_mismatch"),
            ),
            (
                "error.report_content_changed_ineligible.pb",
                ApiError::CaseConflict("report_content_changed_ineligible"),
            ),
        ] {
            assert_error(name, error);
        }
        assert_bytes(
            "staff.error.report_content_changed_ineligible.pb",
            &crate::http::proto::vink::staff::common::v1::ErrorEnvelope {
                error: Some(crate::http::proto::vink::staff::common::v1::ErrorDetail {
                    code: "report_content_changed_ineligible".into(),
                    message: "report_content_changed_ineligible".into(),
                    field: None,
                    current_version: None,
                    retry_after_seconds: None,
                    issues: Vec::new(),
                    detail: None,
                }),
            }
            .encode_to_vec(),
        );
    }
}
