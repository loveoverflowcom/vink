WITH target AS (
    SELECT p.work_id, p.audience = 'public' AND p.lifecycle = 'active'
           AND NOT EXISTS (SELECT FROM account_deletions a WHERE a.principal_id = w.owner_id)
           AS disclose_text
    FROM work_publications p JOIN works w ON w.id = p.work_id
    WHERE p.work_id = $1
), decisions AS (
    SELECT h.revision_id, h.decision_version, h.moderation, h.policy_version, h.provenance_kind,
           h.actor_id, h.moderator_grant_id, h.policy_reason_code, h.needs_admin_cause,
           h.reason, h.reason_kind, h.evaluator_message, h.evaluation_id, h.case_id, h.appeal_id, h.created_at,
           h.is_correction, h.publicly_withdrawn, h.legacy_evidence, h.evaluator_kind, h.evaluator_model
    FROM work_revision_decision_history h JOIN target t USING (work_id)
    UNION ALL
    SELECT m.revision_id, m.decision_version, m.moderation, m.policy_version, m.provenance_kind,
           m.admin_actor, m.moderator_grant_id, m.policy_reason_code, m.needs_admin_cause,
           m.admin_reason, m.reason_kind, NULL, NULL, NULL, NULL, m.updated_at,
           false, false, true, NULL, NULL
    FROM work_revision_moderation m JOIN target t USING (work_id)
    WHERE NOT EXISTS (
        SELECT FROM work_revision_decision_history h
        WHERE (h.work_id, h.revision_id, h.decision_version) =
              (m.work_id, m.revision_id, m.decision_version)
    )
), evidence AS (
    SELECT d.*, c.version AS case_version, a.state AS appeal_state,
           CASE
             WHEN d.provenance_kind IN ('admin', 'moderator') THEN 'human'
             WHEN d.provenance_kind IN ('ai_approved', 'ai_rejected', 'ai_needs_admin') THEN
                 COALESCE(d.evaluator_kind, CASE
                     WHEN j.state = 'applied' AND j.scenario IN ('approve', 'reject', 'needs_admin', 'invalid_output')
                     THEN 'ai_mock' END)
             ELSE 'system'
           END AS source_kind,
           d.publicly_withdrawn OR (d.moderation = 'rejected' AND c.id IS NOT NULL AND EXISTS (
               SELECT FROM decisions prior WHERE prior.revision_id = d.revision_id
                AND prior.decision_version = d.decision_version - 1 AND prior.moderation = 'approved'
           )) AS withdrew
    FROM decisions d
    LEFT JOIN moderation_cases c ON c.id = d.case_id AND c.work_id = $1
        AND c.revision_id = d.revision_id AND c.state = 'concluded'
        AND c.decision_version = d.decision_version - 1
    LEFT JOIN work_evaluation_jobs j ON j.id = d.evaluation_id AND j.work_id = $1
        AND j.revision_id = d.revision_id
    LEFT JOIN work_appeals a ON a.id = d.appeal_id AND a.work_id = $1
        AND a.revision_id = d.revision_id AND a.resulting_decision_version = d.decision_version
), events AS (
    SELECT d.revision_id, d.decision_version, d.case_id, d.case_version, NULL::bigint AS moderation_version,
           CASE
             WHEN d.is_correction THEN 'correction'
             WHEN d.appeal_state = 'upheld' THEN 'appeal_upheld'
             WHEN d.appeal_state = 'reversed' THEN 'appeal_reversed'
             WHEN d.withdrew THEN 'unpublish'
             WHEN d.moderation = 'approved' THEN 'approve'
             WHEN d.moderation = 'rejected' THEN 'reject'
             WHEN d.moderation = 'needs_admin' THEN 'escalate'
             ELSE 'submit'
           END AS action,
           d.moderation AS outcome, d.source_kind, d.provenance_kind, d.actor_id,
           d.moderator_grant_id AS grant_id, d.policy_version::text AS policy,
           d.evaluation_id, d.evaluator_model, d.appeal_id,
           COALESCE(d.policy_reason_code, d.needs_admin_cause) AS reason_code,
           CASE WHEN t.disclose_text THEN d.reason END AS reason,
           CASE WHEN t.disclose_text THEN d.evaluator_message END AS author_message,
           d.withdrew AS publicly_withdrawn,
           d.legacy_evidence OR (d.provenance_kind IS NOT DISTINCT FROM 'legacy_bootstrap')
                OR d.source_kind IS NULL OR (d.source_kind = 'human' AND d.actor_id IS NULL)
                OR (d.case_id IS NOT NULL AND d.case_version IS NULL)
                OR (d.appeal_id IS NOT NULL AND d.appeal_state IS NULL)
                AS missing_legacy_evidence,
           d.created_at AS occurred_at, 0 AS step, d.reason_kind
    FROM evidence d CROSS JOIN target t
    UNION ALL
    SELECT a.revision_id, a.decision_version, NULL, NULL, NULL, 'appeal_filed', 'open',
           'human', 'author', a.appellant_id, NULL, NULL, NULL, NULL, a.id, NULL,
           CASE WHEN t.disclose_text THEN a.author_reason END, NULL, false, false, a.created_at, 1, NULL
    FROM work_appeals a JOIN target t USING (work_id)
    UNION ALL
    SELECT a.revision_id, a.decision_version, NULL, NULL, NULL, 'appeal_closed', 'closed',
           'system', NULL, NULL, NULL, NULL, NULL, NULL, a.id, a.close_reason,
           NULL, NULL, false, false, a.updated_at, 2, NULL
    FROM work_appeals a JOIN target t USING (work_id)
    WHERE a.state = 'closed'
)
SELECT e.*, t.disclose_text
FROM events e CROSS JOIN target t JOIN revisions r ON r.id = e.revision_id AND r.work_id = $1
ORDER BY r.created_at, e.revision_id, e.decision_version, e.step
