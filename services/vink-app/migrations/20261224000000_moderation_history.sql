-- Extend the existing append-only decision records. Unknown legacy provenance stays NULL.
ALTER TABLE work_revision_decision_history
    ADD COLUMN is_correction boolean NOT NULL DEFAULT false,
    ADD COLUMN publicly_withdrawn boolean NOT NULL DEFAULT false,
    ADD COLUMN legacy_evidence boolean NOT NULL DEFAULT false,
    ADD COLUMN evaluator_kind text CHECK (evaluator_kind IN ('ai_mock', 'ai_real')),
    ADD COLUMN evaluator_model text,
    ADD CONSTRAINT work_decision_history_correction CHECK (
        NOT is_correction OR (provenance_kind IS NOT DISTINCT FROM 'admin'
            AND actor_id IS NOT NULL AND reason IS NOT NULL AND appeal_id IS NULL AND case_id IS NULL)
    );
