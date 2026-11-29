-- A stopped epoch can still owe pre-stop events. Later epochs wait for the source checkpoint.
ALTER TABLE reputation_statistics_state ADD COLUMN stop_epoch bigint;
UPDATE reputation_statistics_state SET stop_epoch = 0 WHERE history_until IS NOT NULL;

ALTER TABLE reputation_statistics_state ADD CONSTRAINT reputation_stop_fence
    CHECK ((history_until IS NULL) = (stop_epoch IS NULL));

CREATE OR REPLACE FUNCTION stop_reputation_coverage() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE reputation_statistics_state
       SET history_until = least(history_until, NEW.changed_at),
           stop_epoch = coalesce(stop_epoch, NEW.epoch), visibility = visibility + 1
     WHERE EXISTS (SELECT FROM reputation_readiness WHERE ready_at IS NOT NULL);
    RETURN NULL;
END;
$$;

CREATE TABLE reputation_recoveries (
    epoch bigint PRIMARY KEY,
    missing_from timestamptz NOT NULL,
    recovered_at timestamptz NOT NULL CHECK (recovered_at >= missing_from),
    reflected_events bigint NOT NULL CHECK (reflected_events >= 0)
);

CREATE FUNCTION reject_reputation_checkpoint_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'reputation recovery checkpoints are immutable'
        USING ERRCODE='integrity_constraint_violation';
END;
$$;
CREATE TRIGGER reputation_checkpoint_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON reputation_recoveries
    FOR EACH STATEMENT EXECUTE FUNCTION reject_reputation_checkpoint_change();

-- The worker takes the earliest accepted time across the outstanding queue before it matures
-- unrelated actors. The id prefix alone does not bound timestamps in later batches.
CREATE INDEX reputation_events_accepted_idx ON reputation_events(accepted_at);

-- An unobserved community transition can affect a later debit/re-credit independently
-- for each calendar. Remember the uncertainty even after retention purges the gap itself.
ALTER TABLE reputation_entitlements
    ADD COLUMN week_uncertain boolean NOT NULL DEFAULT false,
    ADD COLUMN month_uncertain boolean NOT NULL DEFAULT false;

-- Current, authoritative source keys. Removed selections retain their source order.
CREATE VIEW reputation_recovery_source AS
WITH anchors AS (
    SELECT 'impact'::text AS component, s.actor_id, s.work_id AS target_id, s.work_id,
           w.owner_id AS recipient_id, false AS anchor_selected, 1::bigint AS anchor_order,
           bool_or(s.selected) AS selected, bool_or(s.selected AND s.revision_id IS DISTINCT FROM wp.hidden_revision_id) AS valid,
           bool_or(CASE WHEN a.accepted_order IS NULL THEN s.version > 1
                        WHEN a.selected <> s.selected THEN true
                        WHEN a.accepted_order = s.accepted_order THEN false
                        ELSE NOT EXISTS (SELECT FROM endorsement_receipts r
                            WHERE r.actor_id=s.actor_id AND r.work_id=s.work_id AND r.revision_id=s.revision_id
                              AND r.committed_order=a.accepted_order AND r.committed_version=s.version)
                   END) AS changed
      FROM work_endorsements s JOIN works w ON w.id=s.work_id
      LEFT JOIN work_publications wp ON wp.work_id=s.work_id
      LEFT JOIN reputation_anchors a ON a.actor_id=s.actor_id AND a.work_id=s.work_id AND a.revision_id=s.revision_id
     GROUP BY s.actor_id,s.work_id,w.owner_id
    UNION ALL
    SELECT 'contribution',s.actor_id,s.comment_id,t.work_id,c.author_id,s.selected,s.accepted_order,s.selected,
           s.selected AND c.review='approved' AND c.removal IS NULL,
           CASE WHEN e.anchor_order IS NULL THEN s.version > 1
                WHEN e.anchor_selected <> s.selected THEN true
                WHEN e.anchor_order = s.accepted_order THEN false
                ELSE NOT EXISTS (SELECT FROM endorsement_receipts r
                    WHERE r.actor_id=s.actor_id AND r.comment_id=s.comment_id
                      AND r.committed_order=e.anchor_order AND r.committed_version=s.version)
           END
      FROM comment_endorsements s JOIN comments c ON c.id=s.comment_id
      JOIN discussion_threads t ON t.id=c.thread_id
      LEFT JOIN reputation_entitlements e ON e.component='contribution'
       AND e.actor_id=s.actor_id AND e.target_id=s.comment_id
)
SELECT a.*, p.created_at + interval '168 hours' AS maturity,
       EXISTS (SELECT FROM publications pub WHERE pub.work_id=a.work_id) AND a.valid AS readable,
       EXISTS (SELECT FROM account_deletions d WHERE d.principal_id IN (a.actor_id,a.recipient_id))
           AS deleted
  FROM anchors a JOIN principals p ON p.id=a.actor_id;

CREATE OR REPLACE FUNCTION reputation_producing_epoch() RETURNS bigint
LANGUAGE plpgsql AS $$
DECLARE
    is_active boolean;
    current_epoch bigint;
BEGIN
    SELECT active, epoch INTO is_active, current_epoch
      FROM reputation_activation FOR KEY SHARE;
    IF is_active THEN
        RETURN current_epoch;
    END IF;
    IF current_epoch > 0 THEN
        UPDATE reputation_statistics_state SET history_until=now(),visibility=visibility+1
         WHERE history_until > now();
    END IF;
    RETURN NULL;
END;
$$;
