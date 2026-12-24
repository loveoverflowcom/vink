SELECT s.work_id, s.generation, s.saved_at, s.cursor_key, target.kind,
       target.revision_id, r.title, r.document, a.display_name, a.handle, a.avatar_id, t.label AS form,
       pub.published_at,
       coalesce(a.retired OR EXISTS (
           SELECT 1 FROM account_deletions d WHERE d.principal_id = target.owner_id), false) AS author_retired,
       f.first_published_at
FROM saved_works s
JOIN saved_work_targets target ON target.work_id = s.work_id
LEFT JOIN revisions r ON r.work_id = target.work_id AND r.id = target.revision_id
LEFT JOIN publications pub ON pub.work_id = target.work_id AND pub.revision_id = target.revision_id
LEFT JOIN public_author_attribution a ON target.kind IN ('readable', 'author_deleted') AND a.id = target.owner_id
LEFT JOIN work_first_publications f ON target.kind = 'author_deleted' AND f.work_id = s.work_id
LEFT JOIN work_metadata_snapshot_tags slot ON slot.snapshot_id = target.metadata_snapshot_id AND slot.slot = 0
LEFT JOIN tags t ON t.id = slot.tag_id AND t.status = 'active'
WHERE s.principal_id = $1 AND s.saved_at IS NOT NULL
  -- A legacy Social retirement also marks hidden or missing publications as author_deleted.
  -- Require a tombstone or a still-public pointer from before the account deletion cutover.
  AND (target.kind <> 'author_deleted'
       OR EXISTS (SELECT 1 FROM work_publications wp
                  WHERE wp.work_id = s.work_id AND wp.deletion_provenance = 'tombstone')
       OR EXISTS (SELECT 1 FROM readable_work_publications live WHERE live.work_id = s.work_id))
  AND ($2::timestamptz IS NULL OR
       (s.saved_at <= $2 AND (s.saved_at < $2 OR s.work_id > $3)))
ORDER BY s.saved_at DESC, s.work_id
LIMIT $4
