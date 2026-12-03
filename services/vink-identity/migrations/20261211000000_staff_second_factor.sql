-- #747 Q14: a Staff session needs two factors. The password is proven first; Identity then mails
-- a one-time code to the account's verified address and issues the Staff session only for that
-- code. The challenge is bound to the account, its password version and its email generation, so a
-- password reset or an address change between the two steps closes it.
--
-- Staff sign-in stays closed until every Identity process runs this binary (an older delivery
-- worker cannot render `staff_sign_in`). Rollback:
-- migrations-rollback/20261211000000_staff_second_factor.down.sql.
LOCK TABLE email_challenges, mail_deliveries, sessions IN SHARE ROW EXCLUSIVE MODE;

ALTER TABLE email_challenges
    DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in')),
    ADD COLUMN staff_password_version integer,
    ADD COLUMN staff_email_generation bigint,
    ADD CONSTRAINT email_challenges_staff_binding CHECK (
        ((purpose = 'staff_sign_in') = (staff_password_version IS NOT NULL)) AND
        ((staff_password_version IS NOT NULL) = (staff_email_generation IS NOT NULL)) AND
        (purpose <> 'staff_sign_in' OR account_id IS NOT NULL) AND
        staff_password_version > 0 AND staff_email_generation > 0);

ALTER TABLE mail_deliveries
    DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in'));

-- Every Staff session issued before this migration proved one factor and lived 30 days. None of
-- them survives the upgrade; the admin signs in again with both factors.
UPDATE sessions SET revoked_at = now(), revoked_reason = 'purpose_retired'
 WHERE purpose = 'staff' AND revoked_at IS NULL;

COMMENT ON COLUMN email_challenges.staff_password_version IS
    'staff_sign_in only: account_passwords.version proven by the first factor; a change closes the challenge.';
COMMENT ON COLUMN email_challenges.staff_email_generation IS
    'staff_sign_in only: account_emails.generation the code was mailed to; a change closes the challenge.';
