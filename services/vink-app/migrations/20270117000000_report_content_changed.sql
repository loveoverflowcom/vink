-- VDR-REPORT-RESOLUTION@r2 (#1461): allow closing content reports as `content_changed`
-- when the reported revision is no longer public or the comment was removed by its author
-- without an eligible moderation withdrawal/hide/remove decision.
-- Backout: `migrations-rollback/20270117000000_report_content_changed.down.sql` refuses once
-- any report or report event records `content_changed`.
ALTER TABLE user_reports
    DROP CONSTRAINT user_reports_status_check,
    DROP CONSTRAINT user_reports_check1,
    ADD CONSTRAINT user_reports_status_check
        CHECK (status IN ('open', 'dismissed', 'actioned', 'escalated', 'content_changed')),
    ADD CONSTRAINT user_reports_status_version_check CHECK (
        (status = 'open' AND version = 1 AND escalated_at IS NULL)
        OR (status = 'escalated' AND version = 2 AND escalated_at IS NOT NULL)
        OR (status IN ('dismissed', 'actioned') AND
            ((version = 2 AND escalated_at IS NULL) OR (version = 3 AND escalated_at IS NOT NULL)))
        OR (status = 'content_changed' AND kind <> 'account_privacy_tech' AND
            ((version = 2 AND escalated_at IS NULL) OR (version = 3 AND escalated_at IS NOT NULL)))
    );

ALTER TABLE user_report_events
    DROP CONSTRAINT user_report_events_disposition_check,
    ADD CONSTRAINT user_report_events_disposition_check
        CHECK (disposition IN ('dismissed', 'actioned', 'escalated', 'content_changed'));
