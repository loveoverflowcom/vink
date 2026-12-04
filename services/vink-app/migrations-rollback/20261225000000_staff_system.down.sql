BEGIN;

LOCK TABLE moderation_automation_state, moderation_automation_audit, moderation_admin_audit,
    moderation_cases IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
    IF EXISTS (SELECT FROM moderation_automation_audit WHERE change_kind = 'policy')
        OR EXISTS (SELECT FROM moderation_cases WHERE origin = 'human_policy')
        OR EXISTS (SELECT FROM moderation_admin_audit WHERE admin_id IS NOT NULL) THEN
        RAISE EXCEPTION 'rollback would discard Staff system provenance';
    END IF;
END
$$;

DROP INDEX moderation_directory_audit_position, moderation_admin_audit_position,
    moderation_automation_audit_position, moderator_appointment_events_position,
    work_revision_decision_history_audit_position, work_appeals_audit_opened_position,
    work_appeals_audit_closed_position, comment_moderation_decisions_audit_position;
ALTER TABLE moderation_admin_audit DROP COLUMN admin_id;
ALTER TABLE moderation_cases
    DROP CONSTRAINT moderation_cases_origin_check,
    ADD CONSTRAINT moderation_cases_origin_check CHECK (origin IN (
        'evaluator_uncertain', 'invalid_output', 'retries_exhausted', 'automation_paused',
        'policy_rereview', 'reviewer_intervention'
    ));
ALTER TABLE moderation_automation_audit DROP COLUMN change_kind, DROP COLUMN work_review_policy;
ALTER TABLE moderation_automation_state DROP COLUMN work_review_policy;

DELETE FROM _sqlx_migrations WHERE version = 20261225000000;
COMMIT;
