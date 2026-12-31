-- Refuse rollback once any report or report event uses `content_changed` (VDR-REPORT-RESOLUTION@r2).
BEGIN;
LOCK TABLE user_reports, user_report_events IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM user_reports WHERE status = 'content_changed')
       OR EXISTS (SELECT FROM user_report_events WHERE disposition = 'content_changed') THEN
        RAISE EXCEPTION 'rollback would drop recorded content_changed report resolutions';
    END IF;
END
$$;
ALTER TABLE user_report_events
    DROP CONSTRAINT user_report_events_disposition_check,
    ADD CONSTRAINT user_report_events_disposition_check
        CHECK (disposition IN ('dismissed', 'actioned', 'escalated'));
ALTER TABLE user_reports
    DROP CONSTRAINT user_reports_status_check,
    DROP CONSTRAINT user_reports_status_version_check,
    ADD CONSTRAINT user_reports_status_check
        CHECK (status IN ('open', 'dismissed', 'actioned', 'escalated')),
    ADD CONSTRAINT user_reports_check1 CHECK (
        (status = 'open' AND version = 1 AND escalated_at IS NULL)
        OR (status = 'escalated' AND version = 2 AND escalated_at IS NOT NULL)
        OR (status IN ('dismissed', 'actioned') AND
            ((version = 2 AND escalated_at IS NULL) OR (version = 3 AND escalated_at IS NOT NULL)))
    );
DELETE FROM _sqlx_migrations WHERE version = 20270117000000;
COMMIT;
