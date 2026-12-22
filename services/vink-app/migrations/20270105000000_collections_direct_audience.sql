-- Remove metadata review gating from Personal Collections (#1201).
-- Lock all tables involved in the legacy eligibility predicate so no concurrent write
-- can slip between classification and view replacement.
LOCK TABLE personal_collections, collection_metadata_policy, collection_metadata_decisions
    IN SHARE ROW EXCLUSIVE MODE;

-- Preserve collections that were actually readable under the legacy SQL + Rust digest rules,
-- including temporarily suspended owners (the view keeps hiding them until suspension lifts).
-- Demote every other public row (idle after edit, pending, rejected, retryable, stale policy,
-- missing/mismatched decision, mismatched Rust SHA-256 digest, blank name, retired/deleted owner)
-- to private and clear its mutable review pointer while retaining collection_metadata_decisions
-- and collection_metadata_policy as historical audit data.
UPDATE personal_collections c
SET audience = 'private',
    review_status = 'idle',
    evaluation_id = NULL,
    metadata_digest = NULL,
    policy_version = NULL
WHERE c.audience = 'public'
  AND NOT (
      c.review_status = 'approved'
      AND c.review_generation > 0
      AND c.metadata_version > 0
      AND c.evaluation_id IS NOT NULL
      AND c.policy_version IS NOT NULL
      AND c.metadata_digest IS NOT NULL
      AND octet_length(c.metadata_digest) = 32
      AND octet_length(c.name) BETWEEN 1 AND 8192
      AND (c.description IS NULL OR octet_length(c.description) <= 8192)
      AND btrim(
          c.name,
          E' \t\n\r\x0B\x0C\u0085\u00A0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200A\u2028\u2029\u202F\u205F\u3000'
      ) <> ''
      AND c.name ~ '\S'
      AND c.metadata_digest = sha256(
          convert_to('vink-collection-metadata-v1', 'UTF8')
          || int8send(octet_length(c.name)::bigint)
          || convert_to(c.name, 'UTF8')
          || CASE
                 WHEN c.description IS NULL THEN '\x00'::bytea
                 ELSE '\x01'::bytea || convert_to(c.description, 'UTF8')
             END
      )
      AND EXISTS (
          SELECT 1
          FROM collection_metadata_policy p
          WHERE p.singleton AND p.version = c.policy_version
      )
      AND EXISTS (
          SELECT 1
          FROM collection_metadata_decisions d
          WHERE d.evaluation_id = c.evaluation_id
            AND d.collection_id = c.id
            AND d.metadata_version = c.metadata_version
            AND d.review_generation = c.review_generation
            AND d.metadata_digest = c.metadata_digest
            AND d.policy_version = c.policy_version
            AND d.verdict = 'approved'
      )
      AND EXISTS (
          SELECT 1
          FROM public_author_attribution a
          WHERE a.id = c.owner_id AND NOT a.retired
      )
      AND NOT EXISTS (
          SELECT 1
          FROM account_deletions ad
          WHERE ad.principal_id = c.owner_id
      )
  );

-- New inserts omit legacy review columns and stay compatible with the existing CHECK constraint.
ALTER TABLE personal_collections
    ALTER COLUMN review_generation SET DEFAULT 0,
    ALTER COLUMN review_status SET DEFAULT 'idle';

-- Replace review-coupled indexes with direct audience indexing.
DROP INDEX personal_collections_pending;
DROP INDEX personal_collections_public_owner;
CREATE INDEX personal_collections_public_owner ON personal_collections (owner_id, id)
    WHERE audience = 'public';

-- Recreate the public projection without metadata policy, decision or digest dependencies.
DROP VIEW public_personal_collections;
CREATE VIEW public_personal_collections AS
SELECT c.id, c.owner_id, c.name, c.description, c.cursor_key
FROM personal_collections c
JOIN public_author_attribution a ON a.id = c.owner_id AND NOT a.retired
WHERE c.audience = 'public'
  AND NOT EXISTS (SELECT 1 FROM account_deletions ad WHERE ad.principal_id = c.owner_id)
  AND NOT EXISTS (SELECT 1 FROM principal_suspensions s WHERE s.principal_id = c.owner_id AND s.lifted_at IS NULL);
