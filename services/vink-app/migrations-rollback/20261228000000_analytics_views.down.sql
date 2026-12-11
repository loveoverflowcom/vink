-- Rollback of 20261228000000_analytics_views (App MIGRATION role, one transaction, only with a
-- binary rollback to a version without the analytics worker). Everything here is derived from
-- `work_view_days`; the next pass of a newer worker rebuilds it.
--
-- Usage: psql "$VINK_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

DROP TABLE analytics_view_days;
DROP TABLE analytics_source_state;
