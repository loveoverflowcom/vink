BEGIN;
LOCK TABLE user_reports, user_report_receipts, user_report_events IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM user_reports) THEN
        RAISE EXCEPTION 'rollback would discard user reports or their audit history';
    END IF;
END
$$;
DROP TABLE user_report_events, user_report_receipts, user_reports;
DELETE FROM _sqlx_migrations WHERE version = 20261226000000;
COMMIT;
