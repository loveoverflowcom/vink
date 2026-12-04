BEGIN;
LOCK TABLE work_revision_decision_history IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM work_revision_decision_history
                WHERE is_correction OR publicly_withdrawn OR legacy_evidence OR evaluator_kind IS NOT NULL
                   OR evaluator_model IS NOT NULL) THEN
        RAISE EXCEPTION 'cannot discard recorded moderation provenance';
    END IF;
END
$$;
ALTER TABLE work_revision_decision_history
    DROP CONSTRAINT work_decision_history_correction,
    DROP COLUMN is_correction,
    DROP COLUMN publicly_withdrawn,
    DROP COLUMN legacy_evidence,
    DROP COLUMN evaluator_kind,
    DROP COLUMN evaluator_model;
DELETE FROM _sqlx_migrations WHERE version = 20261224000000;
COMMIT;
