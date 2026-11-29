-- Reads fence unsettled authority markers separately from ordinary endorsement traffic.
CREATE INDEX reputation_events_authority_idx ON reputation_events (id)
    WHERE kind IN ('work','comment','principal');
CREATE INDEX reputation_events_recipient_idx ON reputation_events (recipient_id)
    WHERE recipient_id IS NOT NULL;
-- Request-time maturity checks seek the first outstanding deadline by recipient or globally.
-- Eligibility stays with the worker. These columns index exactly its held, unmatured rows.
ALTER TABLE reputation_entitlements ADD COLUMN maturity_due_at timestamptz;
CREATE FUNCTION index_reputation_maturity() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.maturity_due_at := NULL;
    IF NOT NEW.effective AND NOT NEW.terminal THEN
        SELECT p.created_at + interval '168 hours' INTO NEW.maturity_due_at
          FROM principals p LEFT JOIN reputation_principal_facts f ON f.principal_id=p.id
         WHERE p.id=NEW.actor_id AND f.matured_at IS NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER index_reputation_maturity BEFORE INSERT OR UPDATE OF effective,terminal,actor_id
    ON reputation_entitlements FOR EACH ROW EXECUTE FUNCTION index_reputation_maturity();
UPDATE reputation_entitlements e SET maturity_due_at=p.created_at+interval '168 hours'
  FROM principals p WHERE p.id=e.actor_id AND NOT e.effective AND NOT e.terminal
   AND NOT EXISTS(SELECT FROM reputation_principal_facts f WHERE f.principal_id=p.id AND f.matured_at IS NOT NULL);
CREATE INDEX reputation_maturity_due_idx ON reputation_entitlements(maturity_due_at)
    WHERE maturity_due_at IS NOT NULL;
CREATE INDEX reputation_recipient_due_idx ON reputation_entitlements(recipient_id,maturity_due_at)
    WHERE maturity_due_at IS NOT NULL;
CREATE FUNCTION sync_reputation_maturity_index() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.matured_at IS NOT NULL THEN
        UPDATE reputation_entitlements SET maturity_due_at=NULL
         WHERE actor_id=NEW.principal_id AND maturity_due_at IS NOT NULL;
    ELSE
        UPDATE reputation_entitlements e SET maturity_due_at=p.created_at+interval '168 hours'
          FROM principals p WHERE p.id=NEW.principal_id AND e.actor_id=p.id AND NOT e.terminal AND NOT e.effective;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER reputation_first_maturity AFTER INSERT ON reputation_principal_facts
    FOR EACH ROW WHEN (NEW.matured_at IS NOT NULL) EXECUTE FUNCTION sync_reputation_maturity_index();
CREATE TRIGGER reputation_maturity_changed AFTER UPDATE OF matured_at ON reputation_principal_facts
    FOR EACH ROW WHEN (OLD.matured_at IS DISTINCT FROM NEW.matured_at) EXECUTE FUNCTION sync_reputation_maturity_index();

-- Late changes to an already sampled OPEN period must also force a fresh generation.
ALTER TABLE reputation_periods DROP CONSTRAINT reputation_periods_stale_closed,
    ADD COLUMN open_snapshot_at timestamptz;
UPDATE reputation_periods p SET open_snapshot_at=(SELECT max(g.as_of) FROM reputation_board_generations g
    WHERE g.calendar=p.calendar AND g.period=p.period AND NOT g.closed) WHERE closed_at IS NULL;
-- Invalidate generations also when the worker applies a marker. A generation built
-- before migration has no such guarantee and must be refreshed before exposure.
UPDATE reputation_statistics_state SET visibility = visibility + 1;

-- Share the current handle and the same standing/deletion rule with both readers.
CREATE VIEW reputation_visible_handles AS
    SELECT a.principal_id, a.current_handle FROM author_profiles a
    WHERE a.current_handle IS NOT NULL
      AND NOT EXISTS (SELECT FROM principal_suspensions s
                       WHERE s.principal_id = a.principal_id AND s.lifted_at IS NULL)
      AND NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id = a.principal_id);
CREATE OR REPLACE VIEW reputation_visible_recipients AS
    SELECT principal_id FROM reputation_visible_handles;
