-- Ấn belongs to members (#1295, EPIC #1269 §3). A bot never receives a score, a ledger row or a
-- place on a board, whichever path builds the projection. One view names the principals that may
-- receive Ấn; the producer, the consumer, backfill, recovery, reconcile and every read use it.
--
-- Only the recipient is filtered. Facts of a bot's work stay in the projection: an Ưng on a
-- member's comment under that work still credits the member (REP-01, REP-02). The Thấm count shown
-- on the work comes from `work_endorsements` and does not change.
--
-- Backout: `migrations-rollback/20270111000000_reputation_member_recipients.down.sql`, refused
-- once a bot exists.

-- Wait for a running projection batch, so it cannot write a bot's row after the purge below.
SELECT pg_advisory_xact_lock(6000646);

CREATE VIEW reputation_eligible_recipients AS
    SELECT id AS principal_id FROM principals WHERE kind = 'member';

COMMENT ON VIEW reputation_eligible_recipients IS
    'Principals that may receive Ấn. Standing, deletion and handle are separate rules of reputation_visible_handles.';

-- Boards, the score of one author and `reputation_visible_recipients` all read this view.
CREATE OR REPLACE VIEW reputation_visible_handles AS
    SELECT a.principal_id, a.current_handle
      FROM author_profiles a
      JOIN reputation_eligible_recipients r ON r.principal_id = a.principal_id
    WHERE a.current_handle IS NOT NULL
      AND NOT EXISTS (SELECT FROM principal_suspensions s
                       WHERE s.principal_id = a.principal_id AND s.lifted_at IS NULL)
      AND NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id = a.principal_id);

-- Bots exist since 20270110000000. Remove what an earlier binary projected for one. Queued events
-- need no change: the consumer drops them. The new visibility makes the worker rebuild every
-- retained board, so a removed row leaves no gap in the ranks. Without a bot nothing changes and
-- the current boards stay readable.
DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM principals WHERE kind <> 'member') THEN
        RETURN;
    END IF;
    DELETE FROM reputation_ledger l USING principals p
     WHERE p.id = l.recipient_id AND p.kind <> 'member';
    DELETE FROM reputation_current_log l USING principals p
     WHERE p.id = l.recipient_id AND p.kind <> 'member';
    DELETE FROM reputation_entitlements e USING principals p
     WHERE p.id = e.recipient_id AND p.kind <> 'member';
    DELETE FROM reputation_anchors a USING works w, principals p
     WHERE w.id = a.work_id AND p.id = w.owner_id AND p.kind <> 'member';
    DELETE FROM reputation_profiles r USING principals p
     WHERE p.id = r.principal_id AND p.kind <> 'member';
    DELETE FROM reputation_board_entries e USING principals p
     WHERE p.id = e.principal_id AND p.kind <> 'member';
    UPDATE reputation_statistics_state SET visibility = visibility + 1;
END
$$;
