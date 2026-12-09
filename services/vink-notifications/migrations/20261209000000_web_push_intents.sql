-- #938: delivery obligations are recorded in the same transaction as inbox mutations.
-- The active epoch must match an externally provisioned, forward-only runtime epoch.
CREATE TABLE web_push_epoch (
    environment text PRIMARY KEY CHECK (environment ~ '^[a-z][a-z0-9-]{0,31}$'),
    epoch uuid NOT NULL,
    activated_at timestamptz NOT NULL,
    recovery_epoch bigint NOT NULL DEFAULT 0 CHECK (recovery_epoch >= 0),
    admission_key text
);

-- Provisioned windows are immutable by key ID and by public key material.
CREATE TABLE web_push_key_windows (
    environment text NOT NULL,
    key_id text NOT NULL,
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    opens_at timestamptz NOT NULL,
    closes_at timestamptz NOT NULL,
    CHECK (closes_at > opens_at AND closes_at <= opens_at + interval '28 days'),
    PRIMARY KEY (environment, key_id),
    UNIQUE (environment, public_key)
);

CREATE TABLE web_push_intents (
    id uuid PRIMARY KEY,
    environment text NOT NULL,
    epoch uuid NOT NULL,
    recipient uuid NOT NULL,
    group_id uuid NOT NULL REFERENCES notification_groups (group_id) ON DELETE CASCADE,
    signal_version bigint NOT NULL CHECK (signal_version > 0),
    event_type text NOT NULL CHECK (event_type IN (
        'comment.root.approved', 'comment.reply.approved',
        'work.moderation.decided', 'comment.moderation.adverse')),
    target jsonb NOT NULL,
    semantic text NOT NULL,
    source_order bigint NOT NULL CHECK (source_order > 0),
    publication_epoch bigint,
    occurred_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL CHECK (expires_at > occurred_at),
    fanned_at timestamptz,
    UNIQUE (environment, epoch, recipient, group_id, signal_version)
);
CREATE INDEX web_push_intents_expiry ON web_push_intents (expires_at);
CREATE INDEX web_push_intents_pending ON web_push_intents (environment, epoch, occurred_at, id)
    WHERE fanned_at IS NULL;

-- Preserve the decision identity through group expiry and recovery. The key is independent
-- of the inbox group, transport, inbox epoch and the relay's delivery/event identity.
CREATE TABLE web_push_decisions (
    environment text NOT NULL,
    recipient uuid NOT NULL,
    work_id uuid NOT NULL,
    revision_id uuid NOT NULL,
    decision_version bigint NOT NULL CHECK (decision_version > 0),
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (environment, recipient, work_id, revision_id, decision_version)
);
CREATE INDEX web_push_decisions_expiry ON web_push_decisions (expires_at);

-- Installations keep an opaque fence after the active binding is removed.
CREATE TABLE web_push_installations (
    environment text NOT NULL,
    installation uuid NOT NULL,
    revision uuid NOT NULL,
    PRIMARY KEY (environment, installation)
);

-- A tag has either a live binding or a 30-day tombstone. It carries no owner or endpoint.
CREATE TABLE web_push_endpoint_tags (
    environment text NOT NULL,
    tag bytea NOT NULL CHECK (octet_length(tag) = 32),
    expires_at timestamptz,
    PRIMARY KEY (environment, tag)
);
CREATE INDEX web_push_endpoint_tags_expiry ON web_push_endpoint_tags (expires_at)
    WHERE expires_at IS NOT NULL;

CREATE TABLE web_push_bindings (
    generation uuid PRIMARY KEY,
    environment text NOT NULL,
    epoch uuid NOT NULL,
    installation uuid NOT NULL,
    recipient uuid NOT NULL,
    session_id uuid NOT NULL,
    session_fence text NOT NULL CHECK (length(session_fence) BETWEEN 1 AND 192),
    standing_version bigint NOT NULL CHECK (standing_version >= 0),
    endpoint_tag bytea NOT NULL,
    sealed_subscription bytea NOT NULL,
    key_id text NOT NULL CHECK (length(key_id) BETWEEN 1 AND 64),
    activated_at timestamptz NOT NULL,
    activation_seq bigint NOT NULL CHECK (activation_seq >= 0),
    expires_at timestamptz NOT NULL CHECK (expires_at > activated_at),
    UNIQUE (environment, installation),
    UNIQUE (environment, endpoint_tag),
    FOREIGN KEY (environment, installation) REFERENCES web_push_installations,
    FOREIGN KEY (environment, endpoint_tag) REFERENCES web_push_endpoint_tags
);
CREATE INDEX web_push_bindings_recipient ON web_push_bindings (environment, epoch, recipient);
CREATE INDEX web_push_bindings_expiry ON web_push_bindings (expires_at);
CREATE INDEX web_push_bindings_session ON web_push_bindings (environment, session_id);

CREATE TABLE web_push_revoked_sessions (
    environment text NOT NULL,
    session_id uuid NOT NULL,
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (environment, session_id)
);
CREATE INDEX web_push_revoked_sessions_expiry ON web_push_revoked_sessions (expires_at);

CREATE TABLE web_push_commands (
    command_scope bytea NOT NULL CHECK (octet_length(command_scope) = 32),
    command_key text NOT NULL CHECK (length(command_key) BETWEEN 1 AND 128),
    fingerprint bytea NOT NULL CHECK (octet_length(fingerprint) = 32),
    result_revision uuid NOT NULL,
    result_generation uuid NOT NULL,
    result_active boolean NOT NULL,
    result_expiry timestamptz,
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (command_scope, command_key)
);
CREATE INDEX web_push_commands_expiry ON web_push_commands (expires_at);

CREATE TABLE web_push_jobs (
    intent_id uuid NOT NULL REFERENCES web_push_intents ON DELETE CASCADE,
    binding_generation uuid NOT NULL REFERENCES web_push_bindings ON DELETE CASCADE,
    state text NOT NULL CHECK (state IN ('pending', 'leased', 'terminal')),
    available_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    attempts smallint NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 4),
    terminal_outcome text CHECK (terminal_outcome IN ('accepted', 'discarded', 'retry_exhausted')),
    lease_token uuid,
    lease_until timestamptz,
    PRIMARY KEY (intent_id, binding_generation),
    CHECK ((state = 'leased') = (lease_token IS NOT NULL AND lease_until IS NOT NULL)),
    CHECK ((state = 'terminal') = (terminal_outcome IS NOT NULL)),
    CHECK ((lease_token IS NULL) = (lease_until IS NULL))
);
CREATE INDEX web_push_jobs_ready ON web_push_jobs (available_at, intent_id, binding_generation)
    WHERE state = 'pending';
CREATE INDEX web_push_jobs_lease ON web_push_jobs (lease_until)
    WHERE state = 'leased';
CREATE INDEX web_push_jobs_expiry ON web_push_jobs (expires_at);
CREATE INDEX web_push_jobs_binding ON web_push_jobs (binding_generation);
