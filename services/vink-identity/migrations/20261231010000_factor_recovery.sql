-- One live interval, [requested_at + 168h, requested_at + 336h). No
-- readiness job, no automatic removal. Expired rows are inert until pruned.
CREATE TABLE factor_recoveries (
    account_id uuid PRIMARY KEY REFERENCES accounts,
    id uuid UNIQUE NOT NULL,
    generation uuid NOT NULL,
    email_generation bigint NOT NULL,
    requested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cancel_hash bytea NOT NULL CHECK (octet_length(cancel_hash)=32)
);
CREATE INDEX factor_recovery_expiry ON factor_recoveries(requested_at);
-- Survives offline rollback. Never contains mail, factors or credentials.
CREATE TABLE IF NOT EXISTS factor_removal_audit (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts,
    operator_uid bigint NOT NULL,
    reason text NOT NULL CHECK (length(trim(reason)) BETWEEN 1 AND 100),
    removed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    sessions_revoked bigint NOT NULL
);

ALTER TABLE second_factor_challenges ADD COLUMN issued_at timestamptz NOT NULL DEFAULT clock_timestamp();
ALTER TABLE email_challenges DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link','factor_management','factor_recovery'));
ALTER TABLE mail_deliveries DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link','factor_management','factor_recovery'));

ALTER TABLE email_challenges ADD COLUMN recovery_pending uuid,
    ADD COLUMN recovery_request uuid,
    ADD CONSTRAINT recovery_binding CHECK (
        (purpose='factor_recovery')=(recovery_pending IS NOT NULL)
        AND (purpose='factor_recovery' OR recovery_request IS NULL));
ALTER TABLE security_notices DROP CONSTRAINT security_notices_event_check,
    ADD COLUMN recovery_id uuid,
    ADD COLUMN recovery_version integer,
    ADD COLUMN recovery_origin text,
    ADD COLUMN first_attempt_at timestamptz,
    ADD CONSTRAINT security_notices_event_check CHECK (event IN
      ('enabled','rotated','disabled','used','regenerated','recovery_requested',
       'recovery_reminder','recovery_cancelled','recovery_completed','operator_removed')),
    ADD CONSTRAINT notice_binding CHECK ((event IN ('recovery_requested','recovery_reminder'))=(recovery_id IS NOT NULL)
      AND (recovery_id IS NULL)=(recovery_version IS NULL)
      AND (recovery_id IS NULL)=(recovery_origin IS NULL));
CREATE INDEX recovery_scheduled ON security_notices(recovery_id) WHERE finished_at IS NULL;

-- The dispatcher locks its notice through handoff. If closure wins it can
-- never be claimed. If dispatch wins, closure waits for that bounded send.
CREATE FUNCTION retire_recovery_mail() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE security_notices SET finished_at=clock_timestamp(), delivered=false, lease=NULL
      WHERE recovery_id=OLD.id AND event='recovery_reminder' AND finished_at IS NULL;
    UPDATE email_challenges SET consumed_at=clock_timestamp()
      WHERE account_id=OLD.account_id AND purpose='factor_recovery' AND consumed_at IS NULL;
    RETURN OLD;
END $$;
CREATE TRIGGER retire_recovery AFTER DELETE ON factor_recoveries
    FOR EACH ROW EXECUTE FUNCTION retire_recovery_mail();

CREATE FUNCTION cancel_factor_recovery(owner_id uuid) RETURNS boolean LANGUAGE plpgsql AS $$
DECLARE started timestamptz;
BEGIN
    DELETE FROM factor_recoveries WHERE account_id=owner_id RETURNING requested_at INTO started;
    IF started IS NULL OR started + interval '336 hours' <= clock_timestamp() THEN
        RETURN false;
    END IF;
    INSERT INTO security_notices(id,address,event)
        SELECT gen_random_uuid(), address,'recovery_cancelled' FROM account_emails WHERE account_id=owner_id;
    IF NOT FOUND THEN RAISE EXCEPTION 'missing recovery destination'; END IF;
    RETURN true;
END $$;

-- Also covers writers from the immediately preceding release. Preserve
-- password resets. Send any cancellation to the previous verified address.
CREATE FUNCTION invalidate_factor_recovery() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME='accounts' THEN PERFORM cancel_factor_recovery(NEW.id);
    ELSIF TG_OP='INSERT' THEN PERFORM cancel_factor_recovery(NEW.account_id);
    ELSE PERFORM cancel_factor_recovery(OLD.account_id);
    END IF;
    IF TG_OP='DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER recover_email BEFORE DELETE OR UPDATE OF address,generation ON account_emails
    FOR EACH ROW EXECUTE FUNCTION invalidate_factor_recovery();
CREATE TRIGGER recover_factor BEFORE DELETE OR UPDATE OF generation ON account_totp
    FOR EACH ROW EXECUTE FUNCTION invalidate_factor_recovery();
CREATE TRIGGER recover_disabled BEFORE UPDATE OF disabled_at ON accounts
    FOR EACH ROW WHEN (NEW.disabled_at IS NOT NULL) EXECUTE FUNCTION invalidate_factor_recovery();
CREATE TRIGGER recover_login AFTER INSERT ON sessions
    FOR EACH ROW WHEN (NEW.second_factor IN ('totp','recovery_code')) EXECUTE FUNCTION invalidate_factor_recovery();
