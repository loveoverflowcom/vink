-- Earlier operator events keep their original provenance.
ALTER TABLE moderator_appointment_events ADD COLUMN admin_id uuid REFERENCES principals(id);

-- One pending or completed two-factor intent per actor/target. Dropping either seat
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
