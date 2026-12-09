-- Rehearse on an isolated copy with push disabled and the external epoch retired.
DO $guard$
BEGIN
    IF EXISTS (SELECT FROM web_push_intents WHERE expires_at > now())
       OR EXISTS (SELECT FROM web_push_bindings WHERE expires_at > now()) THEN
        RAISE EXCEPTION 'live Web Push obligations remain';
    END IF;
END
$guard$;

DROP TABLE web_push_jobs;
DROP TABLE web_push_commands;
DROP TABLE web_push_revoked_sessions;
DROP TABLE web_push_bindings;
DROP TABLE web_push_endpoint_tags;
DROP TABLE web_push_installations;
DROP TABLE web_push_decisions;
DROP TABLE web_push_intents;
DROP TABLE web_push_epoch;
DROP TABLE web_push_key_windows;
DELETE FROM _sqlx_migrations WHERE version = 20261209000000;
