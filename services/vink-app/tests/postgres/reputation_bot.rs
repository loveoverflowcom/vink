//! A bot never receives Ấn (#1295, EPIC #1269 §3), whichever path builds the projection, while an
//! Ưng on a member's comment under a bot's work still credits that member. The sample work is given
//! to a real bot by SQL. Reads go through the public routes.

use reputation_http::{authors, fixture_handle, historical, project, public_router, read};
use vink_app::application::endorsement::SetCommentEndorsement;
use vink_app::domain::ids::CommentId;
use vink_app::domain::principal::{PenName, SuspensionReason};
use vink_app::persistence::reputation_statistics::refresh;
use vink_app::persistence::{MIGRATOR, bot, migrate, reinstate_principal, suspend_principal};

use super::*;

const RATING: &str = "/api/v1/reputation/boards/rating/week";
const GROWTH: &str = "/api/v1/reputation/boards/growth/week";
const DOWN: &str =
    include_str!("../../migrations-rollback/20270111000000_reputation_member_recipients.down.sql");
/// Readers 1..=3 endorse, this member writes the comment.
const WRITER: u128 = 4;

async fn new_bot(pool: &PgPool) -> Uuid {
    bot::create(
        &PgStore::new(pool.clone()),
        Uuid::now_v7(),
        &PenName::parse("Bot thử").unwrap(),
    )
    .await
    .unwrap()
    .bound
    .principal
    .as_uuid()
}

async fn handle(pool: &PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT current_handle FROM author_profiles WHERE principal_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

struct Stage {
    vink: Vink<PgStore>,
    bot: Uuid,
    comment: CommentId,
}

/// The sample work belongs to a bot and carries one approved comment of a member.
async fn stage(pool: &PgPool) -> Stage {
    let vink = setup(pool, WRITER).await;
    for n in 1..=WRITER {
        age(pool, reader_id(n)).await;
    }
    let bot = new_bot(pool).await;
    sqlx::query("UPDATE works SET owner_id = $2 WHERE id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .bind(bot)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE work_publications SET min_review_level = 'moderator' WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE work_revision_moderation
            SET provenance_kind = 'admin',
                admin_actor = $3,
                admin_verdict = 'approve',
                admin_reason = 'Duyệt mẫu cho kiểm thử bot',
                review_level = 'moderator'
          WHERE work_id = $1 AND revision_id = $2",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .bind(R1)
    .bind(dev_seed::OTHER_PRINCIPAL)
    .execute(pool)
    .await
    .unwrap();
    let comment = discussion::published(
        &discussion::discussion(pool).await,
        principal(reader_id(WRITER)),
        None,
        "Nhận xét dưới bài bot",
    )
    .await;
    authors(pool, 0).await;
    Stage { vink, bot, comment }
}

impl Stage {
    async fn ung(&self, n: u128) {
        let set = SetCommentEndorsement {
            work_id: sample_work(),
            comment_id: self.comment,
            command_key: Uuid::now_v7().to_string(),
            expected_order: 1,
            endorsed: true,
        };
        let done = self
            .vink
            .set_comment_endorsement(principal(reader_id(n)), set)
            .await
            .unwrap();
        assert!(matches!(done.result, EndorsementResult::Accepted(_)));
    }

    async fn tham_count(&self) -> i64 {
        self.vink
            .endorsement_summaries(sample_work(), None)
            .await
            .unwrap()
            .work
            .get()
    }

    async fn contribution(&self, pool: &PgPool) -> Option<(i64, i64)> {
        profile(pool, reader_id(WRITER)).await.map(|p| (p.0, p.1))
    }
}

/// Every projection row that names the bot, or a Thấm on its work.
async fn bot_rows(pool: &PgPool, bot: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM reputation_profiles WHERE principal_id = $1)
              + (SELECT count(*) FROM reputation_entitlements WHERE recipient_id = $1)
              + (SELECT count(*) FROM reputation_ledger WHERE recipient_id = $1)
              + (SELECT count(*) FROM reputation_current_log WHERE recipient_id = $1)
              + (SELECT count(*) FROM reputation_board_entries WHERE principal_id = $1)
              + (SELECT count(*) FROM reputation_anchors a JOIN works w ON w.id = a.work_id
                  WHERE w.owner_id = $1)",
    )
    .bind(bot)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn assert_no_drift(pool: &PgPool) {
    assert!(projection::reconcile(pool, false).await.unwrap().is_empty());
}

fn handles(page: &Value) -> Vec<&str> {
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["handle"].as_str().unwrap())
        .collect()
}

/// AC-01, AC-03, AC-04, AC-05 on the live path.
#[sqlx::test(migrations = "./migrations")]
async fn a_tham_on_a_bots_work_scores_nobody_and_an_ung_below_it_scores_the_member(pool: PgPool) {
    let stage = stage(&pool).await;
    let (on, off) = (public_router(&pool, true), public_router(&pool, false));
    let bot_handle = handle(&pool, stage.bot).await;
    let score = format!("/api/v1/reputation/authors/{bot_handle}");
    // The two states before the feature serves do not depend on the kind of account.
    let withheld = read(&off, &score, None, StatusCode::SERVICE_UNAVAILABLE).await;
    assert_eq!(withheld, json!({"state":"disabled"}));
    activate(&pool).await;
    let withheld = read(&on, &score, None, StatusCode::SERVICE_UNAVAILABLE).await;
    assert_eq!(withheld, json!({"state":"unavailable"}));
    projection::backfill(&pool, true).await.unwrap().unwrap();
    historical(&pool).await;

    for n in 1..=3 {
        set(&stage.vink, reader_id(n), 1, true).await;
        stage.ung(n).await;
    }
    assert_eq!(stage.tham_count().await, 3, "the work still shows its Thấm");
    let owed: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT kind FROM reputation_events ORDER BY kind")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(owed, ["ung"], "a Thấm on a bot's work owes no event");
    // An earlier binary may have queued one: the consumer drops it.
    sqlx::query(
        "INSERT INTO reputation_events (kind, activation_epoch, accepted_at, actor_id,
                recipient_id, work_id, revision_id, selected, version, accepted_order, work_public)
         VALUES ('tham', 1, now(), $1, $2, $3, $4, true, 2, 2, true)",
    )
    .bind(reader_id(1))
    .bind(stage.bot)
    .bind(dev_seed::SAMPLE_WORK)
    .bind(R1)
    .execute(&pool)
    .await
    .unwrap();
    drain(&pool).await;
    refresh(&pool, true).await.unwrap().unwrap();

    assert_eq!(bot_rows(&pool, stage.bot).await, 0);
    assert_eq!(stage.contribution(&pool).await, Some((0, 3)));
    assert_no_drift(&pool).await;
    assert_eq!(
        read(&on, &score, None, StatusCode::FORBIDDEN).await,
        json!({"state":"forbidden"})
    );
    let writer = handle(&pool, reader_id(WRITER)).await;
    for board in [RATING, GROWTH] {
        let page = read(&on, board, None, StatusCode::OK).await;
        assert_eq!(handles(&page), [writer.as_str()], "{board}");
        assert!(page["next_cursor"].is_null());
    }
    let own = format!("/api/v1/reputation/authors/{writer}");
    assert_eq!(
        read(&on, &own, None, StatusCode::OK).await["rating_rank"],
        json!({"state":"ranked","position":1})
    );
}

/// AC-02, AC-03: neither rebuild from source brings the bot back.
#[sqlx::test(migrations = "./migrations")]
async fn backfill_and_recovery_never_add_the_bot(pool: PgPool) {
    use projection::recovery::{Recovery, recover};
    let stage = stage(&pool).await;
    set(&stage.vink, reader_id(1), 1, true).await;
    stage.ung(1).await;
    activate(&pool).await;
    let report = projection::backfill(&pool, true).await.unwrap().unwrap();
    assert_eq!(
        (report.entitlements, report.effective, report.profiles),
        (1, 1, 1),
        "only the member's Ưng"
    );
    assert_eq!(bot_rows(&pool, stage.bot).await, 0);
    assert_eq!(stage.contribution(&pool).await, Some((0, 1)));
    assert_no_drift(&pool).await;

    reputation::set_activation(&pool, false, "kiểm thử #1295: gián đoạn")
        .await
        .unwrap();
    // An old worker could have processed the queued Thấm after the migration.
    // It must not survive the FULL JOIN as an unmatched debit at the checkpoint.
    sqlx::query(
        "INSERT INTO reputation_entitlements
             (component,actor_id,target_id,work_id,recipient_id,effective,terminal,week_state,month_state)
         VALUES ('impact',$1,$2,$2,$3,true,false,'unstarted','unstarted')",
    )
    .bind(reader_id(1))
    .bind(dev_seed::SAMPLE_WORK)
    .bind(stage.bot)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO reputation_anchors VALUES ($1,$2,$3,true,2)")
        .bind(reader_id(1))
        .bind(dev_seed::SAMPLE_WORK)
        .bind(R1)
        .execute(&pool)
        .await
        .unwrap();
    // One pair falls in the gap, the next one is a first ON the recovery can still witness.
    set(&stage.vink, reader_id(2), 1, true).await;
    stage.ung(2).await;
    activate(&pool).await;
    set(&stage.vink, reader_id(3), 1, true).await;
    stage.ung(3).await;
    let Recovery::Checkpoint {
        current_changes, ..
    } = recover(&pool, true).await.unwrap()
    else {
        panic!("the gap was recovered");
    };
    assert_eq!(current_changes, 2, "two Ưng, no Thấm");
    drain(&pool).await;
    assert_eq!(bot_rows(&pool, stage.bot).await, 0);
    assert_eq!(stage.contribution(&pool).await, Some((0, 3)));
    assert_no_drift(&pool).await;
    assert!(
        projection::reconcile(&pool, true).await.unwrap().is_empty(),
        "a fixing reconcile writes no profile for the bot"
    );
    assert_eq!(bot_rows(&pool, stage.bot).await, 0);
    assert_eq!(stage.tham_count().await, 3);
}

async fn withdraw(pool: &PgPool) {
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(pool)
        .await
        .unwrap();
}

async fn republish(pool: &PgPool) {
    sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at)
         VALUES ($1, $2, 1, now())",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .bind(R1)
    .execute(pool)
    .await
    .unwrap();
}

/// The first Ưng can arrive after a pointer change with no Thấm event to seed work facts.
#[sqlx::test(migrations = "./migrations")]
async fn first_ung_after_republication_needs_no_tham_event(pool: PgPool) {
    let stage = stage(&pool).await;
    ready(&pool).await;
    withdraw(&pool).await;
    drain(&pool).await;
    republish(&pool).await;
    set(&stage.vink, reader_id(1), 1, true).await;
    stage.ung(1).await;
    drain(&pool).await;
    assert_eq!(stage.contribution(&pool).await, Some((0, 1)));
    assert_eq!(bot_rows(&pool, stage.bot).await, 0);
    assert_no_drift(&pool).await;
}

/// Withdrawal, a removed Thấm, republication and a suspension that is lifted again.
#[sqlx::test(migrations = "./migrations")]
async fn a_bots_work_and_standing_can_change_without_scoring_the_bot(pool: PgPool) {
    let stage = stage(&pool).await;
    let app = public_router(&pool, true);
    ready(&pool).await;
    historical(&pool).await;
    set(&stage.vink, reader_id(1), 1, true).await;
    stage.ung(1).await;
    drain(&pool).await;
    assert_eq!(stage.contribution(&pool).await, Some((0, 1)));

    withdraw(&pool).await;
    set(&stage.vink, reader_id(1), 2, false).await;
    drain(&pool).await;
    assert_eq!(
        stage.contribution(&pool).await,
        Some((0, 0)),
        "markers of a bot's work still reach the member's Ưng"
    );
    republish(&pool).await;
    set(&stage.vink, reader_id(1), 3, true).await;
    drain(&pool).await;
    assert_eq!(stage.contribution(&pool).await, Some((0, 1)));

    refresh(&pool, true).await.unwrap().unwrap();
    let bot = PrincipalId::from_uuid(stage.bot);
    let reason = SuspensionReason::parse("Kiểm thử #1295").unwrap();
    suspend_principal(&pool, bot, &reason).await.unwrap();
    drain(&pool).await;
    read(&app, RATING, None, StatusCode::OK).await;
    reinstate_principal(&pool, bot).await.unwrap();
    drain(&pool).await;
    assert_eq!(bot_rows(&pool, stage.bot).await, 0);
    let score = format!(
        "/api/v1/reputation/authors/{}",
        handle(&pool, stage.bot).await
    );
    read(&app, &score, None, StatusCode::FORBIDDEN).await;
    let page = read(&app, RATING, None, StatusCode::OK).await;
    assert_eq!(handles(&page), [handle(&pool, reader_id(WRITER)).await]);
    assert_no_drift(&pool).await;
}

/// A change to a bot's profile or standing must not invalidate any member snapshot.
#[sqlx::test(migrations = "./migrations")]
async fn bot_lifecycle_preserves_open_and_closed_member_boards(pool: PgPool) {
    authors(&pool, 3).await;
    project(&pool, 3).await;
    activate(&pool).await;
    let (week, _) = historical(&pool).await;
    refresh(&pool, true).await.unwrap().unwrap();
    let app = public_router(&pool, true);
    let closed = format!("{RATING}?period={}", week - 2);
    let before = read(&app, &closed, None, StatusCode::OK).await;
    let open = read(&app, RATING, None, StatusCode::OK).await;
    let id = new_bot(&pool).await;
    let old = handle(&pool, id).await;
    sqlx::query("INSERT INTO author_handle_names(handle,principal_id) VALUES ('bot-renamed',$1)")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE author_profiles SET current_handle='bot-renamed' WHERE principal_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    for name in [old.as_str(), "bot-renamed"] {
        read(
            &app,
            &format!("/api/v1/reputation/authors/{name}"),
            None,
            StatusCode::FORBIDDEN,
        )
        .await;
    }
    assert_eq!(read(&app, RATING, None, StatusCode::OK).await, open);
    let bot = PrincipalId::from_uuid(id);
    let reason = SuspensionReason::parse("Kiểm thử #1295").unwrap();
    suspend_principal(&pool, bot, &reason).await.unwrap();
    drain(&pool).await;
    assert_eq!(read(&app, &closed, None, StatusCode::OK).await, before);
    reinstate_principal(&pool, bot).await.unwrap();
    drain(&pool).await;
    assert_eq!(read(&app, &closed, None, StatusCode::OK).await, before);
    assert_eq!(read(&app, RATING, None, StatusCode::OK).await, open);
}

/// Members on open and closed boards at the schema an earlier binary wrote.
async fn earlier_boards(pool: &PgPool, with_bot: bool) -> (Option<Uuid>, i64) {
    let before = MIGRATOR
        .iter()
        .filter(|m| m.version < REPUTATION_MEMBER_RECIPIENTS_MIGRATION)
        .cloned()
        .collect();
    vink_store_postgres::migrate(pool, &sqlx::migrate::Migrator::with_migrations(before))
        .await
        .unwrap();
    authors(pool, 3).await;
    project(pool, 3).await;
    let bot = if with_bot {
        let bot = new_bot(pool).await;
        // Above every member, so a removed row would leave a gap at the first rank.
        sqlx::query(
            "INSERT INTO reputation_profiles
                    (principal_id, impact, contribution, score_micros, formula_version)
             VALUES ($1, 9, 0, 1064266346, 1)",
        )
        .bind(bot)
        .execute(pool)
        .await
        .unwrap();
        Some(bot)
    } else {
        None
    };
    reputation::set_activation(pool, true, "kiểm thử #1295: trước migration")
        .await
        .unwrap();
    let (week, _) = historical(pool).await;
    // More than the ten closed weeks rebuilt in one pass, even during the grace period.
    sqlx::query("UPDATE reputation_readiness SET week_start=$1")
        .bind(week - 13)
        .execute(pool)
        .await
        .unwrap();
    refresh(pool, true).await.unwrap().unwrap();
    refresh(pool, false).await.unwrap().unwrap();
    (bot, week)
}

async fn visibility(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT visibility FROM reputation_statistics_state")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_migration_removes_a_bot_from_open_boards_without_a_gap(pool: PgPool) {
    let (bot, week) = earlier_boards(&pool, true).await;
    let bot = bot.unwrap();
    let closed = format!("{RATING}?period={}", week - 2);
    let app = public_router(&pool, true);
    assert_eq!(
        handles(&read(&app, &closed, None, StatusCode::OK).await)[0],
        handle(&pool, bot).await
    );
    assert!(bot_rows(&pool, bot).await > 1, "projected by the old rule");
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            REPUTATION_MEMBER_RECIPIENTS_MIGRATION,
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
    assert_eq!(bot_rows(&pool, bot).await, 0);
    // The fixture gives members a score without its Thấm, so only they may drift.
    let drift = projection::reconcile(&pool, false).await.unwrap();
    assert!(drift.iter().all(|row| row.recipient != bot), "{drift:?}");
    // The boards of the old rule are withheld until the worker's next pass rebuilds them.
    read(&app, RATING, None, StatusCode::CONFLICT).await;
    refresh(&pool, false).await.unwrap().unwrap();
    let page = read(&app, RATING, None, StatusCode::OK).await;
    let members: Vec<String> = (1..=3).map(fixture_handle).collect();
    assert_eq!(handles(&page), members);
    read(&app, &closed, None, StatusCode::CONFLICT).await;
    refresh(&pool, false).await.unwrap().unwrap();
    let page = read(&app, &closed, None, StatusCode::OK).await;
    assert_eq!(handles(&page), members);
}

#[sqlx::test(migrations = false)]
async fn without_a_bot_the_migration_keeps_boards_and_can_be_backed_out(pool: PgPool) {
    earlier_boards(&pool, false).await;
    let app = public_router(&pool, true);
    let before = (
        visibility(&pool).await,
        read(&app, RATING, None, StatusCode::OK).await,
    );
    migrate(&pool).await.unwrap();
    let after = (
        visibility(&pool).await,
        read(&app, RATING, None, StatusCode::OK).await,
    );
    assert_eq!(after, before, "AC-06: same snapshot, no rebuild");

    let mut conn = pool.acquire().await.unwrap();
    sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [REPUTATION_MEMBER_RECIPIENTS_MIGRATION]
    );
    new_bot(&pool).await;
    let error = sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().message(),
        "rollback would let bot accounts receive reputation"
    );
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
}
