-- Rollback of 20270101000000_analytics_search (App MIGRATION role, one transaction, only with a
-- binary rollback to a version whose `vink-app serve` does not sample searches). The rows are
-- counts without text; a newer App starts sampling again from its first start, with no history.
--
-- Usage: psql "$VINK_MIGRATE_DATABASE_URL" -v ON_ERROR_STOP=1 -1 -f <this file>

DROP TABLE analytics_search_gaps;
DROP TABLE analytics_search_group_days;
DROP TABLE analytics_search_days;
DROP TABLE analytics_search_state;
