-- Offline cutover: drain Identity and its mail workers before migration or restore.
-- Only expiring enrollment challenges and their delivery intents are retired.
LOCK TABLE email_challenges, mail_deliveries IN ACCESS EXCLUSIVE MODE;
DELETE FROM email_challenges WHERE purpose = 'enroll_password';
ALTER TABLE email_challenges
    DROP COLUMN enrollment_session_id,
    DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password'));
ALTER TABLE mail_deliveries
    DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password'));
