-- Bind each eligible reset to the credential and verified mailbox at issuance.
-- Decoy requests retain the same anonymous challenge lifecycle without a subject.
ALTER TABLE account_emails ADD COLUMN generation bigint NOT NULL DEFAULT 1 CHECK (generation > 0);
ALTER TABLE email_challenges
    DROP CONSTRAINT email_challenges_purpose_check,
    DROP CONSTRAINT email_challenges_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'enroll_password', 'delete_account', 'reset_password')),
    ADD CONSTRAINT email_challenges_purpose_account CHECK (
        purpose IN ('delete_account', 'reset_password') OR
        ((purpose IN ('sign_in', 'register_password')) = (account_id IS NULL))),
    ADD COLUMN reset_handle_hash bytea,
    ADD COLUMN reset_password_version integer,
    ADD COLUMN reset_email_generation bigint,
    ADD CONSTRAINT email_challenges_reset_binding CHECK (
        ((purpose = 'reset_password') = (reset_handle_hash IS NOT NULL)) AND
        octet_length(reset_handle_hash) = 32 AND
        ((purpose = 'reset_password' AND account_id IS NOT NULL) = (reset_password_version IS NOT NULL)) AND
        ((reset_password_version IS NOT NULL) = (reset_email_generation IS NOT NULL)) AND
        reset_password_version > 0 AND reset_email_generation > 0);
ALTER TABLE mail_deliveries DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'enroll_password', 'delete_account', 'reset_password'));
