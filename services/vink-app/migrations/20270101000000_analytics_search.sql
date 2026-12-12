-- Staff analytics, read model part 5 (#1035, Epic #971; VDR-ADMIN-ANALYTICS@r1 PENDING;
-- ANL-08, ANL-M-13, ANL-11; Q08; CHOICE-02 A).
--
-- Searches of the public works API that found nothing. `vink-app serve` counts each successful
-- first page of `GET /api/v1/works` that has a query in a bounded in-memory tally (no SQL on the
-- search path) and adds the tally to these rows in one short transaction a minute. A sample is the
-- Vietnam day, whether the page was empty and the public catalog tags the request filtered by,
-- already resolved by the use case. Nothing here holds query text, a hash of it, a URL, a Referer,
-- a session or a person; a row counts requests at the origin.
--
-- Rows are additive: a flush adds its counts, so two serving processes never overwrite each other.
-- A process that stopped before its last flush leaves a coverage gap, recorded by the next start;
-- the samples it lost are never extrapolated.
--
-- Backout: `migrations-rollback/20270101000000_analytics_search.down.sql` (derived data only).

-- The search source, one row. `coverage_from`: the first instant sampling was on. `watermark`:
-- every sample handled before it is in the rows below or inside a gap. `run_id`: the serving
-- process sampling now, NULL after a clean stop; `run_until` is when it last flushed plus its
-- lease (diagnostic). `disabled_at`: the App runs with sampling switched off
-- (`VINK_ANALYTICS_SEARCH=disabled`). `failure`: the bounded kind of the last failed flush.
CREATE TABLE analytics_search_state (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    coverage_from timestamptz,
    watermark timestamptz,
    run_id uuid,
    run_until timestamptz,
    disabled_at timestamptz,
    failure text CHECK (failure IN ('timeout', 'lock', 'storage')),
    failed_at timestamptz,
    CONSTRAINT analytics_search_state_run_check CHECK ((run_id IS NULL) = (run_until IS NULL)),
    CONSTRAINT analytics_search_state_failed_at_check CHECK ((failure IS NULL) = (failed_at IS NULL)),
    CONSTRAINT analytics_search_state_watermark_check
        CHECK ((coverage_from IS NULL) = (watermark IS NULL) AND watermark >= coverage_from)
);

INSERT INTO analytics_search_state DEFAULT VALUES;

-- The site-wide samples of one Vietnam day: observed requests, the empty ones among them, and the
-- samples dropped because the tally was full. A day without a row had no sample. Kept 90 days.
CREATE TABLE analytics_search_days (
    day date PRIMARY KEY,
    requests bigint NOT NULL CHECK (requests >= 0),
    empty bigint NOT NULL CHECK (empty >= 0 AND empty <= requests),
    dropped bigint NOT NULL CHECK (dropped >= 0)
);

-- The observed samples of one day that filtered by a catalog tag, by the tag's group: the tag
-- itself, or the root theme of a child theme. A sample filtered by several groups counts in each,
-- so the rows overlap and never add up to the day. Kept 90 days.
CREATE TABLE analytics_search_group_days (
    day date NOT NULL,
    tag_id uuid NOT NULL,
    requests bigint NOT NULL CHECK (requests > 0),
    empty bigint NOT NULL CHECK (empty >= 0 AND empty <= requests),
    CONSTRAINT analytics_search_group_days_pkey PRIMARY KEY (day, tag_id)
);

-- Instants whose samples were lost: from the last flush of a process that stopped without its
-- final flush, or from the moment sampling was switched off, to the start of the next sampling
-- process. Kept 90 days.
CREATE TABLE analytics_search_gaps (
    gap_from timestamptz PRIMARY KEY,
    gap_until timestamptz NOT NULL,
    CONSTRAINT analytics_search_gaps_span_check CHECK (gap_until > gap_from)
);
