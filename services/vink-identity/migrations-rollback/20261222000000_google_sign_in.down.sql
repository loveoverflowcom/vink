-- Rollback of 20261222000000_google_sign_in (#1241, EPIC #1237).
-- Run by an operator with the Identity MIGRATION role, in one transaction, after disabling
-- Google sign-in, stopping writes / draining mail workers, taking a backup, and rolling back
-- Identity to a binary that does not embed this migration.
--
-- Destructive for Google external links: deletes Google challenges, their deliveries, external
-- sign-in transactions, link proofs, unlink fences and account_external_identities.
-- Accounts, verified emails, passwords, existing Product/Staff sessions and non-Google
-- challenges/deliveries remain intact.
--
-- Usage: psql "$VINK_IDENTITY_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

LOCK TABLE email_challenges, mail_deliveries IN ACCESS EXCLUSIVE MODE;

DROP TABLE IF EXISTS external_identity_unlinks;
DROP TABLE IF EXISTS external_link_proofs;
DROP TABLE IF EXISTS external_sign_ins;
DROP TABLE IF EXISTS account_external_identities;

DELETE FROM mail_deliveries WHERE purpose IN ('google_sign_up', 'google_link');
DELETE FROM email_challenges WHERE purpose IN ('google_sign_up', 'google_link');

ALTER TABLE email_challenges
    DROP CONSTRAINT IF EXISTS email_challenges_id_purpose_key,
    DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in')),
    DROP CONSTRAINT email_challenges_purpose_account,
    ADD CONSTRAINT email_challenges_purpose_account CHECK (
        purpose IN ('delete_account', 'reset_password') OR
        ((purpose IN ('sign_in', 'register_password')) = (account_id IS NULL)));

ALTER TABLE mail_deliveries
    DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in'));

DELETE FROM _sqlx_migrations WHERE version = 20261222000000;
