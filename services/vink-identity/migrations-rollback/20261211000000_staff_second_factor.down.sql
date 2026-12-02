-- Rollback of 20261211000000_staff_second_factor (#747 Q14). Run by an operator with the Identity
-- MIGRATION role, in one transaction, only together with a binary rollback of Identity *and* App
-- to versions that do not embed it, after Staff sign-in is closed (VINK_STAFF_SIGN_IN=disabled
-- or VINK_STAFF_ORIGIN unset).
--
-- Pending second-factor challenges and their delivery intents are deleted; every Staff session is
-- revoked, because the older binary issues single-factor Staff sessions with the Product lifetime
-- and must not inherit sessions it did not issue. Product sessions are untouched.
--
-- Usage: psql "$VINK_IDENTITY_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>
-- `services/vink-identity/tests/postgres/staff_second_factor.rs` runs this file on real PostgreSQL.

LOCK TABLE email_challenges, mail_deliveries, sessions IN ACCESS EXCLUSIVE MODE;
DELETE FROM mail_deliveries WHERE purpose = 'staff_sign_in';
DELETE FROM email_challenges WHERE purpose = 'staff_sign_in';
UPDATE sessions SET revoked_at = now(), revoked_reason = 'purpose_retired'
 WHERE purpose = 'staff' AND revoked_at IS NULL;
ALTER TABLE email_challenges
    DROP CONSTRAINT email_challenges_staff_binding,
    DROP COLUMN staff_password_version,
    DROP COLUMN staff_email_generation,
    DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password'));
ALTER TABLE mail_deliveries
    DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password'));
DELETE FROM _sqlx_migrations WHERE version = 20261211000000;
