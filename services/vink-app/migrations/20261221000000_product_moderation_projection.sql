-- New appointments are explicit. No historical grant or combination is backfilled.
ALTER TABLE moderation_grants
    DROP CONSTRAINT moderation_grants_capability_check,
    ADD CHECK (capability IN ('works', 'comments', 'moderator')),
    ADD CONSTRAINT moderator_appointment_shape CHECK (
        capability <> 'moderator' OR
        (grantee_kind = 'principal' AND scope_kind = 'global' AND scope_work_id IS NULL AND origin = 'admin')
    ),
    ADD COLUMN appointment_principal_id uuid GENERATED ALWAYS AS
        (CASE WHEN capability = 'moderator' THEN grantee_id END) STORED REFERENCES principals(id);

-- An appointment keeps its subject and identity across renewal and revocation.
CREATE FUNCTION protect_moderator_appointment() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.capability = 'moderator' OR NEW.capability = 'moderator' THEN
        IF OLD.capability <> NEW.capability OR OLD.grantee_id <> NEW.grantee_id
            OR OLD.id <> NEW.id OR OLD.created_at <> NEW.created_at
            OR OLD.revoked THEN
            RAISE EXCEPTION 'moderator appointment identity is immutable and can only be revoked once'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER moderator_appointment_identity BEFORE UPDATE ON moderation_grants
    FOR EACH ROW EXECUTE FUNCTION protect_moderator_appointment();

CREATE UNIQUE INDEX moderator_current_appointment ON moderation_grants (appointment_principal_id)
    WHERE capability = 'moderator' AND NOT revoked;

CREATE TABLE moderator_appointment_events (
    id uuid PRIMARY KEY,
    grant_id uuid NOT NULL REFERENCES moderation_grants(id),
    action text NOT NULL CHECK (action IN ('appointed', 'renewed', 'revoked')),
    note text NOT NULL,
    expires_at timestamptz,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION reject_appointment_event_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'moderator appointment events are immutable' USING ERRCODE = '23514';
END;
$$;
CREATE TRIGGER moderator_events_append_only BEFORE UPDATE OR DELETE OR TRUNCATE ON moderator_appointment_events
    FOR EACH STATEMENT EXECUTE FUNCTION reject_appointment_event_change();

-- Open claims backed by old grants no longer have authority. Concluded cases retain their basis.
UPDATE moderation_cases SET state = 'queued', version = version + 1, claimed_by = NULL,
    claimed_basis_kind = NULL, claimed_basis_grant_id = NULL, updated_at = CURRENT_TIMESTAMP
WHERE state = 'claimed' AND claimed_basis_kind = 'grant';

CREATE FUNCTION public_moderator_badge(subject uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT FROM moderation_grants
        WHERE appointment_principal_id = subject AND capability = 'moderator' AND NOT revoked
          AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP)
    ) AND NOT EXISTS (
        SELECT FROM principal_suspensions WHERE principal_id = subject AND lifted_at IS NULL
    ) AND NOT EXISTS (
        SELECT FROM account_deletions WHERE principal_id = subject
    )
$$;

-- The existing insert trigger validates new decisions only. Historical provenance stays intact.
CREATE OR REPLACE FUNCTION check_comment_decision_authority() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    -- Let the established CHECK report malformed combinations before checking their authority.
    IF (NEW.authority_kind='legacy_grant' AND (NEW.grant_id IS NULL OR NEW.governance_grant_id IS NOT NULL))
       OR (NEW.authority_kind='governance_grant' AND (NEW.grant_id IS NOT NULL OR NEW.governance_grant_id IS NULL)) THEN
        RETURN NEW;
    END IF;
    IF NOT (CASE NEW.authority_kind
        WHEN 'governance_grant' THEN EXISTS (
            SELECT FROM moderation_grants
            WHERE id = NEW.governance_grant_id AND appointment_principal_id = NEW.moderator_id
              AND NOT revoked AND (expires_at IS NULL OR expires_at > NEW.decided_at)
        )
        WHEN 'admin' THEN EXISTS (
            SELECT FROM moderation_admin_seats WHERE principal_id = NEW.moderator_id
        )
        ELSE false
    END) THEN
        RAISE EXCEPTION 'comment decision authority does not match the actor'
            USING ERRCODE = '23514', CONSTRAINT = 'comment_moderation_decisions_authority_matches';
    END IF;
    RETURN NEW;
END;
$$;
