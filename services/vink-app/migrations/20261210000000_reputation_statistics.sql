-- Điểm Vink statistics (#647; VDR-REPUTATION@r1 Q09/Q10/Q15/Q17/Q29/Q43/Q44): weekly and
-- monthly Top Rating / Top Growth boards. Rules live in `domain::reputation`; this schema holds
-- what the boards are built from and what readers serve.
--
-- Current log: every change of a recipient's I or C with its entitlement and accepted time.
-- Rating as of a period end = current count minus the changes accepted at or after that end, for
-- the whole population (members unchanged in the period included). It is the minimized source of
-- exact as-of reconstruction (no dense per-member history), kept only for retained periods.
--
-- Generations: an open period gets an immutable snapshot generation every few minutes; a closed
-- period gets a closed generation when it ends (after a grace and once no queued event precedes
-- its end) and a new version whenever a late event, a correction, a deletion or a suspension made
-- it stale. Each generation keeps the board plus a reserve (top 100 + 50); readers filter current
-- privacy before the limit and report `incomplete` instead of a short list as complete.
--
-- Backout: `migrations-rollback/20261210000000_reputation_statistics.down.sql` (derived data only).

CREATE TABLE reputation_current_log (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    recipient_id uuid NOT NULL,
    component text NOT NULL CHECK (component IN ('impact', 'contribution')),
    actor_id uuid NOT NULL,
    target_id uuid NOT NULL,
    delta smallint NOT NULL CHECK (delta IN (-1, 1)),
    accepted_at timestamptz NOT NULL
);

CREATE INDEX reputation_current_log_at_idx ON reputation_current_log (accepted_at);
CREATE INDEX reputation_current_log_recipient_idx ON reputation_current_log (recipient_id);
CREATE INDEX reputation_current_log_entitlement_idx
    ON reputation_current_log (component, actor_id, target_id);

CREATE TABLE reputation_periods (
    calendar text NOT NULL CHECK (calendar IN ('week', 'month')),
    period bigint NOT NULL,
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL CHECK (ends_at > starts_at),
    closed_at timestamptz,
    version integer NOT NULL DEFAULT 0 CHECK (version >= 0),
    stale boolean NOT NULL DEFAULT false,
    PRIMARY KEY (calendar, period),
    CONSTRAINT reputation_periods_stale_closed CHECK (NOT stale OR closed_at IS NOT NULL)
);

CREATE TABLE reputation_board_generations (
    calendar text NOT NULL CHECK (calendar IN ('week', 'month')),
    period bigint NOT NULL,
    board text NOT NULL CHECK (board IN ('rating', 'growth')),
    generation bigint NOT NULL CHECK (generation >= 1),
    as_of timestamptz NOT NULL,
    closed boolean NOT NULL,
    -- Closed generations count all eligible candidates. Open generations count the retained top-k.
    candidates integer NOT NULL CHECK (candidates >= 0),
    PRIMARY KEY (calendar, period, board, generation)
);

CREATE TABLE reputation_board_entries (
    calendar text NOT NULL,
    period bigint NOT NULL,
    board text NOT NULL,
    generation bigint NOT NULL,
    rank integer NOT NULL CHECK (rank >= 1 AND rank <= 150),
    principal_id uuid NOT NULL,
    -- `score_micros` for rating, `g_tenths` for growth.
    score bigint NOT NULL,
    PRIMARY KEY (calendar, period, board, generation, rank),
    FOREIGN KEY (calendar, period, board, generation)
        REFERENCES reputation_board_generations ON DELETE CASCADE
);

CREATE INDEX reputation_board_entries_principal_idx ON reputation_board_entries (principal_id);

-- A generation and its visibility fence are captured in the same database snapshot.
CREATE TABLE reputation_statistics_state (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    visibility bigint NOT NULL DEFAULT 0,
    history_from timestamptz
);
-- Existing S04 installations have no exact delta log before this migration.
INSERT INTO reputation_statistics_state (history_from)
    SELECT CASE WHEN ready_at IS NOT NULL THEN now() END FROM reputation_readiness;

ALTER TABLE reputation_board_generations ADD COLUMN visibility bigint NOT NULL;
CREATE VIEW reputation_visible_recipients AS
    SELECT a.principal_id FROM author_profiles a
    WHERE a.current_handle IS NOT NULL
      AND NOT EXISTS (SELECT FROM principal_suspensions s
                       WHERE s.principal_id = a.principal_id AND s.lifted_at IS NULL)
      AND NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id = a.principal_id);

CREATE FUNCTION invalidate_reputation_boards() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT FROM reputation_readiness WHERE ready_at IS NOT NULL) THEN
        UPDATE reputation_statistics_state SET visibility = visibility + 1;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER reputation_profile_issued AFTER INSERT ON author_profiles
    FOR EACH ROW EXECUTE FUNCTION invalidate_reputation_boards();
CREATE TRIGGER reputation_profile_retired AFTER UPDATE OF current_handle ON author_profiles
    FOR EACH ROW WHEN ((OLD.current_handle IS NULL) <> (NEW.current_handle IS NULL))
    EXECUTE FUNCTION invalidate_reputation_boards();
CREATE TRIGGER reputation_standing_changed AFTER INSERT OR UPDATE OF lifted_at ON principal_suspensions
    FOR EACH ROW EXECUTE FUNCTION invalidate_reputation_boards();
CREATE TRIGGER reputation_recipient_deleted AFTER INSERT ON account_deletions
    FOR EACH ROW WHEN (NEW.principal_id IS NOT NULL) EXECUTE FUNCTION invalidate_reputation_boards();
CREATE TRIGGER reputation_history_corrected AFTER INSERT ON reputation_corrections
    FOR EACH ROW EXECUTE FUNCTION invalidate_reputation_boards();
