-- The images of the current version of a draft (WR-08, #1216): one row per distinct image the
-- saved source names, written by the same transaction as that source. Positions and descriptions
-- stay in the source. A name in the source without a row here is only text.
ALTER TABLE work_images ADD CONSTRAINT work_images_id_work UNIQUE (id, work_id);

CREATE TABLE working_draft_images (
    work_id uuid NOT NULL REFERENCES working_drafts (work_id) ON DELETE CASCADE,
    image_id uuid NOT NULL,
    PRIMARY KEY (work_id, image_id),
    -- An image of another work can never be linked, and a linked image cannot be deleted.
    CONSTRAINT working_draft_images_own_image
        FOREIGN KEY (image_id, work_id) REFERENCES work_images (id, work_id)
);
