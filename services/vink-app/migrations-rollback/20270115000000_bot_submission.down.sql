BEGIN;
LOCK TABLE work_publications, work_publication_command_receipts IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM work_publication_command_receipts WHERE effective_review_level IS NOT NULL) THEN
        RAISE EXCEPTION 'rollback would drop effective bot submission levels';
    END IF;
END
$$;
DROP FUNCTION bot_submission_now();
ALTER TABLE work_publication_command_receipts DROP COLUMN effective_review_level;
ALTER TABLE work_publications DROP COLUMN bot_first_submitted_at;
DELETE FROM _sqlx_migrations WHERE version = 20270115000000;
COMMIT;
