-- Stop both new binaries first. Apply in one transaction as App migration owner.
DROP TABLE analytics_account_days;
DELETE FROM analytics_source_state WHERE source = 'identity_accounts';
ALTER TABLE analytics_source_state
    DROP CONSTRAINT analytics_source_state_source_check,
    DROP CONSTRAINT analytics_source_state_failure_check,
    ADD CONSTRAINT analytics_source_state_source_check CHECK (source IN ('views', 'responses', 'contributors')),
    ADD CONSTRAINT analytics_source_state_failure_check CHECK (failure IN ('timeout', 'lock', 'storage'));
