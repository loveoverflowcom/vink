-- Rollback of 20261210000000_session_purpose (#744). Run by an operator with the Identity
-- MIGRATION role, in one transaction, only together with a binary rollback of Identity *and* App
-- to versions that do not embed it, after the Staff entrance is closed (VINK_STAFF_ORIGIN unset).
--
-- Staff sessions are deleted, not converted: an older verifier must never see a staff session.
-- (It could not match one anyway: staff credentials use their own prefix and hash domain.)
-- Product sessions are untouched, so no Product user is signed out.
--
-- Usage: psql "$VINK_IDENTITY_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>
-- `services/vink-identity/tests/postgres/session_purpose.rs` runs this file on real PostgreSQL.

LOCK TABLE sessions IN ACCESS EXCLUSIVE MODE;
DELETE FROM sessions WHERE purpose = 'staff';
DROP INDEX IF EXISTS sessions_active_staff_idx;
DROP TRIGGER IF EXISTS sessions_purpose_immutable ON sessions;
DROP FUNCTION IF EXISTS sessions_purpose_is_immutable();
UPDATE sessions SET revoked_reason = 'logout' WHERE revoked_reason = 'purpose_retired';
ALTER TABLE sessions DROP CONSTRAINT sessions_revoked_reason_check,
    ADD CONSTRAINT sessions_revoked_reason_check CHECK
        (revoked_reason IN ('logout', 'account_disabled', 'email_changed', 'password_reset'));
ALTER TABLE sessions DROP COLUMN purpose;
DELETE FROM _sqlx_migrations WHERE version = 20261210000000;
