CREATE TABLE user_reports (
    id uuid PRIMARY KEY,
    reporter_id uuid NOT NULL REFERENCES principals (id),
    kind text NOT NULL,
    work_id uuid REFERENCES works (id),
    revision_id uuid,
    comment_id uuid REFERENCES comments (id),
    observed_version bigint,
    reason text NOT NULL,
    details text CHECK (char_length(details) BETWEEN 1 AND 2000),
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'dismissed', 'actioned', 'escalated')),
    version bigint NOT NULL DEFAULT 1 CHECK (version BETWEEN 1 AND 3),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    escalated_at timestamptz,
    UNIQUE (id, reporter_id),
    FOREIGN KEY (work_id, revision_id) REFERENCES revisions (work_id, id),
    CHECK (
        (kind = 'content_work' AND work_id IS NOT NULL AND revision_id IS NOT NULL
            AND comment_id IS NULL AND observed_version IS NOT NULL AND observed_version >= 0
            AND reason IN ('spam', 'harassment', 'policy_violation', 'other'))
        OR (kind = 'content_comment' AND work_id IS NOT NULL AND revision_id IS NULL
            AND comment_id IS NOT NULL AND observed_version IS NOT NULL AND observed_version >= 1
            AND reason IN ('spam', 'harassment', 'policy_violation', 'other'))
        OR (kind = 'account_privacy_tech' AND work_id IS NULL AND revision_id IS NULL
            AND comment_id IS NULL AND observed_version IS NULL AND escalated_at IS NULL
            AND reason IN ('account', 'privacy', 'technical') AND details IS NOT NULL)
    ),
    CHECK (
        (status = 'open' AND version = 1 AND escalated_at IS NULL)
        OR (status = 'escalated' AND version = 2 AND escalated_at IS NOT NULL)
        OR (status IN ('dismissed', 'actioned') AND
            ((version = 2 AND escalated_at IS NULL) OR (version = 3 AND escalated_at IS NOT NULL)))
    )
);

CREATE UNIQUE INDEX user_reports_unresolved_target
ON user_reports (reporter_id, kind, coalesce(revision_id, comment_id), observed_version)
WHERE status IN ('open', 'escalated') AND kind <> 'account_privacy_tech';

CREATE INDEX user_reports_community_queue ON user_reports (id DESC)
WHERE kind <> 'account_privacy_tech' AND status = 'open';
CREATE INDEX user_reports_feedback_queue ON user_reports (id DESC)
WHERE kind = 'account_privacy_tech';
CREATE INDEX user_reports_escalated_queue ON user_reports (id DESC)
WHERE escalated_at IS NOT NULL;

CREATE TABLE user_report_receipts (
    reporter_id uuid NOT NULL REFERENCES principals (id),
    command_key text NOT NULL CHECK (command_key ~ '^[A-Za-z0-9_-]{8,128}$'),
    payload_digest bytea NOT NULL CHECK (octet_length(payload_digest) = 32),
    report_id uuid NOT NULL,
    PRIMARY KEY (reporter_id, command_key),
    FOREIGN KEY (report_id, reporter_id) REFERENCES user_reports (id, reporter_id)
);

CREATE TABLE user_report_events (
    report_id uuid NOT NULL REFERENCES user_reports (id),
    version bigint NOT NULL CHECK (version BETWEEN 2 AND 3),
    disposition text NOT NULL CHECK (disposition IN ('dismissed', 'actioned', 'escalated')),
    actor_id uuid NOT NULL REFERENCES principals (id),
    moderator_grant_id uuid REFERENCES moderation_grants (id),
    reason text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 240),
    related_decision_version bigint CHECK (related_decision_version > 0),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (report_id, version),
    CHECK (related_decision_version IS NULL OR disposition = 'actioned'),
    CHECK (disposition <> 'escalated' OR moderator_grant_id IS NOT NULL)
);

CREATE INDEX user_report_events_audit_position
ON user_report_events (created_at DESC, report_id DESC, version DESC);

CREATE TRIGGER user_report_events_append_only
    BEFORE UPDATE OR DELETE ON user_report_events
    FOR EACH ROW EXECUTE FUNCTION reject_moderation_decision_change();
