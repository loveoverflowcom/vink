-- Withhold the entire suffix on S05: it cannot interpret recovery checkpoints or credit uncertainty.
DO $$
DECLARE is_active boolean;
BEGIN
    PERFORM pg_advisory_xact_lock(6000646);
    SELECT active INTO is_active FROM reputation_activation FOR UPDATE;
    IF is_active THEN
        RAISE EXCEPTION 'reputation is active; deactivate it first';
    END IF;
END $$;
ALTER TABLE reputation_statistics_state DROP CONSTRAINT reputation_stop_fence;
UPDATE reputation_statistics_state
   SET history_until=least(history_until,(SELECT min(missing_from) FROM reputation_recoveries)),
       visibility=visibility+1;
CREATE OR REPLACE FUNCTION stop_reputation_coverage() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE reputation_statistics_state
       SET history_until = least(history_until, NEW.changed_at), visibility = visibility + 1
     WHERE EXISTS (SELECT FROM reputation_readiness WHERE ready_at IS NOT NULL);
    RETURN NULL;
END;
$$;
DROP VIEW reputation_recovery_source;
DROP INDEX reputation_events_accepted_idx;
DROP TABLE reputation_recoveries;
DROP FUNCTION reject_reputation_checkpoint_change();
ALTER TABLE reputation_statistics_state DROP COLUMN stop_epoch;
ALTER TABLE reputation_entitlements DROP COLUMN week_uncertain, DROP COLUMN month_uncertain;
DELETE FROM _sqlx_migrations WHERE version=20261211000000;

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
    RETURN NULL;
END;
$$;
