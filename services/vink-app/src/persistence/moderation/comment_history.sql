WITH target AS (
    SELECT c.id, c.created_at, c.admission_reason, c.admission_policy,
           p.audience = 'public' AND p.lifecycle = 'active' AND c.removal IS DISTINCT FROM 'author'
           AND NOT EXISTS (SELECT FROM account_deletions a WHERE a.principal_id IN (c.author_id, w.owner_id))
           AS disclose_text
    FROM comments c JOIN discussion_threads t ON t.id = c.thread_id
    JOIN works w ON w.id = t.work_id
    LEFT JOIN work_publications p ON p.work_id = w.id
    WHERE c.id = $1
), events AS (
    SELECT 1::bigint AS moderation_version, 'admit' AS action,
           CASE WHEN t.admission_reason = 'trusted_and_clear' THEN 'approved' ELSE 'pending' END AS outcome,
           'system' AS source_kind, 'admission' AS provenance_kind,
           NULL::uuid AS actor_id, NULL::uuid AS grant_id, t.admission_policy AS policy,
           t.admission_reason AS reason_code, NULL::text AS reason,
           false AS missing_legacy_evidence, t.created_at AS occurred_at
    FROM target t
    UNION ALL
    SELECT d.version, d.action,
           CASE d.action
             WHEN 'approve' THEN 'approved' WHEN 'restore' THEN 'approved'
             WHEN 'reject' THEN 'rejected' WHEN 'hide' THEN 'rejected' ELSE 'removed'
           END,
           'human', d.authority_kind, d.moderator_id, COALESCE(d.governance_grant_id, d.grant_id),
           NULL, NULL, CASE WHEN t.disclose_text THEN d.reason END,
           d.authority_kind = 'legacy_grant' AND (d.grant_id IS NULL OR (d.action <> 'approve' AND d.reason IS NULL)),
           d.decided_at
    FROM comment_moderation_decisions d JOIN target t ON t.id = d.comment_id
    UNION ALL
    SELECT r.resulting_version, 'hold', 'pending', 'system', r.actor,
           NULL, NULL, j.policy, r.finding, NULL, false, r.completed_at
    FROM target t JOIN comment_post_reviews j ON j.comment_id = t.id
    JOIN comment_post_review_receipts r ON r.ticket_id = j.id
    WHERE r.outcome = 'held'
)
SELECT e.*, NULL::text AS reason_kind, NULL::uuid AS revision_id, NULL::bigint AS decision_version, NULL::uuid AS case_id,
       NULL::bigint AS case_version, NULL::uuid AS evaluation_id, NULL::text AS evaluator_model,
       NULL::uuid AS appeal_id, CASE WHEN e.action IN ('reject', 'hide', 'remove') THEN e.reason END AS author_message,
       false AS publicly_withdrawn, COALESCE(t.disclose_text, false) AS disclose_text
FROM events e CROSS JOIN target t
ORDER BY e.moderation_version, e.occurred_at, e.action
