-- Staff analytics, read model part 1 (#1028, Epic #971; VDR-ADMIN-ANALYTICS@r1 PENDING;
-- ANL-M-01, ANL-10, ANL-11; CHOICE-01 A per #1026).
--
-- Site-wide views per Vietnam day of the works that are public now, recomputed by `vink-worker`
-- from the owner's `work_view_days`: every pass reads a day range at one snapshot, filters the
-- owner's `readable_work_publications` and replaces each day's row with absolute values. A retry,
-- a second worker or a replay therefore converges, and a work that was hidden, withdrawn or
-- deleted leaves the days it had at the next pass. This is a derived copy, not a second counter:
-- nothing here is per work, per author or per reader, Product never reads it, and the counting
-- rules (VIEW-01..12) stay with Lượt xem.
--
-- Backout: `migrations-rollback/20261228000000_analytics_views.down.sql` (derived data only).

-- One row per analytics source. `coverage_from` is the instant from which the source has
-- complete data (`work_view_counting.started_at` for views; NULL before counting started).
-- `watermark` is the snapshot instant the last complete pass reflects (NULL before the first).
-- A failed pass keeps the previous watermark and records a bounded failure kind, never a message.
-- `disabled_at` is set while the worker runs with the job switched off. The lease keeps two
-- workers from running the same source at once; it expires on its own if a worker dies.
CREATE TABLE analytics_source_state (
    source text PRIMARY KEY CHECK (source IN ('views')),
    coverage_from timestamptz,
    watermark timestamptz,
    attempted_at timestamptz,
    failure text CHECK (failure IN ('timeout', 'lock', 'storage')),
    failed_at timestamptz,
    disabled_at timestamptz,
    lease_holder uuid,
    lease_until timestamptz,
    CONSTRAINT analytics_source_state_failed_at_check CHECK ((failure IS NULL) = (failed_at IS NULL)),
    CONSTRAINT analytics_source_state_lease_until_check CHECK ((lease_holder IS NULL) = (lease_until IS NULL))
);

INSERT INTO analytics_source_state (source) VALUES ('views');

-- Site-wide views of one Vietnam day over the works public at `computed_at`, with how many works
-- and distinct authors contributed (inputs of the ANL-03 disclosure rule; never shown as such).
-- A computed day with no view is a row of zeros; a day without a row was not computed. Rows are
-- kept for 90 days (ANL-11); an older snapshot never replaces a newer one.
CREATE TABLE analytics_view_days (
    day date PRIMARY KEY,
    views bigint NOT NULL CHECK (views >= 0),
    works bigint NOT NULL CHECK (works >= 0),
    authors bigint NOT NULL CHECK (authors >= 0 AND authors <= works),
    computed_at timestamptz NOT NULL,
    CONSTRAINT analytics_view_days_empty_check
        CHECK ((views = 0) = (works = 0) AND (works = 0) = (authors = 0))
);
