-- Roll back with the statistics worker stopped, before rolling back 20261210000000.
DROP TABLE reputation_period_gaps;
DROP TRIGGER reputation_producer_stopped ON reputation_activation_changes;
DROP VIEW reputation_statistics_coverage;
DELETE FROM _sqlx_migrations WHERE version = 20261210010000;
