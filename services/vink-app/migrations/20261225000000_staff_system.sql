-- Persist the Work policy separately from the MOD-14 emergency switch.
-- Hybrid with the existing evaluator configuration preserves #536 for existing installations.
ALTER TABLE moderation_automation_state
    ADD COLUMN work_review_policy text NOT NULL DEFAULT 'hybrid'
        CHECK (work_review_policy IN ('ai', 'human', 'hybrid'));

ALTER TABLE moderation_automation_audit
    ADD COLUMN change_kind text NOT NULL DEFAULT 'mode' CHECK (change_kind IN ('mode', 'policy')),
    ADD COLUMN work_review_policy text CHECK (work_review_policy IN ('ai', 'human', 'hybrid')),
    ADD CHECK (change_kind <> 'policy' OR work_review_policy IS NOT NULL);

ALTER TABLE moderation_cases
    DROP CONSTRAINT moderation_cases_origin_check,
    ADD CONSTRAINT moderation_cases_origin_check CHECK (origin IN (
        'evaluator_uncertain', 'invalid_output', 'retries_exhausted', 'automation_paused',
        'policy_rereview', 'reviewer_intervention', 'human_policy'
    ));

-- Keep raw legacy operator labels private. New Staff actions use their authenticated principal.
ALTER TABLE moderation_admin_audit ADD COLUMN admin_id uuid REFERENCES principals(id);

CREATE INDEX moderation_directory_audit_position ON moderation_directory_audit (created_at DESC, id DESC);
CREATE INDEX moderation_admin_audit_position ON moderation_admin_audit (created_at DESC, id DESC);
CREATE INDEX moderation_automation_audit_position ON moderation_automation_audit (created_at DESC, id DESC);
CREATE INDEX moderator_appointment_events_position ON moderator_appointment_events (recorded_at DESC, id DESC);
CREATE INDEX work_revision_decision_history_audit_position ON work_revision_decision_history (created_at DESC, id DESC);
CREATE INDEX work_appeals_audit_opened_position ON work_appeals (created_at DESC, id DESC);
CREATE INDEX work_appeals_audit_closed_position ON work_appeals (updated_at DESC, id DESC) WHERE state = 'closed';
CREATE INDEX comment_moderation_decisions_audit_position ON comment_moderation_decisions (decided_at DESC, comment_id DESC, version DESC);
