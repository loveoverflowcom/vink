CREATE OR REPLACE VIEW reputation_visible_recipients AS
    SELECT a.principal_id FROM author_profiles a
    WHERE a.current_handle IS NOT NULL
      AND NOT EXISTS (SELECT FROM principal_suspensions s
                       WHERE s.principal_id = a.principal_id AND s.lifted_at IS NULL)
      AND NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id = a.principal_id);
DROP VIEW reputation_visible_handles;
UPDATE reputation_periods SET stale=false WHERE closed_at IS NULL AND stale;
ALTER TABLE reputation_periods DROP COLUMN open_snapshot_at,
    ADD CONSTRAINT reputation_periods_stale_closed CHECK(NOT stale OR closed_at IS NOT NULL);
DROP TRIGGER reputation_first_maturity ON reputation_principal_facts;
DROP TRIGGER reputation_maturity_changed ON reputation_principal_facts;
DROP FUNCTION sync_reputation_maturity_index();
DROP TRIGGER index_reputation_maturity ON reputation_entitlements;
DROP FUNCTION index_reputation_maturity();
ALTER TABLE reputation_entitlements DROP COLUMN maturity_due_at;
DROP INDEX reputation_events_authority_idx;
DROP INDEX reputation_events_recipient_idx;
DELETE FROM _sqlx_migrations WHERE version=20261212000000;
