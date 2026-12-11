-- Staff analytics, read model part 2 (#1031, Epic #971; VDR-ADMIN-ANALYTICS@r1 PENDING;
-- ANL-M-02..06, ANL-03, ANL-05, ANL-10, ANL-11).
--
-- Views by main group (form) and by root theme, the atoms that let the Staff read refuse a theme
-- whose difference with another published number would isolate a small set of works, and the
-- content windows (new works, new authors, older works still read). Like part 1, every row is
-- derived by `vink-worker` and replaced by absolute values read at one snapshot through the
-- owner's `readable_work_publications`, so a retry or a replay converges and a work that was
-- hidden, withdrawn, deleted, reclassified or republished leaves its old groups at the next pass.
-- Nothing here names a work, an author or a reader; groups name catalog tags only.
--
-- Backout: `migrations-rollback/20261229000000_analytics_groups.down.sql` (derived data only).

-- The public classification of every readable work at the reading statement's snapshot, as
-- discovery projects it (`domain::taxonomy::classify_sources`, AI set empty until #739):
--
-- * `form_id`: the bound metadata snapshot's form (slot 0, at most one by the snapshot's key),
--   resolved through merges to an active form. None, or one that ends retired: NULL, shown as
--   “Chưa phân loại”. The current revision's taxonomy applies to every day (ANL-05).
-- * `themes`: the distinct active root themes of the work, ascending: the author's roots (slots
--   1..3) resolved through merges, and the active roots above the revision's effective Admin
--   children (canonical adds minus canonical excludes; an exclusion wins a merge collision).
--   A child counts once under its root (ANL-M-03). '{}' when none.
--
-- Merge chains are followed over the whole (small, curated) catalog once per statement; the
-- depth bound only turns corruption into "not classified" instead of a runaway query.
CREATE VIEW analytics_work_classes AS
WITH RECURSIVE chain (id, cur, depth) AS (
    SELECT id, id, 0 FROM tags
    UNION ALL
    SELECT c.id, t.merged_into, c.depth + 1
      FROM chain c JOIN tags t ON t.id = c.cur
     WHERE t.merged_into IS NOT NULL AND c.depth < 64
),
canon AS (
    SELECT c.id, e.id AS canonical, e.facet, e.parent_id, e.status = 'active' AS active
      FROM chain c JOIN tags e ON e.id = c.cur
     WHERE e.merged_into IS NULL
),
pub AS (
    SELECT p.work_id, p.revision_id, p.metadata_snapshot_id, w.owner_id
      FROM readable_work_publications p JOIN works w ON w.id = p.work_id
),
forms AS (
    SELECT p.work_id, k.canonical AS form_id
      FROM pub p
      JOIN work_metadata_snapshot_tags s ON s.snapshot_id = p.metadata_snapshot_id AND s.slot = 0
      JOIN canon k ON k.id = s.tag_id
     WHERE k.active AND k.facet = 'form'
),
children AS (
    SELECT o.revision_id, k.canonical
      FROM revision_tag_overrides o JOIN canon k ON k.id = o.tag_id
     WHERE o.action = 'add' AND k.active AND k.facet = 'theme' AND k.parent_id IS NOT NULL
    EXCEPT
    SELECT o.revision_id, k.canonical
      FROM revision_tag_overrides o JOIN canon k ON k.id = o.tag_id
     WHERE o.action = 'exclude'
),
roots AS (
    SELECT p.work_id, k.canonical AS root
      FROM pub p
      JOIN work_metadata_snapshot_tags s ON s.snapshot_id = p.metadata_snapshot_id AND s.slot > 0
      JOIN canon k ON k.id = s.tag_id
     WHERE k.active AND k.facet = 'theme' AND k.parent_id IS NULL
    UNION
    SELECT p.work_id, r.canonical
      FROM pub p
      JOIN children ch ON ch.revision_id = p.revision_id
      JOIN tags c ON c.id = ch.canonical
      JOIN canon r ON r.id = c.parent_id
     WHERE r.active AND r.parent_id IS NULL
),
themes AS (
    SELECT work_id, array_agg(root ORDER BY root) AS themes FROM roots GROUP BY work_id
)
SELECT p.work_id, p.owner_id, f.form_id, coalesce(t.themes, '{}'::uuid[]) AS themes
  FROM pub p
  LEFT JOIN forms f ON f.work_id = p.work_id
  LEFT JOIN themes t ON t.work_id = p.work_id;

COMMENT ON VIEW analytics_work_classes IS
    'Public main group (form) and root themes of every readable work at the statement snapshot (#1031). Read only by the analytics job.';

-- Views of one Vietnam day by group, with the works and distinct authors behind each cell (inputs
-- of the ANL-03 rule; never shown as such). `facet` 'form' with `tag_id` NULL is “Chưa phân
-- loại”; the form rows of a day add up to that day's `analytics_view_days` row, the theme rows
-- overlap. A day of the retained range with no row has no view in that group.
CREATE TABLE analytics_view_group_days (
    day date NOT NULL,
    facet text NOT NULL CHECK (facet IN ('form', 'theme')),
    tag_id uuid,
    views bigint NOT NULL CHECK (views > 0),
    works bigint NOT NULL CHECK (works > 0 AND works <= views),
    authors bigint NOT NULL CHECK (authors > 0 AND authors <= works),
    computed_at timestamptz NOT NULL,
    CONSTRAINT analytics_view_group_days_theme_named CHECK (facet = 'form' OR tag_id IS NOT NULL),
    CONSTRAINT analytics_view_group_days_key UNIQUE NULLS NOT DISTINCT (day, facet, tag_id)
);

-- The atoms of one day: the views of the works that share one form (NULL: “Chưa phân loại”) and
-- exactly one set of root themes ('{}': none). They partition the day's views, so the Staff read
-- can check that every number it may derive from the published groups covers enough works and
-- authors (ANL-M-03: themes overlap). Never shown.
CREATE TABLE analytics_view_atom_days (
    day date NOT NULL,
    form_id uuid,
    themes uuid[] NOT NULL,
    views bigint NOT NULL CHECK (views > 0),
    works bigint NOT NULL CHECK (works > 0 AND works <= views),
    authors bigint NOT NULL CHECK (authors > 0 AND authors <= works),
    computed_at timestamptz NOT NULL,
    CONSTRAINT analytics_view_atom_days_key UNIQUE NULLS NOT DISTINCT (day, form_id, themes)
);

-- Content trends of one window of whole Vietnam days ending at `last_day` (the periods a request
-- may ask for until the next pass, and the periods they are compared with), at one snapshot:
--
-- * ANL-M-04/05: readable works whose first publication is `exact` and falls in the window, and
--   their distinct owners;
-- * coverage of ANL-M-04: readable works left out because their first publication time is not
--   exact and may fall in the window (`unknown`, or `legacy` with the pointer's time on or after
--   the window's first day: the real first publication is never later than that time);
-- * ANL-M-06: readable works with views in the window whose first publication is proven to be at
--   least 90 days before the window's first day (`exact`, or `legacy` by the pointer's time), with
--   their views and distinct owners, and the same for every work with views in the window (the
--   total the older set is a part of; inputs of the ANL-03 rule).
CREATE TABLE analytics_content_windows (
    last_day date NOT NULL,
    days smallint NOT NULL CHECK (days IN (1, 7, 30)),
    new_works bigint NOT NULL CHECK (new_works >= 0),
    new_authors bigint NOT NULL CHECK (new_authors >= 0 AND new_authors <= new_works),
    inexact_works bigint NOT NULL CHECK (inexact_works >= 0),
    viewed_works bigint NOT NULL CHECK (viewed_works >= 0),
    viewed_views bigint NOT NULL CHECK (viewed_views >= viewed_works),
    viewed_authors bigint NOT NULL CHECK (viewed_authors >= 0 AND viewed_authors <= viewed_works),
    old_works bigint NOT NULL CHECK (old_works >= 0 AND old_works <= viewed_works),
    old_views bigint NOT NULL CHECK (old_views >= old_works AND old_views <= viewed_views),
    old_authors bigint NOT NULL CHECK (old_authors >= 0 AND old_authors <= old_works
                                       AND old_authors <= viewed_authors),
    other_authors bigint NOT NULL CHECK (other_authors >= 0 AND other_authors <= viewed_authors),
    computed_at timestamptz NOT NULL,
    PRIMARY KEY (last_day, days),
    CONSTRAINT analytics_content_windows_new_check CHECK ((new_works = 0) = (new_authors = 0)),
    CONSTRAINT analytics_content_windows_old_check CHECK ((old_works = 0) = (old_authors = 0)),
    CONSTRAINT analytics_content_windows_other_check
        CHECK ((viewed_works = old_works) = (other_authors = 0))
);
