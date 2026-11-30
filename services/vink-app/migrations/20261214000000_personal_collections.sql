-- Collections own their metadata and reference, but never write, a Work or its public pointer.
CREATE TABLE personal_collections (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES principals (id),
    name text NOT NULL CHECK (octet_length(name) BETWEEN 1 AND 8192),
    description text CHECK (octet_length(description) <= 8192),
    metadata_version bigint NOT NULL CHECK (metadata_version > 0),
    order_version bigint NOT NULL CHECK (order_version > 0),
    audience text NOT NULL CHECK (audience IN ('private', 'public')),
    review_generation bigint NOT NULL CHECK (review_generation >= 0),
    evaluation_id uuid UNIQUE,
    metadata_digest bytea,
    policy_version bigint,
    review_status text NOT NULL CHECK (review_status IN ('idle', 'pending', 'approved', 'rejected', 'retryable')),
    cursor_key uuid NOT NULL DEFAULT gen_random_uuid(),
    CHECK (
        (review_status = 'idle' AND evaluation_id IS NULL AND metadata_digest IS NULL AND policy_version IS NULL)
        OR (review_status <> 'idle' AND audience = 'public' AND review_generation > 0
            AND evaluation_id IS NOT NULL AND metadata_digest IS NOT NULL
            AND octet_length(metadata_digest) = 32 AND policy_version IS NOT NULL AND policy_version > 0)
    )
);

CREATE INDEX personal_collections_owner ON personal_collections (owner_id, id);
CREATE INDEX personal_collections_public_owner ON personal_collections (owner_id, id)
    WHERE audience = 'public' AND review_status = 'approved';
CREATE INDEX personal_collections_pending ON personal_collections (evaluation_id)
    WHERE audience = 'public' AND review_status = 'pending';

CREATE TABLE personal_collection_members (
    collection_id uuid NOT NULL REFERENCES personal_collections (id) ON DELETE CASCADE,
    -- WorkId is durable organizational information even when the Work owner removes its body.
    -- Admission checks actual live ownership under the Work lock; reads join current authority.
    work_id uuid NOT NULL,
    position integer NOT NULL CHECK (position BETWEEN 0 AND 255),
    PRIMARY KEY (collection_id, work_id),
    UNIQUE (collection_id, position) DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX personal_collection_members_work ON personal_collection_members (work_id, collection_id);

CREATE TABLE personal_collection_receipts (
    actor_id uuid NOT NULL REFERENCES principals (id),
    command_key uuid NOT NULL,
    digest bytea NOT NULL CHECK (octet_length(digest) = 32),
    collection_id uuid NOT NULL,
    applied boolean NOT NULL,
    PRIMARY KEY (actor_id, command_key)
);

-- Moderation's independent, typed metadata policy and audit. No Work evaluation job or
-- production mock capability may issue decisions for this target.
CREATE TABLE collection_metadata_policy (
    singleton boolean PRIMARY KEY CHECK (singleton),
    version bigint NOT NULL CHECK (version > 0)
);
INSERT INTO collection_metadata_policy VALUES (true, 1);

CREATE TABLE collection_metadata_decisions (
    evaluation_id uuid PRIMARY KEY,
    collection_id uuid NOT NULL REFERENCES personal_collections (id) ON DELETE CASCADE,
    moderator_id uuid NOT NULL REFERENCES principals (id),
    metadata_version bigint NOT NULL,
    review_generation bigint NOT NULL,
    metadata_digest bytea NOT NULL CHECK (octet_length(metadata_digest) = 32),
    policy_version bigint NOT NULL,
    verdict text NOT NULL CHECK (verdict IN ('approved', 'rejected')),
    decided_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX collection_metadata_decisions_collection ON collection_metadata_decisions (collection_id);
CREATE INDEX collection_metadata_decisions_moderator ON collection_metadata_decisions (moderator_id);

-- The permanent retirement fence also removes collection-private data and replay receipts.
CREATE FUNCTION purge_retired_collections() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM personal_collections WHERE owner_id = NEW.principal_id;
    DELETE FROM personal_collection_receipts WHERE actor_id = NEW.principal_id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER personal_collections_retirement AFTER INSERT ON social_retirements
    FOR EACH ROW EXECUTE FUNCTION purge_retired_collections();
CREATE TRIGGER personal_collections_profile_retirement AFTER UPDATE OF current_handle ON author_profiles
    FOR EACH ROW WHEN (OLD.current_handle IS NOT NULL AND NEW.current_handle IS NULL)
    EXECUTE FUNCTION purge_retired_collections();

-- Projection eligibility is evaluated in the same snapshot as membership and the canonical
-- Publication pointer. Never fall back to a candidate or to an author/deletion tombstone.
CREATE VIEW readable_collection_works AS
SELECT p.work_id, w.owner_id, p.revision_id, r.title
FROM publications p
JOIN works w ON w.id = p.work_id
JOIN revisions r ON r.work_id = p.work_id AND r.id = p.revision_id
JOIN public_author_attribution a ON a.id = w.owner_id AND NOT a.retired
LEFT JOIN work_publications wp ON wp.work_id = p.work_id
WHERE r.title IS NOT NULL AND r.document IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM account_deletions d WHERE d.principal_id = w.owner_id)
  AND (wp.work_id IS NULL OR (
    wp.lifecycle = 'active' AND wp.audience = 'public'
    AND (wp.pointer_revision_id, wp.pointer_intent_generation) = (p.revision_id, p.generation)
    AND wp.hidden_revision_id IS NULL AND wp.review_withdrawn_revision_id IS NULL
  ));

CREATE VIEW public_personal_collections AS
SELECT c.id, c.owner_id, c.name, c.description, c.cursor_key, c.metadata_digest
FROM personal_collections c
JOIN collection_metadata_policy p ON p.singleton AND p.version = c.policy_version
JOIN collection_metadata_decisions d ON d.evaluation_id = c.evaluation_id
    AND d.collection_id = c.id AND d.metadata_version = c.metadata_version
    AND d.review_generation = c.review_generation AND d.metadata_digest = c.metadata_digest
    AND d.policy_version = c.policy_version AND d.verdict = 'approved'
JOIN public_author_attribution a ON a.id = c.owner_id AND NOT a.retired
WHERE c.audience = 'public' AND c.review_status = 'approved'
  AND NOT EXISTS (SELECT 1 FROM account_deletions ad WHERE ad.principal_id = c.owner_id)
  AND NOT EXISTS (SELECT 1 FROM principal_suspensions s WHERE s.principal_id = c.owner_id AND s.lifted_at IS NULL);
