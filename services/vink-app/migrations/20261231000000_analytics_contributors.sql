-- Staff analytics, read model part 4 (#1033, Epic #971; VDR-ADMIN-ANALYTICS@r1 PENDING;
-- ANL-M-11/12, ANL-07, ANL-11; Q06 App part, Q07, Q11).
--
-- Contributors: the distinct principals who contributed public content on a Vietnam day (an
-- `exact` first publication of a work of theirs that is still readable, or a root comment or reply
-- that is still public on a readable work), their DAU/WAU/MAU and their return D1/D7/D30. Derived
-- by `vink-worker` under its own source `contributors`.
--
-- The only per-person rows are `analytics_contributor_days`: a day and a principal, nothing else
-- (no work, IP, user agent, URL, text or session), kept for 35 days from the day of activity and
-- read only by the job. Every pass rebuilds them from the owner tables, so a deleted or retired
-- account leaves them at the next pass, and a replay of an old pass's rows is replaced. The Staff
-- read sees only the aggregates.
--
-- Backout: `migrations-rollback/20261231000000_analytics_contributors.down.sql` (derived data only).

ALTER TABLE analytics_source_state
    DROP CONSTRAINT analytics_source_state_source_check,
    ADD CONSTRAINT analytics_source_state_source_check
        CHECK (source IN ('views', 'responses', 'contributors'));

INSERT INTO analytics_source_state (source) VALUES ('contributors');

-- S(D): who contributed on Vietnam day `day`. Job only; at most 35 days (ANL-11).
CREATE TABLE analytics_contributor_days (
    day date NOT NULL,
    principal_id uuid NOT NULL,
    CONSTRAINT analytics_contributor_days_pkey PRIMARY KEY (day, principal_id)
);

-- DAU/WAU/MAU: distinct contributors over the `days` (1, 7 or 30) days ending `last_day` (up to the
-- pass when `last_day` is the pass's today).
CREATE TABLE analytics_contributor_windows (
    last_day date NOT NULL,
    days smallint NOT NULL CHECK (days IN (1, 7, 30)),
    contributors bigint NOT NULL CHECK (contributors >= 0),
    computed_at timestamptz NOT NULL,
    CONSTRAINT analytics_contributor_windows_pkey PRIMARY KEY (last_day, days)
);

-- ANL-07: the cohorts of days `first_day..last_day` returning exactly `lag` days later: `size`
-- person-days, `returned` of them came back on day D + lag, from `people` distinct people.
CREATE TABLE analytics_contributor_returns (
    first_day date NOT NULL,
    last_day date NOT NULL CHECK (last_day >= first_day),
    lag smallint NOT NULL CHECK (lag IN (1, 7, 30)),
    people bigint NOT NULL CHECK (people >= 0),
    size bigint NOT NULL CHECK (size >= people),
    returned bigint NOT NULL CHECK (returned >= 0 AND returned <= size),
    computed_at timestamptz NOT NULL,
    CONSTRAINT analytics_contributor_returns_pkey PRIMARY KEY (first_day, last_day, lag),
    CONSTRAINT analytics_contributor_returns_empty_check CHECK ((people = 0) = (size = 0))
);
