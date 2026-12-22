-- Reclaiming the temporary data of private images (WR-08, #1217). The store and this database
-- share no transaction, so a removal takes two durable steps: `purging` is committed first and
-- ends every use of the image (only `ready` can be linked, read or counted against a quota), then
-- the object is deleted, then the row becomes `purged`. A crash in between leaves `purging`, and
-- deleting again is safe. A `purged` or `rejected` row is only the receipt of its command.
--
-- An App of the previous release answers an internal error when a client repeats the command of a
-- row in a new state; it never links, reads or counts one. Before going back to that release, stop
-- the reclaim job. The rows can stay.
ALTER TABLE work_images DROP CONSTRAINT work_images_state_check;
ALTER TABLE work_images ADD CONSTRAINT work_images_state_check
    CHECK (state IN ('pending', 'ready', 'rejected', 'failed', 'purging', 'purged'));
-- When the removal was decided, then when the object was confirmed gone.
ALTER TABLE work_images ADD COLUMN reclaimed_at timestamptz;
ALTER TABLE work_images ADD CONSTRAINT work_images_reclaimed
    CHECK ((state IN ('purging', 'purged')) = (reclaimed_at IS NOT NULL));

-- Reconciliation walks the table by primary key in bounded pages; nothing ever read this index.
DROP INDEX work_images_unsettled;

CREATE OR REPLACE FUNCTION keep_work_image_facts() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF (NEW.id, NEW.work_id, NEW.owner_id, NEW.command_key, NEW.declared_mime,
        NEW.declared_bytes, NEW.declared_sha256, NEW.object_key)
       IS DISTINCT FROM
       (OLD.id, OLD.work_id, OLD.owner_id, OLD.command_key, OLD.declared_mime,
        OLD.declared_bytes, OLD.declared_sha256, OLD.object_key)
       OR (NEW.state = OLD.state AND
           (NEW.rejection, NEW.mime, NEW.bytes, NEW.width, NEW.height, NEW.sha256)
           IS DISTINCT FROM
           (OLD.rejection, OLD.mime, OLD.bytes, OLD.width, OLD.height, OLD.sha256))
       OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
           ('pending', 'ready'), ('pending', 'rejected'), ('pending', 'failed'),
           ('pending', 'purging'), ('ready', 'purging'), ('failed', 'purging'),
           ('purging', 'purged')))
    THEN
        RAISE EXCEPTION 'work image facts are immutable' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.state = 'purging' AND OLD.state = 'ready'
       AND EXISTS (SELECT 1 FROM working_draft_images WHERE image_id = OLD.id)
    THEN
        RAISE EXCEPTION 'a linked work image cannot be reclaimed' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
