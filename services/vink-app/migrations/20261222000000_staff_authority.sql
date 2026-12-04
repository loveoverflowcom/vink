-- Earlier operator events keep their original provenance.
ALTER TABLE moderator_appointment_events ADD COLUMN admin_id uuid REFERENCES principals(id);

-- Capture the actor already recorded by the grant writer when an older binary inserts
-- the original event shape. Renewal has no corresponding actor field on the grant.
CREATE FUNCTION record_moderator_event_actor() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    SELECT CASE NEW.action WHEN 'appointed' THEN g.created_by ELSE g.revoked_by END
      INTO NEW.admin_id FROM moderation_grants g WHERE g.id = NEW.grant_id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER moderator_event_actor BEFORE INSERT ON moderator_appointment_events
    FOR EACH ROW WHEN (NEW.admin_id IS NULL AND NEW.action IN ('appointed','revoked'))
    EXECUTE FUNCTION record_moderator_event_actor();

-- One pending two-factor intent per actor/target. Dropping either seat
-- invalidates the intent, including across CLI removal and a later reappointment.
CREATE TABLE staff_last_seat_intents (
    actor uuid NOT NULL REFERENCES moderation_admin_seats(principal_id) ON DELETE CASCADE,
    target uuid NOT NULL REFERENCES moderation_admin_seats(principal_id) ON DELETE CASCADE,
    intent_id uuid NOT NULL UNIQUE,
    challenge_handle text NOT NULL,
    session_digest bytea NOT NULL,
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (actor, target)
);
