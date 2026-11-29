-- The receipt is pruned with the challenge. It neither stores a password verifier
-- for the submitted value nor grants a new session.
ALTER TABLE email_challenges ADD COLUMN reset_operation_id uuid,
    ADD CHECK (reset_operation_id IS NULL OR
        (purpose = 'reset_password' AND account_id IS NOT NULL AND consumed_at IS NOT NULL));
ALTER TABLE sessions DROP CONSTRAINT sessions_revoked_reason_check,
    ADD CONSTRAINT sessions_revoked_reason_check CHECK
        (revoked_reason IN ('logout', 'account_disabled', 'email_changed', 'password_reset'));
