-- Rehearse with the Web Push worker stopped.
ALTER TABLE web_push_jobs DROP CONSTRAINT web_push_jobs_terminal_outcome_check;
UPDATE web_push_jobs SET terminal_outcome = CASE
    WHEN terminal_outcome = 'accepted_by_provider' THEN 'accepted'
    ELSE 'discarded'
END WHERE terminal_outcome IN ('accepted_by_provider', 'message_rejected',
                               'provider_configuration', 'endpoint_refused');
ALTER TABLE web_push_jobs ADD CONSTRAINT web_push_jobs_terminal_outcome_check
    CHECK (terminal_outcome IN ('accepted', 'discarded', 'retry_exhausted'));
DELETE FROM _sqlx_migrations WHERE version = 20261209000001;
