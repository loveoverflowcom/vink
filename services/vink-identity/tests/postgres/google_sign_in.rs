//! PR 2 (#1241, EPIC #1237): Google sign-in Identity storage on real PostgreSQL — migration &
//! rollback on realistic data (AC-01), T1–T3, five ordered rules, outbox, limits, proof bindings
//! and two-connection concurrency races (AC-02), cancel, prune, operator unlink during in-flight
//! callbacks and Staff isolation (AC-03).

use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::Arc;

use sqlx::PgPool;
use tokio::sync::{Barrier, Notify};
use uuid::Uuid;
use vink_identity::accounts::{
    AccountStore, Retention, disable_account, enable_account, prune, unlink_external_identity,
};
use vink_identity::contract::{CredentialRejection, SessionPurpose};
use vink_identity::credential::{ChallengeHandle, SessionCredential};
use vink_identity::delivery::{DeliveryPolicy, Worker};
use vink_identity::email_code::{Code, EmailAddress, Policy};
use vink_identity::external::{
    ExternalProvider, ExternalSignInHandle, ProviderSubject, VerifiedExternalClaims,
};
use vink_identity::mail::LocalOutbox;
use vink_identity::outcome::{
    ChallengeOutcome, EmailChangeStart, ExternalIdentityUnlink, ExternalLinkOutcome,
    ExternalLinkRejection, ExternalSignInCancel, ExternalSignInConsume, ExternalSignInOutcome,
    ExternalSignInRejection, NewSession, SignInOutcome, StaffSignInStart, Throttle,
    VerifyRegistrationOutcome,
};
use vink_identity::password::{Password, Username};
use vink_identity::persistence::{MIGRATOR, SchemaState, migrate, schema_state};

#[path = "google_sign_in/contention.rs"]
mod contention;

const DOWN_GOOGLE: &str =
    include_str!("../../migrations-rollback/20261222000000_google_sign_in.down.sql");
const PASSWORD: &str = "mat-khau-google-2026";

struct GoogleRig {
    store: AccountStore,
    worker: Worker,
    outbox: PathBuf,
}

impl Drop for GoogleRig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.outbox);
    }
}

impl GoogleRig {
    fn new(pool: &PgPool) -> Self {
        let outbox = std::env::temp_dir().join(format!("vink-google-outbox-{}", Uuid::now_v7()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&outbox)
            .unwrap();
        let wake = Arc::new(Notify::new());
        let store = AccountStore::new(pool.clone(), Policy::default(), wake.clone());
        let transport = Arc::new(LocalOutbox::open(&outbox).unwrap());
        let worker = Worker::new(pool.clone(), transport, DeliveryPolicy::default(), wake);
        Self {
            store,
            worker,
            outbox,
        }
    }

    async fn read_mail(&self, handle: &ChallengeHandle) -> (Code, String) {
        self.worker.run_once().await.unwrap();
        let text = std::fs::read_to_string(self.outbox.join(format!("{}.txt", handle.id.simple())))
            .expect("delivered outbox mail");
        let raw_code = text
            .lines()
            .find_map(|line| line.strip_prefix("X-Vink-Code: "))
            .expect("code header");
        (Code::parse(raw_code).unwrap(), text)
    }

    async fn start_and_consume(&self) -> ExternalSignInHandle {
        let started = self
            .store
            .start_external_sign_in(ExternalProvider::Google)
            .await
            .unwrap();
        let ExternalSignInConsume::Consumed(consumed) = self
            .store
            .consume_external_sign_in(
                ExternalProvider::Google,
                &started.handle,
                started.state.expose(),
            )
            .await
            .unwrap()
        else {
            panic!("expected T1 consume to succeed");
        };
        assert_eq!(consumed.nonce, started.nonce);
        assert_eq!(consumed.pkce_verifier, started.pkce_verifier);
        started.handle
    }

    async fn register_password_account(&self, email: &str, username: &str) -> NewSession {
        let address = EmailAddress::parse(email).unwrap();
        let ChallengeOutcome::Issued { handle, .. } =
            self.store.start_registration(&address).await.unwrap()
        else {
            panic!("registration challenge");
        };
        let (code, _) = self.read_mail(&handle).await;
        let VerifyRegistrationOutcome::Verified(reg) = self
            .store
            .verify_registration_challenge(&handle, &code)
            .await
            .unwrap()
        else {
            panic!("verify registration");
        };
        self.store
            .complete_registration_with_token(
                &reg.token,
                Some(&address),
                Some(&Username::parse(username).unwrap()),
                &Password::parse(PASSWORD).unwrap(),
            )
            .await
            .unwrap()
            .unwrap()
    }

    async fn sign_in_staff(&self, username: &str) -> NewSession {
        let StaffSignInStart::SecondFactor { handle, .. } = self
            .store
            .start_staff_sign_in(&Username::parse(username).unwrap().into(), PASSWORD)
            .await
            .unwrap()
        else {
            panic!("staff first factor");
        };
        let (code, _) = self.read_mail(&handle).await;
        let SignInOutcome::Authenticated(session) = self
            .store
            .complete_staff_sign_in(&handle, &code)
            .await
            .unwrap()
        else {
            panic!("staff second factor");
        };
        session
    }
}

fn google_claims(
    sub: &str,
    email: Option<&str>,
    email_verified: bool,
    hosted_domain: Option<&str>,
) -> VerifiedExternalClaims {
    VerifiedExternalClaims {
        provider: ExternalProvider::Google,
        subject: ProviderSubject::parse(sub).unwrap(),
        email: email.map(|raw| EmailAddress::parse(raw).unwrap()),
        email_verified,
        hosted_domain: hosted_domain.map(ToOwned::to_owned),
    }
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// Columns, constraints and indexes of the public schema, one readable line each.
async fn schema_lines(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT line FROM (
             SELECT format('column %s.%s %s not_null=%s', c.relname, a.attname,
                           format_type(a.atttypid, a.atttypmod), a.attnotnull) AS line
               FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid
              WHERE c.relnamespace = 'public'::regnamespace AND c.relkind = 'r'
                AND a.attnum > 0 AND NOT a.attisdropped
             UNION ALL
             SELECT format('constraint %s %s %s', conrelid::regclass, conname,
                           pg_get_constraintdef(oid))
               FROM pg_constraint WHERE connamespace = 'public'::regnamespace
             UNION ALL
             SELECT indexdef FROM pg_indexes WHERE schemaname = 'public'
         ) AS described ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every stored row of the tables that existed before the migration.
async fn existing_rows(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT line FROM (
             SELECT 'accounts ' || t::text AS line FROM accounts t
             UNION ALL SELECT 'account_emails ' || t::text FROM account_emails t
             UNION ALL SELECT 'account_passwords ' || t::text FROM account_passwords t
             UNION ALL SELECT 'account_deletions ' || t::text FROM account_deletions t
             UNION ALL SELECT 'registration_sessions ' || t::text FROM registration_sessions t
             UNION ALL SELECT 'sessions ' || t::text FROM sessions t
             UNION ALL SELECT 'email_challenges ' || t::text FROM email_challenges t
             UNION ALL SELECT 'mail_deliveries ' || t::text FROM mail_deliveries t
         ) AS stored ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// AC-01: upgrade does not backfill links by email, preserves all existing accounts/sessions/mail,
/// enforces schema invariants in both directions, rolls back cleanly keeping accounts and sessions,
/// and migrates forward again cleanly.
#[sqlx::test(migrations = false)]
async fn google_migration_preserves_existing_data_and_recovers_cleanly(pool: PgPool) {
    MIGRATOR.run_to(20261214000000, &pool).await.unwrap();
    let rig = GoogleRig::new(&pool);

    // Seed realistic pre-upgrade data: password account (with Product + Staff sessions),
    // OTP-only account, disabled account, retired account, pending sign-in challenge + delivery.
    let pw_product = rig
        .register_password_account("quan.tri@gmail.com", "quan_tri_g")
        .await;
    // A Staff row as this schema's binary wrote it, for the same reason.
    let staff_credential = SessionCredential::generate(SessionPurpose::Staff).unwrap();
    sqlx::query(
        "INSERT INTO sessions (id, account_id, token_hash, expires_at, purpose)
         VALUES ($1, $2, $3, now() + interval '8 hours', 'staff')",
    )
    .bind(Uuid::now_v7())
    .bind(pw_product.account_id)
    .bind(staff_credential.hash().as_slice())
    .execute(&pool)
    .await
    .unwrap();

    let otp_email = EmailAddress::parse("chi.otp@gmail.com").unwrap();
    let ChallengeOutcome::Issued {
        handle: otp_handle, ..
    } = rig.store.start_sign_in(&otp_email).await.unwrap()
    else {
        panic!("otp start");
    };
    let (otp_code, _) = rig.read_mail(&otp_handle).await;
    let SignInOutcome::Authenticated(otp_session) = rig
        .store
        .complete_sign_in(&otp_handle, &otp_code)
        .await
        .unwrap()
    else {
        panic!("otp complete");
    };

    let disabled_session = rig
        .register_password_account("bi.khoa@gmail.com", "bi_khoa_g")
        .await;
    disable_account(&pool, disabled_session.account_id)
        .await
        .unwrap();

    let retired_session = rig
        .register_password_account("da.xoa@gmail.com", "da_xoa_g")
        .await;
    // By mailbox proof: password checks need 20261228000000_email_password_sign_in.
    let retired_email = EmailAddress::parse("da.xoa@gmail.com").unwrap();
    let ChallengeOutcome::Issued { handle, .. } = rig
        .store
        .start_deletion(&retired_email, Some(retired_session.account_id))
        .await
        .unwrap()
    else {
        panic!("deletion start");
    };
    let (code, _) = rig.read_mail(&handle).await;
    rig.store
        .complete_deletion_code(
            &handle,
            &code,
            Some(retired_session.account_id),
            Uuid::now_v7(),
        )
        .await
        .unwrap()
        .unwrap();

    let pending_email = EmailAddress::parse("cho.ma@vi-du.vn").unwrap();
    let ChallengeOutcome::Issued {
        handle: pending_challenge,
        ..
    } = rig.store.start_sign_in(&pending_email).await.unwrap()
    else {
        panic!("pending challenge");
    };

    let schema_before = schema_lines(&pool).await;
    let rows_before = existing_rows(&pool).await;

    // Upgrade stops at 20261222000000 and does not backfill any external links.
    MIGRATOR.run_to(20261222000000, &pool).await.unwrap();
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        0,
        "upgrade must never backfill links by email"
    );
    assert_eq!(existing_rows(&pool).await, rows_before);
    assert_eq!(
        rig.store
            .verify_for(&pw_product.credential.encode(), SessionPurpose::Product)
            .await
            .unwrap()
            .unwrap()
            .account_id,
        pw_product.account_id
    );
    assert_eq!(
        rig.store
            .verify_for(&staff_credential.encode(), SessionPurpose::Staff)
            .await
            .unwrap()
            .unwrap()
            .account_id,
        pw_product.account_id
    );
    assert_eq!(
        rig.store
            .verify(&otp_session.credential.encode())
            .await
            .unwrap()
            .unwrap()
            .account_id,
        otp_session.account_id
    );

    // Schema fences: 1-to-1 both directions and purpose-checked proofs.
    let g_handle = rig.start_and_consume().await;
    let ExternalSignInOutcome::Authenticated(g_session) = rig
        .store
        .complete_external_sign_in(
            &g_handle,
            &google_claims("sub-new-gmail", Some("moi@gmail.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 4 create");
    };
    // Same account cannot take a second Google sub.
    assert!(
        sqlx::query(
            "INSERT INTO account_external_identities (provider, provider_subject, account_id)
             VALUES ('google', 'sub-second-for-same-account', $1)",
        )
        .bind(g_session.account_id)
        .execute(&pool)
        .await
        .is_err()
    );
    // Same Google sub cannot link to a second account.
    assert!(
        sqlx::query(
            "INSERT INTO account_external_identities (provider, provider_subject, account_id)
             VALUES ('google', 'sub-new-gmail', $1)",
        )
        .bind(otp_session.account_id)
        .execute(&pool)
        .await
        .is_err()
    );
    // A `sign_in` challenge cannot carry an `external_link_proofs` row.
    assert!(
        sqlx::query(
            "INSERT INTO external_link_proofs
                 (challenge_id, sign_in_id, purpose, provider, provider_subject)
             VALUES ($1, $2, 'google_sign_up', 'google', 'sub-wrong-purpose')",
        )
        .bind(pending_challenge.id)
        .bind(g_handle.id)
        .execute(&pool)
        .await
        .is_err()
    );

    // Also create a pending google_link challenge + delivery before rollback.
    let link_sign_in = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired { .. } = rig
        .store
        .complete_external_sign_in(
            &link_sign_in,
            &google_claims("sub-link-otp", Some("chi.otp@gmail.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 3 confirm");
    };

    // Rollback in one transaction: drops Google tables and Google challenges/deliveries only.
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(DOWN_GOOGLE).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();

    for dropped in [
        "account_external_identities",
        "external_sign_ins",
        "external_link_proofs",
        "external_identity_unlinks",
    ] {
        let present: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
            .bind(dropped)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!present, "{dropped} must be dropped on rollback");
    }
    assert_eq!(schema_lines(&pool).await, schema_before);
    let rows_after = existing_rows(&pool).await;
    for row in &rows_before {
        assert!(rows_after.contains(row), "rollback changed an existing row");
    }
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM email_challenges WHERE purpose IN ('google_sign_up', 'google_link')"
        )
        .await,
        0
    );
    // Existing accounts, sessions (including Google-created account), Staff and pending non-Google challenge survive!
    assert_eq!(
        rig.store
            .verify_for(&staff_credential.encode(), SessionPurpose::Staff)
            .await
            .unwrap()
            .unwrap()
            .account_id,
        pw_product.account_id
    );
    assert_eq!(
        rig.store
            .verify(&g_session.credential.encode())
            .await
            .unwrap()
            .unwrap()
            .account_id,
        g_session.account_id
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM email_challenges WHERE id = $1")
            .bind(pending_challenge.id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    // The Google-created account can still sign in with email OTP after schema rollback.
    let moi_email = EmailAddress::parse("moi@gmail.com").unwrap();
    let ChallengeOutcome::Issued {
        handle: fallback_h, ..
    } = rig.store.start_sign_in(&moi_email).await.unwrap()
    else {
        panic!("fallback otp");
    };
    let (fallback_code, _) = rig.read_mail(&fallback_h).await;
    let SignInOutcome::Authenticated(fallback_session) = rig
        .store
        .complete_sign_in_for_policy(&fallback_h, &fallback_code, SessionPurpose::Product, false)
        .await
        .unwrap()
    else {
        panic!("fallback complete");
    };
    assert_eq!(fallback_session.account_id, g_session.account_id);

    // Re-upgrade cleanly; Google account now needs to re-link via Rule 3 OTP.
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Pending);
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            20261222000000,
            20261223000000,
            20261228000000,
            20261228010000,
            20261231000000,
            20261231010000
        ]
    );
    let relink = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &relink,
                &google_claims("sub-new-gmail", Some("moi@gmail.com"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::ConfirmRequired { .. }
    ));
}

/// AC-02: T1 consumes exactly once under two concurrent connections, clears nonce & verifier,
/// rejects wrong state/browser/replay/expiry without affecting sibling sign-ins, and records
/// provider errors only for a matching state.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn t1_consumes_once_under_concurrency_and_protects_other_sign_ins(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let s1 = rig
        .store
        .start_external_sign_in(ExternalProvider::Google)
        .await
        .unwrap();
    let s2 = rig
        .store
        .start_external_sign_in(ExternalProvider::Google)
        .await
        .unwrap();

    // Wrong state and wrong browser handle fail without touching s1 or s2.
    assert!(matches!(
        rig.store
            .consume_external_sign_in(ExternalProvider::Google, &s1.handle, "wrong-state")
            .await
            .unwrap(),
        ExternalSignInConsume::Closed
    ));
    assert!(matches!(
        rig.store
            .consume_external_sign_in(ExternalProvider::Google, &s2.handle, s1.state.expose())
            .await
            .unwrap(),
        ExternalSignInConsume::Closed
    ));
    assert!(
        !rig.store
            .reject_external_sign_in_callback(ExternalProvider::Google, &s1.handle, "wrong-state")
            .await
            .unwrap()
    );

    // Two concurrent callbacks race on s1: exactly one receives (nonce, pkce_verifier).
    let barrier = Arc::new(Barrier::new(2));
    let (r1, r2) = tokio::join!(
        {
            let store = rig.store.clone();
            let handle = s1.handle.clone();
            let state = s1.state.expose().to_owned();
            let barrier = barrier.clone();
            async move {
                barrier.wait().await;
                store
                    .consume_external_sign_in(ExternalProvider::Google, &handle, &state)
                    .await
                    .unwrap()
            }
        },
        {
            let store = rig.store.clone();
            let handle = s1.handle.clone();
            let state = s1.state.expose().to_owned();
            let barrier = barrier.clone();
            async move {
                barrier.wait().await;
                store
                    .consume_external_sign_in(ExternalProvider::Google, &handle, &state)
                    .await
                    .unwrap()
            }
        }
    );
    let wins = [&r1, &r2]
        .into_iter()
        .filter(|r| matches!(r, ExternalSignInConsume::Consumed(_)))
        .count();
    assert_eq!(wins, 1, "exactly one callback may consume T1");

    // Secrets are cleared immediately in DB and replay fails.
    let cleared: bool = sqlx::query_scalar(
        "SELECT consumed_at IS NOT NULL AND nonce IS NULL AND pkce_verifier IS NULL
           FROM external_sign_ins WHERE id = $1",
    )
    .bind(s1.handle.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(cleared);
    assert!(matches!(
        rig.store
            .consume_external_sign_in(ExternalProvider::Google, &s1.handle, s1.state.expose())
            .await
            .unwrap(),
        ExternalSignInConsume::Closed
    ));

    // Sibling s2 was untouched and handles provider error (`access_denied`) through T1.
    assert!(
        rig.store
            .reject_external_sign_in_callback(
                ExternalProvider::Google,
                &s2.handle,
                s2.state.expose(),
            )
            .await
            .unwrap()
    );
    assert!(
        !rig.store
            .reject_external_sign_in_callback(
                ExternalProvider::Google,
                &s2.handle,
                s2.state.expose(),
            )
            .await
            .unwrap()
    );

    // Expired sign-in cannot be consumed.
    let s3 = rig
        .store
        .start_external_sign_in(ExternalProvider::Google)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE external_sign_ins
            SET created_at = now() - interval '15 minutes',
                expires_at = now() - interval '5 minutes'
          WHERE id = $1",
    )
    .bind(s3.handle.id)
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        rig.store
            .consume_external_sign_in(ExternalProvider::Google, &s3.handle, s3.state.expose())
            .await
            .unwrap(),
        ExternalSignInConsume::Closed
    ));
}

/// AC-02: five ordered rules of §2, Rule 1 ignores token email/missing email, Gmail dot/`+`
/// preserved verbatim, Workspace `hd` verified, Rules 3 and 5 indistinguishable before OTP, and
/// `google_link` does not consume the account's `change_email` quota.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn t2_enforces_five_ordered_rules_and_keeps_rule_3_and_5_indistinguishable(pool: PgPool) {
    let rig = GoogleRig::new(&pool);

    // Rule 2: unlinked sub with email_verified = false or missing email -> EmailUnverified.
    let h = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &h,
                &google_claims("sub-u1", Some("a@gmail.com"), false, None)
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::EmailUnverified)
    ));
    let h = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(&h, &google_claims("sub-u2", None, true, None))
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::EmailUnverified)
    ));

    // Rule 4a: exact gmail.com with dots and `+tag` preserved verbatim (no folding).
    let h = rig.start_and_consume().await;
    let ExternalSignInOutcome::Authenticated(gmail_session) = rig
        .store
        .complete_external_sign_in(
            &h,
            &google_claims("sub-A", Some("Tac.Gia+Tho@GMAIL.COM"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 4 gmail");
    };
    let stored_email: String =
        sqlx::query_scalar("SELECT address FROM account_emails WHERE account_id = $1")
            .bind(gmail_session.account_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored_email, "tac.gia+tho@gmail.com");
    // Issued session is Product only, never Staff.
    assert_eq!(
        rig.store
            .verify_for(&gmail_session.credential.encode(), SessionPurpose::Staff)
            .await
            .unwrap(),
        Err(CredentialRejection::WrongPurpose)
    );

    // Rule 4b: Google Workspace with valid matching `hd` creates atomically.
    let h = rig.start_and_consume().await;
    let ExternalSignInOutcome::Authenticated(ws_session) = rig
        .store
        .complete_external_sign_in(
            &h,
            &google_claims(
                "sub-WS",
                Some("bien.tap@toa-soan.vn"),
                true,
                Some("TOA-SOAN.VN"),
            ),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 4 workspace");
    };
    assert_ne!(ws_session.account_id, gmail_session.account_id);

    // Rule 1: `sub-A` already linked -> signs into A even with B's email or NO email or unverified!
    let h = rig.start_and_consume().await;
    let ExternalSignInOutcome::Authenticated(s_no_email) = rig
        .store
        .complete_external_sign_in(&h, &google_claims("sub-A", None, false, None))
        .await
        .unwrap()
    else {
        panic!("Rule 1 without email");
    };
    assert_eq!(s_no_email.account_id, gmail_session.account_id);

    let h = rig.start_and_consume().await;
    let ExternalSignInOutcome::Authenticated(s_other_email) = rig
        .store
        .complete_external_sign_in(
            &h,
            &google_claims(
                "sub-A",
                Some("bien.tap@toa-soan.vn"),
                true,
                Some("toa-soan.vn"),
            ),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 1 with B email");
    };
    assert_eq!(s_other_email.account_id, gmail_session.account_id);

    // Rule 1 when A is disabled -> AccountDisabled (never falls through to B's email!).
    disable_account(&pool, gmail_session.account_id)
        .await
        .unwrap();
    let h = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &h,
                &google_claims(
                    "sub-A",
                    Some("bien.tap@toa-soan.vn"),
                    true,
                    Some("toa-soan.vn")
                ),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::AccountDisabled)
    ));

    // Rule 5: free third-party mailbox (or empty/mismatched `hd`) -> ConfirmRequired + `google_sign_up` mail.
    let h5 = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired { challenge: c5, .. } = rig
        .store
        .complete_external_sign_in(
            &h5,
            &google_claims("sub-third", Some("ban.doc@yahoo.com"), true, Some("")),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 5 confirm");
    };
    let (_, mail5) = rig.read_mail(&c5).await;
    assert!(mail5.contains("X-Vink-Purpose: google_sign_up"));
    assert!(mail5.contains("tạo tài khoản"));

    // Rule 3: existing account (even disabled or already linked to another Google sub!) ->
    // SAME ConfirmRequired shape before OTP; distinct `google_link` mail for mailbox owner only.
    let h3_disabled = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c3_disabled,
        ..
    } = rig
        .store
        .complete_external_sign_in(
            &h3_disabled,
            &google_claims("sub-other-for-A", Some("tac.gia+tho@gmail.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 3 disabled account must stay indistinguishable before OTP");
    };
    let (_, mail3) = rig.read_mail(&c3_disabled).await;
    assert!(mail3.contains("X-Vink-Purpose: google_link"));
    assert!(mail3.contains("liên kết Google với tài khoản Vink đang có"));

    // Rule 3 rate limit: 3 per address / 15m applies, but does NOT consume per-account email-change quota.
    let existing = rig
        .register_password_account("han.muc@gmail.com", "han_muc_u")
        .await;
    // Clear registration challenge window first.
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();
    for i in 0..3 {
        let h = rig.start_and_consume().await;
        assert!(matches!(
            rig.store
                .complete_external_sign_in(
                    &h,
                    &google_claims(
                        &format!("sub-lim-{i}"),
                        Some("han.muc@gmail.com"),
                        true,
                        None
                    ),
                )
                .await
                .unwrap(),
            ExternalSignInOutcome::ConfirmRequired { .. }
        ));
    }
    let h_fourth = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &h_fourth,
                &google_claims("sub-lim-3", Some("han.muc@gmail.com"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::RateLimited(Throttle::Address))
    ));
    // Account can STILL start an email change to a new address because `google_link` used NULL `account_id`.
    let new_addr = EmailAddress::parse("dia.chi.moi@vi-du.vn").unwrap();
    assert!(matches!(
        rig.store
            .start_email_change(&existing.credential.encode(), &new_addr)
            .await
            .unwrap(),
        EmailChangeStart::Issued(ChallengeOutcome::Issued { .. })
    ));
}

/// AC-02: T3 checks browser+challenge handle pair, 5 failed attempts, expiry, email change away
/// and back (generation bump), disable+re-enable, account deletion, already-linked account, and
/// `google_sign_up` collision without ever switching purpose or leaving orphan accounts.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn t3_enforces_proof_bindings_attempts_generation_and_standing(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let existing = rig
        .register_password_account("goc@vi-du.vn", "nguoi_goc")
        .await;
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();

    // 1. 5 wrong codes close the proof and sign-in; 6th attempt with the real code fails.
    let h_fail = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_fail, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_fail,
            &google_claims("sub-5fail", Some("goc@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm");
    };
    let (real_code, _) = rig.read_mail(&c_fail).await;
    let wrong = Code::parse(if real_code.expose() == "000000" {
        "111111"
    } else {
        "000000"
    })
    .unwrap();
    // Mismatched browser handle is rejected without burning attempts.
    let other_browser = ExternalSignInHandle::generate(h_fail.id).unwrap();
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&other_browser, &c_fail, &wrong)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));
    for _ in 0..4 {
        assert!(matches!(
            rig.store
                .complete_external_link_challenge(&h_fail, &c_fail, &wrong)
                .await
                .unwrap(),
            ExternalLinkOutcome::Rejected(ExternalLinkRejection::InvalidCode)
        ));
    }
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&h_fail, &c_fail, &wrong)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&h_fail, &c_fail, &real_code)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));

    // 2. Email changed away AND changed back: generation bumped -> old proof closed.
    let h_gen = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_gen, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_gen,
            &google_claims("sub-gen", Some("goc@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm gen");
    };
    let (code_gen, _) = rig.read_mail(&c_gen).await;
    for target_mail in ["tam@vi-du.vn", "goc@vi-du.vn"] {
        sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
            .execute(&pool)
            .await
            .unwrap();
        let addr = EmailAddress::parse(target_mail).unwrap();
        let EmailChangeStart::Issued(ChallengeOutcome::Issued { handle: ch, .. }) = rig
            .store
            .start_email_change(&existing.credential.encode(), &addr)
            .await
            .unwrap()
        else {
            panic!("email change start");
        };
        let (ec_code, _) = rig.read_mail(&ch).await;
        rig.store
            .complete_email_change(&existing.credential.encode(), &ch, &ec_code)
            .await
            .unwrap();
    }
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&h_gen, &c_gen, &code_gen)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));

    // 3. Disable then re-enable between T2 and T3 closes the proof permanently.
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();
    let h_dis = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_dis, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_dis,
            &google_claims("sub-dis", Some("goc@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm dis");
    };
    let (code_dis, _) = rig.read_mail(&c_dis).await;
    disable_account(&pool, existing.account_id).await.unwrap();
    enable_account(&pool, existing.account_id).await.unwrap();
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&h_dis, &c_dis, &code_dis)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));

    // 4. `google_link` happy path, then a second Google sub for the same account gets AlreadyLinked.
    let h_ok = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_ok, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_ok,
            &google_claims("sub-first-link", Some("goc@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm ok");
    };
    let (code_ok, _) = rig.read_mail(&c_ok).await;
    let ExternalLinkOutcome::Authenticated(linked_session) = rig
        .store
        .complete_external_link_challenge(&h_ok, &c_ok, &code_ok)
        .await
        .unwrap()
    else {
        panic!("expected link success");
    };
    assert_eq!(linked_session.account_id, existing.account_id);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM external_link_proofs").await,
        0
    );

    let h_dup = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_dup, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_dup,
            &google_claims("sub-second-link", Some("goc@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm dup");
    };
    let (code_dup, _) = rig.read_mail(&c_dup).await;
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&h_dup, &c_dup, &code_dup)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::AlreadyLinked)
    ));

    // 5. `google_sign_up` happy path vs email registered in between (never switches purpose!).
    let h_su = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_su, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_su,
            &google_claims("sub-su-ok", Some("moi@yahoo.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm su");
    };
    let (code_su, _) = rig.read_mail(&c_su).await;
    let ExternalLinkOutcome::Authenticated(su_session) = rig
        .store
        .complete_external_link_challenge(&h_su, &c_su, &code_su)
        .await
        .unwrap()
    else {
        panic!("su complete");
    };
    assert_ne!(su_session.account_id, existing.account_id);

    // Competing registration steals the address before `google_sign_up` T3 completes.
    let h_race = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_race, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_race,
            &google_claims("sub-su-race", Some("chen@yahoo.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm race");
    };
    let (code_race, _) = rig.read_mail(&c_race).await;
    let accounts_before = count(&pool, "SELECT count(*) FROM accounts").await;
    let pw_winner = rig
        .register_password_account("chen@yahoo.com", "chen_giua")
        .await;
    assert_eq!(
        count(&pool, "SELECT count(*) FROM accounts").await,
        accounts_before + 1
    );
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&h_race, &c_race, &code_race)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));
    // Zero orphan account and the password winner was NOT linked to `sub-su-race`.
    assert_eq!(
        count(&pool, "SELECT count(*) FROM accounts").await,
        accounts_before + 1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM account_external_identities WHERE account_id = $1",
        )
        .bind(pw_winner.account_id)
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
}

/// AC-02: two-connection concurrency races on T2 (same Gmail / different sub, same sub, and
/// Gmail vs password registration) and T3 (two proofs for one account) leave zero orphan rows.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn t2_and_t3_concurrent_races_leave_zero_orphan_rows(pool: PgPool) {
    let rig = GoogleRig::new(&pool);

    // Race A: two different Google subs with the exact same new Gmail address.
    let h1 = rig.start_and_consume().await;
    let h2 = rig.start_and_consume().await;
    let b1 = Arc::new(Barrier::new(2));
    let (o1, o2) = tokio::join!(
        {
            let store = rig.store.clone();
            let h = h1.clone();
            let b = b1.clone();
            async move {
                b.wait().await;
                store
                    .complete_external_sign_in(
                        &h,
                        &google_claims("sub-race-1", Some("trung@gmail.com"), true, None),
                    )
                    .await
                    .unwrap()
            }
        },
        {
            let store = rig.store.clone();
            let h = h2.clone();
            let b = b1.clone();
            async move {
                b.wait().await;
                store
                    .complete_external_sign_in(
                        &h,
                        &google_claims("sub-race-2", Some("trung@gmail.com"), true, None),
                    )
                    .await
                    .unwrap()
            }
        }
    );
    let auths = [&o1, &o2]
        .into_iter()
        .filter(|o| matches!(o, ExternalSignInOutcome::Authenticated(_)))
        .count();
    let confirms = [&o1, &o2]
        .into_iter()
        .filter(|o| matches!(o, ExternalSignInOutcome::ConfirmRequired { .. }))
        .count();
    assert_eq!(
        (auths, confirms),
        (1, 1),
        "one creates atomically; the other retries into Rule 3 ConfirmRequired"
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        1
    );

    // Race B: two concurrent sign-ins for the exact same new `sub` and Gmail.
    let h3 = rig.start_and_consume().await;
    let h4 = rig.start_and_consume().await;
    let b2 = Arc::new(Barrier::new(2));
    let (o3, o4) = tokio::join!(
        {
            let store = rig.store.clone();
            let h = h3.clone();
            let b = b2.clone();
            async move {
                b.wait().await;
                store
                    .complete_external_sign_in(
                        &h,
                        &google_claims("sub-same", Some("cung.sub@gmail.com"), true, None),
                    )
                    .await
                    .unwrap()
            }
        },
        {
            let store = rig.store.clone();
            let h = h4.clone();
            let b = b2.clone();
            async move {
                b.wait().await;
                store
                    .complete_external_sign_in(
                        &h,
                        &google_claims("sub-same", Some("cung.sub@gmail.com"), true, None),
                    )
                    .await
                    .unwrap()
            }
        }
    );
    let (ExternalSignInOutcome::Authenticated(s3), ExternalSignInOutcome::Authenticated(s4)) =
        (o3, o4)
    else {
        panic!("same-sub concurrent sign-in should resolve to the same account");
    };
    assert_eq!(s3.account_id, s4.account_id);
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 2);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        2
    );

    // Race C: two concurrent T3 completions for two different Google subs targeting one account.
    let target = rig
        .register_password_account("hai.link@vi-du.vn", "hai_link")
        .await;
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();
    let hl1 = rig.start_and_consume().await;
    let hl2 = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired { challenge: cl1, .. } = rig
        .store
        .complete_external_sign_in(
            &hl1,
            &google_claims("sub-t3-a", Some("hai.link@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("c1");
    };
    let ExternalSignInOutcome::ConfirmRequired { challenge: cl2, .. } = rig
        .store
        .complete_external_sign_in(
            &hl2,
            &google_claims("sub-t3-b", Some("hai.link@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("c2");
    };
    let (code1, _) = rig.read_mail(&cl1).await;
    let (code2, _) = rig.read_mail(&cl2).await;
    let b3 = Arc::new(Barrier::new(2));
    let (t3_1, t3_2) = tokio::join!(
        {
            let store = rig.store.clone();
            let b = b3.clone();
            async move {
                b.wait().await;
                store
                    .complete_external_link_challenge(&hl1, &cl1, &code1)
                    .await
                    .unwrap()
            }
        },
        {
            let store = rig.store.clone();
            let b = b3.clone();
            async move {
                b.wait().await;
                store
                    .complete_external_link_challenge(&hl2, &cl2, &code2)
                    .await
                    .unwrap()
            }
        }
    );
    let t3_wins = [&t3_1, &t3_2]
        .into_iter()
        .filter(|r| matches!(r, ExternalLinkOutcome::Authenticated(s) if s.account_id == target.account_id))
        .count();
    let t3_already = [&t3_1, &t3_2]
        .into_iter()
        .filter(|r| {
            matches!(
                r,
                ExternalLinkOutcome::Rejected(ExternalLinkRejection::AlreadyLinked)
            )
        })
        .count();
    assert_eq!((t3_wins, t3_already), (1, 1));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM account_external_identities WHERE account_id = $1",
        )
        .bind(target.account_id)
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
}

/// AC-03: cancelling before T2 blocks late issuance; cancelling during OTP closes proof & mail;
/// cancelling after commit revokes only the issued Product session without undoing the account or
/// link; replay after commit never issues a second session.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn cancel_blocks_late_issuance_and_revokes_committed_product_session_only(pool: PgPool) {
    let rig = GoogleRig::new(&pool);

    // 1. T1 succeeded, then cancel ran BEFORE T2: T2 is blocked cleanly.
    let h_pre_t2 = rig.start_and_consume().await;
    assert_eq!(
        rig.store.cancel_external_sign_in(&h_pre_t2).await.unwrap(),
        ExternalSignInCancel::Cancelled {
            session_revoked: false,
            proof_closed: false,
        }
    );
    // Repeat cancel is idempotent.
    assert_eq!(
        rig.store.cancel_external_sign_in(&h_pre_t2).await.unwrap(),
        ExternalSignInCancel::Cancelled {
            session_revoked: false,
            proof_closed: false,
        }
    );
    // Wrong secret returns NotFound without touching anything.
    let wrong_handle = ExternalSignInHandle::generate(h_pre_t2.id).unwrap();
    assert_eq!(
        rig.store
            .cancel_external_sign_in(&wrong_handle)
            .await
            .unwrap(),
        ExternalSignInCancel::NotFound
    );
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &h_pre_t2,
                &google_claims("sub-cancelled", Some("huy@gmail.com"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 0);

    // 2. Cancel during OTP closes proof and cancels pending mail.
    let h_otp = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired { challenge, .. } = rig
        .store
        .complete_external_sign_in(
            &h_otp,
            &google_claims("sub-cancel-otp", Some("huy@yahoo.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm");
    };
    assert_eq!(
        rig.store.cancel_external_sign_in(&h_otp).await.unwrap(),
        ExternalSignInCancel::Cancelled {
            session_revoked: false,
            proof_closed: true,
        }
    );
    let mail_state: String =
        sqlx::query_scalar("SELECT state FROM mail_deliveries WHERE challenge_id = $1")
            .bind(challenge.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(mail_state, "cancelled");

    // 3. Cancel AFTER T2 committed: revokes Product session only, keeps account & link, and
    // replay of T2 never issues a second session.
    let h_post = rig.start_and_consume().await;
    let ExternalSignInOutcome::Authenticated(session) = rig
        .store
        .complete_external_sign_in(
            &h_post,
            &google_claims("sub-committed", Some("da.ghi@gmail.com"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("Rule 4");
    };
    // Replay of T2 cannot issue a second session.
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &h_post,
                &google_claims("sub-committed", Some("da.ghi@gmail.com"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));
    assert_eq!(
        rig.store.cancel_external_sign_in(&h_post).await.unwrap(),
        ExternalSignInCancel::Cancelled {
            session_revoked: true,
            proof_closed: false,
        }
    );
    assert_eq!(
        rig.store
            .verify(&session.credential.encode())
            .await
            .unwrap(),
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        1
    );
}

/// AC-03: operator unlink rejects wrong pairs, fences off in-flight callbacks still exchanging a
/// code with Google, revokes Product sessions while leaving Staff sessions untouched, records a
/// hash-only audit row, and `prune` clears expired secrets/proofs immediately and deletes rows
/// after 1 day while keeping challenge throttle counters and active links.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn operator_unlink_fences_inflight_callback_and_prune_cleans_expired_records(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let pw_product = rig
        .register_password_account("van.hanh@vi-du.vn", "van_hanh")
        .await;
    let staff_session = rig.sign_in_staff("van_hanh").await;
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();

    // Link Google `sub-ops` to this account via Rule 3 + T3.
    let sub = ProviderSubject::parse("sub-ops").unwrap();
    let h_link = rig.start_and_consume().await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: c_link, ..
    } = rig
        .store
        .complete_external_sign_in(
            &h_link,
            &google_claims("sub-ops", Some("van.hanh@vi-du.vn"), true, None),
        )
        .await
        .unwrap()
    else {
        panic!("confirm");
    };
    let (code_link, _) = rig.read_mail(&c_link).await;
    let ExternalLinkOutcome::Authenticated(google_product) = rig
        .store
        .complete_external_link_challenge(&h_link, &c_link, &code_link)
        .await
        .unwrap()
    else {
        panic!("link complete");
    };

    // Wrong account or wrong sub -> NotLinked, nothing revoked or changed.
    assert_eq!(
        unlink_external_identity(&pool, Uuid::now_v7(), ExternalProvider::Google, &sub)
            .await
            .unwrap(),
        ExternalIdentityUnlink::NotLinked
    );
    assert_eq!(
        unlink_external_identity(
            &pool,
            pw_product.account_id,
            ExternalProvider::Google,
            &ProviderSubject::parse("sub-other").unwrap(),
        )
        .await
        .unwrap(),
        ExternalIdentityUnlink::NotLinked
    );

    // Simulate an in-flight callback: T1 already committed, now exchanging code with Google!
    let inflight = rig.start_and_consume().await;

    // Operator unlinks `(account, google, sub-ops)` while `inflight` is mid-exchange.
    let ExternalIdentityUnlink::Unlinked {
        audit_id,
        sessions_revoked,
        ..
    } = unlink_external_identity(&pool, pw_product.account_id, ExternalProvider::Google, &sub)
        .await
        .unwrap()
    else {
        panic!("expected unlink");
    };
    assert_eq!(sessions_revoked, 2, "both Product sessions revoked");
    assert_eq!(
        count(&pool, "SELECT count(*) FROM external_identity_unlinks").await,
        1
    );
    let stored_audit: Uuid =
        sqlx::query_scalar("SELECT id FROM external_identity_unlinks WHERE account_id = $1")
            .bind(pw_product.account_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored_audit, audit_id);

    // Product sessions are revoked, while Staff session stays active!
    assert_eq!(
        rig.store
            .verify(&pw_product.credential.encode())
            .await
            .unwrap(),
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(
        rig.store
            .verify(&google_product.credential.encode())
            .await
            .unwrap(),
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(
        rig.store
            .verify_for(&staff_session.credential.encode(), SessionPurpose::Staff)
            .await
            .unwrap()
            .unwrap()
            .account_id,
        pw_product.account_id
    );

    // In-flight callback finishes talking to Google and enters T2 -> fenced off cleanly!
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &inflight,
                &google_claims("sub-ops", Some("van.hanh@vi-du.vn"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));

    // A brand-new sign-in started AFTER unlink works normally (Rule 3 OTP to re-link).
    let fresh_after_unlink = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &fresh_after_unlink,
                &google_claims("sub-ops", Some("van.hanh@vi-du.vn"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::ConfirmRequired { .. }
    ));

    // Prune behavior:
    // 1) Recently expired unconsumed sign-in (< 1d): secrets cleared immediately, row kept.
    let exp_recent = rig
        .store
        .start_external_sign_in(ExternalProvider::Google)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE external_sign_ins
            SET created_at = now() - interval '20 minutes',
                expires_at = now() - interval '10 minutes'
          WHERE id = $1",
    )
    .bind(exp_recent.handle.id)
    .execute(&pool)
    .await
    .unwrap();
    // 2) Old expired sign-in (> 1d): deleted by prune.
    let exp_old = rig
        .store
        .start_external_sign_in(ExternalProvider::Google)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE external_sign_ins
            SET created_at = now() - interval '2 days',
                expires_at = now() - interval '2 days' + interval '5 minutes'
          WHERE id = $1",
    )
    .bind(exp_old.handle.id)
    .execute(&pool)
    .await
    .unwrap();
    // 3) Expire `fresh_after_unlink` so its proof is closed & pending mail cancelled while its
    //    `email_challenges` row remains for 7-day anti-abuse throttle retention.
    sqlx::query(
        "UPDATE external_sign_ins
            SET created_at = now() - interval '20 minutes',
                expires_at = now() - interval '10 minutes'
          WHERE id = $1",
    )
    .bind(fresh_after_unlink.id)
    .execute(&pool)
    .await
    .unwrap();

    let pruned = prune(&pool, Retention::default()).await.unwrap();
    assert_eq!(pruned.external_sign_ins, 1);
    assert_eq!(pruned.external_proofs_closed, 1);

    let recent_cleared: bool = sqlx::query_scalar(
        "SELECT nonce IS NULL AND pkce_verifier IS NULL AND cancelled_at IS NOT NULL
           FROM external_sign_ins WHERE id = $1",
    )
    .bind(exp_recent.handle.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(recent_cleared);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM external_link_proofs").await,
        0
    );
    // Staff session still alive after prune.
    assert!(
        rig.store
            .verify_for(&staff_session.credential.encode(), SessionPurpose::Staff)
            .await
            .unwrap()
            .is_ok()
    );
    // Prune is idempotent.
    let again = prune(&pool, Retention::default()).await.unwrap();
    assert_eq!(
        (again.external_sign_ins, again.external_proofs_closed),
        (0, 0)
    );
}
