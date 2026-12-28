-- Password sign-in by verified email (#1357, USER-08@r3). Expand step only: `username` becomes
-- optional and failed attempts are counted per account, whichever identifier was typed. The
-- previous Identity keeps running on this schema because it only reads `WHERE username = $1` and
-- always writes `username`. Dropping the column and the trigger belongs to #1360.
--
-- Once an account without a username exists, `username` cannot return to NOT NULL. See
-- docs/domains/accounts/authentication-operations.md and
-- migrations-rollback/20261228000000_email_password_sign_in.down.sql.

LOCK TABLE account_passwords, password_login_attempts IN ACCESS EXCLUSIVE MODE;

-- UNIQUE and CHECK on `username` already accept NULL.
ALTER TABLE account_passwords ALTER COLUMN username DROP NOT NULL;

COMMENT ON TABLE account_passwords IS
    'Argon2id PHC password hash of a native Identity account. The account_id is the subject id. username is a retired sign-in name (case-insensitive ASCII, never public) and NULL for accounts created without one.';

-- No foreign key: the row is a short-lived counter, and a reference would make every attempt
-- wait for whoever holds the account lock.
ALTER TABLE password_login_attempts
    ALTER COLUMN username DROP NOT NULL,
    ADD COLUMN account_id uuid,
    ADD COLUMN identifier_hash bytea;

-- The key of an attempt. It must match `SignInIdentifier::unknown_key` in src/identifier.rs.
CREATE FUNCTION password_login_attempt_key() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.account_id IS NULL AND NEW.identifier_hash IS NULL THEN
        -- Written by the previous Identity, which only knows the username.
        SELECT p.account_id INTO NEW.account_id
          FROM account_passwords p WHERE p.username = NEW.username;
        IF NEW.account_id IS NULL THEN
            NEW.identifier_hash := sha256(
                convert_to('vink-identity/sign-in-identifier/v1', 'UTF8') || '\x00'::bytea
                    || convert_to(NEW.username, 'UTF8'));
        END IF;
    ELSIF NEW.account_id IS NOT NULL AND NEW.username IS NULL THEN
        -- Written by this Identity. The previous one still counts by username.
        SELECT p.username INTO NEW.username
          FROM account_passwords p WHERE p.account_id = NEW.account_id;
    END IF;
    RETURN NEW;
END;
$$;

UPDATE password_login_attempts a SET account_id = p.account_id
  FROM account_passwords p WHERE p.username = a.username;
UPDATE password_login_attempts SET identifier_hash = sha256(
        convert_to('vink-identity/sign-in-identifier/v1', 'UTF8') || '\x00'::bytea
            || convert_to(username, 'UTF8'))
 WHERE account_id IS NULL;

CREATE TRIGGER password_login_attempt_key BEFORE INSERT ON password_login_attempts
    FOR EACH ROW EXECUTE FUNCTION password_login_attempt_key();

ALTER TABLE password_login_attempts
    ADD CONSTRAINT password_login_attempts_one_key
        CHECK (num_nonnulls(account_id, identifier_hash) = 1),
    ADD CONSTRAINT password_login_attempts_identifier_hash_length
        CHECK (octet_length(identifier_hash) = 32);

CREATE INDEX password_login_attempts_account_created_idx
    ON password_login_attempts (account_id, created_at) WHERE account_id IS NOT NULL;
CREATE INDEX password_login_attempts_identifier_created_idx
    ON password_login_attempts (identifier_hash, created_at) WHERE identifier_hash IS NOT NULL;

COMMENT ON TABLE password_login_attempts IS
    'Password checks started in the last day, for throttling. Each row has one key: the account, or SHA-256(domain, identifier) when no account matched, so an unknown address is never stored. A successful sign-in removes the rows of its account. username only serves the previous Identity.';
