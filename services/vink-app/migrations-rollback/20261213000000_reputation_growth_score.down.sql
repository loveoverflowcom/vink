ALTER TABLE reputation_board_entries DROP COLUMN rating_micros;
DELETE FROM _sqlx_migrations WHERE version=20261213000000;
