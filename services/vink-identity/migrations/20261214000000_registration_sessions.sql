-- Independent 30-minute registration session issued after proving mailbox control (Stage 2)
-- or verifying a new mailbox during email-code sign-in. Carries no login authority and never
-- verifies as a Product or Staff session. Consumed atomically with account + credential creation.

CREATE TABLE registration_sessions (
    id uuid PRIMARY KEY,
    address text NOT NULL
        CHECK (address = lower(address) AND octet_length(address) BETWEEN 3 AND 254),
    token_hash bytea NOT NULL CONSTRAINT registration_sessions_token_hash_key UNIQUE
        CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    revoked_at timestamptz,
    CONSTRAINT registration_sessions_expiry CHECK (expires_at > created_at),
    CONSTRAINT registration_sessions_terminal CHECK (NOT (consumed_at IS NOT NULL AND revoked_at IS NOT NULL))
);

CREATE INDEX registration_sessions_address_created_idx
    ON registration_sessions (address, created_at);
CREATE INDEX registration_sessions_expires_idx
    ON registration_sessions (expires_at);

COMMENT ON TABLE registration_sessions IS
    'Short-lived (30m absolute, non-sliding) mailbox-verification proof for Stage 3 account setup. Stores only SHA-256(domain, 256-bit secret); consumed atomically when creating the account or revoked on email change.';
