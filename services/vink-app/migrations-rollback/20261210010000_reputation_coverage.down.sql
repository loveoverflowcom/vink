-- Roll back with the statistics worker stopped, before rolling back 20261210000000.
DROP TABLE reputation_period_gaps;
DROP TRIGGER reputation_producer_stopped ON reputation_activation_changes;
DROP FUNCTION stop_reputation_coverage();
DROP VIEW reputation_statistics_coverage;
ALTER TABLE reputation_statistics_state DROP COLUMN history_until;
DELETE FROM _sqlx_migrations WHERE version = 20261210010000;
