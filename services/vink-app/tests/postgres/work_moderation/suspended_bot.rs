//! Q7 of EPIC #1269 (#1284, MOD-17). A suspended bot publishes nothing on any path, keeps its
//! waiting cases and its public revision, and nothing goes public by itself once it is reinstated.
use super::admin_cases::{PRODUCT, STAFF, assert_hidden, post, read, read_protobuf, submit};
use super::*;
use prost::Message;
use vink_app::application::follow::SetFollowInput;
use vink_app::domain::moderation::appeal::AppealVerdict;
use vink_app::domain::principal::SuspensionReason;
use vink_app::http::proto::moderation_pb;
use vink_app::persistence::moderation::history::correct_work;
use vink_app::persistence::{appeals, reinstate_principal, suspend_principal};

const REASON: &str = "Nguồn tin sai, chờ người vận hành";

async fn suspend(pool: &PgPool, principal: PrincipalId) {
    suspend_principal(pool, principal, &SuspensionReason::parse(REASON).unwrap())
        .await
        .unwrap();
}

/// Everything a refused approval must leave alone: cases, notes, decisions, levels, intent,
/// pointers and appeals.
pub(super) async fn durable(pool: &PgPool) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT to_jsonb(c) FROM moderation_cases c
         UNION ALL SELECT to_jsonb(n) FROM moderation_case_notes n
         UNION ALL SELECT to_jsonb(m) FROM work_revision_moderation m
         UNION ALL SELECT to_jsonb(h) FROM work_revision_decision_history h
         UNION ALL SELECT to_jsonb(w) FROM work_publications w
         UNION ALL SELECT to_jsonb(p) FROM publications p
         UNION ALL SELECT to_jsonb(a) FROM work_appeals a
         UNION ALL SELECT to_jsonb(l) FROM auth_rate_limits l WHERE bucket = 'moderation.post_review'
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn decide(
    pool: &PgPool,
    actor: ReviewActor,
    case: CaseId,
    version: CaseVersion,
    verdict: CaseVerdict,
) -> Result<(), ModerationActionError> {
    conclude_case(
        pool,
        actor,
        case,
        version,
        verdict,
        Some(DecisionReason::parse("Đã đọc bản này").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .map(|_| ())
}

const HELD: ModerationActionError = ModerationActionError::Conflict("author_suspended");

/// AC-01, AC-04: submission, case, appeal and correction are refused without a trace. Reinstating
/// publishes nothing, and the next approval is judged again.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn suspension_refuses_every_publishing_path_and_changes_nothing(pool: PgPool) {
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot bị đình chỉ").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let (product, staff) = (ReviewActor::Moderator(moderator), ReviewActor::Admin(admin));

    let mut rejected = Vec::new();
    for _ in 0..2 {
        advance_bot_day(&pool).await;
        let (work, rev, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
        let version = claim(&pool, product, case).await;
        decide(&pool, product, case, version, CaseVerdict::Reject)
            .await
            .unwrap();
        rejected.push((work, rev));
    }
    advance_bot_day(&pool).await;
    let (waiting, _, low) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let low_version = claim(&pool, product, low).await;
    advance_bot_day(&pool).await;
    let (high_work, high_rev, high) = submit(&vink, bot, ReviewLevel::Admin).await;
    let high_version = claim(&pool, staff, high).await;
    let expected = DecisionVersion::new(2).unwrap();
    let (appealed, appealed_rev) = rejected[0];
    let appeal = legacy_bot_appeal(&pool, appealed, appealed_rev).await;
    let (draft, draft_rev) =
        draft_and_snapshot(&vink, bot, None, 0, "Chưa nộp", "Nháp.", "held-snapshot").await;
    let (corrected, corrected_rev) = rejected[1];
    let again = DecisionReason::parse("Xem lại").unwrap();
    let correct = || {
        correct_work(
            &pool,
            admin,
            WorkCorrection {
                work: corrected,
                revision: corrected_rev,
                expected,
                verdict: AdminVerdict::Approve,
                reason: again.clone(),
            },
            OffsetDateTime::now_utc() + time::Duration::minutes(5),
        )
    };
    let reverse = || {
        appeals::conclude(
            &pool,
            admin,
            appeal,
            expected,
            AppealVerdict::Reverse,
            again.clone(),
        )
    };

    suspend(&pool, bot).await;
    let before = durable(&pool).await;
    // Admission wins over the suspension conflict, even for the exact case and version.
    assert_hidden(&app_router(&pool), moderator, high_work, high_rev, high).await;
    assert_eq!(
        vink.request_public_with_level(
            Some(bot),
            draft,
            "held-submit",
            draft_rev,
            1,
            ReviewLevel::Moderator
        )
        .await
        .unwrap_err(),
        AuthorPublicationError::Suspended
    );
    for (actor, case, version) in [(product, low, low_version), (staff, high, high_version)] {
        assert_eq!(
            decide(&pool, actor, case, version, CaseVerdict::Approve).await,
            Err(HELD)
        );
    }
    // A suspension must not turn a hidden case or missing authority into a revealing 409.
    assert_eq!(
        decide(&pool, product, high, high_version, CaseVerdict::Approve).await,
        Err(ModerationActionError::NotFound),
    );
    assert!(matches!(
        decide(
            &pool,
            ReviewActor::Admin(moderator),
            high,
            high_version,
            CaseVerdict::Approve
        )
        .await,
        Err(ModerationActionError::Forbidden(_))
    ));
    let refused = post(
        &app_router(&pool),
        admin,
        &format!("{STAFF}/cases/{high}/conclude"),
        json!({"expected_version":high_version.get(),"verdict":"approved","reason":"Đã xem"}),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(refused["error"]["code"], "author_suspended");
    assert_eq!(reverse().await.err(), Some(HELD));
    assert_eq!(correct().await.unwrap_err(), HELD);
    assert_eq!(durable(&pool).await, before);

    reinstate_principal(&pool, bot).await.unwrap();
    assert_eq!(
        durable(&pool).await,
        before,
        "nothing goes public by itself"
    );
    assert_eq!(
        decide(
            &pool,
            product,
            low,
            CaseVersion::FIRST,
            CaseVerdict::Approve
        )
        .await,
        Err(ModerationActionError::Conflict("case_version_stale"))
    );
    assert_eq!(
        decide(&pool, product, high, high_version, CaseVerdict::Approve).await,
        Err(ModerationActionError::NotFound),
        "the level still belongs to an Admin"
    );
    decide(&pool, product, low, low_version, CaseVerdict::Approve)
        .await
        .unwrap();
    decide(&pool, staff, high, high_version, CaseVerdict::Approve)
        .await
        .unwrap();
    reverse().await.unwrap();
    correct().await.unwrap();
    for work in [waiting, high_work, appealed, corrected] {
        assert!(public_pointer(&pool, work.as_uuid()).await.is_some());
    }
    assert_eq!(public_pointer(&pool, draft.as_uuid()).await, None);
}

/// AC-03, AC-06: the public revision stays readable, a reviewer may still reject and withdraw, and
/// only Staff learns the standing. Neither entrance learns why.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn suspension_keeps_reading_rejecting_and_withdrawing(pool: PgPool) {
    let app = app_router(&pool);
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot còn bài").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let product = ReviewActor::Moderator(moderator);
    let (work, r1, first) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let version = claim(&pool, product, first).await;
    decide(&pool, product, first, version, CaseVerdict::Approve)
        .await
        .unwrap();
    let (_, r2) = draft_and_snapshot(
        &vink,
        bot,
        Some(work),
        1,
        "Bản hai",
        "Chờ.",
        "keep-snapshot",
    )
    .await;
    vink.request_public_with_level(
        Some(bot),
        work,
        "keep-submit",
        r2,
        2,
        ReviewLevel::Moderator,
    )
    .await
    .unwrap();
    let case = open_case_id(&pool, work, r2).await;
    let detail = |base: &str| format!("{base}/cases/{case}");
    assert_eq!(
        read(&app, admin, &detail(STAFF)).await["author_standing"],
        "active"
    );
    suspend(&pool, bot).await;

    for (actor, base) in [(admin, STAFF), (moderator, PRODUCT)] {
        let page = read(&app, actor, &format!("{base}/queue/page")).await;
        let queue = read(&app, actor, &format!("{base}/queue")).await;
        let full = read(&app, actor, &detail(base)).await;
        for row in [&page["items"][0], &queue[0], &full] {
            assert_eq!(row["id"], case.to_string());
            assert_eq!(row["author_kind"], "bot");
            if base == STAFF {
                assert_eq!(row["author_standing"], "suspended");
            } else {
                assert!(row.get("author_standing").is_none(), "{row}");
            }
            assert!(!row.to_string().contains("Nguồn tin sai"));
        }

        let pb = async |path: &str| {
            let bytes = read_protobuf(&app, actor, path).await;
            assert!(!String::from_utf8_lossy(&bytes).contains(REASON));
            bytes
        };
        let page = moderation_pb::WorkModerationPage::decode(
            pb(&format!("{base}/queue/page")).await.as_slice(),
        )
        .unwrap();
        let queue = moderation_pb::WorkModerationQueue::decode(
            pb(&format!("{base}/queue")).await.as_slice(),
        )
        .unwrap();
        let full = moderation_pb::CaseDetail::decode(pb(&detail(base)).await.as_slice()).unwrap();
        let expected = (base == STAFF).then_some("suspended");
        for item in [&page.items[0], &queue.items[0]] {
            assert_eq!(item.id, case.to_string());
            assert_eq!(item.author_standing.as_deref(), expected);
        }
        assert_eq!(full.id, case.to_string());
        assert_eq!(full.author_standing.as_deref(), expected);
    }

    // Claiming and noting go on; only the approval is held, with its own code on both surfaces.
    let path = detail(PRODUCT);
    post(
        &app,
        moderator,
        &format!("{path}/claim"),
        json!({"expected_version":1}),
        StatusCode::OK,
    )
    .await;
    let note = "Cần kiểm tra nguồn";
    post(
        &app,
        moderator,
        &format!("{path}/note"),
        json!({"expected_version":2,"note":note}),
        StatusCode::OK,
    )
    .await;
    let before = durable(&pool).await;
    let held = post(
        &app,
        moderator,
        &format!("{path}/conclude"),
        json!({"expected_version":3,"verdict":"approved","reason":"Ổn"}),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(held["error"]["code"], "author_suspended");
    assert_eq!(durable(&pool).await, before);
    let unchanged = read(&app, moderator, &path).await;
    assert_eq!(unchanged["version"], 3);
    assert_eq!(unchanged["notes"][0]["note"], note);
    let reader = async || {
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
        json(&body)
    };
    assert!(reader().await.to_string().contains(&r1.to_string()));
    post(
        &app,
        moderator,
        &format!("{path}/conclude"),
        json!({"expected_version":3,"verdict":"rejected","reason":"Chưa rõ nguồn"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(r1.as_uuid())
    );
    let mut pin = read(&app, moderator, &format!("{PRODUCT}/{work}/post-review")).await;
    pin["reason"] = "Vi phạm chính sách".into();
    post(
        &app,
        moderator,
        &format!("{PRODUCT}/{work}/unpublish"),
        pin,
        StatusCode::OK,
    )
    .await;
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
    assert_eq!(reader().await["status"], "review_withdrawn");
    reinstate_principal(&pool, bot).await.unwrap();
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
}

/// AC-05: changing credentials leaves both an already published revision and a claimed Admin
/// case intact. Identity is scripted here; the App, HTTP requests and database are real.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn rotating_a_bot_token_preserves_publication_and_pending_review(pool: PgPool) {
    let edge = crate::automation::edge(&pool).await;
    let (admin, moderator) = setup_admin_and_moderator(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let actor = ReviewActor::Moderator(moderator);
    let (work, rev, case) = submit(&vink, edge.bot, ReviewLevel::Moderator).await;
    let version = claim(&pool, actor, case).await;
    decide(&pool, actor, case, version, CaseVerdict::Approve)
        .await
        .unwrap();
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(rev.as_uuid())
    );
    advance_bot_day(&pool).await;
    let (pending, _, high) = submit(&vink, edge.bot, ReviewLevel::Admin).await;
    let staff = ReviewActor::Admin(admin);
    let version = claim(&pool, staff, high).await;
    assert_eq!(work_min_level(&pool, pending).await, "admin");
    let before = durable(&pool).await;
    edge.rotate().await;
    assert_eq!(durable(&pool).await, before);
    decide(&pool, staff, high, version, CaseVerdict::Approve)
        .await
        .unwrap();
}

/// AC-03: an open intervention is settled through its case, not direct unpublish.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn suspended_bot_public_intervention_allows_only_withdrawal(pool: PgPool) {
    let (_, moderator) = setup_admin_and_moderator(&pool).await;
    let bot = create_bot(&pool, "Bot có bài công khai").await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let product = ReviewActor::Moderator(moderator);
    let (work, r1, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
    let version = claim(&pool, product, case).await;
    decide(&pool, product, case, version, CaseVerdict::Approve)
        .await
        .unwrap();
    suspend(&pool, bot).await;

    // Confirming an existing public revision still records an approval. The hold applies to
    // that decision too, without taking the public text away or spending a withdrawal.
    let check = open_intervention_case(&pool, product, work, r1, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let version = claim(&pool, product, check).await;
    let before = durable(&pool).await;
    assert_eq!(
        decide(&pool, product, check, version, CaseVerdict::Approve).await,
        Err(HELD)
    );
    assert_eq!(durable(&pool).await, before);
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(r1.as_uuid())
    );
    decide(&pool, product, check, version, CaseVerdict::Reject)
        .await
        .unwrap();
    assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
}

/// AC-07: a suspended member's waiting work is still reviewed and published as before.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_suspended_member_author_keeps_the_earlier_rule(pool: PgPool) {
    let (_, moderator) = setup_admin_and_moderator(&pool).await;
    let member = create_member(&pool, "Thành viên bị đình chỉ").await;
    let vink =
        Vink::new(PgStore::new(pool.clone()).with_evaluator(EvaluatorReadiness::NotConfigured));
    let (work, rev) = draft_and_snapshot(
        &vink,
        member,
        None,
        0,
        "Bài thành viên",
        "Chờ người duyệt.",
        "member-snapshot",
    )
    .await;
    vink.request_public(Some(member), work, "member-submit", rev, 1)
        .await
        .unwrap();
    let case = open_case_id(&pool, work, rev).await;
    let actor = ReviewActor::Moderator(moderator);
    let version = claim(&pool, actor, case).await;
    suspend(&pool, member).await;
    decide(&pool, actor, case, version, CaseVerdict::Approve)
        .await
        .unwrap();
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(rev.as_uuid())
    );
}

/// AC-02 with a barrier, for a bot whose ID sorts before the reviewer's and one that sorts after:
/// the rows are taken in ID order, so both directions need their own run.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn suspension_and_approval_serialize_in_both_orders(pool: PgPool) {
    let early = create_bot(&pool, "Bot tạo trước").await;
    let (_, moderator) = setup_admin_and_moderator(&pool).await;
    let late = create_bot(&pool, "Bot tạo sau").await;
    assert!(early < moderator && moderator < late);
    let vink = Vink::new(PgStore::new(pool.clone()));
    let actor = ReviewActor::Moderator(moderator);
    for bot in [early, late] {
        let (work, rev, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
        let version = claim(&pool, actor, case).await;
        let approve = || {
            let pool = pool.clone();
            tokio::spawn(
                async move { decide(&pool, actor, case, version, CaseVerdict::Approve).await },
            )
        };

        // Suspension first: the approval waits for it, then refuses.
        let mut suspending = pool.begin().await.unwrap();
        let pid = backend_pid(&mut suspending).await;
        sqlx::query(
            "INSERT INTO principal_suspensions (id, principal_id, reason) VALUES ($1, $2, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(bot.as_uuid())
        .bind(REASON)
        .execute(&mut *suspending)
        .await
        .unwrap();
        let blocked = approve();
        wait_blocked_by(&pool, pid).await;
        // While the decision waits for the bot, it may hold only a smaller reviewer ID.
        // Taking the reviewer first unconditionally would deadlock with a follow in ID order.
        let reviewer_free: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM principals WHERE id = $1 FOR UPDATE SKIP LOCKED")
                .bind(moderator.as_uuid())
                .fetch_optional(&mut *suspending)
                .await
                .unwrap();
        assert_eq!(reviewer_free.is_some(), bot < moderator);
        suspending.commit().await.unwrap();
        assert_eq!(blocked.await.unwrap(), Err(HELD));
        assert_eq!(public_pointer(&pool, work.as_uuid()).await, None);
        reinstate_principal(&pool, bot).await.unwrap();

        // Approval first: it holds both principals while it waits for the case row, so the real
        // suspension command waits for it. The work is public before the bot is suspended.
        let mut pauser = pool.begin().await.unwrap();
        let pid = backend_pid(&mut pauser).await;
        sqlx::query("SELECT 1 FROM moderation_cases WHERE id = $1 FOR UPDATE")
            .bind(case.as_uuid())
            .execute(&mut *pauser)
            .await
            .unwrap();
        let approving = approve();
        wait_blocked_by(&pool, pid).await;
        let suspending = {
            let pool = pool.clone();
            tokio::spawn(async move { suspend(&pool, bot).await })
        };
        wait_blocked(&pool, 2).await;
        assert!(!suspending.is_finished(), "the suspension waits");
        pauser.rollback().await.unwrap();
        assert_eq!(approving.await.unwrap(), Ok(()));
        suspending.await.unwrap();
        assert_eq!(
            public_pointer(&pool, work.as_uuid()).await,
            Some(rev.as_uuid())
        );
    }
}

/// AC-02, repeated: approval, suspension, a submission of another work, an intervention on a third
/// one and a follow by the same reviewer cross on one bot. A deadlock victim would surface as
/// `Unavailable`; every answer here is a decided one.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn crossed_commands_on_one_bot_never_deadlock(pool: PgPool) {
    let early = create_bot(&pool, "Bot trước").await;
    let (admin, _) = setup_admin_and_moderator(&pool).await;
    let reviewer =
        crate::follow::seed_author(&pool, Uuid::now_v7(), "Người duyệt", "nguoi-duyet").await;
    create_moderation_grant(
        &pool,
        admin,
        GrantSpec {
            grantee: Grantee::Principal(reviewer),
            capability: ReviewCapability::Moderator,
            scope: GrantScope::Global,
            expires_at: None,
        },
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let late = create_bot(&pool, "Bot sau").await;
    assert!(early < reviewer && reviewer < late);
    let store = PgStore::new(pool.clone());
    let vink = Vink::new(store.clone());
    let actor = ReviewActor::Moderator(reviewer);
    let (mut published, mut held) = (0, 0);
    for bot in [early, late] {
        let handle: String = sqlx::query_scalar(
            "SELECT current_handle FROM author_profiles WHERE principal_id = $1",
        )
        .bind(bot.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
        // Take the same first row as set_follow. Once approval is waiting on it, the
        // second row must still be free. NOWAIT catches either inversion deterministically
        // without waiting for PostgreSQL to pick a deadlock victim.
        let (_, _, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
        let version = claim(&pool, actor, case).await;
        let mut follow = pool.begin().await.unwrap();
        let pid = backend_pid(&mut follow).await;
        sqlx::query("SELECT id FROM principals WHERE id = $1 FOR UPDATE")
            .bind(bot.min(reviewer).as_uuid())
            .fetch_one(&mut *follow)
            .await
            .unwrap();
        let approving = {
            let pool = pool.clone();
            tokio::spawn(
                async move { decide(&pool, actor, case, version, CaseVerdict::Approve).await },
            )
        };
        wait_blocked_by(&pool, pid).await;
        sqlx::query("SELECT id FROM principals WHERE id = $1 FOR UPDATE NOWAIT")
            .bind(bot.max(reviewer).as_uuid())
            .fetch_one(&mut *follow)
            .await
            .expect("approval must wait for the lower ID before locking the higher one");
        follow.rollback().await.unwrap();
        approving.await.unwrap().unwrap();

        let mut order = 0;
        for round in 0..8 {
            advance_bot_day(&pool).await;
            let (public, public_rev, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
            let version = claim(&pool, actor, case).await;
            decide(&pool, actor, case, version, CaseVerdict::Approve)
                .await
                .unwrap();
            advance_bot_day(&pool).await;
            let (work, _, case) = submit(&vink, bot, ReviewLevel::Moderator).await;
            let version = claim(&pool, actor, case).await;
            let (other, other_rev) = draft_and_snapshot(
                &vink,
                bot,
                None,
                0,
                "Bài khác",
                "Nộp cùng lúc.",
                "cross-snapshot",
            )
            .await;
            advance_bot_day(&pool).await;
            let (approval, (), submission, intervention, follow) = tokio::join!(
                decide(&pool, actor, case, version, CaseVerdict::Approve),
                suspend(&pool, bot),
                vink.request_public_with_level(
                    Some(bot),
                    other,
                    "cross-submit",
                    other_rev,
                    1,
                    ReviewLevel::Moderator
                ),
                open_intervention_case(&pool, actor, public, public_rev, OffsetDateTime::now_utc()),
                store.set_follow(
                    reviewer,
                    &handle,
                    SetFollowInput {
                        command_id: Uuid::now_v7(),
                        expected_order: order,
                        following: round % 2 == 0,
                    }
                ),
            );
            let pointer = public_pointer(&pool, work.as_uuid()).await;
            match approval {
                Ok(()) => {
                    assert!(pointer.is_some());
                    published += 1;
                }
                Err(error) => {
                    assert_eq!(error, HELD);
                    assert_eq!(pointer, None);
                    held += 1;
                }
            }
            assert!(
                matches!(submission, Ok(_) | Err(AuthorPublicationError::Suspended)),
                "{submission:?}"
            );
            intervention.unwrap();
            match follow {
                Ok(done) => order = done.accepted_order,
                Err(error) => assert!(
                    matches!(
                        error,
                        vink_app::application::follow::FollowError::TargetUnavailable
                    ),
                    "{error:?}"
                ),
            }
            reinstate_principal(&pool, bot).await.unwrap();
            // Each round starts with both pending slots free, even when suspension won.
            if pointer.is_none() {
                vink.set_private(Some(bot), work, "cross-private", 2)
                    .await
                    .unwrap();
            }
            if submission.is_ok() {
                vink.set_private(Some(bot), other, "cross-private", 2)
                    .await
                    .unwrap();
            }
        }
    }
    assert_eq!(published + held, 16);
}
