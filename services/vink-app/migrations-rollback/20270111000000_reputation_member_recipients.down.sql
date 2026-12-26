-- Schema backout of 20270111000000_reputation_member_recipients. Refused once a bot exists: the
-- earlier binary would give it a score and a place on the boards. Members keep every row.
BEGIN;

SELECT pg_advisory_xact_lock(6000646);
LOCK TABLE principals IN SHARE MODE;

DO $$
BEGIN
    IF EXISTS (SELECT FROM principals WHERE kind <> 'member') THEN
        RAISE EXCEPTION 'rollback would let bot accounts receive reputation';
    END IF;
END
$$;

CREATE OR REPLACE VIEW reputation_visible_handles AS
    SELECT a.principal_id, a.current_handle FROM author_profiles a
    WHERE a.current_handle IS NOT NULL
      AND NOT EXISTS (SELECT FROM principal_suspensions s
                       WHERE s.principal_id = a.principal_id AND s.lifted_at IS NULL)
      AND NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id = a.principal_id);
CREATE OR REPLACE FUNCTION invalidate_reputation_boards() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT FROM reputation_readiness WHERE ready_at IS NOT NULL) THEN
        UPDATE reputation_statistics_state SET visibility = visibility + 1;
    END IF;
    RETURN NULL;
END;
$$;
DROP FUNCTION purge_bot_reputation();
DROP VIEW reputation_eligible_recipients;

DELETE FROM _sqlx_migrations WHERE version = 20270111000000;
COMMIT;
