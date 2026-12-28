-- #1294: filter on the actor the metric describes. The public reader and
-- member discussions (even on bot works) still use readable_work_publications.
CREATE VIEW analytics_members AS
    SELECT id FROM principals WHERE kind = 'member';

CREATE VIEW analytics_member_publications AS
    SELECT p.work_id, p.revision_id, w.owner_id
      FROM readable_work_publications p
      JOIN works w ON w.id = p.work_id
      JOIN analytics_members m ON m.id = w.owner_id;

-- Stop older workers before upgrading. Fence their outstanding leases under
-- the same row locks as each chunk. Old aggregates may already meet ANL-03
-- or ANL-07 only because of bots. Fail closed until each source is rebuilt.
DO $$
BEGIN
    IF EXISTS (SELECT FROM principals WHERE kind <> 'member') THEN
        UPDATE analytics_source_state
           SET lease_holder = NULL, lease_until = NULL, watermark = NULL, coverage_from = NULL
         WHERE source IN ('views', 'responses', 'contributors');

        DELETE FROM analytics_view_days;
        DELETE FROM analytics_view_group_days;
        DELETE FROM analytics_view_atom_days;
        DELETE FROM analytics_content_windows;
        DELETE FROM analytics_top_works;
        DELETE FROM analytics_comment_days;
        DELETE FROM analytics_contributor_days;
        DELETE FROM analytics_contributor_windows;
        DELETE FROM analytics_contributor_returns;
    END IF;
END
$$;
