-- Only the current fifteen positions. No titles, author data or revision text.
CREATE TABLE recent_reads (
    principal_id uuid NOT NULL REFERENCES principals(id) ON DELETE CASCADE,
    work_id uuid NOT NULL,
    position bigint GENERATED ALWAYS AS IDENTITY,
    opened_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (principal_id, work_id)
);

-- Deduplicate accepted retries even after the work has moved or been evicted.
-- Receipts never identify a work. Expired keys are pruned on the next write.
CREATE TABLE recent_read_receipts (
    principal_id uuid NOT NULL REFERENCES principals(id) ON DELETE CASCADE,
    event_id uuid NOT NULL,
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (principal_id, event_id)
);

CREATE FUNCTION purge_retired_recent_reads() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM recent_reads WHERE principal_id = NEW.principal_id;
    DELETE FROM recent_read_receipts WHERE principal_id = NEW.principal_id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER recent_reads_retirement AFTER INSERT ON social_retirements
    FOR EACH ROW EXECUTE FUNCTION purge_retired_recent_reads();
CREATE TRIGGER recent_reads_profile_retirement AFTER UPDATE OF current_handle ON author_profiles
    FOR EACH ROW WHEN (OLD.current_handle IS NOT NULL AND NEW.current_handle IS NULL)
    EXECUTE FUNCTION purge_retired_recent_reads();
