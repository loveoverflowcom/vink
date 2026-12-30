-- Stop writers and drain notices first. Run with ON_ERROR_STOP.
DO $$ BEGIN
LOCK TABLE account_totp, security_notices IN ACCESS EXCLUSIVE MODE;
    IF EXISTS (SELECT FROM account_totp) THEN
        RAISE EXCEPTION 'rollback blocked by active second factors';
    END IF;
    IF EXISTS (SELECT FROM security_notices WHERE finished_at IS NULL) THEN
        RAISE EXCEPTION 'drain security notices first';
    END IF;
DROP TRIGGER factor_session ON sessions;
DROP TRIGGER factor_deletion ON account_deletions;
DROP FUNCTION require_second_factor();
DROP TRIGGER factor_logout ON sessions;
DROP FUNCTION cancel_session_setup();
DROP TRIGGER factor_email ON account_emails;
DROP TRIGGER factor_disabled ON accounts;
DROP TRIGGER factor_password ON account_passwords;
DROP FUNCTION invalidate_second_factor();
DROP TABLE security_notices, second_factor_attempts, second_factor_challenges, account_recovery_codes, totp_setups, account_totp;
DELETE FROM mail_deliveries WHERE purpose='factor_management';
DELETE FROM email_challenges WHERE purpose='factor_management';
ALTER TABLE email_challenges DROP COLUMN factor_session_id, DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link'));
ALTER TABLE mail_deliveries DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link'));
UPDATE sessions SET revoked_reason='purpose_retired' WHERE revoked_reason='factor_changed';
ALTER TABLE sessions DROP COLUMN second_factor, DROP CONSTRAINT sessions_revoked_reason_check,
    ADD CONSTRAINT sessions_revoked_reason_check CHECK (revoked_reason IN
        ('logout','account_disabled','email_changed','password_reset','purpose_retired'));
ALTER TABLE account_deletions DROP COLUMN second_factor;
DELETE FROM _sqlx_migrations WHERE version=20261231000000;
END $$;
