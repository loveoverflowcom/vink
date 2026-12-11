-- Rollback of 20261230000000_analytics_responses (App MIGRATION role, one transaction, only with a
-- binary rollback to a version whose analytics job has no `responses` source). Everything here is
-- derived from owner tables; the next pass of a newer worker rebuilds it.
--
-- Usage: psql "$VINK_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

DROP TABLE analytics_top_works;
DROP TABLE analytics_comment_days;
DELETE FROM analytics_source_state WHERE source = 'responses';
ALTER TABLE analytics_source_state
    DROP CONSTRAINT analytics_source_state_source_check,
    ADD CONSTRAINT analytics_source_state_source_check CHECK (source IN ('views'));
