-- Private images an author uploads into a work (WR-08, #1215). One row per upload command,
-- written before any image byte is accepted. The store and this database share no transaction:
-- the row names the object key first, so bytes left behind by a failure can always be found
-- (`pending` past its lease, or `failed`). A row never proves that its object exists.
CREATE TABLE work_images (
    id uuid PRIMARY KEY,
    work_id uuid NOT NULL REFERENCES works (id),
    owner_id uuid NOT NULL REFERENCES principals (id),
    command_key text NOT NULL CHECK (command_key ~ '^[A-Za-z0-9_-]{8,128}$'),
    -- What the client said it would send. Together with the work it is the command's payload.
    declared_mime text NOT NULL CHECK (declared_mime IN ('image/jpeg', 'image/png', 'image/webp')),
    declared_bytes bigint NOT NULL CHECK (declared_bytes > 0),
    declared_sha256 bytea NOT NULL CHECK (octet_length(declared_sha256) = 32),
    state text NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'ready', 'rejected', 'failed')),
    rejection text CHECK (rejection IN ('unsupported_type', 'too_large', 'unreadable')),
    -- Location: which store, and the server-generated key inside it. Never leaves the App.
    store text NOT NULL DEFAULT 'local' CHECK (store IN ('local')),
    object_key uuid NOT NULL UNIQUE,
    -- Facts read back from the normalized output; present exactly when the image is ready.
    mime text,
    bytes bigint,
    width integer,
    height integer,
    sha256 bytea,
    reserved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    lease_expires_at timestamptz NOT NULL,
    settled_at timestamptz,
    UNIQUE (owner_id, command_key),
    CHECK ((state = 'pending') = (settled_at IS NULL)),
    CHECK ((state = 'rejected') = (rejection IS NOT NULL)),
    CHECK (CASE WHEN state = 'ready'
        THEN num_nonnulls(mime, bytes, width, height, sha256) = 5
             AND mime = 'image/webp' AND bytes > 0 AND width > 0 AND height > 0
             AND octet_length(sha256) = 32
        ELSE num_nonnulls(mime, bytes, width, height, sha256) = 0
    END)
);

CREATE INDEX work_images_work ON work_images (work_id);
-- What reconciliation (#1217) reads.
CREATE INDEX work_images_unsettled ON work_images (lease_expires_at)
    WHERE state IN ('pending', 'failed');

-- An asset is one command, one object and, once settled, one answer.
CREATE FUNCTION keep_work_image_facts() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF (NEW.id, NEW.work_id, NEW.owner_id, NEW.command_key, NEW.declared_mime,
        NEW.declared_bytes, NEW.declared_sha256, NEW.object_key)
       IS DISTINCT FROM
       (OLD.id, OLD.work_id, OLD.owner_id, OLD.command_key, OLD.declared_mime,
        OLD.declared_bytes, OLD.declared_sha256, OLD.object_key)
       OR (OLD.state <> 'pending' AND
           (NEW.state, NEW.rejection, NEW.mime, NEW.bytes, NEW.width, NEW.height, NEW.sha256)
           IS DISTINCT FROM
           (OLD.state, OLD.rejection, OLD.mime, OLD.bytes, OLD.width, OLD.height, OLD.sha256))
    THEN
        RAISE EXCEPTION 'work image facts are immutable' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER work_images_keep_facts BEFORE UPDATE ON work_images
    FOR EACH ROW EXECUTE FUNCTION keep_work_image_facts();
