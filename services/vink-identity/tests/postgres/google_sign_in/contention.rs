//! #1241 AC-02/AC-03: forced lock orders between Google sign-in and the other Identity writers.
//! Each race parks one side on a row this test holds, so the interleaving does not depend on
//! timing. A lock cycle would surface as `StoreError::Unavailable` from the deadlock victim.

use std::time::Duration;

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
use vink_identity::accounts::{
    AccountChange, Retention, disable_account, enable_account, prune, unlink_external_identity,
};
use vink_identity::contract::{ChallengeRejection, CredentialRejection, SessionPurpose};
use vink_identity::credential::ChallengeHandle;
use vink_identity::email_code::{Code, EmailAddress};
use vink_identity::external::{ExternalProvider, ExternalSignInHandle, ProviderSubject};
use vink_identity::identifier::PasswordSubject;
use vink_identity::outcome::{
    ChallengeOutcome, EmailChangeOutcome, EmailChangeStart, ExternalIdentityUnlink,
    ExternalLinkOutcome, ExternalLinkRejection, ExternalSignInCancel, ExternalSignInOutcome,
    ExternalSignInRejection, NewRegistrationSession, NewSession, PasswordRegistrationError,
    SignInOutcome, VerifyRegistrationOutcome,
};
use vink_identity::password::{Password, Username};

use super::{GoogleRig, PASSWORD, count, google_claims};

/// Waits until exactly `expected` backends of this test database wait for a lock.
async fn blocked(pool: &PgPool, expected: i64) {
    for _ in 0..400 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{expected} blocked backend(s) never observed");
}

async fn hold<'a>(pool: &PgPool, sql: &'static str, id: Uuid) -> Transaction<'a, Postgres> {
    let mut tx = pool.begin().await.unwrap();
    let held = sqlx::query(sql).bind(id).execute(&mut *tx).await.unwrap();
    assert_eq!(held.rows_affected(), 1, "the parking row must exist");
    tx
}

/// Moves earlier challenges out of the per-address window; the ceilings have their own tests.
async fn forget_throttle(pool: &PgPool) {
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(pool)
        .await
        .unwrap();
}

async fn mail_state(pool: &PgPool, challenge: &ChallengeHandle) -> (String, bool) {
    sqlx::query_as("SELECT state, code IS NULL FROM mail_deliveries WHERE challenge_id = $1")
        .bind(challenge.id)
        .fetch_one(pool)
        .await
        .unwrap()
}

impl GoogleRig {
    /// T1 + T2 for a mailbox that needs a code. The mail stays queued: no worker runs here.
    async fn confirmation(
        &self,
        sub: &str,
        email: &str,
    ) -> (ExternalSignInHandle, ChallengeHandle) {
        let handle = self.start_and_consume().await;
        let ExternalSignInOutcome::ConfirmRequired { challenge, .. } = self
            .store
            .complete_external_sign_in(&handle, &google_claims(sub, Some(email), true, None))
            .await
            .unwrap()
        else {
            panic!("{sub}: expected a confirmation code");
        };
        (handle, challenge)
    }

    async fn authenticated(&self, sub: &str, email: &str) -> (ExternalSignInHandle, NewSession) {
        let handle = self.start_and_consume().await;
        let ExternalSignInOutcome::Authenticated(session) = self
            .store
            .complete_external_sign_in(&handle, &google_claims(sub, Some(email), true, None))
            .await
            .unwrap()
        else {
            panic!("{sub}: expected a session");
        };
        (handle, session)
    }

    async fn email_change(&self, session: &NewSession, to: &str) -> (ChallengeHandle, Code) {
        let EmailChangeStart::Issued(ChallengeOutcome::Issued { handle, .. }) = self
            .store
            .start_email_change(
                &session.credential.encode(),
                &EmailAddress::parse(to).unwrap(),
            )
            .await
            .unwrap()
        else {
            panic!("email change to {to}");
        };
        let (code, _) = self.read_mail(&handle).await;
        (handle, code)
    }

    async fn registration_code(&self, email: &str) -> (ChallengeHandle, Code) {
        let ChallengeOutcome::Issued { handle, .. } = self
            .store
            .start_registration(&EmailAddress::parse(email).unwrap())
            .await
            .unwrap()
        else {
            panic!("registration challenge for {email}");
        };
        let (code, _) = self.read_mail(&handle).await;
        (handle, code)
    }

    async fn registration_proof(&self, email: &str) -> NewRegistrationSession {
        let (challenge, code) = self.registration_code(email).await;
        let VerifyRegistrationOutcome::Verified(proof) = self
            .store
            .verify_registration_challenge(&challenge, &code)
            .await
            .unwrap()
        else {
            panic!("registration proof for {email}");
        };
        proof
    }

    async fn otp_session(&self, email: &str) -> NewSession {
        let ChallengeOutcome::Issued { handle, .. } = self
            .store
            .start_sign_in(&EmailAddress::parse(email).unwrap())
            .await
            .unwrap()
        else {
            panic!("sign-in challenge for {email}");
        };
        let (code, _) = self.read_mail(&handle).await;
        let SignInOutcome::Authenticated(session) =
            self.store.complete_sign_in(&handle, &code).await.unwrap()
        else {
            panic!("sign-in for {email}");
        };
        session
    }
}

/// Every writer that closes a Google proof must also cancel its queued code. The mail is still
/// `pending` here, which is what a slow or unavailable relay leaves behind.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn closing_a_proof_cancels_its_unsent_mail_on_every_path(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let cancelled = ("cancelled".to_owned(), true);

    // Disable, then enable after a proof was issued against the disabled account.
    let locked = rig
        .register_password_account("khoa@vi-du.vn", "khoa_g")
        .await;
    let (_, challenge) = rig.confirmation("sub-khoa-1", "khoa@vi-du.vn").await;
    assert_eq!(
        disable_account(&pool, locked.account_id).await.unwrap(),
        AccountChange::Changed {
            sessions_revoked: 1
        }
    );
    assert_eq!(mail_state(&pool, &challenge).await, cancelled);
    let (_, challenge) = rig.confirmation("sub-khoa-2", "khoa@vi-du.vn").await;
    assert_eq!(
        enable_account(&pool, locked.account_id).await.unwrap(),
        AccountChange::Changed {
            sessions_revoked: 0
        }
    );
    assert_eq!(mail_state(&pool, &challenge).await, cancelled);

    // Email change closes the account's own link proof and a sign-up proof for the new address.
    let mover = rig
        .register_password_account("cu@vi-du.vn", "doi_email_g")
        .await;
    let (change, code) = rig.email_change(&mover, "moi@vi-du.vn").await;
    let (_, own) = rig.confirmation("sub-cu", "cu@vi-du.vn").await;
    let (_, claimed) = rig.confirmation("sub-moi", "moi@vi-du.vn").await;
    assert_eq!(
        rig.store
            .complete_email_change(&mover.credential.encode(), &change, &code)
            .await
            .unwrap(),
        EmailChangeOutcome::Changed
    );
    assert_eq!(mail_state(&pool, &own).await, cancelled);
    assert_eq!(mail_state(&pool, &claimed).await, cancelled);

    // Both registration paths claim the mailbox of a pending Google sign-up.
    let address = EmailAddress::parse("dang.ky@vi-du.vn").unwrap();
    let registration = rig.registration_proof(address.as_str()).await;
    let (_, sign_up) = rig.confirmation("sub-dang-ky", address.as_str()).await;
    rig.store
        .complete_registration_with_token(
            &registration.token,
            Some(&address),
            Some(&Username::parse("dang_ky_g").unwrap()),
            &Password::parse(PASSWORD).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(mail_state(&pool, &sign_up).await, cancelled);

    let address = EmailAddress::parse("mot.buoc@vi-du.vn").unwrap();
    let (challenge, code) = rig.registration_code(address.as_str()).await;
    let (_, sign_up) = rig.confirmation("sub-mot-buoc", address.as_str()).await;
    rig.store
        .register_password(
            &address,
            &challenge,
            &code,
            Some(&Username::parse("mot_buoc_g").unwrap()),
            &Password::parse(PASSWORD).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(mail_state(&pool, &sign_up).await, cancelled);

    // Operator unlink closes a second Google account's pending proof for the same account.
    let (_, linked) = rig.authenticated("sub-go", "go@gmail.com").await;
    let (_, pending) = rig.confirmation("sub-go-khac", "go@gmail.com").await;
    let ExternalIdentityUnlink::Unlinked { proofs_closed, .. } = unlink_external_identity(
        &pool,
        linked.account_id,
        ExternalProvider::Google,
        &ProviderSubject::parse("sub-go").unwrap(),
    )
    .await
    .unwrap() else {
        panic!("unlink");
    };
    assert_eq!(proofs_closed, 1);
    assert_eq!(mail_state(&pool, &pending).await, cancelled);

    // Deletion removes the challenge and its queued mail altogether.
    let leaving = rig.register_password_account("xoa@vi-du.vn", "xoa_g").await;
    let (_, challenge) = rig.confirmation("sub-xoa", "xoa@vi-du.vn").await;
    rig.store
        .complete_deletion_password(
            &PasswordSubject::Session {
                account: leaving.account_id,
                identifier: Some(Username::parse("xoa_g").unwrap().into()),
            },
            PASSWORD,
            Uuid::now_v7(),
        )
        .await
        .unwrap()
        .unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM mail_deliveries WHERE challenge_id = $1")
            .bind(challenge.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(left, 0);

    assert_eq!(
        count(&pool, "SELECT count(*) FROM external_link_proofs").await,
        0
    );
    assert_eq!(
        rig.worker.run_once().await.unwrap(),
        0,
        "nothing is left to send"
    );
}

/// T3 of a sign-up holds its sign-in row and then waits for the unique address. A writer that
/// claims the same address must take the sign-in row before the address, never after it.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn claiming_an_address_during_google_sign_up_never_deadlocks(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let mover = rig
        .register_password_account("nguon@vi-du.vn", "nguon_g")
        .await;

    // Verified email change against T3.
    let (change, change_code) = rig.email_change(&mover, "dich@vi-du.vn").await;
    let (sign_in, challenge) = rig.confirmation("sub-dich", "dich@vi-du.vn").await;
    let (code, _) = rig.read_mail(&challenge).await;
    let parked = hold(
        &pool,
        "SELECT 1 FROM email_challenges WHERE id = $1 FOR UPDATE",
        challenge.id,
    )
    .await;
    let store = rig.store.clone();
    let confirm = tokio::spawn(async move {
        store
            .complete_external_link_challenge(&sign_in, &challenge, &code)
            .await
    });
    blocked(&pool, 1).await;
    let (store, credential) = (rig.store.clone(), mover.credential.encode());
    let claim = tokio::spawn(async move {
        store
            .complete_email_change(&credential, &change, &change_code)
            .await
    });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();
    let ExternalLinkOutcome::Authenticated(created) = confirm.await.unwrap().unwrap() else {
        panic!("the confirmation that already held its sign-in must finish");
    };
    assert_eq!(
        claim.await.unwrap().unwrap(),
        EmailChangeOutcome::Rejected(ChallengeRejection::AddressUnavailable)
    );
    assert_ne!(created.account_id, mover.account_id);

    // One-step password registration against T3.
    let address = EmailAddress::parse("tranh@vi-du.vn").unwrap();
    let (registration, registration_code) = rig.registration_code(address.as_str()).await;
    let (sign_in, challenge) = rig.confirmation("sub-tranh", address.as_str()).await;
    let (code, _) = rig.read_mail(&challenge).await;
    let parked = hold(
        &pool,
        "SELECT 1 FROM email_challenges WHERE id = $1 FOR UPDATE",
        challenge.id,
    )
    .await;
    let store = rig.store.clone();
    let confirm = tokio::spawn(async move {
        store
            .complete_external_link_challenge(&sign_in, &challenge, &code)
            .await
    });
    blocked(&pool, 1).await;
    let store = rig.store.clone();
    let claim = tokio::spawn(async move {
        store
            .register_password(
                &address,
                &registration,
                &registration_code,
                Some(&Username::parse("tranh_g").unwrap()),
                &Password::parse(PASSWORD).unwrap(),
            )
            .await
    });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();
    assert!(matches!(
        confirm.await.unwrap().unwrap(),
        ExternalLinkOutcome::Authenticated(_)
    ));
    assert_eq!(
        claim.await.unwrap().unwrap().unwrap_err(),
        PasswordRegistrationError::EmailAlreadyOwned
    );

    // Both writers claim one address that also has a pending Google sign-up. The registration
    // parks after it wrote the account, on the proof of its other tab.
    forget_throttle(&pool).await;
    let address = EmailAddress::parse("ba.ben@vi-du.vn").unwrap();
    let winner = rig.registration_proof(address.as_str()).await;
    let other_tab = rig.registration_proof(address.as_str()).await;
    forget_throttle(&pool).await;
    let (change, change_code) = rig.email_change(&mover, address.as_str()).await;
    let (sign_in, challenge) = rig.confirmation("sub-ba-ben", address.as_str()).await;
    let (code, _) = rig.read_mail(&challenge).await;
    let parked = hold(
        &pool,
        "SELECT 1 FROM registration_sessions WHERE id = $1 FOR UPDATE",
        other_tab.session_id,
    )
    .await;
    let store = rig.store.clone();
    let register = tokio::spawn(async move {
        store
            .complete_registration_with_token(
                &winner.token,
                Some(&address),
                Some(&Username::parse("ba_ben_g").unwrap()),
                &Password::parse(PASSWORD).unwrap(),
            )
            .await
    });
    blocked(&pool, 1).await;
    let (store, credential) = (rig.store.clone(), mover.credential.encode());
    let claim = tokio::spawn(async move {
        store
            .complete_email_change(&credential, &change, &change_code)
            .await
    });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();
    register.await.unwrap().unwrap().unwrap();
    assert_eq!(
        claim.await.unwrap().unwrap(),
        EmailChangeOutcome::Rejected(ChallengeRejection::AddressUnavailable)
    );
    assert!(matches!(
        rig.store
            .complete_external_link_challenge(&sign_in, &challenge, &code)
            .await
            .unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));

    // The mover, the registration, and one account per confirmed Google sign-up; no losing
    // candidate survives.
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 4);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        2
    );
}

/// Deleting an account clears `issued_session_id` through its foreign key, after the session rows.
/// Cancel takes the sign-in first, so deletion must too.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn cancel_during_account_deletion_never_deadlocks(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let (sign_in, google) = rig.authenticated("sub-xoa-huy", "xoa.huy@gmail.com").await;
    let second = rig.otp_session("xoa.huy@gmail.com").await;
    assert_eq!(second.account_id, google.account_id);
    let ChallengeOutcome::Issued { handle, .. } = rig
        .store
        .start_deletion(
            &EmailAddress::parse("xoa.huy@gmail.com").unwrap(),
            Some(google.account_id),
        )
        .await
        .unwrap()
    else {
        panic!("deletion challenge");
    };
    let (code, _) = rig.read_mail(&handle).await;

    // Deletion removes the older Google session, then parks on the newer one.
    let parked = hold(
        &pool,
        "SELECT 1 FROM sessions WHERE id = $1 FOR UPDATE",
        second.session_id,
    )
    .await;
    let store = rig.store.clone();
    let deletion = tokio::spawn(async move {
        store
            .complete_deletion_code(&handle, &code, None, Uuid::now_v7())
            .await
    });
    blocked(&pool, 1).await;
    let store = rig.store.clone();
    let cancel = tokio::spawn(async move { store.cancel_external_sign_in(&sign_in).await });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();

    deletion.await.unwrap().unwrap().unwrap();
    assert_eq!(
        cancel.await.unwrap().unwrap(),
        ExternalSignInCancel::Cancelled {
            session_revoked: false,
            proof_closed: false,
        }
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM sessions").await, 0);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM external_sign_ins WHERE cancelled_at IS NULL"
        )
        .await,
        0,
        "a sign-in whose account is gone stays closed"
    );
}

/// Hourly maintenance takes sign-ins first and skips the ones a callback, code or cancel holds.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn prune_skips_a_sign_in_in_use_and_closes_it_next_time(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let (busy, busy_mail) = rig.confirmation("sub-ban", "ban@vi-du.vn").await;
    let (_, idle_mail) = rig.confirmation("sub-ranh", "ranh@vi-du.vn").await;
    sqlx::query(
        "UPDATE external_sign_ins SET created_at = now() - interval '20 minutes',
                expires_at = now() - interval '10 minutes'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let in_use = hold(
        &pool,
        "SELECT 1 FROM external_sign_ins WHERE id = $1 FOR UPDATE",
        busy.id,
    )
    .await;
    let pruned = tokio::time::timeout(Duration::from_secs(5), prune(&pool, Retention::default()))
        .await
        .expect("prune must not wait for a sign-in in use")
        .unwrap();
    assert_eq!(pruned.external_proofs_closed, 1);
    assert_eq!(mail_state(&pool, &idle_mail).await.0, "cancelled");
    assert_eq!(mail_state(&pool, &busy_mail).await.0, "pending");
    in_use.rollback().await.unwrap();
    let pruned = prune(&pool, Retention::default()).await.unwrap();
    assert_eq!(pruned.external_proofs_closed, 1);
    assert_eq!(mail_state(&pool, &busy_mail).await.0, "cancelled");
}

/// Rule 4 against the two flows that can take its address first. Both end in one clean retry that
/// asks for a code; the candidate account never survives and nobody is linked by email.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn rule_4_losing_its_address_retries_into_a_confirmation(pool: PgPool) {
    let rig = GoogleRig::new(&pool);

    // Verified email change: Rule 4 waits on the unique address index, not on the mailbox lock.
    let mover = rig
        .register_password_account("truoc@vi-du.vn", "truoc_g")
        .await;
    let other_device = rig.otp_session("truoc@vi-du.vn").await;
    let (change, code) = rig.email_change(&mover, "dich.den@gmail.com").await;
    let parked = hold(
        &pool,
        "SELECT 1 FROM sessions WHERE id = $1 FOR UPDATE",
        other_device.session_id,
    )
    .await;
    let (store, credential) = (rig.store.clone(), mover.credential.encode());
    let claim = tokio::spawn(async move {
        store
            .complete_email_change(&credential, &change, &code)
            .await
    });
    blocked(&pool, 1).await;
    let sign_in = rig.start_and_consume().await;
    let (store, handle) = (rig.store.clone(), sign_in.clone());
    let google = tokio::spawn(async move {
        store
            .complete_external_sign_in(
                &handle,
                &google_claims("sub-den", Some("dich.den@gmail.com"), true, None),
            )
            .await
    });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();
    assert_eq!(claim.await.unwrap().unwrap(), EmailChangeOutcome::Changed);
    assert!(matches!(
        google.await.unwrap().unwrap(),
        ExternalSignInOutcome::ConfirmRequired { .. }
    ));
    let proof: (Uuid, i64) = sqlx::query_as(
        "SELECT target_account_id, email_generation FROM external_link_proofs WHERE sign_in_id = $1",
    )
    .bind(sign_in.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(proof, (mover.account_id, 2));

    // Three-stage registration: both sides take the mailbox lock.
    let address = EmailAddress::parse("dang.ky.chen@gmail.com").unwrap();
    let proof = rig.registration_proof(address.as_str()).await;
    let other_tab = rig.registration_proof(address.as_str()).await;
    // The winner revokes the other tab's proof after it wrote the account: park it there.
    let parked = hold(
        &pool,
        "SELECT 1 FROM registration_sessions WHERE id = $1 FOR UPDATE",
        other_tab.session_id,
    )
    .await;
    let (store, token, email) = (rig.store.clone(), proof.token, address.clone());
    let register = tokio::spawn(async move {
        store
            .complete_registration_with_token(
                &token,
                Some(&email),
                Some(&Username::parse("chen_g").unwrap()),
                &Password::parse(PASSWORD).unwrap(),
            )
            .await
    });
    blocked(&pool, 1).await;
    let handle = rig.start_and_consume().await;
    let store = rig.store.clone();
    let google = tokio::spawn(async move {
        store
            .complete_external_sign_in(
                &handle,
                &google_claims("sub-chen", Some("dang.ky.chen@gmail.com"), true, None),
            )
            .await
    });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();
    let winner = register.await.unwrap().unwrap().unwrap();
    assert!(matches!(
        google.await.unwrap().unwrap(),
        ExternalSignInOutcome::ConfirmRequired { .. }
    ));
    let target: Uuid = sqlx::query_scalar(
        "SELECT target_account_id FROM external_link_proofs WHERE provider_subject = 'sub-chen'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(target, winner.account_id);

    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 2);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        0
    );
}

/// Two T2 for one Google account but different addresses only meet at the link's primary key.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn one_subject_with_two_addresses_creates_one_account(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    // The winner has written account, email and link but not committed.
    let mut winner = pool.begin().await.unwrap();
    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(account)
        .execute(&mut *winner)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO account_emails (account_id, address, verified_at)
         VALUES ($1, 'mot@gmail.com', now())",
    )
    .bind(account)
    .execute(&mut *winner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO account_external_identities (provider, provider_subject, account_id)
         VALUES ('google', 'sub-hai-dia-chi', $1)",
    )
    .bind(account)
    .execute(&mut *winner)
    .await
    .unwrap();

    let handle = rig.start_and_consume().await;
    let store = rig.store.clone();
    let loser = tokio::spawn(async move {
        store
            .complete_external_sign_in(
                &handle,
                &google_claims("sub-hai-dia-chi", Some("hai@gmail.com"), true, None),
            )
            .await
    });
    blocked(&pool, 1).await;
    winner.commit().await.unwrap();
    let ExternalSignInOutcome::Authenticated(session) = loser.await.unwrap().unwrap() else {
        panic!("the retry must sign in through Rule 1");
    };
    assert_eq!(session.account_id, account);
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
    assert_eq!(count(&pool, "SELECT count(*) FROM account_emails").await, 1);
}

/// CHOICE-01 option A: a persistent conflict is tried twice, never more, then closes the sign-in.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_persistent_conflict_retries_once_and_closes_the_sign_in(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    // A sequence keeps counting across the rollbacks.
    sqlx::raw_sql(
        "CREATE SEQUENCE conflicts;
         CREATE FUNCTION always_conflict() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM nextval('conflicts');
             RAISE unique_violation;
         END $$;
         CREATE TRIGGER always_conflict BEFORE INSERT ON account_external_identities
             FOR EACH ROW EXECUTE FUNCTION always_conflict();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let handle = rig.start_and_consume().await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &handle,
                &google_claims("sub-xung-dot", Some("xung.dot@gmail.com"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));
    assert_eq!(count(&pool, "SELECT last_value FROM conflicts").await, 2);
    for table in [
        "SELECT count(*) FROM accounts",
        "SELECT count(*) FROM account_emails",
        "SELECT count(*) FROM sessions",
        "SELECT count(*) FROM external_sign_ins WHERE cancelled_at IS NULL",
    ] {
        assert_eq!(count(&pool, table).await, 0, "{table}");
    }
}

/// A failure between two writes leaves no account, link, session, proof or mail behind, and does
/// not spend the sign-in or the code.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_failure_between_writes_leaves_nothing_behind(pool: PgPool) {
    const TOTALS: &str = "SELECT (SELECT count(*) FROM accounts)
        + (SELECT count(*) FROM account_emails)
        + (SELECT count(*) FROM account_external_identities)
        + (SELECT count(*) FROM sessions)
        + (SELECT count(*) FROM email_challenges)
        + (SELECT count(*) FROM mail_deliveries)
        + (SELECT count(*) FROM external_link_proofs)";
    const BREAK: &str = "CREATE FUNCTION broken() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'injected'; END $$;
         CREATE TRIGGER broken BEFORE INSERT ON sessions
             FOR EACH ROW EXECUTE FUNCTION broken();
         CREATE TRIGGER broken BEFORE INSERT ON external_link_proofs
             FOR EACH ROW EXECUTE FUNCTION broken();";
    const REPAIR: &str = "DROP FUNCTION broken CASCADE";
    let rig = GoogleRig::new(&pool);
    rig.register_password_account("co.san@vi-du.vn", "co_san_g")
        .await;
    forget_throttle(&pool).await;

    // Rules 4, 3 and 5: the session or the proof is the last write of each.
    for (sub, email) in [
        ("sub-loi-4", "loi@gmail.com"),
        ("sub-loi-3", "co.san@vi-du.vn"),
        ("sub-loi-5", "loi@vi-du.vn"),
    ] {
        let before = count(&pool, TOTALS).await;
        let handle = rig.start_and_consume().await;
        let claims = google_claims(sub, Some(email), true, None);
        sqlx::raw_sql(BREAK).execute(&pool).await.unwrap();
        assert!(
            rig.store
                .complete_external_sign_in(&handle, &claims)
                .await
                .is_err()
        );
        assert_eq!(count(&pool, TOTALS).await, before, "{sub}");
        sqlx::raw_sql(REPAIR).execute(&pool).await.unwrap();
        assert!(!matches!(
            rig.store
                .complete_external_sign_in(&handle, &claims)
                .await
                .unwrap(),
            ExternalSignInOutcome::Rejected(_)
        ));
    }

    // T3 for both purposes: the same code still works once the database recovers.
    forget_throttle(&pool).await;
    for (sub, email) in [("sub-ma-3", "co.san@vi-du.vn"), ("sub-ma-5", "ma@vi-du.vn")] {
        let (sign_in, challenge) = rig.confirmation(sub, email).await;
        let (code, _) = rig.read_mail(&challenge).await;
        let before = count(&pool, TOTALS).await;
        sqlx::raw_sql(BREAK).execute(&pool).await.unwrap();
        assert!(
            rig.store
                .complete_external_link_challenge(&sign_in, &challenge, &code)
                .await
                .is_err()
        );
        assert_eq!(count(&pool, TOTALS).await, before, "{sub}");
        sqlx::raw_sql(REPAIR).execute(&pool).await.unwrap();
        assert!(matches!(
            rig.store
                .complete_external_link_challenge(&sign_in, &challenge, &code)
                .await
                .unwrap(),
            ExternalLinkOutcome::Authenticated(_)
        ));
    }
}

/// The time limit and a cancel are both re-read after a lock wait, at T2 and at T3.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn expiry_or_cancel_during_a_lock_wait_issues_nothing(pool: PgPool) {
    const LOCK_MAILBOX: &str = "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))";
    let rig = GoogleRig::new(&pool);
    let target = rig
        .register_password_account("dich@vi-du.vn", "dich_g")
        .await;
    forget_throttle(&pool).await;
    let sessions = count(&pool, "SELECT count(*) FROM sessions").await;

    for (name, cancel) in [("het-han", false), ("huy", true)] {
        // T2, Rule 4: parked on the mailbox lock.
        let email = format!("{name}@gmail.com");
        let handle = rig.start_and_consume().await;
        let mut parked = pool.begin().await.unwrap();
        sqlx::query(LOCK_MAILBOX)
            .bind(&email)
            .execute(&mut *parked)
            .await
            .unwrap();
        let (store, sign_in, sub) = (rig.store.clone(), handle.clone(), format!("sub-t2-{name}"));
        let google = tokio::spawn(async move {
            store
                .complete_external_sign_in(&sign_in, &google_claims(&sub, Some(&email), true, None))
                .await
        });
        blocked(&pool, 1).await;
        close(&rig, &pool, &handle, cancel).await;
        parked.rollback().await.unwrap();
        assert!(matches!(
            google.await.unwrap().unwrap(),
            ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
        ));

        // T2, Rule 3: the owner lookup must still lock the account before issuing an OTP.
        let handle = rig.start_and_consume().await;
        let parked = hold(
            &pool,
            "SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE",
            target.account_id,
        )
        .await;
        let mails = count(&pool, "SELECT count(*) FROM mail_deliveries").await;
        let (store, sign_in) = (rig.store.clone(), handle.clone());
        let google = tokio::spawn(async move {
            store
                .complete_external_sign_in(
                    &sign_in,
                    &google_claims("sub-owner-wait", Some("dich@vi-du.vn"), true, None),
                )
                .await
        });
        blocked(&pool, 1).await;
        close(&rig, &pool, &handle, cancel).await;
        parked.rollback().await.unwrap();
        assert!(matches!(
            google.await.unwrap().unwrap(),
            ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
        ));
        assert_eq!(
            count(&pool, "SELECT count(*) FROM mail_deliveries").await,
            mails
        );

        // T3, link: parked on the target account.
        let (handle, challenge) = rig
            .confirmation(&format!("sub-t3-{name}"), "dich@vi-du.vn")
            .await;
        let (code, _) = rig.read_mail(&challenge).await;
        let parked = hold(
            &pool,
            "SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE",
            target.account_id,
        )
        .await;
        let (store, sign_in) = (rig.store.clone(), handle.clone());
        let confirm = tokio::spawn(async move {
            store
                .complete_external_link_challenge(&sign_in, &challenge, &code)
                .await
        });
        blocked(&pool, 1).await;
        close(&rig, &pool, &handle, cancel).await;
        parked.rollback().await.unwrap();
        assert!(matches!(
            confirm.await.unwrap().unwrap(),
            ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
        ));
    }
    assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM sessions").await,
        sessions
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        0
    );
}

async fn close(rig: &GoogleRig, pool: &PgPool, handle: &ExternalSignInHandle, cancel: bool) {
    if cancel {
        assert!(matches!(
            rig.store.cancel_external_sign_in(handle).await.unwrap(),
            ExternalSignInCancel::Cancelled { .. }
        ));
    } else {
        sqlx::query(
            "UPDATE external_sign_ins SET created_at = now() - interval '5 minutes',
                    expires_at = clock_timestamp() WHERE id = $1",
        )
        .bind(handle.id)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// Unlink against a callback that already read the link, in both orders: whichever commits first,
/// no Product session of the account stays open and its Staff session is untouched.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn unlink_racing_a_linked_callback_leaves_no_open_product_session(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let account = rig
        .register_password_account("go@vi-du.vn", "go_lien_ket")
        .await;
    let staff = rig.sign_in_staff("go_lien_ket").await;
    let subject = ProviderSubject::parse("sub-go-dua").unwrap();

    for callback_first in [true, false] {
        sqlx::query(
            "INSERT INTO account_external_identities (provider, provider_subject, account_id)
             VALUES ('google', 'sub-go-dua', $1)",
        )
        .bind(account.account_id)
        .execute(&pool)
        .await
        .unwrap();
        let handle = rig.start_and_consume().await;
        let parked = hold(
            &pool,
            "SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE",
            account.account_id,
        )
        .await;
        let callback = || {
            let (store, handle) = (rig.store.clone(), handle.clone());
            tokio::spawn(async move {
                store
                    .complete_external_sign_in(
                        &handle,
                        &google_claims("sub-go-dua", Some("go@vi-du.vn"), true, None),
                    )
                    .await
                    .unwrap()
            })
        };
        let unlink = || {
            let (pool, subject, id) = (pool.clone(), subject.clone(), account.account_id);
            tokio::spawn(async move {
                unlink_external_identity(&pool, id, ExternalProvider::Google, &subject)
                    .await
                    .unwrap()
            })
        };
        // Row-lock waiters are served in arrival order.
        let (callback, unlink) = if callback_first {
            let first = callback();
            blocked(&pool, 1).await;
            (first, unlink())
        } else {
            let first = unlink();
            blocked(&pool, 1).await;
            (callback(), first)
        };
        blocked(&pool, 2).await;
        parked.rollback().await.unwrap();

        assert!(matches!(
            unlink.await.unwrap(),
            ExternalIdentityUnlink::Unlinked { .. }
        ));
        match callback.await.unwrap() {
            ExternalSignInOutcome::Authenticated(session) if callback_first => assert_eq!(
                rig.store
                    .verify(&session.credential.encode())
                    .await
                    .unwrap(),
                Err(CredentialRejection::Revoked)
            ),
            ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed) if !callback_first => {
            }
            other => panic!("callback_first={callback_first}: {other:?}"),
        }
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM sessions WHERE purpose = 'product' AND revoked_at IS NULL"
            )
            .await,
            0
        );
        assert_eq!(
            count(&pool, "SELECT count(*) FROM account_external_identities").await,
            0
        );
    }
    assert!(
        rig.store
            .verify_for(&staff.credential.encode(), SessionPurpose::Staff)
            .await
            .unwrap()
            .is_ok()
    );
}

/// Deletion wins over a code already being checked, and a callback started before the deletion
/// cannot recreate the account. The subject digest is dropped once no such callback can exist.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn deletion_fences_pending_google_work_then_forgets_the_subject(pool: PgPool) {
    let rig = GoogleRig::new(&pool);
    let (_, account) = rig.authenticated("sub-roi-di", "roi.di@gmail.com").await;
    let in_flight = rig.start_and_consume().await;
    let (sign_in, challenge) = rig.confirmation("sub-khac", "roi.di@gmail.com").await;
    let (code, _) = rig.read_mail(&challenge).await;
    let ChallengeOutcome::Issued {
        handle: deletion, ..
    } = rig
        .store
        .start_deletion(
            &EmailAddress::parse("roi.di@gmail.com").unwrap(),
            Some(account.account_id),
        )
        .await
        .unwrap()
    else {
        panic!("deletion challenge");
    };
    let (deletion_code, _) = rig.read_mail(&deletion).await;
    let parked = hold(
        &pool,
        "SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE",
        account.account_id,
    )
    .await;
    let store = rig.store.clone();
    let delete = tokio::spawn(async move {
        store
            .complete_deletion_code(&deletion, &deletion_code, None, Uuid::now_v7())
            .await
    });
    blocked(&pool, 1).await;
    let store = rig.store.clone();
    let confirm = tokio::spawn(async move {
        store
            .complete_external_link_challenge(&sign_in, &challenge, &code)
            .await
    });
    blocked(&pool, 2).await;
    parked.rollback().await.unwrap();
    delete.await.unwrap().unwrap().unwrap();
    assert!(matches!(
        confirm.await.unwrap().unwrap(),
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));
    assert!(matches!(
        rig.store
            .complete_external_sign_in(
                &in_flight,
                &google_claims("sub-roi-di", Some("roi.di@gmail.com"), true, None),
            )
            .await
            .unwrap(),
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));
    assert_eq!(count(&pool, "SELECT count(*) FROM account_emails").await, 0);
    assert_eq!(count(&pool, "SELECT count(*) FROM sessions").await, 0);

    // An operator unlink of a living account keeps its audit row through the same prune.
    let (_, living) = rig.authenticated("sub-o-lai", "o.lai@gmail.com").await;
    unlink_external_identity(
        &pool,
        living.account_id,
        ExternalProvider::Google,
        &ProviderSubject::parse("sub-o-lai").unwrap(),
    )
    .await
    .unwrap();
    prune(&pool, Retention::default()).await.unwrap();
    assert_eq!(
        count(&pool, "SELECT count(*) FROM external_identity_unlinks").await,
        2,
        "the fence outlives every callback it must stop"
    );
    sqlx::query("UPDATE external_identity_unlinks SET unlinked_at = now() - interval '2 days'")
        .execute(&pool)
        .await
        .unwrap();
    prune(&pool, Retention::default()).await.unwrap();
    let kept: Vec<Uuid> = sqlx::query_scalar("SELECT account_id FROM external_identity_unlinks")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kept, [living.account_id]);
}
