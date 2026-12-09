-- #939: make provider acceptance and actionable terminal errors explicit.
ALTER TABLE web_push_jobs DROP CONSTRAINT web_push_jobs_terminal_outcome_check;
UPDATE web_push_jobs SET terminal_outcome = 'accepted_by_provider' WHERE terminal_outcome = 'accepted';
ALTER TABLE web_push_jobs ADD CONSTRAINT web_push_jobs_terminal_outcome_check
    CHECK (terminal_outcome IN ('accepted_by_provider', 'discarded', 'retry_exhausted',
                               'message_rejected', 'provider_configuration', 'endpoint_refused'));
