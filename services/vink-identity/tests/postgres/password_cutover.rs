//! Upgrade a pre-cutover Identity database containing both kinds of account and pending mail.
use sqlx::PgPool;
use std::{os::unix::fs::PermissionsExt, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Notify;
use uuid::Uuid;
use vink_identity::{
    accounts::AccountStore,
    credential::ChallengeHandle,
    delivery::{DeliveryPolicy, Worker},
    email_code::{Code, EmailAddress, Policy},
    mail::{LocalOutbox, Transport},
    outcome::{ChallengeOutcome, NewSession, SignInOutcome},
    password::{Password, Username, hash_password},
    persistence::{MIGRATOR, migrate},
};

struct Harness {
    store: AccountStore,
    worker: Worker,
    outbox: PathBuf,
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.outbox);
    }
}

fn policy() -> Policy {
    Policy {
        max_challenges_per_window: 50,
        max_email_changes_per_window: 50,
        max_challenges_globally: 500,
        ..Policy::default()
    }
}

fn harness(pool: &PgPool) -> Harness {
    let outbox = std::env::temp_dir().join(format!("vink-cutover-outbox-{}", Uuid::now_v7()));
    std::fs::create_dir(&outbox).unwrap();
    std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700)).unwrap();
    let wake = Arc::new(Notify::new());
    Harness {
        store: AccountStore::new(pool.clone(), policy(), wake.clone()),
        worker: Worker::new(
            pool.clone(),
            Arc::new(LocalOutbox::open(&outbox).unwrap()) as Transport,
            DeliveryPolicy::default(),
            wake,
        ),
        outbox,
    }
}

fn user(raw: &str) -> Username {
    Username::parse(raw).unwrap()
}

fn pass(raw: &str) -> Password {
    Password::parse(raw).unwrap()
}

fn hashed(raw: &str) -> String {
    hash_password(&pass(raw)).unwrap()
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

impl Harness {
    async fn code(&self, handle: &ChallengeHandle) -> Code {
        self.worker.run_once().await.unwrap();
        let text = std::fs::read_to_string(self.outbox.join(format!("{}.txt", handle.id.simple())))
            .unwrap();
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix("X-Vink-Code: "))
            .unwrap();
        Code::parse(line).unwrap()
    }

    /// First sign-in of `raw`: creates the account (or finds it) and a session.
    async fn email_sign_in(&self, raw: &str) -> NewSession {
        let address = EmailAddress::parse(raw).unwrap();
        let ChallengeOutcome::Issued { handle, .. } =
            self.store.start_sign_in(&address).await.unwrap()
        else {
            panic!("rate limited");
        };
        match self
            .store
            .complete_sign_in(&handle, &self.code(&handle).await)
            .await
            .unwrap()
        {
            SignInOutcome::Authenticated(session) => session,
            other => panic!("unexpected sign-in outcome: {other:?}"),
        }
    }
}

/// Waits until a backend other than the test's is blocked on a lock held by `holder`.
async fn wait_until_blocked(pool: &PgPool) {
    for _ in 0..400 {
        let blocked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no backend became blocked");
}

#[sqlx::test(migrations = false)]
async fn cutover_fences_pending_mail_and_preserves_accounts_and_sessions(pool: PgPool) {
    MIGRATOR.run_to(20261208000000, &pool).await.unwrap();
    let h = harness(&pool);
    let dual = h.email_sign_in("dual@example.test").await;
    let otp = h.email_sign_in("otp@example.test").await;
    let hash = hashed("mat-khau-moi-123");
    sqlx::query(
        "INSERT INTO account_passwords(account_id,username,password_hash) VALUES ($1,'tac_gia',$2)",
    )
    .bind(dual.account_id)
    .bind(&hash)
    .execute(&pool)
    .await
    .unwrap();
    let address = EmailAddress::parse("otp@example.test").unwrap();
    let ChallengeOutcome::Issued { handle, .. } = h.store.start_sign_in(&address).await.unwrap()
    else {
        panic!("challenge")
    };
    // Reconstruct the persisted state of an unsent, session-bound legacy proof.
    let digits: String =
        sqlx::query_scalar("SELECT code FROM mail_deliveries WHERE challenge_id=$1")
            .bind(handle.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let code = Code::parse(&digits).unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE email_challenges SET purpose='enroll_password',account_id=$2,enrollment_session_id=$3 WHERE id=$1")
        .bind(handle.id).bind(otp.account_id).bind(otp.session_id).execute(&mut *tx).await.unwrap();
    sqlx::query("UPDATE mail_deliveries SET purpose='enroll_password' WHERE challenge_id=$1")
        .bind(handle.id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let other_pool = pool.clone();
    let migration = tokio::spawn(async move { migrate(&other_pool).await });
    wait_until_blocked(&pool).await;
    tx.commit().await.unwrap();
    assert_eq!(
        migration.await.unwrap().unwrap().applied,
        [
            20261209000000,
            20261210000000,
            20261211000000,
            20261214000000,
            20261222000000,
            20261223000000,
            20261228000000,
            20261228010000,
            20261231000000,
            20261231010000
        ]
    );
    assert!(migrate(&pool).await.unwrap().applied.is_empty());
    assert_eq!(h.worker.run_once().await.unwrap(), 0);
    for _ in 0..2 {
        assert!(matches!(
            h.store.complete_sign_in(&handle, &code).await.unwrap(),
            SignInOutcome::Rejected(vink_identity::contract::ChallengeRejection::ChallengeClosed)
        ));
    }
    assert!(
        !h.outbox
            .join(format!("{}.txt", handle.id.simple()))
            .exists()
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM email_challenges WHERE purpose='enroll_password'"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM mail_deliveries WHERE purpose='enroll_password'"
        )
        .await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_passwords").await,
        1
    );
    let persisted: String =
        sqlx::query_scalar("SELECT password_hash FROM account_passwords WHERE account_id=$1")
            .bind(dual.account_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(persisted, hash);
    for session in [&dual, &otp] {
        assert_eq!(
            h.store
                .verify(&session.credential.encode())
                .await
                .unwrap()
                .unwrap()
                .session_id,
            session.session_id
        );
    }
    assert_eq!(
        h.store
            .sign_in_password(&user("tac_gia").into(), "mat-khau-moi-123")
            .await
            .unwrap()
            .unwrap()
            .account_id,
        dual.account_id
    );
    assert_eq!(
        h.email_sign_in("otp@example.test").await.account_id,
        otp.account_id
    );
    assert_eq!(
        h.email_sign_in("dual@example.test").await.account_id,
        dual.account_id
    );
    let rejected = sqlx::query("UPDATE email_challenges SET purpose='enroll_password',account_id=$1 WHERE address='otp@example.test'")
        .bind(otp.account_id).execute(&pool).await.unwrap_err();
    assert_eq!(
        rejected.as_database_error().unwrap().constraint(),
        Some("email_challenges_purpose_check")
    );
}
