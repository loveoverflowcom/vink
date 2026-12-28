-- Q4. Author withdrawal and deletion keep work_publications. Count the first
-- successful request, never the latest revision or the time it was approved.
ALTER TABLE work_publications ADD COLUMN bot_first_submitted_at timestamptz;
ALTER TABLE work_publication_command_receipts
    ADD COLUMN effective_review_level text CHECK (
        effective_review_level IS NULL OR
        (operation = 'request_public' AND effective_review_level IN ('moderator', 'admin'))
    );

-- The old receipt exposed no level. Do not invent one from today's floor.
UPDATE work_publications p
SET bot_first_submitted_at = history.first_at
FROM (
    SELECT r.work_id, min(r.created_at) AS first_at
    FROM work_publication_command_receipts r
    JOIN principals a ON a.id = r.actor_id AND a.kind = 'bot'
    WHERE r.operation = 'request_public'
    GROUP BY r.work_id
) history
WHERE history.work_id = p.work_id;

-- Unlike now(), this samples after the principal fence, even across midnight.
CREATE FUNCTION bot_submission_now() RETURNS timestamptz
    LANGUAGE sql VOLATILE AS $$ SELECT clock_timestamp() $$;
