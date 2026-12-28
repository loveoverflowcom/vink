-- Older workers count bot works toward disclosure thresholds.
BEGIN;
LOCK TABLE principals IN SHARE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM principals WHERE kind <> 'member') THEN
        RAISE EXCEPTION 'rollback would count bots in community analytics';
    END IF;
END
$$;
DROP VIEW analytics_member_publications;
DROP VIEW analytics_members;
DELETE FROM _sqlx_migrations WHERE version = 20270116000000;
COMMIT;
