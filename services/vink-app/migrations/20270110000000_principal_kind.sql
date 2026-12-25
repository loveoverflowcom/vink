-- Account kind of a principal (#1278, EPIC #1269 H1). The runtime role may write every table, so
-- the rules are declared here instead of being left to Rust.
--
-- Each dependent table carries the kind it needs in a generated column and references
-- principals (id, kind). A writer cannot set a generated column, so an older App binary keeps
-- inserting the shapes it knows, and the foreign keys hold in any write order without new locks.

ALTER TABLE principals
    ADD COLUMN kind text NOT NULL DEFAULT 'member',
    ADD CONSTRAINT principals_kind_check CHECK (kind IN ('member', 'bot')),
    ADD CONSTRAINT principals_id_kind_key UNIQUE (id, kind);

COMMENT ON COLUMN principals.kind IS
    'member or bot, fixed when the row is created. Only vink-app bot create writes a bot; no HTTP route does.';

CREATE FUNCTION reject_principal_kind_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'the kind of a principal is immutable'
        USING ERRCODE = '23514', CONSTRAINT = 'principals_kind_immutable';
END;
$$;
CREATE TRIGGER principals_kind_is_immutable BEFORE UPDATE ON principals
    FOR EACH ROW WHEN (OLD.kind IS DISTINCT FROM NEW.kind)
    EXECUTE FUNCTION reject_principal_kind_change();

-- A vink-automation subject acts as a bot, every other subject as a member.
ALTER TABLE principal_bindings
    ADD COLUMN principal_kind text NOT NULL GENERATED ALWAYS AS
        (CASE WHEN authority = 'vink-automation' THEN 'bot' ELSE 'member' END) STORED,
    ADD CONSTRAINT principal_bindings_kind_fkey
        FOREIGN KEY (principal_id, principal_kind) REFERENCES principals (id, kind);

-- Queue a check for every UUID a new bot takes before binding. Checking only the inserted UUID
-- misses a move followed by a member taking the old UUID. Bound rows cannot move (immutable
-- bindings and their FK). Unbound member rows stay lawful (seed and technical principals).
CREATE FUNCTION require_bot_binding() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM principal_bindings WHERE principal_id = NEW.id) THEN
        RAISE EXCEPTION 'a bot principal needs a vink-automation binding'
            USING ERRCODE = '23514', CONSTRAINT = 'principals_bot_binding';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER principals_bot_is_bound AFTER INSERT OR UPDATE OF id ON principals
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.kind = 'bot')
    EXECUTE FUNCTION require_bot_binding();

-- Moderation roles belong to members. ON DELETE matches the existing key of each table.
ALTER TABLE moderation_admin_seats
    ADD COLUMN principal_kind text NOT NULL GENERATED ALWAYS AS ('member') STORED,
    ADD CONSTRAINT moderation_admin_seats_member_fkey
        FOREIGN KEY (principal_id, principal_kind) REFERENCES principals (id, kind)
        ON DELETE CASCADE;

ALTER TABLE moderation_group_members
    ADD COLUMN principal_kind text NOT NULL GENERATED ALWAYS AS ('member') STORED,
    ADD CONSTRAINT moderation_group_members_member_fkey
        FOREIGN KEY (principal_id, principal_kind) REFERENCES principals (id, kind)
        ON DELETE CASCADE;

-- grantee_id names a principal or a group. NULL for a group skips the key (MATCH SIMPLE). An
-- appointment is always a principal grant, so appointment_principal_id is covered as well.
ALTER TABLE moderation_grants
    ADD COLUMN grantee_principal_kind text GENERATED ALWAYS AS
        (CASE WHEN grantee_kind = 'principal' THEN 'member' END) STORED,
    ADD CONSTRAINT moderation_grants_member_fkey
        FOREIGN KEY (grantee_id, grantee_principal_kind) REFERENCES principals (id, kind);
