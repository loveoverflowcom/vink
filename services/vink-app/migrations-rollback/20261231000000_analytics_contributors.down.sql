-- Rollback of 20261231000000_analytics_contributors (App MIGRATION role, one transaction, only
-- with a binary rollback to a version whose analytics job has no `contributors` source).
-- Everything here is derived from owner tables; the next pass of a newer worker rebuilds it, and
-- dropping the per-person days removes them at once.
--
-- Usage: psql "$VINK_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

DROP TABLE analytics_contributor_returns;
DROP TABLE analytics_contributor_windows;
DROP TABLE analytics_contributor_days;
DELETE FROM analytics_source_state WHERE source = 'contributors';
ALTER TABLE analytics_source_state
    DROP CONSTRAINT analytics_source_state_source_check,
    ADD CONSTRAINT analytics_source_state_source_check CHECK (source IN ('views', 'responses'));
