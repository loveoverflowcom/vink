-- With an existing ready S04 projection, no cutover epoch was recorded at backfill. If its
-- producer has stopped, keep the earliest possible gap until an authoritative recovery.
ALTER TABLE reputation_statistics_state ADD COLUMN history_until timestamptz;
UPDATE reputation_statistics_state
   SET history_until = (SELECT min(changed_at) FROM reputation_activation_changes WHERE NOT active)
 WHERE EXISTS (SELECT FROM reputation_readiness WHERE ready_at IS NOT NULL);

CREATE VIEW reputation_statistics_coverage AS
SELECT r.week_start, r.month_start, s.history_from, s.history_until
  FROM reputation_readiness r CROSS JOIN reputation_statistics_state s;

-- The operator holds the producer row FOR UPDATE; backfill holds it FOR SHARE through its
-- readiness commit. Observe whether backfill actually committed first, even when this
-- operator's transaction started earlier. Keep its timestamp as the conservative cut.
CREATE FUNCTION stop_reputation_coverage() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE reputation_statistics_state
       SET history_until = least(history_until, NEW.changed_at), visibility = visibility + 1
     WHERE EXISTS (SELECT FROM reputation_readiness WHERE ready_at IS NOT NULL);
    RETURN NULL;
END;
$$;
CREATE TRIGGER reputation_producer_stopped AFTER INSERT ON reputation_activation_changes
    FOR EACH ROW WHEN (NOT NEW.active) EXECUTE FUNCTION stop_reputation_coverage();

-- A source order with conflicting transaction timestamps cannot prove the intervening boards.
-- Keep only the affected retained periods. The other calendar has its own state and coverage.
CREATE TABLE reputation_period_gaps (
    calendar text NOT NULL CHECK (calendar IN ('week','month')),
    period bigint NOT NULL,
    PRIMARY KEY (calendar,period)
);
