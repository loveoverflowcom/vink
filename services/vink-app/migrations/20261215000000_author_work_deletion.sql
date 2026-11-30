ALTER TABLE work_publication_command_receipts
    DROP CONSTRAINT work_publication_command_receipts_operation_check,
    ADD CHECK (operation IN ('capture_snapshot', 'request_public', 'set_private', 'delete'));

-- A stale projection restored beside a terminal work or retired account stays unreadable.
-- WorkId remains stable and the original pointer table still owns write serialization.
CREATE VIEW readable_work_publications AS
SELECT p.*
FROM publications p
JOIN works w ON w.id = p.work_id
WHERE NOT EXISTS (
    SELECT 1 FROM work_publications wp WHERE wp.work_id = p.work_id AND wp.lifecycle <> 'active'
)
AND NOT EXISTS (
    SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id
);

CREATE OR REPLACE VIEW publications_with_exact_first_time AS
SELECT p.work_id, p.revision_id, p.metadata_snapshot_id, f.first_published_at, f.provenance
FROM readable_work_publications p
JOIN work_first_publications f USING (work_id)
WHERE f.provenance = 'exact';

-- A saved relation survives lost access; only a Reader tombstone can supply
-- the neutral author-deleted row. Hidden-provenance deletions remain omitted.
CREATE OR REPLACE VIEW saved_work_targets AS
SELECT w.id AS work_id, w.owner_id, visibility.kind,
       CASE WHEN visibility.kind = 'readable' THEN p.revision_id END AS revision_id,
       CASE WHEN visibility.kind = 'readable' THEN p.metadata_snapshot_id END AS metadata_snapshot_id
FROM works w
JOIN public_author_attribution a ON a.id = w.owner_id
LEFT JOIN readable_work_publications p ON p.work_id = w.id
LEFT JOIN work_publications wp ON wp.work_id = w.id
CROSS JOIN LATERAL (SELECT CASE
    WHEN wp.lifecycle = 'removed' OR wp.review_withdrawn_revision_id IS NOT NULL THEN NULL
    WHEN wp.lifecycle = 'author_deleted' THEN
         CASE WHEN wp.deletion_provenance = 'tombstone' THEN 'author_deleted' END
    WHEN a.retired THEN 'author_deleted'
    WHEN wp.hidden_revision_id IS NOT NULL THEN 'hidden'
    WHEN p.revision_id IS NOT NULL THEN 'readable'
END AS kind) visibility
WHERE visibility.kind IS NOT NULL;

-- A reviewable revision is the live candidate, or the canonical currently readable pointer.
-- Find both by ID without enumerating historic revisions.
CREATE VIEW work_review_targets AS
SELECT wp.work_id, w.owner_id, r.id AS revision_id, r.content_hash, m.decision_version, wp.policy_version,
       (m.moderation = 'approved' AND p.work_id IS NOT NULL) AS readable,
       (m.moderation IN ('pending', 'needs_admin')
        AND coalesce(wp.intent_revision_id = r.id AND wp.intent_generation = wp.generation, false)) AS submitted
FROM work_publications wp
JOIN works w ON w.id = wp.work_id
JOIN revisions r ON r.work_id = wp.work_id
    AND r.id IN (wp.intent_revision_id, wp.pointer_revision_id)
JOIN work_revision_moderation m ON m.work_id = wp.work_id AND m.revision_id = r.id
LEFT JOIN publications p ON p.work_id = wp.work_id AND p.revision_id = r.id
    AND (p.revision_id, p.generation) = (wp.pointer_revision_id, wp.pointer_intent_generation)
WHERE wp.lifecycle = 'active' AND wp.audience = 'public'
  AND r.title IS NOT NULL AND r.document IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id);

-- The work and its discussion have independent eligibility. Terminal facts
-- are monotone in the projection; old producer events lack these two fields.
ALTER TABLE reputation_events ADD COLUMN work_retired boolean, ADD COLUMN work_thread_readable boolean;
ALTER TABLE reputation_work_facts
    ADD COLUMN work_retired boolean NOT NULL DEFAULT false,
    ADD COLUMN work_thread_readable boolean;

CREATE VIEW reputation_live_work_facts AS
SELECT w.id AS work_id, a.work_public, wp.hidden_revision_id, a.work_retired,
       a.work_public OR coalesce(
           (wp.lifecycle = 'active' AND
               (wp.hidden_revision_id IS NOT NULL OR wp.review_withdrawn_revision_id IS NOT NULL))
           OR (wp.lifecycle = 'author_deleted' AND wp.deletion_provenance = 'tombstone'), false
       ) AS work_thread_readable
FROM works w
LEFT JOIN work_publications wp ON wp.work_id = w.id
CROSS JOIN LATERAL (
    SELECT coalesce(wp.lifecycle <> 'active', false) AS work_retired,
           coalesce(wp.lifecycle = 'active', true)
               AND EXISTS (SELECT 1 FROM publications p WHERE p.work_id = w.id) AS work_public
) a;

CREATE OR REPLACE FUNCTION reputation_mark_work() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    subject uuid;
    stamp bigint;
BEGIN
    subject := CASE WHEN TG_OP = 'DELETE' THEN OLD.work_id ELSE NEW.work_id END;
    stamp := reputation_producing_epoch();
    IF stamp IS NULL THEN
        RETURN NULL;
    END IF;
    INSERT INTO reputation_events (kind, activation_epoch, accepted_at, work_id, work_public,
                                   hidden_revision_id, work_retired, work_thread_readable)
    SELECT 'work', stamp, now(), f.work_id, f.work_public, f.hidden_revision_id,
           f.work_retired, f.work_thread_readable
      FROM reputation_live_work_facts f WHERE f.work_id = subject;
    RETURN NULL;
END;
$$;

DROP TRIGGER work_publications_reputation_marker ON work_publications;
CREATE TRIGGER work_publications_reputation_marker
    AFTER UPDATE ON work_publications
    FOR EACH ROW
    WHEN (OLD.audience IS DISTINCT FROM NEW.audience
          OR OLD.lifecycle IS DISTINCT FROM NEW.lifecycle
          OR OLD.hidden_revision_id IS DISTINCT FROM NEW.hidden_revision_id
          OR OLD.review_withdrawn_revision_id IS DISTINCT FROM NEW.review_withdrawn_revision_id
          OR OLD.pointer_revision_id IS DISTINCT FROM NEW.pointer_revision_id)
    EXECUTE FUNCTION reputation_mark_work();

CREATE TRIGGER author_work_retirement_reputation_marker
    AFTER INSERT ON work_publications
    FOR EACH ROW WHEN (NEW.lifecycle = 'author_deleted')
    EXECUTE FUNCTION reputation_mark_work();

-- The terminal classification is immutable across retries, stale writes and data repair.
-- A full backup can still decode/import the historical Removed rows.
CREATE FUNCTION reject_work_retirement_reversal() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'terminal work lifecycle is immutable' USING ERRCODE = 'check_violation';
END;
$$;
CREATE TRIGGER work_retirement_is_terminal
    BEFORE UPDATE ON work_publications
    FOR EACH ROW WHEN (
        OLD.lifecycle <> 'active'
        AND (OLD.lifecycle, OLD.deletion_provenance, OLD.tombstone_revision_id, OLD.tombstone_intent_generation)
          IS DISTINCT FROM
            (NEW.lifecycle, NEW.deletion_provenance, NEW.tombstone_revision_id, NEW.tombstone_intent_generation)
    ) EXECUTE FUNCTION reject_work_retirement_reversal();
