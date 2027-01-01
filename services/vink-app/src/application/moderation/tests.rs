use super::*;
use crate::domain::moderation::tests::{admin, evaluation_id, reason};
use crate::domain::moderation::{
    AdminOutcome, AdminVerdict, AppliedEvaluation, DecisionVersion, EvaluationRefusal,
    EvaluationTarget, EvaluatorOutcome, NeedsAdminCause, PolicyReasonCode,
};
use crate::domain::publication::AuthorOutcome;
use crate::domain::publication::tests::{owner, revision, snapshot, work};

#[test]
fn unauthenticated_and_suspended_principals_are_refused_before_any_author_or_admin_plan() {
    let publication = Publication::new(work(1), owner());
    let moderation = WorkModeration::new(work(1));
    for (actor, expected) in [
        (None, ModerationPlanError::Unauthenticated),
        (
            Some(BoundPrincipal {
                principal: owner(),
                standing: Standing::Suspended,
            }),
            ModerationPlanError::Suspended,
        ),
    ] {
        assert_eq!(
            plan_author_publication(
                actor,
                &publication,
                &moderation,
                AuthorCommand::SaveSnapshot(snapshot(1)),
                None,
            ),
            Err(expected)
        );
        assert_eq!(
            plan_work_admin_decision(
                actor,
                Some(work(1)),
                &publication,
                &moderation,
                AdminDecision {
                    revision: revision(1),
                    digest: snapshot(1).content.hash().clone(),
                    expected: DecisionVersion::FIRST,
                    verdict: AdminVerdict::Approve,
                    reason: reason("Kiểm tra quyền"),
                },
            ),
            Err(expected)
        );
    }
}

#[test]
fn scripted_evaluator_steps_all_nine_classes_and_never_falls_back_to_approve_when_empty() {
    assert_eq!(
        ScriptedEvaluator::LOCAL_TEST_ONLY_LABEL,
        "local_test_scripted_evaluator"
    );
    let author_actor = Some(BoundPrincipal {
        principal: owner(),
        standing: Standing::Active,
    });
    let admin_actor = Some(BoundPrincipal {
        principal: admin(),
        standing: Standing::Active,
    });

    let saved = plan_author_publication(
        author_actor,
        &Publication::new(work(1), owner()),
        &WorkModeration::new(work(1)),
        AuthorCommand::SaveSnapshot(snapshot(1)),
        None,
    )
    .unwrap();
    assert_eq!(saved.outcome, AuthorOutcome::Saved);

    let submitted = plan_author_publication(
        author_actor,
        &saved.publication,
        &saved.moderation,
        AuthorCommand::RequestPublic {
            revision: revision(1),
            expected: saved.publication.facts().generation,
        },
        Some(evaluation_id(1)),
    )
    .unwrap();
    let ticket1 = submitted.ticket.unwrap();

    // Unscripted call on an empty ScriptedEvaluator returns ProviderError (Retryable), never Approve.
    let mut empty_evaluator = ScriptedEvaluator::new([]);
    let (unscripted_res, unscripted_trans) = evaluate_and_apply_work_revision(
        &mut empty_evaluator,
        &submitted.publication,
        &submitted.moderation,
        &ticket1,
    )
    .unwrap();
    assert_eq!(unscripted_res.outcome, EvaluatorOutcome::ProviderError);
    assert_eq!(unscripted_trans.outcome, AppliedEvaluation::Retryable);
    assert_eq!(empty_evaluator.unscripted_calls(), 1);
    assert_eq!(unscripted_trans.publication.readable_revision(), None);

    // Exercise helper constructors for all 9 ScriptKind variants.
    let (mod_job2, ticket2) = plan_work_reevaluation(
        &unscripted_trans.publication,
        &unscripted_trans.moderation,
        revision(1),
        evaluation_id(2),
    )
    .unwrap();
    let mut scripted = ScriptedEvaluator::new([
        ScriptedStep::timeout(&ticket2),
        ScriptedStep::duplicate_result(&ticket2, EvaluatorOutcome::Approve),
    ]);
    let (_, timeout_trans) = evaluate_and_apply_work_revision(
        &mut scripted,
        &unscripted_trans.publication,
        &mod_job2,
        &ticket2,
    )
    .unwrap();
    assert_eq!(timeout_trans.outcome, AppliedEvaluation::Retryable);
    assert_eq!(
        evaluate_and_apply_work_revision(
            &mut scripted,
            &timeout_trans.publication,
            &timeout_trans.moderation,
            &ticket2,
        ),
        Err(EvaluationRefusal::Duplicate.into())
    );

    let (mod_job3, ticket3) = plan_work_reevaluation(
        &timeout_trans.publication,
        &timeout_trans.moderation,
        revision(1),
        evaluation_id(3),
    )
    .unwrap();
    scripted.push(ScriptedStep::wrong_revision(
        &ticket3,
        EvaluationTarget::WorkRevision {
            work: work(1),
            revision: revision(2),
            digest: snapshot(2).content.hash().clone(),
        },
        EvaluatorOutcome::Approve,
    ));
    assert_eq!(
        evaluate_and_apply_work_revision(
            &mut scripted,
            &timeout_trans.publication,
            &mod_job3,
            &ticket3,
        ),
        Err(EvaluationRefusal::WrongRevision.into())
    );

    scripted.push(ScriptedStep::provider_error(&ticket3));
    let (_, provider_err_trans) = evaluate_and_apply_work_revision(
        &mut scripted,
        &timeout_trans.publication,
        &mod_job3,
        &ticket3,
    )
    .unwrap();
    assert_eq!(provider_err_trans.outcome, AppliedEvaluation::Retryable);

    let (mod_job4, ticket4) = plan_work_reevaluation(
        &provider_err_trans.publication,
        &provider_err_trans.moderation,
        revision(1),
        evaluation_id(4),
    )
    .unwrap();
    scripted.push(ScriptedStep::approve(&ticket4));
    let (_, approved_r1) = evaluate_and_apply_work_revision(
        &mut scripted,
        &provider_err_trans.publication,
        &mod_job4,
        &ticket4,
    )
    .unwrap();
    assert_eq!(approved_r1.outcome, AppliedEvaluation::Published);

    // r2 -> Reject
    let saved_r2 = plan_author_publication(
        author_actor,
        &approved_r1.publication,
        &approved_r1.moderation,
        AuthorCommand::SaveSnapshot(snapshot(2)),
        None,
    )
    .unwrap();
    let sub_r2 = plan_author_publication(
        author_actor,
        &saved_r2.publication,
        &saved_r2.moderation,
        AuthorCommand::RequestPublic {
            revision: revision(2),
            expected: saved_r2.publication.facts().generation,
        },
        Some(evaluation_id(5)),
    )
    .unwrap();
    let ticket5 = sub_r2.ticket.unwrap();
    scripted.push(ScriptedStep::reject(
        &ticket5,
        PolicyReasonCode::SafetyPolicy,
    ));
    let (_, rejected_r2) = evaluate_and_apply_work_revision(
        &mut scripted,
        &sub_r2.publication,
        &sub_r2.moderation,
        &ticket5,
    )
    .unwrap();
    assert_eq!(
        rejected_r2.outcome,
        AppliedEvaluation::Rejected {
            reason: PolicyReasonCode::SafetyPolicy
        }
    );

    // r3 -> NeedsAdmin -> InvalidOutput (on r4) -> DelayedResult (after admin override)
    let saved_r3 = plan_author_publication(
        author_actor,
        &rejected_r2.publication,
        &rejected_r2.moderation,
        AuthorCommand::SaveSnapshot(snapshot(3)),
        None,
    )
    .unwrap();
    let sub_r3 = plan_author_publication(
        author_actor,
        &saved_r3.publication,
        &saved_r3.moderation,
        AuthorCommand::RequestPublic {
            revision: revision(3),
            expected: saved_r3.publication.facts().generation,
        },
        Some(evaluation_id(6)),
    )
    .unwrap();
    let ticket6 = sub_r3.ticket.unwrap();
    let bumped = sub_r3.moderation.bump_policy().unwrap();
    let (requeued_r3, ticket7) =
        plan_work_reevaluation(&sub_r3.publication, &bumped, revision(3), evaluation_id(7))
            .unwrap();
    scripted.push(ScriptedStep::needs_admin(&ticket7));
    let (_, needs_admin_r3) = evaluate_and_apply_work_revision(
        &mut scripted,
        &sub_r3.publication,
        &requeued_r3,
        &ticket7,
    )
    .unwrap();
    assert_eq!(
        needs_admin_r3.outcome,
        AppliedEvaluation::NeedsAdmin {
            cause: NeedsAdminCause::Uncertain
        }
    );

    let admin_override_r3 = plan_work_admin_decision(
        admin_actor,
        Some(work(1)),
        &needs_admin_r3.publication,
        &needs_admin_r3.moderation,
        AdminDecision {
            revision: revision(3),
            digest: snapshot(3).content.hash().clone(),
            expected: DecisionVersion::new(2).unwrap(),
            verdict: AdminVerdict::Approve,
            reason: reason("Duyệt thủ công r3"),
        },
    )
    .unwrap();
    assert_eq!(admin_override_r3.outcome, AdminOutcome::Published);

    scripted.push(ScriptedStep::delayed_result(
        &ticket6,
        EvaluatorOutcome::Reject(PolicyReasonCode::SafetyPolicy),
    ));
    assert_eq!(
        evaluate_and_apply_work_revision(
            &mut scripted,
            &admin_override_r3.publication,
            &admin_override_r3.moderation,
            &ticket6,
        ),
        Err(EvaluationRefusal::Overridden.into())
    );

    let saved_r4 = plan_author_publication(
        author_actor,
        &admin_override_r3.publication,
        &admin_override_r3.moderation,
        AuthorCommand::SaveSnapshot(snapshot(4)),
        None,
    )
    .unwrap();
    let sub_r4 = plan_author_publication(
        author_actor,
        &saved_r4.publication,
        &saved_r4.moderation,
        AuthorCommand::RequestPublic {
            revision: revision(4),
            expected: saved_r4.publication.facts().generation,
        },
        Some(evaluation_id(8)),
    )
    .unwrap();
    let ticket8 = sub_r4.ticket.unwrap();
    scripted.push(ScriptedStep::invalid_output(
        &ticket8,
        r#"{"verdict":"approve","extra":true}"#,
    ));
    let (_, invalid_r4) = evaluate_and_apply_work_revision(
        &mut scripted,
        &sub_r4.publication,
        &sub_r4.moderation,
        &ticket8,
    )
    .unwrap();
    assert_eq!(
        invalid_r4.outcome,
        AppliedEvaluation::NeedsAdmin {
            cause: NeedsAdminCause::InvalidOutput
        }
    );

    let executed: std::collections::BTreeSet<ScriptKind> =
        scripted.executed_kinds().iter().copied().collect();
    assert_eq!(executed, std::collections::BTreeSet::from(ScriptKind::ALL));
}

#[test]
fn deletion_authority_uses_the_owner_and_standing_and_is_terminal() {
    let publication = Publication::new(work(1), owner());
    let moderation = WorkModeration::new(work(1));
    let author = BoundPrincipal {
        principal: owner(),
        standing: Standing::Active,
    };
    let command = || AuthorCommand::Delete {
        expected: Some(publication.facts().generation),
    };
    for (actor, refusal) in [
        (None, ModerationPlanError::Unauthenticated),
        (
            Some(BoundPrincipal {
                standing: Standing::Suspended,
                ..author
            }),
            ModerationPlanError::Suspended,
        ),
        (
            Some(BoundPrincipal {
                principal: admin(),
                ..author
            }),
            ModerationPlanError::Rejected(ModerationError::Publication(
                crate::domain::publication::PublicationError::NotFound,
            )),
        ),
    ] {
        assert_eq!(
            plan_author_publication(actor, &publication, &moderation, command(), None),
            Err(refusal)
        );
    }
    let deleted =
        plan_author_publication(Some(author), &publication, &moderation, command(), None).unwrap();
    assert!(deleted.publication.facts().lifecycle.is_author_deleted());
    assert!(deleted.withdrawn_reviews);
    assert_eq!(
        plan_author_publication(
            Some(author),
            &deleted.publication,
            &deleted.moderation,
            command(),
            None
        ),
        Err(ModerationPlanError::Rejected(ModerationError::Publication(
            crate::domain::publication::PublicationError::WorkUnavailable
        )))
    );
}

#[tokio::test]
async fn conclude_work_case_verifies_images_before_commit_and_keeps_refusals_strict() {
    use std::sync::{Arc, Mutex};

    use time::OffsetDateTime;
    use uuid::Uuid;

    use crate::application::Vink;
    use crate::application::work_images::{
        ImageReadError, ImageVerifier, ReadableImage, RevisionImages,
    };
    use crate::domain::ids::{AssetId, CaseId};
    use crate::domain::moderation::authority::ReviewActor;
    use crate::domain::moderation::case::{CaseVerdict, CaseVersion};
    use crate::domain::moderation::{
        AdminOutcome, AdminTransition, DecisionReason, WorkRejectionKind,
    };
    use crate::domain::publication::{Effects, PointerEffect};
    use crate::domain::work_image::{ImageFacts, LinkedImage, Sha256Digest};

    #[derive(Clone)]
    struct FakeStore {
        read_images: Option<RevisionImages>,
        commit_error: Option<ModerationActionError>,
        require_verified: bool,
        events: Arc<Mutex<Vec<String>>>,
        last_verified: Arc<Mutex<Option<RevisionImages>>>,
    }

    impl FakeStore {
        fn new(read_images: Option<RevisionImages>, require_verified: bool) -> Self {
            Self {
                read_images,
                commit_error: None,
                require_verified,
                events: Arc::new(Mutex::new(Vec::new())),
                last_verified: Arc::new(Mutex::new(None)),
            }
        }
    }

    impl WorkCaseConclusionStore for FakeStore {
        async fn case_images_for_approval(
            &self,
            _reviewer: ReviewActor,
            _case_id: CaseId,
            _expected_version: CaseVersion,
            _now: OffsetDateTime,
        ) -> Result<Option<RevisionImages>, ModerationActionError> {
            self.events.lock().unwrap().push("read_images".into());
            Ok(self.read_images.clone())
        }

        async fn conclude_work_case(
            &self,
            _reviewer: ReviewActor,
            command: &ConcludeWorkCase,
            image_check: Result<Option<VerifiedCaseImages>, ImageReadError>,
        ) -> Result<AdminTransition, ModerationActionError> {
            let verified_images = image_check
                .as_ref()
                .map_err(|error| {
                    self.events
                        .lock()
                        .unwrap()
                        .push(format!("refuse:{error:?}"));
                    ModerationActionError::Conflict("images_not_reviewable")
                })?
                .as_ref();
            let count = verified_images.map_or(0, |v| v.images().links().count());
            self.events
                .lock()
                .unwrap()
                .push(format!("commit:{:?}:{count}", command.verdict));
            *self.last_verified.lock().unwrap() = verified_images.map(|v| v.images().clone());
            if let Some(error) = &self.commit_error {
                return Err(error.clone());
            }
            if command.verdict == CaseVerdict::Approve
                && self.require_verified
                && verified_images.is_none()
            {
                return Err(ModerationActionError::Conflict("images_not_reviewable"));
            }
            Ok(AdminTransition {
                publication: Publication::new(work(1), owner()),
                moderation: WorkModeration::new(work(1)),
                outcome: AdminOutcome::Published,
                effects: Effects {
                    evaluation: None,
                    pointer: PointerEffect::Unchanged,
                },
            })
        }
    }

    struct FakeVerifier {
        fail_on: Option<(Uuid, ImageReadError)>,
        events: Arc<Mutex<Vec<String>>>,
    }

    impl ImageVerifier for FakeVerifier {
        async fn verify_image(&self, image: ReadableImage) -> Result<(), ImageReadError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("verify:{}", image.object));
            if let Some((target, error)) = self.fail_on
                && target == image.object
            {
                return Err(error);
            }
            Ok(())
        }
    }

    fn make_image(n: u128) -> (LinkedImage, ReadableImage) {
        let asset = AssetId::from_uuid(Uuid::from_u128(n));
        let facts = ImageFacts {
            bytes: 42,
            width: 100,
            height: 80,
            digest: Sha256Digest([n as u8; 32]),
        };
        (
            LinkedImage {
                asset,
                width: facts.width,
                height: facts.height,
                bytes: facts.bytes,
            },
            ReadableImage {
                object: Uuid::from_u128(100 + n),
                facts,
            },
        )
    }

    let reviewer = ReviewActor::Moderator(admin());
    let case_id = CaseId::from_uuid(Uuid::from_u128(7));
    let version = CaseVersion::new(2).unwrap();
    let now = OffsetDateTime::UNIX_EPOCH;
    let two_images = RevisionImages::from_resolved(vec![make_image(1), make_image(2)]);

    // 1. Illustrated approval verifies every image strictly between snapshot read and commit.
    let store = FakeStore::new(Some(two_images.clone()), true);
    let verifier = FakeVerifier {
        fail_on: None,
        events: Arc::clone(&store.events),
    };
    let vink = Vink::new(store.clone());
    vink.conclude_work_case(
        reviewer,
        ConcludeWorkCase {
            case_id,
            expected_version: version,
            verdict: CaseVerdict::Approve,
            reason: None,
            now,
        },
        Some(&verifier),
    )
    .await
    .unwrap();
    assert_eq!(
        *store.events.lock().unwrap(),
        vec![
            "read_images".to_string(),
            format!("verify:{}", Uuid::from_u128(101)),
            format!("verify:{}", Uuid::from_u128(102)),
            "commit:Approve:2".to_string(),
        ]
    );
    assert_eq!(
        *store.last_verified.lock().unwrap(),
        Some(two_images.clone())
    );

    // 2. Failed verification reaches the locked refusal path without an approval proof.
    for error in [ImageReadError::Lost, ImageReadError::Unavailable] {
        let store = FakeStore::new(Some(two_images.clone()), true);
        let verifier = FakeVerifier {
            fail_on: Some((Uuid::from_u128(102), error)),
            events: Arc::clone(&store.events),
        };
        let err = Vink::new(store.clone())
            .conclude_work_case(
                reviewer,
                ConcludeWorkCase {
                    case_id,
                    expected_version: version,
                    verdict: CaseVerdict::Approve,
                    reason: None,
                    now,
                },
                Some(&verifier),
            )
            .await
            .unwrap_err();
        assert_eq!(
            err,
            ModerationActionError::Conflict("images_not_reviewable")
        );
        assert_eq!(
            *store.events.lock().unwrap(),
            vec![
                "read_images".to_string(),
                format!("verify:{}", Uuid::from_u128(101)),
                format!("verify:{}", Uuid::from_u128(102)),
                format!("refuse:{error:?}"),
            ],
            "failed image verification must never supply an approval proof"
        );
    }

    // 3. Absent storage skips pre-read and fails closed on illustrated approvals inside commit.
    let store = FakeStore::new(Some(two_images.clone()), true);
    let err = Vink::new(store.clone())
        .conclude_work_case::<FakeVerifier>(
            reviewer,
            ConcludeWorkCase {
                case_id,
                expected_version: version,
                verdict: CaseVerdict::Approve,
                reason: None,
                now,
            },
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        err,
        ModerationActionError::Conflict("images_not_reviewable")
    );
    assert_eq!(*store.events.lock().unwrap(), vec!["commit:Approve:0"]);

    // 4. Reject skips both image snapshot read and byte verification, even with a failing store.
    let store = FakeStore::new(Some(two_images.clone()), true);
    let verifier = FakeVerifier {
        fail_on: Some((Uuid::from_u128(101), ImageReadError::Lost)),
        events: Arc::clone(&store.events),
    };
    Vink::new(store.clone())
        .conclude_work_case(
            reviewer,
            ConcludeWorkCase {
                case_id,
                expected_version: version,
                verdict: CaseVerdict::Reject,
                reason: Some(reason("Không đạt")),
                now,
            },
            Some(&verifier),
        )
        .await
        .unwrap();
    assert_eq!(*store.events.lock().unwrap(), vec!["commit:Reject:0"]);

    // 5. Text-only / ineligible pre-read (`Ok(None)`) skips storage I/O and reaches commit so
    //    authoritative refusals (MOD-12 requeue, standing fence, case_closed) run unchanged.
    let mut store = FakeStore::new(None, false);
    store.commit_error = Some(ModerationActionError::Suspended);
    let verifier = FakeVerifier {
        fail_on: Some((Uuid::from_u128(101), ImageReadError::Lost)),
        events: Arc::clone(&store.events),
    };
    let err = Vink::new(store.clone())
        .conclude_work_case(
            reviewer,
            ConcludeWorkCase {
                case_id,
                expected_version: version,
                verdict: CaseVerdict::Approve,
                reason: None,
                now,
            },
            Some(&verifier),
        )
        .await
        .unwrap_err();
    assert_eq!(err, ModerationActionError::Suspended);
    assert_eq!(
        *store.events.lock().unwrap(),
        vec!["read_images", "commit:Approve:0"]
    );

    // 6. A classified rejection kind on Approve is refused before any read or storage I/O.
    let store = FakeStore::new(Some(two_images), true);
    let verifier = FakeVerifier {
        fail_on: None,
        events: Arc::clone(&store.events),
    };
    let classified = DecisionReason::parse("Sai loại")
        .unwrap()
        .classified(Some(WorkRejectionKind::Editorial));
    let err = Vink::new(store.clone())
        .conclude_work_case(
            reviewer,
            ConcludeWorkCase {
                case_id,
                expected_version: version,
                verdict: CaseVerdict::Approve,
                reason: Some(classified),
                now,
            },
            Some(&verifier),
        )
        .await
        .unwrap_err();
    assert_eq!(err, ModerationActionError::ValidationFailed("reason_kind"));
    assert!(store.events.lock().unwrap().is_empty());
}
