-- PR 2 (#1241, EPIC #1237): Google sign-in storage for Product accounts in Identity.
-- Adds external identity links, single-use OAuth sign-in transactions, mailbox-proof bindings
-- for google_sign_up / google_link challenges, and an unlink revocation/audit fence so an
-- operator unlink invalidates even in-flight callbacks exchanging a code with Google.
--
-- Does not backfill links from existing emails. Existing accounts, credentials, sessions and
-- Staff flows stay untouched. Rollback: migrations-rollback/20261222000000_google_sign_in.down.sql.

LOCK TABLE email_challenges, mail_deliveries IN SHARE ROW EXCLUSIVE MODE;

ALTER TABLE email_challenges
    DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in', 'google_sign_up', 'google_link')),
    DROP CONSTRAINT email_challenges_purpose_account,
    ADD CONSTRAINT email_challenges_purpose_account CHECK (
        purpose IN ('delete_account', 'reset_password') OR
        ((purpose IN ('sign_in', 'register_password', 'google_sign_up', 'google_link'))
            = (account_id IS NULL))),
    ADD CONSTRAINT email_challenges_id_purpose_key UNIQUE (id, purpose);

ALTER TABLE mail_deliveries
    DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in', 'google_sign_up', 'google_link'));

CREATE TABLE account_external_identities (
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject text NOT NULL CHECK (octet_length(provider_subject) BETWEEN 1 AND 255),
    account_id uuid NOT NULL REFERENCES account_emails (account_id) ON DELETE CASCADE,
    linked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, provider_subject),
    UNIQUE (account_id, provider)
);

COMMENT ON TABLE account_external_identities IS
    'One-to-one external provider links per account (provider, provider_subject) <-> (account_id, provider). Cascades on account retirement (account_emails delete) and survives verified email changes.';

CREATE TABLE external_sign_ins (
    id uuid PRIMARY KEY,
    provider text NOT NULL CHECK (provider IN ('google')),
    browser_hash bytea NOT NULL CHECK (octet_length(browser_hash) = 32),
    state_hash bytea NOT NULL CHECK (octet_length(state_hash) = 32),
    nonce text,
    pkce_verifier text,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    cancelled_at timestamptz,
    issued_session_id uuid UNIQUE REFERENCES sessions (id) ON DELETE SET NULL,
    CHECK (expires_at > created_at AND expires_at <= created_at + interval '10 minutes'),
    CHECK (cancelled_at IS NULL OR consumed_at IS NOT NULL),
    CHECK (issued_session_id IS NULL OR consumed_at IS NOT NULL),
    CHECK ((consumed_at IS NULL) = (nonce IS NOT NULL)),
    CHECK ((consumed_at IS NULL) = (pkce_verifier IS NOT NULL))
);
CREATE INDEX external_sign_ins_expires_idx ON external_sign_ins (expires_at);

COMMENT ON TABLE external_sign_ins IS
    'Single-use browser-bound OAuth sign-in transactions (max 10 minutes). Consuming or cancelling clears nonce and pkce_verifier immediately; at most one Product session may be bound.';

CREATE TABLE external_link_proofs (
    challenge_id uuid PRIMARY KEY,
    sign_in_id uuid NOT NULL UNIQUE REFERENCES external_sign_ins (id) ON DELETE CASCADE,
    purpose text NOT NULL CHECK (purpose IN ('google_sign_up', 'google_link')),
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject text NOT NULL CHECK (octet_length(provider_subject) BETWEEN 1 AND 255),
    target_account_id uuid REFERENCES account_emails (account_id) ON DELETE CASCADE,
    email_generation bigint CHECK (email_generation > 0),
    FOREIGN KEY (challenge_id, purpose)
        REFERENCES email_challenges (id, purpose) ON DELETE CASCADE,
    CHECK ((purpose = 'google_link') = (target_account_id IS NOT NULL)),
    CHECK ((purpose = 'google_link') = (email_generation IS NOT NULL))
);
CREATE INDEX external_link_proofs_target_idx ON external_link_proofs (target_account_id);

COMMENT ON TABLE external_link_proofs IS
    'Binds a pending google_sign_up or google_link email challenge to its external_sign_ins transaction, provider_subject and (for google_link) target account and email generation.';

CREATE TABLE external_identity_unlinks (
    id uuid PRIMARY KEY,
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject_hash bytea NOT NULL CHECK (octet_length(provider_subject_hash) = 32),
    account_id uuid NOT NULL REFERENCES accounts (id),
    unlinked_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX external_identity_unlinks_subject_idx
    ON external_identity_unlinks (provider, provider_subject_hash, unlinked_at DESC);

COMMENT ON TABLE external_identity_unlinks IS
    'Audit and revocation fence for operator unlinks and retired external links. Stores only SHA-256(domain, provider, sub) so in-flight callbacks started before unlink are fenced off without retaining raw provider_subject.';
