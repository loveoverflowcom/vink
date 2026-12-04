BEGIN;
LOCK TABLE comment_moderation_decisions IN ACCESS EXCLUSIVE MODE;
-- A recorded hide or restore is immutable history. Refuse rollback after first use.
ALTER TABLE comment_moderation_decisions
    DROP CONSTRAINT comment_moderation_post_action_check,
    ADD CONSTRAINT comment_moderation_decisions_action_check CHECK (action IN ('approve', 'reject', 'remove')),
    DROP COLUMN hidden_content_hash, DROP COLUMN hidden_approved_version;
DROP TRIGGER comment_moderation_hidden_guard ON comment_moderation_decisions;
DROP FUNCTION guard_hidden_comment_decision();
DELETE FROM _sqlx_migrations WHERE version = 20261223000000;
COMMIT;
