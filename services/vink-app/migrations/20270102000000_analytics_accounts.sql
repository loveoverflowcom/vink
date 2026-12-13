-- ANL-M-10. Only derived daily totals. Roll back with the matching .down.sql.
ALTER TABLE analytics_source_state
    DROP CONSTRAINT analytics_source_state_source_check,
    DROP CONSTRAINT analytics_source_state_failure_check,
    ADD CONSTRAINT analytics_source_state_source_check
        CHECK (source IN ('views', 'responses', 'contributors', 'identity_accounts')),
    ADD CONSTRAINT analytics_source_state_failure_check
        CHECK (failure IN ('timeout', 'lock', 'storage') OR
               (source = 'identity_accounts' AND failure = 'identity'));

INSERT INTO analytics_source_state (source) VALUES ('identity_accounts');
CREATE TABLE analytics_account_days (
    day date PRIMARY KEY,
    registrations bigint NOT NULL CHECK (registrations >= 0)
);
