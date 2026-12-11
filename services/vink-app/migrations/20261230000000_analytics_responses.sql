-- Staff analytics, read model part 3 (#1032, Epic #971; VDR-ADMIN-ANALYTICS@r1 PENDING;
-- ANL-M-07..09, ANL-04, ANL-10, ANL-11).
--
-- Public responses: the comments still public by Vietnam day of creation, and the bounded Top-K
-- candidates of the two ranked tables (Thấm on the current public revision; public root comments
-- and replies). Both are derived by `vink-worker` under their own source `responses`, so a failure
-- here never ages the views, and are replaced by absolute values read at one snapshot through the
-- owner's `readable_work_publications` and the discussion's public rule (approved, not removed).
--
-- The candidates name works: a Top table identifies works by design (ANL-M-07/08). They are not
-- trusted at read: the Staff read keeps a candidate only while its work is readable at the read's
-- snapshot (and, for Thấm, while the revision it was counted on is still the public one), so a
-- work hidden, withdrawn or deleted, or whose author deleted the account, leaves the table at the
-- next read even when the worker is stopped. Nothing here names an author, a reader, a comment or
-- an endorser, and nothing holds a view count of a work.
--
-- Backout: `migrations-rollback/20261230000000_analytics_responses.down.sql` (derived data only).

ALTER TABLE analytics_source_state
    DROP CONSTRAINT analytics_source_state_source_check,
    ADD CONSTRAINT analytics_source_state_source_check CHECK (source IN ('views', 'responses'));

INSERT INTO analytics_source_state (source) VALUES ('responses');

-- ANL-M-09: root comments and replies that are public at `computed_at`, on works readable at that
-- snapshot, created on Vietnam day `day`. A computed day without one is a row of zeros; a day
-- without a row was not computed. Kept for 90 days (ANL-11). Counts only: a comment that is
-- later hidden or removed leaves its day at the next pass ("còn công khai").
CREATE TABLE analytics_comment_days (
    day date PRIMARY KEY,
    roots bigint NOT NULL CHECK (roots >= 0),
    replies bigint NOT NULL CHECK (replies >= 0),
    computed_at timestamptz NOT NULL
);

-- ANL-M-07/08: at most K candidates per table, the eligible works with the highest value at the
-- pass's snapshot, ties by work id ascending (`rank` 1..K follows that order). `revision_id` is the
-- public revision whose Thấm were counted (`endorsed` only). `roots` and `replies` make up the
-- value of a `commented` row. A pass replaces a whole table in one transaction.
CREATE TABLE analytics_top_works (
    board text NOT NULL CHECK (board IN ('endorsed', 'commented')),
    rank smallint NOT NULL CHECK (rank >= 1),
    work_id uuid NOT NULL,
    revision_id uuid,
    value bigint NOT NULL CHECK (value >= 1),
    roots bigint CHECK (roots >= 0),
    replies bigint CHECK (replies >= 0),
    computed_at timestamptz NOT NULL,
    CONSTRAINT analytics_top_works_pkey PRIMARY KEY (board, rank),
    CONSTRAINT analytics_top_works_work_key UNIQUE (board, work_id),
    CONSTRAINT analytics_top_works_shape_check CHECK (
        (board = 'endorsed' AND revision_id IS NOT NULL AND roots IS NULL AND replies IS NULL)
        OR (board = 'commented' AND revision_id IS NULL AND roots IS NOT NULL
            AND replies IS NOT NULL AND roots + replies = value)
    )
);
