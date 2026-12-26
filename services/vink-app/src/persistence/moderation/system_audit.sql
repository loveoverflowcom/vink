-- Project existing history. Never select operator labels, reasons, evaluator messages or content.
WITH audit AS (
    SELECT a.created_at AS occurred_at, 1::smallint AS source_order, a.id, 0::bigint AS position_version,
           a.admin_id AS actor_id,
           CASE a.change WHEN 'granted' THEN 'grant_created' WHEN 'revoked' THEN 'grant_revoked'
               WHEN 'group_created' THEN 'group_created' WHEN 'joined' THEN 'group_member_added'
               WHEN 'left' THEN 'group_member_removed' END AS action_kind,
           CASE WHEN a.grant_id IS NULL THEN 'group' ELSE 'grant' END AS target_type,
           COALESCE(a.grant_id, a.group_id) AS target_id, a.member_id AS related_id,
           NULL::text AS result, 'admin' AS actor_role
    FROM moderation_directory_audit a
    UNION ALL
    SELECT a.recorded_at, 2::smallint, a.id, 0, a.admin_id, 'moderator_' || a.action,
           'grant', a.grant_id, NULL, NULL, CASE WHEN a.admin_id IS NOT NULL THEN 'admin' END
    FROM moderator_appointment_events a
    UNION ALL
    SELECT a.created_at, 3::smallint, a.id, 0, a.admin_id,
           CASE a.action WHEN 'add' THEN 'seat_added' WHEN 'remove' THEN 'seat_removed' END,
           'seat', a.principal_id, NULL, NULL, CASE WHEN a.admin_id IS NOT NULL THEN 'admin' END
    FROM moderation_admin_audit a
    UNION ALL
    SELECT a.created_at, 4::smallint, a.id, 0, a.admin_id,
           CASE WHEN a.change_kind = 'policy' THEN 'work_policy_changed'
                WHEN a.mode = 'paused' THEN 'automation_paused' ELSE 'automation_resumed' END,
           'automation', NULL, NULL,
           CASE WHEN a.change_kind = 'policy' THEN a.work_review_policy ELSE a.mode END, 'admin'
    FROM moderation_automation_audit a
    UNION ALL
    SELECT h.created_at, 5::smallint, h.id, 0, h.actor_id,
           CASE WHEN h.is_correction THEN 'correction'
                WHEN a.state = 'upheld' THEN 'appeal_upheld'
                WHEN a.state = 'reversed' THEN 'appeal_reversed'
                WHEN h.publicly_withdrawn OR (
                    h.case_id IS NOT NULL AND h.moderation = 'rejected' AND EXISTS (
                        SELECT FROM work_revision_decision_history prior
                        WHERE (prior.work_id, prior.revision_id, prior.decision_version) =
                              (h.work_id, h.revision_id, h.decision_version - 1)
                          AND prior.moderation = 'approved'
                    )
                ) THEN 'unpublish'
                WHEN h.moderation = 'approved' THEN 'work_approved'
                WHEN h.moderation = 'rejected' THEN 'work_rejected'
                WHEN h.moderation = 'needs_admin' THEN 'work_escalated' END,
           CASE WHEN a.id IS NULL THEN 'work_revision' ELSE 'appeal' END,
           COALESCE(a.id, h.revision_id), h.work_id, h.moderation,
           CASE WHEN h.provenance_kind IN ('admin', 'moderator') THEN h.provenance_kind END
    FROM work_revision_decision_history h
    LEFT JOIN work_appeals a ON a.id = h.appeal_id AND a.work_id = h.work_id
        AND a.revision_id = h.revision_id AND a.resulting_decision_version = h.decision_version
    WHERE h.moderation <> 'pending' OR h.is_correction
    UNION ALL
    SELECT a.created_at, 6::smallint, a.id, 0, a.appellant_id, 'appeal_filed', 'appeal', a.id, a.work_id, 'open', 'author'
    FROM work_appeals a
    UNION ALL
    SELECT a.updated_at, 7::smallint, a.id, 0, NULL, 'appeal_closed', 'appeal', a.id, a.work_id, 'closed', NULL
    FROM work_appeals a WHERE a.state = 'closed'
    UNION ALL
    SELECT d.decided_at, 8::smallint, d.comment_id, d.version, d.moderator_id,
           CASE d.action WHEN 'approve' THEN 'comment_approved' WHEN 'reject' THEN 'comment_rejected'
                WHEN 'remove' THEN 'comment_removed' WHEN 'hide' THEN 'hide' WHEN 'restore' THEN 'restore' END,
           'comment', d.comment_id, NULL, NULL,
           CASE d.authority_kind WHEN 'admin' THEN 'admin' ELSE 'moderator' END
    FROM comment_moderation_decisions d
    UNION ALL
    SELECT e.created_at, 9::smallint, e.report_id, e.version, e.actor_id,
           'report_' || e.disposition, 'report', e.report_id, NULL, e.disposition,
           -- A report event records only a grant; without one the source names no role.
           CASE WHEN e.moderator_grant_id IS NOT NULL THEN 'moderator' END
    FROM user_report_events e
), page AS (
SELECT occurred_at, source_order, id, position_version, actor_id, actor_role, action_kind,
       target_type, target_id, related_id, result
FROM audit
WHERE ($1::uuid IS NULL OR actor_id = $1)
  AND ($2::text IS NULL OR action_kind = $2)
  AND ($3::text IS NULL OR target_type = $3)
  AND ($4::timestamptz IS NULL OR occurred_at >= $4)
  AND ($5::timestamptz IS NULL OR occurred_at < $5)
  AND ($6::timestamptz IS NULL OR (occurred_at, source_order, id, position_version) < ($6, $7, $8, $9))
ORDER BY occurred_at DESC, source_order DESC, id DESC, position_version DESC
LIMIT $10
)
-- The person acted on, resolved for the page only.
SELECT page.*,
       CASE page.target_type WHEN 'seat' THEN page.target_id WHEN 'group' THEN page.related_id
            WHEN 'grant' THEN CASE WHEN g.grantee_kind = 'principal' THEN g.grantee_id END
       END AS person_id
FROM page LEFT JOIN moderation_grants g ON page.target_type = 'grant' AND g.id = page.target_id
ORDER BY occurred_at DESC, source_order DESC, page.id DESC, position_version DESC
