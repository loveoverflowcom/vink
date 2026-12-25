-- Rollback of 20261223000000_automation_tokens (#1279). Run by an operator with the Identity
-- MIGRATION role, in one transaction, only together with a binary rollback of Identity to a
-- version that does not embed it.
--
-- Every automation subject and token is deleted: programs stop being verified and need new
-- tokens after migrating forward. Accounts and sessions are untouched.
--
-- Usage: psql "$VINK_IDENTITY_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>
-- `services/vink-identity/tests/postgres/automation.rs` runs this file on real PostgreSQL.

DROP TABLE IF EXISTS automation_tokens;
DROP TABLE IF EXISTS automation_subjects;
DROP FUNCTION IF EXISTS automation_tokens_facts_are_immutable();
DROP FUNCTION IF EXISTS automation_subjects_keep_disabled();
DELETE FROM _sqlx_migrations WHERE version = 20261223000000;
