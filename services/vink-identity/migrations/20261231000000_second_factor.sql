-- Identity only. No implicit enrollment. See matching offline rollback.
CREATE TABLE account_totp (
    account_id uuid PRIMARY KEY REFERENCES account_emails ON DELETE CASCADE,
    generation uuid NOT NULL UNIQUE,
    key_version integer NOT NULL CHECK (key_version > 0),
    ciphertext bytea NOT NULL CHECK (octet_length(ciphertext) = 48),
    last_step bigint NOT NULL CHECK (last_step >= 0),
    enabled_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE totp_setups (
    account_id uuid PRIMARY KEY REFERENCES account_emails ON DELETE CASCADE,
    session_id uuid NOT NULL UNIQUE REFERENCES sessions ON DELETE CASCADE,
    generation uuid NOT NULL UNIQUE,
    replaces uuid REFERENCES account_totp(generation) ON DELETE CASCADE,
    key_version integer NOT NULL CHECK (key_version > 0),
    ciphertext bytea NOT NULL CHECK (octet_length(ciphertext) = 48),
    expires_at timestamptz NOT NULL,
    failures integer NOT NULL DEFAULT 0 CHECK (failures BETWEEN 0 AND 5)
);
CREATE INDEX totp_setups_expiry ON totp_setups(expires_at);

CREATE TABLE account_recovery_codes (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES account_totp ON DELETE CASCADE,
    verifier text NOT NULL CHECK (verifier LIKE '$argon2id$%'),
    used_at timestamptz
);
CREATE INDEX recovery_unused ON account_recovery_codes(account_id) WHERE used_at IS NULL;

CREATE TABLE second_factor_challenges (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES account_totp ON DELETE CASCADE,
    verifier bytea NOT NULL CHECK (octet_length(verifier) = 32),
    first_method text NOT NULL CHECK (first_method IN ('password','email_code','google','google_link','staff')),
    password_version integer,
    email_generation bigint NOT NULL,
    generation uuid NOT NULL,
    staff_session_id uuid REFERENCES sessions ON DELETE CASCADE,
    sign_in_id uuid UNIQUE REFERENCES external_sign_ins ON DELETE CASCADE,
    provider_subject text,
    failures integer NOT NULL DEFAULT 0 CHECK (failures BETWEEN 0 AND 5),
    expires_at timestamptz NOT NULL,
    CHECK (first_method = 'staff' OR staff_session_id IS NULL),
    CHECK (first_method NOT IN ('password','staff') OR password_version IS NOT NULL),
    CHECK ((first_method IN ('google','google_link')) = (sign_in_id IS NOT NULL)),
    CHECK ((sign_in_id IS NULL) = (provider_subject IS NULL))
);
CREATE INDEX second_factor_expiry ON second_factor_challenges(expires_at);
CREATE INDEX second_factor_owner ON second_factor_challenges(account_id);

CREATE TABLE second_factor_attempts (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES account_emails ON DELETE CASCADE,
    attempted_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX second_factor_budget ON second_factor_attempts(account_id, attempted_at);

-- An accepted recovery-code deletion still owes its owner a notification.
CREATE TABLE security_notices (
    id uuid PRIMARY KEY,
    address text NOT NULL,
    event text NOT NULL CHECK (event IN ('enabled','rotated','disabled','used','regenerated')),
    due_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    lease uuid,
    attempts integer NOT NULL DEFAULT 0,
    finished_at timestamptz,
    delivered boolean
);
CREATE INDEX security_notices_due ON security_notices(due_at) WHERE finished_at IS NULL;

ALTER TABLE sessions ADD COLUMN second_factor text CHECK (second_factor IN ('totp','recovery_code','email_code')),
    DROP CONSTRAINT sessions_revoked_reason_check,
    ADD CONSTRAINT sessions_revoked_reason_check CHECK (revoked_reason IN
      ('logout','account_disabled','email_changed','password_reset','purpose_retired','factor_changed'));
ALTER TABLE account_deletions ADD COLUMN second_factor text CHECK (second_factor IN ('totp','recovery_code'));

-- Old binaries do not supply a factor. Lock the account before reading enrollment,
-- including inserts by an old binary racing the first confirmation.
CREATE FUNCTION require_second_factor() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM 1 FROM accounts WHERE id = NEW.account_id FOR NO KEY UPDATE;
    IF EXISTS (SELECT FROM account_totp WHERE account_id = NEW.account_id)
       AND (NEW.second_factor IS NULL OR NEW.second_factor NOT IN ('totp','recovery_code')) THEN
        RAISE EXCEPTION 'second factor required' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER factor_session BEFORE INSERT ON sessions FOR EACH ROW EXECUTE FUNCTION require_second_factor();
CREATE TRIGGER factor_deletion BEFORE INSERT ON account_deletions FOR EACH ROW EXECUTE FUNCTION require_second_factor();

ALTER TABLE email_challenges DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link','factor_management')),
    ADD COLUMN factor_session_id uuid,
    ADD CONSTRAINT factor_binding CHECK ((purpose='factor_management')=(factor_session_id IS NOT NULL));
ALTER TABLE mail_deliveries DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link','factor_management'));

CREATE FUNCTION invalidate_second_factor() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE owner_id uuid;
BEGIN
    IF TG_TABLE_NAME='accounts' THEN owner_id := NEW.id;
    ELSE owner_id := NEW.account_id;
    END IF;
    IF TG_TABLE_NAME='account_emails' AND EXISTS (SELECT FROM account_totp WHERE account_id=owner_id)
       AND current_setting('vink.email_totp',true) IS DISTINCT FROM owner_id::text THEN
        RAISE EXCEPTION 'second factor required' USING ERRCODE = 'check_violation';
    END IF;
    DELETE FROM second_factor_challenges WHERE account_id=owner_id;
    DELETE FROM totp_setups WHERE account_id=owner_id;
    UPDATE email_challenges SET consumed_at=clock_timestamp()
      WHERE account_id=owner_id AND purpose='factor_management' AND consumed_at IS NULL;
    RETURN NEW;
END $$;
CREATE TRIGGER factor_email AFTER UPDATE OF address,generation ON account_emails
    FOR EACH ROW EXECUTE FUNCTION invalidate_second_factor();
CREATE TRIGGER factor_password AFTER UPDATE OF version ON account_passwords
    FOR EACH ROW EXECUTE FUNCTION invalidate_second_factor();
CREATE TRIGGER factor_disabled AFTER UPDATE OF disabled_at ON accounts
    FOR EACH ROW WHEN (NEW.disabled_at IS NOT NULL) EXECUTE FUNCTION invalidate_second_factor();

CREATE FUNCTION cancel_session_setup() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM totp_setups WHERE session_id=NEW.id;
    -- Staff completion rechecks the live session after locking the challenge.
    -- Do not invert that lock order here. Expired claims are pruned.
    RETURN NEW;
END $$;
CREATE TRIGGER factor_logout AFTER UPDATE OF revoked_at ON sessions
    FOR EACH ROW WHEN (NEW.revoked_at IS NOT NULL) EXECUTE FUNCTION cancel_session_setup();
