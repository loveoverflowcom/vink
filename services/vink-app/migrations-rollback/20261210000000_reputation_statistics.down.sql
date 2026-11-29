-- Rollback of 20261210000000_reputation_statistics (App MIGRATION role, one transaction, only with
-- a binary rollback to a version without Điểm Vink statistics). Everything here is derived from
-- the projection; refuses only while the feature is active.
--
-- Usage: psql "$VINK_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

DO $guard$
BEGIN
    IF EXISTS (SELECT FROM reputation_activation WHERE active) THEN
        RAISE EXCEPTION 'reputation is active; deactivate it first';
    END IF;
END
$guard$;

DROP TRIGGER reputation_profile_issued ON author_profiles;
DROP TRIGGER reputation_profile_retired ON author_profiles;
DROP TRIGGER reputation_standing_changed ON principal_suspensions;
DROP TRIGGER reputation_recipient_deleted ON account_deletions;
DROP TRIGGER reputation_history_corrected ON reputation_corrections;
DROP FUNCTION invalidate_reputation_boards();
DROP VIEW reputation_visible_recipients;
DROP TABLE reputation_statistics_state;
DROP TABLE reputation_board_entries;
DROP TABLE reputation_board_generations;
DROP TABLE reputation_periods;
DROP TABLE reputation_current_log;
DELETE FROM _sqlx_migrations WHERE version = 20261210000000;
