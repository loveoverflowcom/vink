-- Restore fence for terminal deletions (#691 AC-06).
--
-- A copy of the App database may predate an author deletion or an account deletion. Serving it
-- would bring the deleted work back. The fence row is bound to the cluster history it was opened
-- on: PostgreSQL system identifier and WAL timeline. Point-in-time recovery promotes a new
-- timeline; a new cluster has a new system identifier. `infra/production/backup.sh` and the
-- maintenance controller leave this table's data out of App dumps, so any logical restore starts
-- without a row. A `CREATE DATABASE … TEMPLATE` copy keeps the row: the maintenance controller
-- swaps one back only while writers stayed drained. Missing row, a row in
-- state `reapplied` or a binding that differs from the live one all mean CLOSED: `vink-app serve`
-- and `vink-worker` refuse to start and readiness reports `checks.recovery = "closed"`.
--
-- A logical restore also gives the row a new tuple xmin, unlike a physical clone.
-- The reader compares xmin with issued_xid and rejects old or ambiguous XID epochs.
--
-- Reopening needs evidence (`vink-app recovery`): deletion receipts reapplied from an open source
-- that is at least as new (`reapplied`), or a physical recovery of this same cluster whose WAL
-- replay the operator attests with its end LSN (`physical`). A populated database left closed
-- here, without any fence history, opens once with `live`: the release controller or operator
-- attests that it is the database in service. Every change is audited.
CREATE VIEW app_recovery_binding AS
SELECT s.system_identifier,
       ('x' || substr(pg_walfile_name(pg_current_wal_lsn()), 1, 8))::bit(32)::int::bigint AS timeline_id
FROM pg_control_system() s;

CREATE TABLE app_recovery_fence (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    state text NOT NULL CHECK (state IN ('open', 'reapplied')),
    system_identifier bigint NOT NULL,
    timeline_id bigint NOT NULL,
    issued_xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
    evidence text NOT NULL CHECK (evidence IN ('migration', 'reapplied', 'physical', 'live')),
    detail jsonb NOT NULL DEFAULT '{}'::jsonb,
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT app_recovery_fence_pending CHECK (state = 'open' OR evidence = 'reapplied')
);

CREATE TABLE app_recovery_fence_changes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    action text NOT NULL CHECK (action IN ('opened', 'closed', 'reapplied')),
    evidence text CHECK (evidence IN ('migration', 'reapplied', 'physical', 'live')),
    note text NOT NULL CHECK (length(note) BETWEEN 1 AND 500),
    detail jsonb NOT NULL DEFAULT '{}'::jsonb,
    system_identifier bigint NOT NULL,
    timeline_id bigint NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

-- Only a database without any App work or account history can open automatically.
-- A populated database at this migration could be an older logical restore.
INSERT INTO app_recovery_fence (state, system_identifier, timeline_id, evidence)
SELECT 'open', system_identifier, timeline_id, 'migration' FROM app_recovery_binding
WHERE NOT EXISTS (SELECT 1 FROM works)
  AND NOT EXISTS (SELECT 1 FROM principal_bindings)
  AND NOT EXISTS (SELECT 1 FROM account_deletions);

INSERT INTO app_recovery_fence_changes
    (action, evidence, note, system_identifier, timeline_id)
SELECT 'opened', 'migration', 'empty database migration 20261216000000', system_identifier, timeline_id
FROM app_recovery_fence;

COMMENT ON TABLE app_recovery_fence IS
    'Restore fence (#691 AC-06). Open only while bound to this cluster timeline; App dumps omit its data. Change it with vink-app recovery.';
