-- Stop issuers and close bound challenges before reverting the verifier.
UPDATE email_challenges SET consumed_at = clock_timestamp()
 WHERE staff_session_id IS NOT NULL AND consumed_at IS NULL;
ALTER TABLE email_challenges DROP COLUMN staff_session_id;
DELETE FROM _sqlx_migrations WHERE version = 20261228010000;
