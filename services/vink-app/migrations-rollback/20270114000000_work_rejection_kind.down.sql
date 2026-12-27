-- No loss of classified decisions, even on a revision superseded by a correction.
BEGIN;
LOCK TABLE work_revision_moderation, work_revision_decision_history IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM work_revision_moderation WHERE reason_kind IS NOT NULL)
       OR EXISTS (SELECT FROM work_revision_decision_history WHERE reason_kind IS NOT NULL) THEN
        RAISE EXCEPTION 'rollback would drop recorded work rejection kinds';
    END IF;
END
$$;
ALTER TABLE work_revision_decision_history DROP COLUMN reason_kind;
ALTER TABLE work_revision_moderation DROP COLUMN reason_kind;
DELETE FROM _sqlx_migrations WHERE version = 20270114000000;
COMMIT;
