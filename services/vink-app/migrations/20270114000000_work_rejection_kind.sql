-- MOD-17. Never infer a category from existing text. Only a human rejection can carry one.
ALTER TABLE work_revision_moderation ADD COLUMN reason_kind text
    CHECK (reason_kind IS NULL OR (
        reason_kind IN ('policy', 'editorial') AND moderation = 'rejected'
        AND provenance_kind IS NOT NULL AND provenance_kind IN ('moderator', 'admin')
        AND admin_reason IS NOT NULL AND policy_reason_code IS NULL
    ));

ALTER TABLE work_revision_decision_history ADD COLUMN reason_kind text
    CHECK (reason_kind IS NULL OR (
        reason_kind IN ('policy', 'editorial') AND moderation = 'rejected'
        AND provenance_kind IS NOT NULL AND provenance_kind IN ('moderator', 'admin')
        AND reason IS NOT NULL AND policy_reason_code IS NULL
        AND (reason_kind <> 'editorial' OR NOT publicly_withdrawn)
    ));
