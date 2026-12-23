-- WR-08. One immutable binding per distinct asset. Order and alt text are
-- already in the hashed Markdown. Do not reinterpret any historical revision.
ALTER TABLE work_images ADD CONSTRAINT work_image_digest UNIQUE (work_id, id, sha256);
CREATE TABLE revision_images (
    work_id uuid NOT NULL,
    revision_id uuid NOT NULL,
    image_id uuid NOT NULL,
    sha256 bytea NOT NULL CHECK (octet_length(sha256) = 32),
    PRIMARY KEY (revision_id, image_id),
    FOREIGN KEY (work_id, revision_id) REFERENCES revisions (work_id, id),
    FOREIGN KEY (work_id, image_id, sha256) REFERENCES work_images (work_id, id, sha256)
);
CREATE INDEX revision_images_asset ON revision_images(image_id);
-- The existing account erasure transaction redacts the revision first.
-- Withdrawal, removal of the image from the draft and O-08 never release it.
CREATE FUNCTION protect_revision_images() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' AND EXISTS (
        SELECT FROM revisions WHERE id = OLD.revision_id AND document IS NULL
    ) THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'revision images are immutable' USING ERRCODE = 'check_violation';
END;
$$;
CREATE TRIGGER immutable_revision_image BEFORE UPDATE OR DELETE ON revision_images
    FOR EACH ROW EXECUTE FUNCTION protect_revision_images();
