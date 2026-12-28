-- Rollback of 20261228000000_email_password_sign_in (#1357). Run by an operator with the Identity
-- MIGRATION role, in one transaction, only together with a binary rollback of Identity to a
-- version that does not embed it.
--
-- It works only while every account still has a username and refuses otherwise: NOT NULL would
-- need an invented one. In that case keep this schema and run the previous Identity on it; see
-- docs/domains/accounts/authentication-operations.md.
--
-- Usage: psql "$VINK_IDENTITY_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>
-- `services/vink-identity/tests/postgres/email_password.rs` runs this file on real PostgreSQL.

LOCK TABLE account_passwords, password_login_attempts IN ACCESS EXCLUSIVE MODE;
DO $$ BEGIN
    IF EXISTS (SELECT FROM account_passwords WHERE username IS NULL) THEN
        RAISE EXCEPTION 'Accounts without a username exist; account_passwords.username cannot return to NOT NULL';
    END IF;
END $$;

DROP TRIGGER password_login_attempt_key ON password_login_attempts;
DROP FUNCTION password_login_attempt_key();
-- Attempts on an unknown address have no username to go back to.
DELETE FROM password_login_attempts WHERE username IS NULL;
ALTER TABLE password_login_attempts
    DROP COLUMN account_id,
    DROP COLUMN identifier_hash,
    ALTER COLUMN username SET NOT NULL;
ALTER TABLE account_passwords ALTER COLUMN username SET NOT NULL;

COMMENT ON TABLE account_passwords IS
    'Username and Argon2id PHC password hash for native Identity accounts. The account_id is the subject id; username is case-insensitive ASCII, never public.';
COMMENT ON TABLE password_login_attempts IS
    'Recent failed login attempts per username for throttling. Pruned after retention.';
DELETE FROM _sqlx_migrations WHERE version = 20261228000000;
