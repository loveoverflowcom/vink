-- #1279 (EPIC #1269): credentials for programs. They have their own tables because `sessions`
-- must reference an `accounts` row and an automation subject is not a person: it has no address,
-- password or account, so it never reaches account statistics or mail.
-- Rollback: migrations-rollback/20261223000000_automation_tokens.down.sql.
CREATE TABLE automation_subjects (
    id uuid PRIMARY KEY,
    label text NOT NULL CONSTRAINT automation_subjects_label_check
        CHECK (char_length(label) BETWEEN 1 AND 100),
    created_at timestamptz NOT NULL DEFAULT now(),
    disabled_at timestamptz
);

COMMENT ON TABLE automation_subjects IS
    'A program that may hold automation tokens (authority vink-automation). Grants no role: what it may do is decided by the App.';

-- Clearing disabled_at would silently reactivate every unexpired token of this subject.
CREATE FUNCTION automation_subjects_keep_disabled() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.disabled_at IS NOT NULL AND NEW.disabled_at IS DISTINCT FROM OLD.disabled_at THEN
        RAISE EXCEPTION 'automation subject cannot be re-enabled'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER automation_subjects_keep_disabled
    BEFORE UPDATE ON automation_subjects
    FOR EACH ROW EXECUTE FUNCTION automation_subjects_keep_disabled();

CREATE TABLE automation_tokens (
    id uuid PRIMARY KEY,
    subject_id uuid NOT NULL REFERENCES automation_subjects (id),
    label text NOT NULL CONSTRAINT automation_tokens_label_check
        CHECK (char_length(label) BETWEEN 1 AND 100),
    token_hash bytea NOT NULL CONSTRAINT automation_tokens_hash_key UNIQUE
        CONSTRAINT automation_tokens_hash_check CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    CONSTRAINT automation_tokens_lifetime_check CHECK
        (expires_at > created_at AND expires_at - created_at <= interval '90 days')
);

CREATE INDEX automation_tokens_subject_idx ON automation_tokens (subject_id);

-- No renewal and no un-revoke: what a token is was fixed when it was issued.
CREATE FUNCTION automation_tokens_facts_are_immutable() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    IF (NEW.id, NEW.subject_id, NEW.token_hash, NEW.created_at, NEW.expires_at)
            IS DISTINCT FROM
            (OLD.id, OLD.subject_id, OLD.token_hash, OLD.created_at, OLD.expires_at)
        OR (OLD.revoked_at IS NOT NULL AND NEW.revoked_at IS DISTINCT FROM OLD.revoked_at)
    THEN
        RAISE EXCEPTION 'automation_tokens facts are fixed at issuance'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER automation_tokens_immutable
    BEFORE UPDATE ON automation_tokens
    FOR EACH ROW EXECUTE FUNCTION automation_tokens_facts_are_immutable();

COMMENT ON COLUMN automation_tokens.token_hash IS
    'SHA-256 of a domain-separated 256-bit secret. The token itself is never stored.';
