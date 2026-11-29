-- A producer shutdown after backfill breaks continuous coverage even if a new epoch starts.
-- Derive this fence from the cutover audit, including installations upgraded from S04.
CREATE VIEW reputation_statistics_coverage AS
SELECT r.week_start, r.month_start, s.history_from,
       (SELECT min(c.changed_at) FROM reputation_activation_changes c
         WHERE NOT c.active AND c.changed_at >= r.ready_at) AS history_until
  FROM reputation_readiness r CROSS JOIN reputation_statistics_state s;

CREATE TRIGGER reputation_producer_stopped AFTER INSERT ON reputation_activation_changes
    FOR EACH ROW WHEN (NOT NEW.active) EXECUTE FUNCTION invalidate_reputation_boards();

-- A source order with conflicting transaction timestamps cannot prove the intervening boards.
-- Keep only the affected retained periods. The other calendar has its own state and coverage.
CREATE TABLE reputation_period_gaps (
    calendar text NOT NULL CHECK (calendar IN ('week','month')),
    period bigint NOT NULL,
    PRIMARY KEY (calendar,period)
);
