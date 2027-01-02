//! PostgreSQL integration tests for work review levels and bot publication guards (#1282, MOD-17).
//!
//! Covers AC-01..AC-06 and AC-08 against real PostgreSQL triggers, locks, and worker paths.

use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;
use vink_app::application::Vink;
use vink_app::application::publication::AuthorPublicationError;
use vink_app::domain::document::DocumentData;
use vink_app::domain::ids::{CaseId, PrincipalId, RevisionId, WorkId};
use vink_app::domain::moderation::authority::{
    GrantScope, GrantSpec, Grantee, ReviewActor, ReviewCapability,
};
use vink_app::domain::moderation::automation::{
    AutomationChange, AutomationMode, AutomationVersion, EvaluatorReadiness, WorkReviewPolicy,
};
use vink_app::domain::moderation::case::{CaseVerdict, CaseVersion};
use vink_app::domain::moderation::{DecisionReason, ReviewLevel};
use vink_app::domain::principal::PenName;
use vink_app::persistence::evaluation::{
    AnsweredBy, JobOutcome, claim_job, finish_answered_job, submitted_text,
};
use vink_app::persistence::moderation::{
    add_admin_seat, change_automation, conclude_case, create_moderation_grant,
};
use vink_app::persistence::{MIGRATOR, PgStore, SchemaState, bot, migrate};

use super::*;
use vink_app::application::moderation::{ModerationActionError, WorkCorrection};
use vink_app::domain::moderation::{AdminVerdict, DecisionVersion, WorkEvaluatorAnswer};
use vink_app::persistence::moderation::{CaseCommand, case_command, open_intervention_case};

/// A pre-06E appeal must still respect the Admin and suspension fences. The live writer
/// refuses new appeals by bots, so seed this historical row from the exact stored rejection.
async fn legacy_bot_appeal(
    pool: &PgPool,
    work: WorkId,
    rev: RevisionId,
) -> vink_app::domain::ids::AppealId {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO work_appeals(id, work_id, revision_id, decision_version, content_digest,
                                   appellant_id, decided_by, moderator_id)
         SELECT $3, m.work_id, m.revision_id, m.decision_version, r.content_hash,
                w.owner_id, 'moderator', m.admin_actor
           FROM work_revision_moderation m JOIN works w ON w.id = m.work_id
           JOIN revisions r ON r.id = m.revision_id AND r.work_id = m.work_id
          WHERE m.work_id = $1 AND m.revision_id = $2 AND m.moderation = 'rejected'
            AND m.provenance_kind = 'moderator'
         RETURNING id",
    )
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .bind(Uuid::now_v7())
    .fetch_one(pool)
    .await
    .unwrap();
    vink_app::domain::ids::AppealId::from_uuid(id)
}

#[path = "admin_cases.rs"]
pub(crate) mod admin_cases;
#[path = "commit_boundary.rs"]
mod commit_boundary;
#[path = "editorial.rs"]
mod editorial;
#[path = "suspended_bot.rs"]
mod suspended_bot;

const DOWN: &str =
    include_str!("../../../migrations-rollback/20270112000000_work_review_level.down.sql");

pub(crate) async fn create_bot(pool: &PgPool, name: &str) -> PrincipalId {
    bot::create(
        &PgStore::new(pool.clone()),
        Uuid::now_v7(),
        &PenName::parse(name).unwrap(),
    )
    .await
    .unwrap()
    .bound
    .principal
}

async fn create_member(pool: &PgPool, name: &str) -> PrincipalId {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, $2)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    PrincipalId::from_uuid(id)
}

pub(crate) async fn setup_admin_and_moderator(pool: &PgPool) -> (PrincipalId, PrincipalId) {
    let admin = create_member(pool, "Admin kiểm thử #1282");
    let moderator = create_member(pool, "Mod kiểm thử #1282");
    let (admin, moderator) = (admin.await, moderator.await);
    let mut conn = pool.acquire().await.unwrap();
    add_admin_seat(&mut conn, "test-1282", admin, Some("AC test #1282"))
        .await
        .unwrap();
    drop(conn);
    create_moderation_grant(
        pool,
        admin,
        GrantSpec {
            grantee: Grantee::Principal(moderator),
            capability: ReviewCapability::Moderator,
            scope: GrantScope::Global,
            expires_at: None,
        },
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    (admin, moderator)
}

async fn draft_and_snapshot(
    vink: &Vink<PgStore>,
    owner: PrincipalId,
    work: Option<WorkId>,
    draft_version: i64,
    title: &str,
    body: &str,
    key: &str,
) -> (WorkId, RevisionId) {
    let doc_data = DocumentData {
        format: "markdown".into(),
        source: format!("# {title}\n\n{body}"),
    };
    let work = match work {
        Some(work) => {
            vink.save_draft(
                Some(owner),
                vink_app::application::SaveDraft {
                    work_id: work,
                    expected_version: draft_version,
                    title: None,
                    document: doc_data,
                },
            )
            .await
            .unwrap();
            work
        }
        None => {
            vink.create_draft(Some(owner), WorkId::from_uuid(Uuid::now_v7()), doc_data)
                .await
                .unwrap()
                .work_id
        }
    };
    let expected_draft = if draft_version == 0 {
        1
    } else {
        draft_version + 1
    };
    let meta_version: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT version FROM work_draft_metadata WHERE work_id = $1), 1)",
    )
    .bind(work.as_uuid())
    .fetch_one(vink.store().pool())
    .await
    .unwrap();
    let snap = vink
        .capture_snapshot(Some(owner), work, key, expected_draft, meta_version)
        .await
        .unwrap();
    (work, snap.revision_id)
}

pub(crate) async fn open_case_id(pool: &PgPool, work: WorkId, revision: RevisionId) -> CaseId {
    let id: Uuid = sqlx::query_scalar(
        "SELECT id FROM moderation_cases
          WHERE work_id = $1 AND revision_id = $2
            AND state IN ('queued', 'claimed', 'escalated')
            AND subject_kind = 'work_revision'",
    )
    .bind(work.as_uuid())
    .bind(revision.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap();
    CaseId::from_uuid(id)
}

pub(crate) async fn claim(pool: &PgPool, actor: ReviewActor, case: CaseId) -> CaseVersion {
    case_command(
        pool,
        actor,
        case,
        CaseVersion::FIRST,
        CaseCommand::Claim,
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap()
    .version()
}

async fn active_job_count(pool: &PgPool, work: WorkId) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM work_evaluation_jobs
          WHERE work_id = $1 AND state IN ('open', 'leased')",
    )
    .bind(work.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn work_min_level(pool: &PgPool, work: WorkId) -> String {
    sqlx::query_scalar("SELECT min_review_level FROM work_publications WHERE work_id = $1")
        .bind(work.as_uuid())
        .fetch_one(pool)
        .await
        .unwrap()
}

/// AC-01: Under mock, hybrid, manual, and OpenAI modes, bot submissions always open one
/// `human_policy` case, open zero evaluator jobs, never call OpenAI, and never auto-publish.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn bot_submissions_always_queue_for_humans_across_all_modes(pool: PgPool) {
    let (admin, _) = setup_admin_and_moderator(&pool).await;
    let fake = FakeOpenAi::start(StatusCode::OK, false).await;

    let modes = [
        ("mock", EvaluatorReadiness::Mock536, WorkReviewPolicy::Ai),
        (
            "hybrid",
            EvaluatorReadiness::Mock536,
            WorkReviewPolicy::Hybrid,
        ),
        (
            "manual",
            EvaluatorReadiness::NotConfigured,
            WorkReviewPolicy::Human,
        ),
        (
            "openai",
            EvaluatorReadiness::OpenAiUnqualified,
            WorkReviewPolicy::Ai,
        ),
    ];

    for (label, readiness, policy) in modes {
        let cur_ver: i64 =
            sqlx::query_scalar("SELECT version FROM moderation_automation_state WHERE id = 1")
                .fetch_one(&pool)
                .await
                .unwrap();
        let cur_policy: String = sqlx::query_scalar(
            "SELECT work_review_policy FROM moderation_automation_state WHERE id = 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if cur_policy != policy.as_str() {
            change_automation(
                &pool,
                admin,
                AutomationVersion::new(cur_ver).unwrap(),
                AutomationChange::WorkReviewPolicy(policy),
                Some(DecisionReason::parse(&format!("Đặt mode {label}")).unwrap()),
                Some(OffsetDateTime::now_utc() + time::Duration::minutes(5)),
                readiness,
            )
            .await
            .unwrap();
        }
        let vink = Vink::new(PgStore::new(pool.clone()).with_evaluator(readiness));
        for level in [ReviewLevel::Moderator, ReviewLevel::Admin] {
            let bot = create_bot(&pool, "Bot AC-01").await;
            let (work, rev) = draft_and_snapshot(
                &vink,
                bot,
                None,
                0,
                &format!("Bài {label} {}", level.as_str()),
                "Nội dung bài bot.",
                &format!("snap-{label}-{}", level.as_str()),
            )
            .await;
            let outcome = vink
                .request_public_with_level(
                    Some(bot),
                    work,
                    &format!("sub-{label}-{}", level.as_str()),
                    rev,
                    1,
                    level,
                )
                .await
                .unwrap();
            assert!(outcome.ticket.is_none(), "{label} {}", level.as_str());
            assert_eq!(active_job_count(&pool, work).await, 0);
            assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
            assert_eq!(case_origins(&pool, rev.as_uuid()).await, ["human_policy"]);
            assert_eq!(work_min_level(&pool, work).await, level.as_str());
        }
        let _ = fake.pass(&pool).await;
    }
    assert_eq!(fake.calls(), 0);
}

/// AC-02: Legacy open or leased bot jobs are closed, never disclose text, ignore late verdicts
/// (including timeout/retryable), and are drained when automation is re-enabled.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn legacy_bot_jobs_never_run_send_text_or_retry(pool: PgPool) {
    let (admin, _) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot AC-02").await;
    let fake = FakeOpenAi::start(StatusCode::OK, false).await;
    let vink =
        Vink::new(PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::OpenAiUnqualified));
    let (work, rev) = draft_and_snapshot(
        &vink,
        bot,
        None,
        0,
        "Bài bot job cũ",
        "Nội dung không được gửi đi.",
        "snap-ac02",
    )
    .await;
    vink.request_public_with_level(Some(bot), work, "sub-ac02", rev, 1, ReviewLevel::Moderator)
        .await
        .unwrap();

    let digest: String = sqlx::query_scalar("SELECT content_hash FROM revisions WHERE id = $1")
        .bind(rev.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    let job_open = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO work_evaluation_jobs
             (id, work_id, revision_id, content_digest, policy_version, state,
              claim_generation, attempts, max_attempts, scenario)
         VALUES ($1, $2, $3, $4, 1, 'open', 0, 0, 3, 'openai_moderation')",
    )
    .bind(job_open)
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .bind(&digest)
    .execute(&pool)
    .await
    .unwrap();

    // claim_job drains the open bot job instead of leasing it.
    assert!(
        claim_job(&pool, "w1", 30, Some("approve"))
            .await
            .unwrap()
            .is_none()
    );
    let state: String = sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE id = $1")
        .bind(job_open)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "rerouted");

    // Simulate a job already leased before upgrade.
    let job_leased = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO work_evaluation_jobs
             (id, work_id, revision_id, content_digest, policy_version, state,
              claim_generation, attempts, max_attempts, claimed_by, lease_expires_at, scenario)
         VALUES ($1, $2, $3, $4, 1, 'leased', 1, 1, 3, 'w-old', now() + interval '5 minutes', 'openai_moderation')",
    )
    .bind(job_leased)
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .bind(&digest)
    .execute(&pool)
    .await
    .unwrap();
    let claim = vink_app::persistence::evaluation::ClaimedJob {
        id: job_leased,
        work_id: work.as_uuid(),
        revision_id: rev.as_uuid(),
        policy_version: 1,
        content_digest: digest.clone(),
        claim_generation: 1,
        attempts: 1,
        max_attempts: 3,
        scenario: Some("openai_moderation".into()),
    };
    assert!(
        submitted_text(&pool, "w-old", &claim)
            .await
            .unwrap()
            .is_none()
    );
    // The view can still check submission metadata. A full revision load now
    // fails, so this catches a worker that reads the manuscript before refusing.
    sqlx::query("ALTER TABLE revisions RENAME COLUMN document TO unavailable_document")
        .execute(&pool)
        .await
        .unwrap();
    let approval =
        WorkEvaluatorAnswer::from_json(r#"{"verdict":"approve","message":"Bài đủ điều kiện."}"#);
    assert!(matches!(approval, WorkEvaluatorAnswer::Approved(_)));
    for answer in [
        WorkEvaluatorAnswer::Timeout,
        WorkEvaluatorAnswer::ProviderError,
        approval,
    ] {
        sqlx::query("UPDATE work_evaluation_jobs SET state='leased', lease_expires_at=now()+interval '5 minutes' WHERE id=$1")
        .bind(job_leased).execute(&pool).await.unwrap();
        let outcome = finish_answered_job(
            &pool,
            "w-old",
            &claim,
            Some(answer),
            AnsweredBy::Provider {
                model: "omni-moderation-latest",
            },
            0,
        )
        .await
        .unwrap();
        assert_eq!(outcome, JobOutcome::Rerouted);
        assert_eq!(active_job_count(&pool, work).await, 0);
        assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
        assert_eq!(fake.calls(), 0);

        assert_eq!(case_origins(&pool, rev.as_uuid()).await, ["human_policy"]);
    }
    sqlx::query("ALTER TABLE revisions RENAME COLUMN unavailable_document TO document")
        .execute(&pool)
        .await
        .unwrap();
    // Simulate a restart before the lease expires. The worker must revoke it now.
    sqlx::query("UPDATE work_evaluation_jobs SET state='leased', lease_expires_at=now()+interval '1 hour' WHERE id=$1")
        .bind(job_leased).execute(&pool).await.unwrap();
    assert!(fake.pass(&pool).await.is_none());
    assert_eq!(active_job_count(&pool, work).await, 0);
    assert_eq!(fake.calls(), 0);
    assert_eq!(
        finish_answered_job(
            &pool,
            "w-old",
            &claim,
            Some(WorkEvaluatorAnswer::ProviderError),
            AnsweredBy::Script,
            0
        )
        .await
        .unwrap(),
        JobOutcome::Stale
    );

    // Pause then re-enable automation: a fresh legacy open bot job is drained in the same commit.
    let job_re = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO work_evaluation_jobs
             (id, work_id, revision_id, content_digest, policy_version, state,
              claim_generation, attempts, max_attempts, scenario)
         VALUES ($1, $2, $3, $4, 1, 'open', 0, 0, 3, 'approve')",
    )
    .bind(job_re)
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .bind(&digest)
    .execute(&pool)
    .await
    .unwrap();
    let ver: i64 =
        sqlx::query_scalar("SELECT version FROM moderation_automation_state WHERE id = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    for (version, stop, resume) in [
        (
            ver,
            AutomationChange::Mode(AutomationMode::Paused),
            AutomationChange::Mode(AutomationMode::Enabled),
        ),
        (
            ver + 2,
            AutomationChange::WorkReviewPolicy(WorkReviewPolicy::Human),
            AutomationChange::WorkReviewPolicy(WorkReviewPolicy::Ai),
        ),
    ] {
        change_automation(
            &pool,
            admin,
            AutomationVersion::new(version).unwrap(),
            stop,
            Some(DecisionReason::parse("Tạm dừng thử").unwrap()),
            Some(OffsetDateTime::now_utc() + time::Duration::minutes(5)),
            EvaluatorReadiness::Mock536,
        )
        .await
        .unwrap();
        sqlx::query("UPDATE work_evaluation_jobs SET state = 'open' WHERE id = $1")
            .bind(job_re)
            .execute(&pool)
            .await
            .unwrap();
        change_automation(
            &pool,
            admin,
            AutomationVersion::new(version + 1).unwrap(),
            resume,
            Some(DecisionReason::parse("Bật lại thử").unwrap()),
            Some(OffsetDateTime::now_utc() + time::Duration::minutes(5)),
            EvaluatorReadiness::Mock536,
        )
        .await
        .unwrap();
        assert_eq!(active_job_count(&pool, work).await, 0);
        assert_eq!(case_origins(&pool, rev.as_uuid()).await, ["human_policy"]);
    }
}

/// AC-03: Once a work reaches `admin`, rejecting, making private, adding revisions, or requesting
/// `moderator` never lowers it; direct SQL downgrade fails with 23514; sibling work stays `moderator`.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn work_review_level_is_monotonic_per_work_even_under_direct_sql(pool: PgPool) {
    let (admin, _) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot AC-03").await;
    let vink = Vink::new(PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::Mock536));

    let (work_a, rev_a1) =
        draft_and_snapshot(&vink, bot, None, 0, "Bài A", "Bản 1.", "test-snap-a1").await;
    let (work_b, rev_b1) =
        draft_and_snapshot(&vink, bot, None, 0, "Bài B", "Bản 1.", "test-snap-b1").await;
    vink.request_public_with_level(
        Some(bot),
        work_a,
        "test-sub-a1",
        rev_a1,
        1,
        ReviewLevel::Admin,
    )
    .await
    .unwrap();
    advance_bot_day(&pool).await;
    vink.request_public_with_level(
        Some(bot),
        work_b,
        "test-sub-b1",
        rev_b1,
        1,
        ReviewLevel::Moderator,
    )
    .await
    .unwrap();
    assert_eq!(work_min_level(&pool, work_a).await, "admin");
    assert_eq!(work_min_level(&pool, work_b).await, "moderator");

    let case_a1 = open_case_id(&pool, work_a, rev_a1).await;
    conclude_case(
        &pool,
        ReviewActor::Admin(admin),
        case_a1,
        claim(&pool, ReviewActor::Admin(admin), case_a1).await,
        CaseVerdict::Reject,
        Some(DecisionReason::parse("Từ chối bản 1").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    assert_eq!(work_min_level(&pool, work_a).await, "admin");

    vink.set_private(Some(bot), work_a, "test-priv-a", 2)
        .await
        .unwrap();
    assert_eq!(work_min_level(&pool, work_a).await, "admin");

    let (_, rev_a2) = draft_and_snapshot(
        &vink,
        bot,
        Some(work_a),
        1,
        "Bài A",
        "Bản 2.",
        "test-snap-a2",
    )
    .await;
    vink.request_public_with_level(
        Some(bot),
        work_a,
        "test-sub-a2",
        rev_a2,
        3,
        ReviewLevel::Moderator,
    )
    .await
    .unwrap();
    assert_eq!(work_min_level(&pool, work_a).await, "admin");
    assert_eq!(work_min_level(&pool, work_b).await, "moderator");

    let delete = sqlx::query("DELETE FROM work_publications WHERE work_id=$1")
        .bind(work_a.as_uuid())
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        delete.as_database_error().unwrap().constraint(),
        Some("work_publications_min_review_level_monotonic")
    );
    let err = sqlx::query(
        "UPDATE work_publications SET min_review_level = 'moderator' WHERE work_id = $1",
    )
    .bind(work_a.as_uuid())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().constraint(),
        Some("work_publications_min_review_level_monotonic")
    );
}

/// AC-05 & AC-06: Moderator cannot approve an Admin-level work, direct SQL cannot publish an
/// under-level revision, and resubmitting a readable Moderator-approved revision after the work
/// rises to Admin returns ReviewLevelRequiresNewRevision while keeping Reader serving r1.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn pointer_guards_and_choice_04_protect_published_revisions(pool: PgPool) {
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot AC-05-06").await;
    let vink = Vink::new(PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::Mock536));
    let app = app(&pool).await;

    let (work, r1) =
        draft_and_snapshot(&vink, bot, None, 0, "Bài A", "Nội dung r1.", "test-snap-r1").await;
    let sub1 = vink
        .request_public_with_level(
            Some(bot),
            work,
            "test-sub-r1",
            r1,
            1,
            ReviewLevel::Moderator,
        )
        .await
        .unwrap();
    let case1 = open_case_id(&pool, work, r1).await;
    conclude_case(
        &pool,
        ReviewActor::Moderator(moderator),
        case1,
        claim(&pool, ReviewActor::Moderator(moderator), case1).await,
        CaseVerdict::Approve,
        Some(DecisionReason::parse("Duyệt r1").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(r1.as_uuid())
    );

    // Submit r2 at Admin -> work rises to Admin while r1 stays readable.
    let (_, r2) = draft_and_snapshot(
        &vink,
        bot,
        Some(work),
        1,
        "Bài A",
        "Nội dung r2.",
        "test-snap-r2",
    )
    .await;
    let sub2 = vink
        .request_public_with_level(
            Some(bot),
            work,
            "test-sub-r2",
            r2,
            sub1.generation.get(),
            ReviewLevel::Admin,
        )
        .await
        .unwrap();

    // Moderator cannot approve r2.
    let case2 = open_case_id(&pool, work, r2).await;
    let actor = ReviewActor::Moderator(moderator);
    assert!(matches!(
        case_command(
            &pool,
            actor,
            case2,
            CaseVersion::FIRST,
            CaseCommand::Claim,
            OffsetDateTime::now_utc()
        )
        .await,
        Err(ModerationActionError::NotFound)
    ));
    assert!(matches!(
        conclude_case(
            &pool,
            actor,
            case2,
            CaseVersion::FIRST,
            CaseVerdict::Approve,
            None,
            OffsetDateTime::now_utc()
        )
        .await,
        Err(ModerationActionError::NotFound)
    ));

    // Direct SQL cannot point publications at unapproved r2.
    let sql_err = sqlx::query("UPDATE publications SET revision_id = $2 WHERE work_id = $1")
        .bind(work.as_uuid())
        .bind(r2.as_uuid())
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        sql_err.as_database_error().unwrap().constraint(),
        Some("publications_review_level_check")
    );

    let (before_status, before) = reader_status(&app, work.as_uuid()).await;
    assert_eq!(before_status, StatusCode::OK);
    assert_eq!(before["status"], "published");
    // AC-06 (CHOICE-04 A): resubmitting readable r1 on Admin work returns clear error and keeps Reader on r1.
    let err = vink
        .request_public_with_level(
            Some(bot),
            work,
            "resub-r1",
            r1,
            sub2.generation.get(),
            ReviewLevel::Moderator,
        )
        .await
        .unwrap_err();
    assert_eq!(err, AuthorPublicationError::ReviewLevelRequiresNewRevision);
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(r1.as_uuid())
    );
    let (status, _, body) = call(
        &app,
        "GET",
        &reader_read_path(work.as_uuid()),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body), before);

    // Q5: withdrawing r1 must not clear the newer intent or touch its case.
    let intervention = open_intervention_case(&pool, actor, work, r1, OffsetDateTime::now_utc())
        .await
        .unwrap();
    conclude_case(
        &pool,
        actor,
        intervention,
        claim(&pool, actor, intervention).await,
        CaseVerdict::Reject,
        Some(DecisionReason::parse("Thu hồi bản đang đọc").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    assert_eq!(open_case_id(&pool, work, r2).await, case2);
    let taken = case_command(
        &pool,
        ReviewActor::Admin(admin),
        case2,
        CaseVersion::FIRST,
        CaseCommand::TakeOver(DecisionReason::parse("Nhận ca cần Admin").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    // Admin rejects r2.
    conclude_case(
        &pool,
        ReviewActor::Admin(admin),
        case2,
        taken.version(),
        CaseVerdict::Reject,
        Some(DecisionReason::parse("Từ chối r2").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
}

/// AC-08: Existing works migrate to `automatic`, older migrator reports `Diverged`, and rollback
/// succeeds only before any non-automatic level is stored.
#[sqlx::test(migrations = false)]
async fn migration_defaults_existing_works_flags_old_binary_and_refuses_unsafe_backout(
    pool: PgPool,
) {
    let prior_migrations = MIGRATOR
        .iter()
        .filter(|m| m.version < WORK_REVIEW_LEVEL_MIGRATION)
        .cloned()
        .collect();
    let prior = sqlx::migrate::Migrator::with_migrations(prior_migrations);
    vink_store_postgres::migrate(&pool, &prior).await.unwrap();
    seed(&pool).await;

    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            WORK_REVIEW_LEVEL_MIGRATION,
            PUBLIC_AUTHOR_ACCOUNT_KIND_MIGRATION,
            WORK_REJECTION_KIND_MIGRATION,
            BOT_SUBMISSION_MIGRATION,
            ANALYTICS_MEMBERS_MIGRATION,
            REPORT_CONTENT_CHANGED_MIGRATION,
            ESCALATED_REPORT_STATUS_MIGRATION,
            SKETCHES_MIGRATION,
        ]
    );
    assert_eq!(
        work_min_level(&pool, WorkId::from_uuid(dev_seed::SAMPLE_WORK)).await,
        "automatic"
    );
    assert_eq!(
        vink_store_postgres::schema_state(&pool, &prior)
            .await
            .unwrap(),
        SchemaState::Diverged(vink_store_postgres::Divergence::Unknown {
            version: WORK_REVIEW_LEVEL_MIGRATION
        })
    );

    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [WORK_REVIEW_LEVEL_MIGRATION]
    );

    sqlx::query("UPDATE work_publications SET min_review_level = 'moderator' WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let err = sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().message(),
        "rollback would drop recorded non-automatic work review levels"
    );
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    drop(conn);
    let applied: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM _sqlx_migrations WHERE version = $1 AND success)",
    )
    .bind(WORK_REVIEW_LEVEL_MIGRATION)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(applied);
}

/// Hold the canonical work row until the two independent production transactions
/// are actually waiting. pg_stat_activity is sampled in separate transactions.
async fn wait_on_work(pool: &PgPool, count: i64) {
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
               WHERE datname=current_database() AND wait_event_type='Lock'
                 AND query LIKE '%FROM work_publications WHERE work_id%FOR UPDATE%'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if blocked >= count {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("authors and moderators share the work publication lock");
}

async fn ordered_race<A, B>(
    pool: &PgPool,
    work: WorkId,
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
) -> (A, B) {
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT work_id FROM work_publications WHERE work_id=$1 FOR UPDATE")
        .bind(work.as_uuid())
        .fetch_one(&mut *gate)
        .await
        .unwrap();
    let (a, b, ()) = tokio::join!(
        first,
        async {
            wait_on_work(pool, 1).await;
            second.await
        },
        async {
            wait_on_work(pool, 2).await;
            gate.commit().await.unwrap();
        }
    );
    (a, b)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_levels_fence_stale_commands_and_preserve_admin_on_retry(pool: PgPool) {
    let vink = Vink::new(PgStore::new(pool.clone()));
    for (first, second) in [
        (ReviewLevel::Admin, ReviewLevel::Moderator),
        (ReviewLevel::Moderator, ReviewLevel::Admin),
    ] {
        let bot = create_bot(&pool, "Bot đồng thời").await;
        let (work, rev) = draft_and_snapshot(
            &vink,
            bot,
            None,
            0,
            "Bài đua mức",
            "Bản đang chờ.",
            "race-snapshot",
        )
        .await;
        let sub = vink
            .request_public_with_level(
                Some(bot),
                work,
                "first-submit",
                rev,
                1,
                ReviewLevel::Moderator,
            )
            .await
            .unwrap();
        assert_eq!(work_min_level(&pool, work).await, "moderator");
        assert!(sub.ticket.is_none());
        assert!(
            vink.request_public_with_level(
                Some(bot),
                work,
                "first-submit",
                rev,
                1,
                ReviewLevel::Moderator
            )
            .await
            .unwrap()
            .replayed
        );
        assert_eq!(
            vink.request_public_with_level(
                Some(bot),
                work,
                "first-submit",
                rev,
                1,
                ReviewLevel::Admin
            )
            .await
            .unwrap_err(),
            AuthorPublicationError::KeyReused
        );
        let (one, two) = ordered_race(
            &pool,
            work,
            vink.request_public_with_level(Some(bot), work, "race-first", rev, 2, first),
            vink.request_public_with_level(Some(bot), work, "race-second", rev, 2, second),
        )
        .await;
        let generation = one.unwrap().generation.get();
        assert_eq!(
            two.unwrap_err(),
            AuthorPublicationError::Stale {
                current_generation: generation
            }
        );
        assert_eq!(
            vink.request_public_with_level(Some(bot), work, "race-first", rev, 2, second)
                .await
                .unwrap_err(),
            AuthorPublicationError::KeyReused
        );
        vink.request_public_with_level(Some(bot), work, "race-second", rev, generation, second)
            .await
            .unwrap();
        assert_eq!(work_min_level(&pool, work).await, "admin");
        assert_eq!(case_origins(&pool, rev.as_uuid()).await, ["human_policy"]);
        assert_eq!(active_job_count(&pool, work).await, 0);
        assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn admin_upgrade_races_a_claimed_moderator_in_both_orders(pool: PgPool) {
    let (_, moderator) = setup_admin_and_moderator(&pool).await;
    let actor = ReviewActor::Moderator(moderator);
    let vink = Vink::new(PgStore::new(pool.clone()));
    for upgrade_first in [true, false] {
        let bot = create_bot(&pool, "Bot tranh chấp").await;
        let (work, rev) = draft_and_snapshot(
            &vink,
            bot,
            None,
            0,
            "Bài đang xét",
            "Bản chờ người.",
            "claim-snapshot",
        )
        .await;
        vink.request_public_with_level(
            Some(bot),
            work,
            "claim-submit",
            rev,
            1,
            ReviewLevel::Moderator,
        )
        .await
        .unwrap();
        let case = open_case_id(&pool, work, rev).await;
        let claimed = claim(&pool, actor, case).await;
        let upgrade = vink.request_public_with_level(
            Some(bot),
            work,
            "claim-upgrade",
            rev,
            2,
            ReviewLevel::Admin,
        );
        let approve = conclude_case(
            &pool,
            actor,
            case,
            claimed,
            CaseVerdict::Approve,
            Some(DecisionReason::parse("Đã kiểm tra").unwrap()),
            OffsetDateTime::now_utc(),
        );
        if upgrade_first {
            let (up, verdict) = ordered_race(&pool, work, upgrade, approve).await;
            up.unwrap();
            assert!(matches!(verdict, Err(ModerationActionError::NotFound)));
            let rows: Vec<(Uuid, String, i64, bool)> = sqlx::query_as(
                "SELECT id, state, version,
                        claimed_by IS NULL AND claimed_basis_kind IS NULL AND claimed_basis_grant_id IS NULL
                 FROM moderation_cases WHERE work_id=$1 AND state IN ('queued','claimed','escalated')",
            ).bind(work.as_uuid()).fetch_all(&pool).await.unwrap();
            assert_eq!(
                rows,
                [(case.as_uuid(), "queued".into(), claimed.get() + 1, true)]
            );
            let history: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM work_revision_decision_history WHERE work_id=$1",
            )
            .bind(work.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(history, 1);
            assert_eq!(work_min_level(&pool, work).await, "admin");
            assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
        } else {
            let (verdict, up) = ordered_race(&pool, work, approve, upgrade).await;
            verdict.unwrap();
            assert_eq!(
                up.unwrap_err(),
                AuthorPublicationError::ReviewLevelRequiresNewRevision
            );
            assert_eq!(work_min_level(&pool, work).await, "moderator");
            assert_eq!(
                public_pointer(&pool, work.as_uuid()).await,
                Some(rev.as_uuid())
            );
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn appeals_and_corrections_require_admin_before_publishing_bot_work(pool: PgPool) {
    use vink_app::domain::moderation::appeal::AppealVerdict;
    use vink_app::persistence::{appeals, moderation::history::correct_work};
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    for appeal in [true, false] {
        let bot = create_bot(&pool, "Bot phúc tra").await;
        let (work, rev) = draft_and_snapshot(
            &vink,
            bot,
            None,
            0,
            "Bài kiểm tra",
            "Nội dung thử.",
            "staff-snapshot",
        )
        .await;
        let level = if appeal {
            ReviewLevel::Moderator
        } else {
            ReviewLevel::Admin
        };
        let actor = if appeal {
            ReviewActor::Moderator(moderator)
        } else {
            ReviewActor::Admin(admin)
        };
        vink.request_public_with_level(Some(bot), work, "staff-submit", rev, 1, level)
            .await
            .unwrap();
        let case = open_case_id(&pool, work, rev).await;
        conclude_case(
            &pool,
            actor,
            case,
            claim(&pool, actor, case).await,
            CaseVerdict::Reject,
            Some(DecisionReason::parse("Bác lần đầu").unwrap()),
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
        let expected = DecisionVersion::new(2).unwrap();
        let reason = DecisionReason::parse("Đã kiểm tra lại").unwrap();
        if appeal {
            let id = legacy_bot_appeal(&pool, work, rev).await;
            assert!(matches!(
                appeals::conclude(
                    &pool,
                    moderator,
                    id,
                    expected,
                    AppealVerdict::Reverse,
                    reason.clone()
                )
                .await,
                Err(ModerationActionError::Forbidden("not_admin"))
            ));
            assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
            appeals::conclude(&pool, admin, id, expected, AppealVerdict::Reverse, reason)
                .await
                .unwrap();
        } else {
            let correction = || WorkCorrection {
                work,
                revision: rev,
                expected,
                verdict: AdminVerdict::Approve,
                reason: reason.clone(),
            };
            let until = OffsetDateTime::now_utc() + time::Duration::minutes(5);
            assert!(matches!(
                correct_work(&pool, moderator, correction(), until).await,
                Err(ModerationActionError::Forbidden(_))
            ));
            assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
            correct_work(&pool, admin, correction(), until)
                .await
                .unwrap();
        }
        assert_eq!(
            public_pointer(&pool, work.as_uuid()).await,
            Some(rev.as_uuid())
        );
        assert_eq!(work_min_level(&pool, work).await, level.as_str());
        let provenance:String=sqlx::query_scalar("SELECT provenance_kind FROM work_revision_moderation WHERE work_id=$1 AND revision_id=$2").bind(work.as_uuid()).bind(rev.as_uuid()).fetch_one(&pool).await.unwrap();
        assert_eq!(provenance, "admin");
    }
}
