-- #744: every session is issued for exactly one purpose, fixed for its whole life. Existing
-- sessions were all issued by Product sign-in, so this trusted migration is the only path by
-- which a session predating purposes keeps working, and only as `product`.
--
-- The column default keeps an older binary (rollback) issuing `product` sessions; current code
-- always writes the purpose. A `staff` credential also has its own prefix and hash domain, so a
-- verifier that ignores this column still never matches a staff row. Rollback:
-- migrations-rollback/20261210000000_session_purpose.down.sql.
ALTER TABLE sessions
    ADD COLUMN purpose text NOT NULL DEFAULT 'product'
        CONSTRAINT sessions_purpose_check CHECK (purpose IN ('product', 'staff'));

-- `purpose_retired`: an operator closed every session of a purpose (`vink-identity sessions
-- revoke staff`), e.g. before a binary rollback or after a restore.
ALTER TABLE sessions DROP CONSTRAINT sessions_revoked_reason_check,
    ADD CONSTRAINT sessions_revoked_reason_check CHECK
        (revoked_reason IN ('logout', 'account_disabled', 'email_changed', 'password_reset',
                            'purpose_retired'));

CREATE FUNCTION sessions_purpose_is_immutable() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.purpose IS DISTINCT FROM OLD.purpose THEN
        RAISE EXCEPTION 'sessions.purpose is fixed at issuance' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER sessions_purpose_immutable
    BEFORE UPDATE OF purpose ON sessions
    FOR EACH ROW EXECUTE FUNCTION sessions_purpose_is_immutable();

CREATE INDEX sessions_active_staff_idx ON sessions (account_id)
    WHERE revoked_at IS NULL AND purpose = 'staff';

COMMENT ON COLUMN sessions.purpose IS
    'Surface the session was issued for (product | staff). Immutable; verified against the purpose the caller asks for on every verification. Grants no role: authorization stays in the App.';
