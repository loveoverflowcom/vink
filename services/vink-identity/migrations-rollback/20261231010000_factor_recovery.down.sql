-- Offline only. Drain immediate notices first. Preserve operator audit
-- across rollback and re-upgrade. No changes to enrollment or sessions.
DO $$ BEGIN
LOCK TABLE factor_recoveries, security_notices IN ACCESS EXCLUSIVE MODE;
DELETE FROM factor_recoveries;
IF EXISTS (SELECT FROM security_notices WHERE event IN
    ('operator_removed','recovery_cancelled','recovery_completed','recovery_requested') AND finished_at IS NULL)
    THEN RAISE EXCEPTION 'drain recovery notices first'; END IF;
DROP TRIGGER recover_login ON sessions;
DROP TRIGGER recover_disabled ON accounts;
DROP TRIGGER recover_factor ON account_totp;
DROP TRIGGER recover_email ON account_emails;
DROP FUNCTION invalidate_factor_recovery();
DROP FUNCTION cancel_factor_recovery(uuid);
DROP TRIGGER retire_recovery ON factor_recoveries;
DROP FUNCTION retire_recovery_mail();
DROP TABLE factor_recoveries;
DELETE FROM security_notices WHERE event IN
    ('operator_removed','recovery_cancelled','recovery_completed','recovery_requested','recovery_reminder');
ALTER TABLE security_notices DROP COLUMN recovery_id, DROP COLUMN recovery_version,
    DROP COLUMN recovery_origin, DROP COLUMN first_attempt_at, DROP CONSTRAINT security_notices_event_check,
    ADD CONSTRAINT security_notices_event_check CHECK (event IN ('enabled','rotated','disabled','used','regenerated'));
DELETE FROM mail_deliveries WHERE purpose='factor_recovery';
DELETE FROM email_challenges WHERE purpose='factor_recovery';
ALTER TABLE email_challenges DROP COLUMN recovery_pending, DROP COLUMN recovery_request;
ALTER TABLE second_factor_challenges DROP COLUMN issued_at;
ALTER TABLE email_challenges DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link','factor_management'));
ALTER TABLE mail_deliveries DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in','register_password','change_email','delete_account','reset_password',
         'staff_sign_in','google_sign_up','google_link','factor_management'));
DELETE FROM _sqlx_migrations WHERE version=20261231010000;
END $$;
