//! #1488 on real PostgreSQL: submission, withdrawal, revocation, evaluation and verdict each keep
//! one owner for one commit. A race has one outcome per order, a failed write keeps nothing, and a
//! retry adds no second decision, audit row or event.

use super::*;

/// The rows one commit on `work` may write, exactly as stored.
async fn rows(pool: &PgPool, work: WorkId) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'pointer', (SELECT jsonb_agg(to_jsonb(t)) FROM publications t WHERE work_id = $1),
            'publication', (SELECT jsonb_agg(to_jsonb(t)) FROM work_publications t WHERE work_id = $1),
            'decisions', (SELECT jsonb_agg(to_jsonb(t) ORDER BY revision_id)
                            FROM work_revision_moderation t WHERE work_id = $1),
            'history', (SELECT jsonb_agg(to_jsonb(t) ORDER BY id)
                          FROM work_revision_decision_history t WHERE work_id = $1),
            'cases', (SELECT jsonb_agg(to_jsonb(t) ORDER BY id) FROM moderation_cases t WHERE work_id = $1),
            'jobs', (SELECT jsonb_agg(to_jsonb(t) ORDER BY id) FROM work_evaluation_jobs t WHERE work_id = $1),
            'receipts', (SELECT jsonb_agg(to_jsonb(t) ORDER BY command_key)
                           FROM work_publication_command_receipts t WHERE work_id = $1),
            'events', (SELECT jsonb_agg(to_jsonb(t) ORDER BY id) FROM notification_events t))",
    )
    .bind(work.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// `(decision version, moderation)` of every recorded decision on `revision`, oldest first.
async fn history(pool: &PgPool, revision: RevisionId) -> Vec<(i64, String)> {
    sqlx::query_as(
        "SELECT decision_version, moderation FROM work_revision_decision_history
          WHERE revision_id = $1 ORDER BY decision_version",
    )
    .bind(revision.as_uuid())
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(state, version, claimed)` of the one case of `revision`.
async fn the_case(pool: &PgPool, revision: RevisionId) -> (String, i64, bool) {
    sqlx::query_as(
        "SELECT state, version, claimed_by IS NOT NULL FROM moderation_cases WHERE revision_id = $1",
    )
    .bind(revision.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// How many notices of `revision`'s conclusion are owed.
async fn conclusions_owed(pool: &PgPool, revision: RevisionId) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM notification_events
          WHERE event_type = 'work.moderation.decided' AND envelope LIKE '%' || $1 || '%'",
    )
    .bind(revision.as_uuid().to_string())
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn audience(pool: &PgPool, work: WorkId) -> (String, i64) {
    sqlx::query_as("SELECT audience, generation FROM work_publications WHERE work_id = $1")
        .bind(work.as_uuid())
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Runs `command` once per write in `writes` with that write refused. PostgreSQL must have
/// reached the write (a sequence survives the rollback) and no row may have moved.
async fn refuse_each_write<T: std::fmt::Debug, E>(
    pool: &PgPool,
    work: WorkId,
    writes: &[(&str, &str)],
    command: impl AsyncFn() -> Result<T, E>,
) {
    sqlx::raw_sql(
        "CREATE SEQUENCE refused_writes;
         CREATE FUNCTION refuse_write() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN PERFORM nextval('refused_writes'); RAISE EXCEPTION 'injected write failure'; END $$",
    )
    .execute(pool)
    .await
    .unwrap();
    let before = rows(pool, work).await;
    for (nth, (table, event)) in (1_i64..).zip(writes) {
        let trigger = format!(
            "CREATE TRIGGER refuse_write BEFORE {event} ON {table}
                 FOR EACH ROW EXECUTE FUNCTION refuse_write()"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(trigger))
            .execute(pool)
            .await
            .unwrap();
        let answer = command().await;
        assert!(answer.is_err(), "{event} {table}: {:?}", answer.ok());
        let reached: i64 = sqlx::query_scalar("SELECT last_value FROM refused_writes")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(reached, nth, "{event} {table} is part of this commit");
        assert_eq!(rows(pool, work).await, before, "{event} {table}");
        let drop = format!("DROP TRIGGER refuse_write ON {table}");
        sqlx::raw_sql(sqlx::AssertSqlSafe(drop))
            .execute(pool)
            .await
            .unwrap();
    }
}

/// Runs both commands while `gate` holds a row or table both need: `first` stops there with every
/// lock it took on the way, `second` stops behind it, and only then does the gate open.
async fn race<A, B>(
    pool: &PgPool,
    gate: String,
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
) -> (A, B) {
    let mut held = pool.begin().await.unwrap();
    let pid = backend_pid(&mut held).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(gate))
        .execute(&mut *held)
        .await
        .unwrap();
    let (a, b, ()) = tokio::join!(
        first,
        async {
            wait_blocked_by(pool, pid).await;
            second.await
        },
        async {
            wait_blocked(pool, 2).await;
            held.commit().await.unwrap();
        }
    );
    (a, b)
}

fn on_work(work: WorkId) -> String {
    format!("SELECT 1 FROM work_publications WHERE work_id = '{work}' FOR UPDATE")
}

/// Puts automation in `mode`. Nothing to do when it already is.
async fn set_mode(pool: &PgPool, admin: PrincipalId, mode: AutomationMode) {
    let (stored, version): (String, i64) =
        sqlx::query_as("SELECT mode, version FROM moderation_automation_state")
            .fetch_one(pool)
            .await
            .unwrap();
    if stored == mode.as_str() {
        return;
    }
    change_automation(
        pool,
        admin,
        AutomationVersion::new(version).unwrap(),
        AutomationChange::Mode(mode),
        Some(DecisionReason::parse("Đổi chế độ để kiểm thử").unwrap()),
        Some(OffsetDateTime::now_utc() + time::Duration::minutes(5)),
        EvaluatorReadiness::Mock536,
    )
    .await
    .unwrap();
}

async fn notices_on(pool: &PgPool) {
    vink_app::persistence::notification::set_activation(pool, true, "kiểm thử #1488")
        .await
        .unwrap();
}

/// A member's work whose first revision people approved, with the next one claimed by the same
/// moderator. Generation 3; automation is paused, so both went to people.
struct Waiting {
    vink: Vink<PgStore>,
    author: PrincipalId,
    admin: PrincipalId,
    moderator: PrincipalId,
    work: WorkId,
    public: RevisionId,
    next: RevisionId,
    case: CaseId,
    claimed: CaseVersion,
}

const GENERATION: i64 = 3;

impl Waiting {
    async fn new(pool: &PgPool) -> Self {
        let (admin, moderator) = setup_admin_and_moderator(pool).await;
        set_mode(pool, admin, AutomationMode::Paused).await;
        notices_on(pool).await;
        let vink = Vink::new(PgStore::new(pool.clone()));
        let author = create_member(pool, "Tác giả #1488").await;
        let (work, public) =
            draft_and_snapshot(&vink, author, None, 0, "Bến", "Bản một.", "snapshot-r1").await;
        vink.request_public(Some(author), work, "submit-r1", public, 1)
            .await
            .unwrap();
        let reviewer = ReviewActor::Moderator(moderator);
        let first = open_case_id(pool, work, public).await;
        let version = claim(pool, reviewer, first).await;
        approve(pool, reviewer, first, version).await.unwrap();
        let (_, next) = draft_and_snapshot(
            &vink,
            author,
            Some(work),
            1,
            "Bến",
            "Bản hai.",
            "snapshot-r2",
        )
        .await;
        vink.request_public(Some(author), work, "submit-r2", next, 2)
            .await
            .unwrap();
        let case = open_case_id(pool, work, next).await;
        let claimed = claim(pool, reviewer, case).await;
        assert_eq!(
            public_pointer(pool, work.as_uuid()).await,
            Some(public.as_uuid())
        );
        assert_eq!(audience(pool, work).await, ("public".into(), GENERATION));
        Self {
            vink,
            author,
            admin,
            moderator,
            work,
            public,
            next,
            case,
            claimed,
        }
    }

    async fn approve(&self, pool: &PgPool) -> Result<(), ModerationActionError> {
        let reviewer = ReviewActor::Moderator(self.moderator);
        approve(pool, reviewer, self.case, self.claimed).await
    }

    /// The verdict landed once: one decision, one concluded case, one notice.
    async fn assert_approved_once(&self, pool: &PgPool) {
        assert_eq!(
            history(pool, self.next).await,
            [(1, "pending".into()), (2, "approved".into())]
        );
        assert_eq!(
            the_case(pool, self.next).await,
            ("concluded".into(), self.claimed.get() + 1, false)
        );
        assert_eq!(conclusions_owed(pool, self.next).await, 1);
    }

    /// The verdict never landed: still the submitted decision, and nobody was told.
    async fn assert_undecided(&self, pool: &PgPool, case: &str) {
        assert_eq!(history(pool, self.next).await, [(1, "pending".into())]);
        assert_eq!(
            the_case(pool, self.next).await,
            (case.into(), self.claimed.get() + 1, false)
        );
        assert_eq!(conclusions_owed(pool, self.next).await, 0);
    }
}

async fn approve(
    pool: &PgPool,
    reviewer: ReviewActor,
    case: CaseId,
    expected: CaseVersion,
) -> Result<(), ModerationActionError> {
    conclude_case(
        pool,
        reviewer,
        case,
        expected,
        CaseVerdict::Approve,
        Some(DecisionReason::parse("Đã đọc").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .map(|_| ())
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_new_submission_and_a_verdict_serialize_in_both_orders(pool: PgPool) {
    for submit_first in [true, false] {
        let w = Waiting::new(&pool).await;
        let (_, newer) = draft_and_snapshot(
            &w.vink,
            w.author,
            Some(w.work),
            2,
            "Bến",
            "Bản ba.",
            "snapshot-r3",
        )
        .await;
        let submit = w
            .vink
            .request_public(Some(w.author), w.work, "submit-r3", newer, GENERATION);
        let public = if submit_first {
            let (submitted, verdict) = race(&pool, on_work(w.work), submit, w.approve(&pool)).await;
            submitted.unwrap();
            assert_eq!(verdict, Err(ModerationActionError::Conflict("case_closed")));
            w.assert_undecided(&pool, "closed").await;
            w.public
        } else {
            let (verdict, submitted) = race(&pool, on_work(w.work), w.approve(&pool), submit).await;
            verdict.unwrap();
            submitted.unwrap();
            w.assert_approved_once(&pool).await;
            w.next
        };
        assert_eq!(
            public_pointer(&pool, w.work.as_uuid()).await,
            Some(public.as_uuid()),
            "a pending revision never replaces the readable one"
        );
        assert_eq!(
            audience(&pool, w.work).await,
            ("public".into(), GENERATION + 1)
        );
        assert_eq!(history(&pool, newer).await, [(1, "pending".into())]);
        assert_eq!(the_case(&pool, newer).await, ("queued".into(), 1, false));
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_withdrawal_and_a_verdict_serialize_in_both_orders(pool: PgPool) {
    for withdraw_first in [true, false] {
        let w = Waiting::new(&pool).await;
        let withdraw = w
            .vink
            .set_private(Some(w.author), w.work, "withdraw-r2", GENERATION);
        if withdraw_first {
            let (withdrawn, verdict) =
                race(&pool, on_work(w.work), withdraw, w.approve(&pool)).await;
            withdrawn.unwrap();
            assert_eq!(verdict, Err(ModerationActionError::Conflict("case_closed")));
            w.assert_undecided(&pool, "closed").await;
        } else {
            let (verdict, withdrawn) =
                race(&pool, on_work(w.work), w.approve(&pool), withdraw).await;
            verdict.unwrap();
            withdrawn.unwrap();
            w.assert_approved_once(&pool).await;
        }
        assert_eq!(public_pointer(&pool, w.work.as_uuid()).await, None);
        assert_eq!(
            audience(&pool, w.work).await,
            ("private".into(), GENERATION + 1)
        );
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_revocation_and_a_verdict_serialize_in_both_orders(pool: PgPool) {
    for revoke_first in [true, false] {
        let w = Waiting::new(&pool).await;
        let grant: Uuid = sqlx::query_scalar(
            "SELECT id FROM moderation_grants WHERE appointment_principal_id = $1 AND NOT revoked",
        )
        .bind(w.moderator.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
        let revoke = vink_app::persistence::moderation::revoke_moderation_grant(
            &pool,
            w.admin,
            vink_app::domain::ids::GrantId::from_uuid(grant),
            OffsetDateTime::now_utc(),
        );
        // The first command already holds the appointment when it stops at its actor's row.
        let held = if revoke_first { w.admin } else { w.moderator };
        let gate = format!("SELECT 1 FROM principals WHERE id = '{held}' FOR UPDATE");
        if revoke_first {
            let (revoked, verdict) = race(&pool, gate, revoke, w.approve(&pool)).await;
            revoked.unwrap();
            assert!(
                matches!(verdict, Err(ModerationActionError::Forbidden(_))),
                "{verdict:?}"
            );
            w.assert_undecided(&pool, "queued").await;
        } else {
            let (verdict, revoked) = race(&pool, gate, w.approve(&pool), revoke).await;
            verdict.unwrap();
            revoked.unwrap();
            w.assert_approved_once(&pool).await;
        }
        let public = if revoke_first { w.public } else { w.next };
        assert_eq!(
            public_pointer(&pool, w.work.as_uuid()).await,
            Some(public.as_uuid())
        );
        let revocations: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM moderation_directory_audit WHERE change = 'revoked' AND grant_id = $1",
        )
        .bind(grant)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(revocations, 1);
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_pause_and_a_submission_leave_one_human_case_in_both_orders(pool: PgPool) {
    for pause_first in [true, false] {
        let (admin, _) = setup_admin_and_moderator(&pool).await;
        set_mode(&pool, admin, AutomationMode::Enabled).await;
        let vink = Vink::new(PgStore::new(pool.clone()));
        let author = create_member(&pool, "Tác giả #1488").await;
        let (work, revision) =
            draft_and_snapshot(&vink, author, None, 0, "Bến", "Bản một.", "snapshot-r1").await;
        // Both commands write evaluation jobs after they locked the automation row.
        let gate = "LOCK TABLE work_evaluation_jobs IN SHARE MODE".to_owned();
        let pause = set_mode(&pool, admin, AutomationMode::Paused);
        let submit = vink.request_public(Some(author), work, "submit-r1", revision, 1);
        let submitted = if pause_first {
            race(&pool, gate, pause, submit).await.1
        } else {
            race(&pool, gate, submit, pause).await.0
        };
        assert_eq!(submitted.unwrap().ticket.is_none(), pause_first);
        let jobs: Vec<String> =
            sqlx::query_scalar("SELECT state FROM work_evaluation_jobs WHERE work_id = $1")
                .bind(work.as_uuid())
                .fetch_all(&pool)
                .await
                .unwrap();
        let expected: &[&str] = if pause_first { &[] } else { &["rerouted"] };
        assert_eq!(jobs, expected);
        assert_eq!(the_case(&pool, revision).await, ("queued".into(), 1, false));
        assert_eq!(
            case_origins(&pool, revision.as_uuid()).await,
            ["automation_paused"]
        );
        assert_eq!(history(&pool, revision).await, [(1, "pending".into())]);
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_verdict_that_fails_midway_keeps_nothing_and_its_retry_decides_once(pool: PgPool) {
    let w = Waiting::new(&pool).await;
    refuse_each_write(
        &pool,
        w.work,
        &[
            ("moderation_cases", "UPDATE"),
            ("work_revision_moderation", "UPDATE"),
            ("work_revision_decision_history", "INSERT"),
            ("notification_events", "INSERT"),
            ("work_publications", "UPDATE"),
            ("publications", "UPDATE"),
        ],
        async || w.approve(&pool).await,
    )
    .await;
    w.approve(&pool).await.unwrap();
    w.assert_approved_once(&pool).await;
    assert_eq!(
        public_pointer(&pool, w.work.as_uuid()).await,
        Some(w.next.as_uuid())
    );
    let decided = rows(&pool, w.work).await;
    assert_eq!(
        w.approve(&pool).await,
        Err(ModerationActionError::Conflict("case_closed"))
    );
    assert_eq!(rows(&pool, w.work).await, decided);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_submission_that_fails_midway_keeps_nothing_and_its_key_applies_once(pool: PgPool) {
    let w = Waiting::new(&pool).await;
    let (_, newer) = draft_and_snapshot(
        &w.vink,
        w.author,
        Some(w.work),
        2,
        "Bến",
        "Bản ba.",
        "snapshot-r3",
    )
    .await;
    let submit = async || {
        w.vink
            .request_public(Some(w.author), w.work, "submit-r3", newer, GENERATION)
            .await
    };
    refuse_each_write(
        &pool,
        w.work,
        &[
            ("work_publications", "UPDATE"),
            ("moderation_cases", "UPDATE"),
            ("work_revision_moderation", "INSERT"),
            ("work_revision_decision_history", "INSERT"),
            ("moderation_cases", "INSERT"),
            ("work_publication_command_receipts", "INSERT"),
        ],
        &submit,
    )
    .await;
    assert!(!submit().await.unwrap().replayed);
    w.assert_undecided(&pool, "closed").await;
    assert_eq!(history(&pool, newer).await, [(1, "pending".into())]);
    assert_eq!(the_case(&pool, newer).await, ("queued".into(), 1, false));
    let submitted = rows(&pool, w.work).await;
    assert!(submit().await.unwrap().replayed);
    assert_eq!(rows(&pool, w.work).await, submitted);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_evaluation_that_fails_midway_keeps_its_lease_and_applies_once(pool: PgPool) {
    notices_on(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let author = create_member(&pool, "Tác giả #1488").await;
    let (work, revision) =
        draft_and_snapshot(&vink, author, None, 0, "Bến", "Bản một.", "snapshot-r1").await;
    vink.request_public(Some(author), work, "submit-r1", revision, 1)
        .await
        .unwrap();
    let job = claim_job(&pool, "worker-1488", 600, Some("approve"))
        .await
        .unwrap()
        .unwrap();
    let finish = async || {
        finish_answered_job(
            &pool,
            "worker-1488",
            &job,
            Some(evaluator_approval()),
            AnsweredBy::Script,
            0,
        )
        .await
    };
    refuse_each_write(
        &pool,
        work,
        &[
            ("work_revision_moderation", "UPDATE"),
            ("work_revision_decision_history", "INSERT"),
            ("notification_events", "INSERT"),
            ("work_publications", "UPDATE"),
            ("publications", "INSERT"),
            ("work_evaluation_jobs", "UPDATE"),
        ],
        &finish,
    )
    .await;
    assert!(matches!(finish().await.unwrap(), JobOutcome::Applied(_)));
    assert_eq!(
        history(&pool, revision).await,
        [(1, "pending".into()), (2, "approved".into())]
    );
    assert_eq!(conclusions_owed(&pool, revision).await, 1);
    assert_eq!(
        public_pointer(&pool, work.as_uuid()).await,
        Some(revision.as_uuid())
    );
    let applied = rows(&pool, work).await;
    assert!(matches!(finish().await.unwrap(), JobOutcome::Stale));
    assert_eq!(rows(&pool, work).await, applied);
}
