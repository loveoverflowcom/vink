//! Withdrawing the readable revision while a newer one waits (#1281, PUB-02, MOD-13): the target
//! follows the public pointer, never the author's latest intent, on both surfaces.

use super::*;
use vink_app::application::publication::AuthorPublicationError;
use vink_app::domain::ids::RevisionId;
use vink_app::persistence::evaluation::{JobOutcome, claim_job, finish_job};

const REASON: &str = "Vi phạm chính sách cộng đồng";
const READABLE_TITLE: &str = "Bản một đang công khai";
const WAITING_TITLE: &str = "Bản hai đang chờ";

struct Fixture {
    app: Router,
    vink: Vink<PgStore>,
    owner: Uuid,
    moderator: Uuid,
    admin: Uuid,
}

/// Three separate people: the author, an appointed Moderator and an Admin with a seat.
async fn fixture(pool: &PgPool) -> Fixture {
    let app = app(pool).await;
    let vink = seeded(pool).await;
    let moderator = Uuid::now_v7();
    insert_principal(pool, moderator, "Người duyệt thử").await;
    appoint(pool, moderator).await;
    grant_admin(pool, dev_seed::OTHER_PRINCIPAL).await;
    Fixture {
        app,
        vink,
        owner: dev_seed::SAMPLE_AUTHOR,
        moderator,
        admin: dev_seed::OTHER_PRINCIPAL,
    }
}

/// Submit r2 of a work [`publish_work`] just published: draft 2 -> 3, generation 2 -> 3.
async fn submit_second(vink: &Vink<PgStore>, owner: Uuid, work: WorkId) -> Uuid {
    let owner = Some(PrincipalId::from_uuid(owner));
    vink.save_draft(
        owner,
        save(work, 2, WAITING_TITLE, doc(&[&["Khổ thơ chưa ai đọc."]])),
    )
    .await
    .unwrap();
    let revision = vink
        .capture_snapshot(owner, work, &key(), 3, 1)
        .await
        .unwrap()
        .revision_id;
    vink.request_public(owner, work, &key(), revision, 2)
        .await
        .unwrap();
    revision.as_uuid()
}

async fn bind_scenario(pool: &PgPool, revision: Uuid, scenario: &str) {
    sqlx::query(
        "UPDATE work_evaluation_jobs SET scenario = $2 WHERE revision_id = $1 AND state = 'open'",
    )
    .bind(revision)
    .bind(scenario)
    .execute(pool)
    .await
    .unwrap();
}

async fn post_review(app: &Router, reviewer: ReviewActor, work: WorkId) -> (StatusCode, Value) {
    let prefix = match reviewer {
        ReviewActor::Moderator(_) => "/api/v1",
        ReviewActor::Admin(_) => "/api/v1/staff",
    };
    let (status, cache, body) = call(
        app,
        "GET",
        &format!("{prefix}/moderation/works/{work}/post-review"),
        Some(reviewer.principal().as_uuid()),
        None,
        None,
    )
    .await;
    assert_eq!(cache.as_deref(), Some("no-store"));
    (status, json(&body))
}

/// The command a reviewer builds from `post-review`, which must name exactly `readable`.
async fn pinned(app: &Router, reviewer: ReviewActor, work: WorkId, readable: Uuid) -> Value {
    let (status, mut command) = post_review(app, reviewer, work).await;
    assert_eq!(status, StatusCode::OK, "{command}");
    assert_eq!(command["expected_revision_id"], readable.to_string());
    command["reason"] = json!(REASON);
    command
}

async fn withdraw(
    app: &Router,
    reviewer: ReviewActor,
    work: WorkId,
    command: Value,
) -> (StatusCode, Value) {
    post_moderation(app, reviewer, &format!("works/{work}/unpublish"), command).await
}

/// Everything the waiting revision owns: intent and generation, decision, cases and jobs.
async fn waiting_facts(pool: &PgPool, work: WorkId, revision: Uuid) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'intent', (SELECT jsonb_build_array(audience, generation, intent_revision_id, intent_generation)
                         FROM work_publications WHERE work_id = $1),
            'decision', (SELECT to_jsonb(m) FROM work_revision_moderation m WHERE m.revision_id = $2),
            'history', (SELECT jsonb_agg(to_jsonb(h) ORDER BY h.decision_version)
                          FROM work_revision_decision_history h WHERE h.revision_id = $2),
            'cases', (SELECT jsonb_agg(to_jsonb(c) ORDER BY c.id)
                        FROM moderation_cases c WHERE c.revision_id = $2),
            'jobs', (SELECT jsonb_agg(to_jsonb(j) ORDER BY j.id)
                       FROM work_evaluation_jobs j WHERE j.revision_id = $2))",
    )
    .bind(work.as_uuid())
    .bind(revision)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Everything a withdrawal writes for the work: pointers, decisions, history and cases.
async fn review_facts(pool: &PgPool, work: WorkId) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'pointer', (SELECT to_jsonb(p) FROM publications p WHERE p.work_id = $1),
            'publication', (SELECT to_jsonb(wp) FROM work_publications wp WHERE wp.work_id = $1),
            'decisions', (SELECT jsonb_agg(to_jsonb(m) ORDER BY m.revision_id)
                            FROM work_revision_moderation m WHERE m.work_id = $1),
            'history', (SELECT count(*) FROM work_revision_decision_history WHERE work_id = $1),
            'cases', (SELECT jsonb_agg(to_jsonb(c) ORDER BY c.id)
                        FROM moderation_cases c WHERE c.work_id = $1))",
    )
    .bind(work.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn reader(app: &Router, work: WorkId) -> String {
    let (status, _, body) = call(
        app,
        "GET",
        &format!("/api/v1/works/{work}/reader"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// Readers get the review-withdrawn page and nothing about either revision; the author sees each
/// revision's own state, with the reason only on the withdrawn one.
async fn assert_withdrawn_beside_waiting(
    fx: &Fixture,
    work: WorkId,
    readable: Uuid,
    waiting: Uuid,
) {
    let page = reader(&fx.app, work).await;
    assert_eq!(json(&page)["status"], "review_withdrawn", "{page}");
    assert!(json(&page).get("document").is_none());
    for hidden in [WAITING_TITLE, "Khổ thơ chưa ai đọc.", REASON] {
        assert!(!page.contains(hidden), "{page}");
    }
    let (status, _, body) = call(
        &fx.app,
        "GET",
        &format!("/api/v1/works/{work}/publication/state"),
        Some(fx.owner),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let state = json(&body);
    assert_eq!(state["intent"]["revision_id"], waiting.to_string());
    assert!(state["pointer"].is_null(), "{body}");
    let revision = |id: Uuid| {
        state["revisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["revision_id"] == id.to_string())
            .cloned()
            .unwrap()
    };
    assert_eq!(revision(readable)["moderation"], "rejected");
    assert_eq!(revision(readable)["reason_message"], REASON);
    assert_eq!(revision(waiting)["moderation"], "pending");
    assert!(revision(waiting)["reason_message"].is_null(), "{body}");
}

/// AC-01, AC-02, AC-05 (#1281): r2 waits for the evaluator, then for a person. Each surface
/// withdraws r1 only, and approving r2 afterwards replaces the review-withdrawn page.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn withdrawing_the_readable_revision_keeps_the_waiting_one(pool: PgPool) {
    let fx = fixture(&pool).await;

    // Product Moderator, r2 waiting for the evaluator.
    let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
    let r2 = submit_second(&fx.vink, fx.owner, work).await;
    let before = waiting_facts(&pool, work, r2).await;
    assert_eq!(before["jobs"][0]["state"], "open");
    let command = pinned(&fx.app, community(fx.moderator), work, r1).await;
    let (status, body) = withdraw(&fx.app, community(fx.moderator), work, command).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(waiting_facts(&pool, work, r2).await, before);
    assert_withdrawn_beside_waiting(&fx, work, r1, r2).await;
    bind_scenario(&pool, r2, "approve").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    let page = json(&reader(&fx.app, work).await);
    assert_eq!(page["status"], "published");
    assert_eq!(page["revision_id"], r2.to_string());

    // Staff Admin, r2 waiting for a person because automation is paused.
    let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
    let (status, _, body) = call(
        &fx.app,
        "POST",
        "/api/v1/staff/moderation/automation/mode",
        Some(fx.admin),
        Some(ORIGIN),
        Some(json!({"expected_version": 1, "mode": "paused", "reason": "Bảo trì"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let r2 = submit_second(&fx.vink, fx.owner, work).await;
    let before = waiting_facts(&pool, work, r2).await;
    assert_eq!(before["cases"][0]["state"], "queued");
    let command = pinned(&fx.app, staff(fx.admin), work, r1).await;
    let (status, body) = withdraw(&fx.app, staff(fx.admin), work, command).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(waiting_facts(&pool, work, r2).await, before);
    assert_withdrawn_beside_waiting(&fx, work, r1, r2).await;
    let case = before["cases"][0]["id"].as_str().unwrap();
    for (step, payload) in [
        ("claim", json!({"expected_version": 1})),
        (
            "conclude",
            json!({"expected_version": 2, "verdict": "approved"}),
        ),
    ] {
        let (status, body) = post_moderation(
            &fx.app,
            staff(fx.admin),
            &format!("works/cases/{case}/{step}"),
            payload,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{step}: {body}");
    }
    let page = json(&reader(&fx.app, work).await);
    assert_eq!(page["status"], "published");
    assert_eq!(page["revision_id"], r2.to_string());
}

/// AC-03 (#1281): both writers wait on the same pointer, in a fixed order. r2 is public at the end
/// either way, and a command pinned to r1 never touches it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn withdrawal_races_the_approval_of_the_waiting_revision(pool: PgPool) {
    let fx = fixture(&pool).await;
    for approval_first in [true, false] {
        let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
        let r2 = submit_second(&fx.vink, fx.owner, work).await;
        bind_scenario(&pool, r2, "approve").await;
        let command = pinned(&fx.app, community(fx.moderator), work, r1).await;

        let mut gate = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM publications WHERE work_id = $1 FOR UPDATE")
            .bind(work.as_uuid())
            .execute(&mut *gate)
            .await
            .unwrap();
        let approve = {
            let pool = pool.clone();
            async move { EvaluationWorker::run_once(&pool, "race").await.unwrap() }
        };
        let withdrawal = {
            let (app, moderator) = (fx.app.clone(), community(fx.moderator));
            async move { withdraw(&app, moderator, work, command).await }
        };
        let (approving, withdrawing) = if approval_first {
            let approving = tokio::spawn(approve);
            wait_blocked(&pool, 1).await;
            let withdrawing = tokio::spawn(withdrawal);
            wait_blocked(&pool, 2).await;
            (approving, withdrawing)
        } else {
            let withdrawing = tokio::spawn(withdrawal);
            wait_blocked(&pool, 1).await;
            let approving = tokio::spawn(approve);
            wait_blocked(&pool, 2).await;
            (approving, withdrawing)
        };
        gate.commit().await.unwrap();
        assert!(approving.await.unwrap());
        let (status, body) = withdrawing.await.unwrap();

        let (r1_decision, r1_versions) = if approval_first {
            assert_eq!(status, StatusCode::CONFLICT, "{body}");
            ("approved", 2)
        } else {
            assert_eq!(status, StatusCode::OK, "{body}");
            ("rejected", 3)
        };
        let decision: (String, i64) = sqlx::query_as(
            "SELECT moderation, decision_version FROM work_revision_moderation WHERE revision_id = $1",
        )
        .bind(r1)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(decision, (r1_decision.to_owned(), r1_versions));
        let page = json(&reader(&fx.app, work).await);
        assert_eq!(page["status"], "published");
        assert_eq!(page["revision_id"], r2.to_string());
    }
}

/// AC-04, AC-06 (#1281): recusal, a spent budget and an open intervention case still refuse, two
/// reviewers withdraw once, and nothing is written after the author made the work private or
/// deleted it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn withdrawal_beside_a_waiting_revision_keeps_every_refusal(pool: PgPool) {
    let fx = fixture(&pool).await;
    grant_admin(&pool, fx.owner).await;
    // Publish every work first: `publish_work` runs the oldest open job, which must be its own.
    let mut published = Vec::new();
    for _ in 0..4 {
        published.push(publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await);
    }
    let [raced, intervened, made_private, deleted] = published[..] else {
        unreachable!("four works were published")
    };

    let (work, r1) = raced;
    let r2 = submit_second(&fx.vink, fx.owner, work).await;
    let command = pinned(&fx.app, community(fx.moderator), work, r1).await;
    let before = review_facts(&pool, work).await;
    assert_eq!(
        post_review(&fx.app, staff(fx.owner), work).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, body) = withdraw(&fx.app, staff(fx.owner), work, command.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "moderator_recused");
    let mut waiting_target = command.clone();
    waiting_target["expected_revision_id"] = json!(r2);
    waiting_target["expected_decision_version"] = json!(1);
    assert_eq!(
        withdraw(&fx.app, community(fx.moderator), work, waiting_target)
            .await
            .0,
        StatusCode::CONFLICT,
        "a waiting revision is not a withdrawal target"
    );
    // Pin both adjacent windows so the assertion is stable at a minute boundary.
    sqlx::query(
        "INSERT INTO auth_rate_limits (bucket, network_key, window_start, window_seconds, hits)
         SELECT 'moderation.post_review', sha256(uuid_send($1)),
                to_timestamp(floor(extract(epoch FROM now()) / 60) * 60) + n * interval '1 minute',
                60, 30
           FROM generate_series(0, 1) n",
    )
    .bind(fx.moderator)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        withdraw(&fx.app, community(fx.moderator), work, command.clone())
            .await
            .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(review_facts(&pool, work).await, before);
    sqlx::query("DELETE FROM auth_rate_limits WHERE bucket = 'moderation.post_review'")
        .execute(&pool)
        .await
        .unwrap();

    let (first, second) = tokio::join!(
        withdraw(&fx.app, community(fx.moderator), work, command.clone()),
        withdraw(&fx.app, staff(fx.admin), work, command)
    );
    let mut answers = [first.0, second.0];
    answers.sort();
    assert_eq!(
        answers,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{first:?} {second:?}"
    );

    let (work, r1) = intervened;
    submit_second(&fx.vink, fx.owner, work).await;
    let command = pinned(&fx.app, staff(fx.admin), work, r1).await;
    let (status, body) = post_moderation(
        &fx.app,
        staff(fx.admin),
        &format!("works/{work}/revisions/{r1}/cases"),
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let before = review_facts(&pool, work).await;
    let (status, _) = withdraw(&fx.app, community(fx.moderator), work, command).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(review_facts(&pool, work).await, before);

    let owner = Some(PrincipalId::from_uuid(fx.owner));
    for ((work, r1), delete) in [(made_private, false), (deleted, true)] {
        submit_second(&fx.vink, fx.owner, work).await;
        let command = pinned(&fx.app, community(fx.moderator), work, r1).await;
        if delete {
            fx.vink.delete_work(owner, work, &key(), 3).await.unwrap();
        } else {
            fx.vink.set_private(owner, work, &key(), 3).await.unwrap();
        }
        let before = review_facts(&pool, work).await;
        let (status, _) = withdraw(&fx.app, community(fx.moderator), work, command).await;
        assert_eq!(status, StatusCode::CONFLICT, "delete: {delete}");
        assert_eq!(review_facts(&pool, work).await, before);
        assert_eq!(
            post_review(&fx.app, community(fx.moderator), work).await.0,
            StatusCode::NOT_FOUND
        );
    }
}

/// A rejected r2 stays the author's latest intent while r1 is still read; r1 remains a target.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn withdrawal_reaches_the_readable_revision_after_the_newer_one_is_rejected(pool: PgPool) {
    let fx = fixture(&pool).await;
    let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
    let r2 = submit_second(&fx.vink, fx.owner, work).await;
    bind_scenario(&pool, r2, "reject").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    let page = json(&reader(&fx.app, work).await);
    assert_eq!(page["revision_id"], r1.to_string());
    let before = waiting_facts(&pool, work, r2).await;
    assert_eq!(before["decision"]["moderation"], "rejected");
    let command = pinned(&fx.app, community(fx.moderator), work, r1).await;
    let (status, body) = withdraw(&fx.app, community(fx.moderator), work, command).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(waiting_facts(&pool, work, r2).await, before);
    assert_eq!(
        json(&reader(&fx.app, work).await)["status"],
        "review_withdrawn"
    );
    let resubmitted = fx
        .vink
        .request_public(
            Some(PrincipalId::from_uuid(fx.owner)),
            work,
            &key(),
            RevisionId::from_uuid(r1),
            3,
        )
        .await;
    assert!(
        matches!(resubmitted, Err(AuthorPublicationError::RevisionRejected)),
        "a withdrawn revision is not resubmitted: {resubmitted:?}"
    );
}

/// AC-02 (#1281): a review already under way on r2 is not disturbed. The evaluator keeps its lease
/// after a retry, a reviewer keeps the claim, and both conclude with what they held before.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn withdrawal_leaves_a_review_under_way_on_the_waiting_revision(pool: PgPool) {
    let fx = fixture(&pool).await;

    let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
    let r2 = submit_second(&fx.vink, fx.owner, work).await;
    bind_scenario(&pool, r2, "timeout").await;
    assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
    sqlx::query("UPDATE work_evaluation_jobs SET available_at = now() WHERE state = 'open'")
        .execute(&pool)
        .await
        .unwrap();
    let job = claim_job(&pool, "slow", 60, None).await.unwrap().unwrap();
    assert_eq!(job.revision_id, r2);
    let before = waiting_facts(&pool, work, r2).await;
    let states: Vec<_> = before["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|job| job["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["failed", "leased"]);
    let command = pinned(&fx.app, community(fx.moderator), work, r1).await;
    let (status, body) = withdraw(&fx.app, community(fx.moderator), work, command).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(waiting_facts(&pool, work, r2).await, before);
    let outcome = finish_job(&pool, "slow", &job, Some(evaluator_approval()), 0)
        .await
        .unwrap();
    assert!(matches!(outcome, JobOutcome::Applied(_)), "{outcome:?}");
    let page = json(&reader(&fx.app, work).await);
    assert_eq!(page["revision_id"], r2.to_string());

    // The Moderator holds the case of r2 while the Admin withdraws r1.
    let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
    let (status, _, body) = call(
        &fx.app,
        "POST",
        "/api/v1/staff/moderation/automation/mode",
        Some(fx.admin),
        Some(ORIGIN),
        Some(json!({"expected_version": 1, "mode": "paused", "reason": "Bảo trì"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let r2 = submit_second(&fx.vink, fx.owner, work).await;
    let queued = waiting_facts(&pool, work, r2).await;
    let case = queued["cases"][0]["id"].as_str().unwrap();
    let on_case = async |step: &str, payload: Value| {
        let path = format!("works/cases/{case}/{step}");
        post_moderation(&fx.app, community(fx.moderator), &path, payload).await
    };
    let (status, body) = on_case("claim", json!({"expected_version": 1})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = waiting_facts(&pool, work, r2).await;
    assert_eq!(before["cases"][0]["claimed_by"], fx.moderator.to_string());
    let command = pinned(&fx.app, staff(fx.admin), work, r1).await;
    let (status, body) = withdraw(&fx.app, staff(fx.admin), work, command).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(waiting_facts(&pool, work, r2).await, before);
    let verdict = json!({"expected_version": 2, "verdict": "approved"});
    let (status, body) = on_case("conclude", verdict).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let page = json(&reader(&fx.app, work).await);
    assert_eq!(page["revision_id"], r2.to_string());
}

/// MOD-10 beside #1281: the author is told about r1 only, and an appeal against its withdrawal
/// concludes either way without touching the review of r2 or publishing it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_appeal_against_the_withdrawal_leaves_the_waiting_revision_alone(pool: PgPool) {
    let fx = fixture(&pool).await;
    vink_app::persistence::notification::set_activation(&pool, true, "#1281")
        .await
        .unwrap();
    for verdict in ["uphold", "reverse"] {
        let (work, r1) = publish_work(&pool, &fx.vink, fx.owner, READABLE_TITLE).await;
        let r2 = submit_second(&fx.vink, fx.owner, work).await;
        let command = pinned(&fx.app, community(fx.moderator), work, r1).await;
        let (status, body) = withdraw(&fx.app, community(fx.moderator), work, command).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let told: Vec<(String, String)> = sqlx::query_as(
            "SELECT envelope::jsonb->'target'->>'revision_id', envelope::jsonb->>'semantic_kind'
               FROM notification_events
              WHERE event_type = 'work.moderation.decided'
                AND envelope::jsonb->'target'->>'work_id' = $1
              ORDER BY (envelope::jsonb->>'source_order')::bigint",
        )
        .bind(work.to_string())
        .fetch_all(&pool)
        .await
        .unwrap();
        let r1_told = |kind: &str| (r1.to_string(), kind.to_owned());
        assert_eq!(told, [r1_told("approved"), r1_told("rejected")]);

        let before = waiting_facts(&pool, work, r2).await;
        let (status, _, body) = call(
            &fx.app,
            "POST",
            &format!("/api/v1/works/{work}/revisions/{r1}/appeals"),
            Some(fx.owner),
            Some(ORIGIN),
            Some(json!({"expected_decision_version": 3})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let appeal = json(&body)["appeal"]["id"].as_str().unwrap().to_owned();
        let (status, body) = post_moderation(
            &fx.app,
            staff(fx.admin),
            &format!("appeals/{appeal}/conclude"),
            json!({"expected_decision_version": 3, "verdict": verdict, "reason": "Đã đối chiếu"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{verdict}: {body}");
        assert_eq!(waiting_facts(&pool, work, r2).await, before, "{verdict}");
        let page = reader(&fx.app, work).await;
        assert_ne!(json(&page)["status"], "published", "{verdict}: {page}");
        assert!(!page.contains(WAITING_TITLE), "{verdict}: {page}");

        bind_scenario(&pool, r2, "approve").await;
        assert!(EvaluationWorker::run_once(&pool, "w").await.unwrap());
        let page = json(&reader(&fx.app, work).await);
        assert_eq!(page["revision_id"], r2.to_string(), "{verdict}");
    }
}
