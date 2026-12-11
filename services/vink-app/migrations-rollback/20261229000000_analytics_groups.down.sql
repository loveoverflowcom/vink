-- Rollback of 20261229000000_analytics_groups (App MIGRATION role, one transaction, only with a
-- binary rollback to a version whose analytics job writes no groups or content windows).
-- Everything here is derived from owner tables; the next pass of a newer worker rebuilds it.
--
-- Usage: psql "$VINK_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

DROP TABLE analytics_content_windows;
DROP TABLE analytics_view_atom_days;
DROP TABLE analytics_view_group_days;
DROP VIEW analytics_work_classes;
