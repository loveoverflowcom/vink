-- Schema backout of 20270110000000_principal_kind. Refused once a bot exists: without the column
-- its principal would read as a member and could be given moderation roles.
BEGIN;

LOCK TABLE principals, principal_bindings, moderation_admin_seats, moderation_group_members,
    moderation_grants IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
    IF EXISTS (SELECT FROM principals WHERE kind <> 'member') THEN
        RAISE EXCEPTION 'rollback would turn bot accounts into members';
    END IF;
END
$$;

ALTER TABLE moderation_grants DROP COLUMN grantee_principal_kind;
ALTER TABLE moderation_group_members DROP COLUMN principal_kind;
ALTER TABLE moderation_admin_seats DROP COLUMN principal_kind;
DROP TRIGGER principals_bot_is_bound ON principals;
DROP FUNCTION require_bot_binding();
ALTER TABLE principal_bindings DROP COLUMN principal_kind;
DROP TRIGGER principals_kind_is_immutable ON principals;
DROP FUNCTION reject_principal_kind_change();
ALTER TABLE principals DROP CONSTRAINT principals_id_kind_key, DROP COLUMN kind;

DELETE FROM _sqlx_migrations WHERE version = 20270110000000;
COMMIT;
