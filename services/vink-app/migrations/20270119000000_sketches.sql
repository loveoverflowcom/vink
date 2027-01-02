-- SKT-02/03/07. Additive. No Work or taxonomy references. The old
-- binary will refuse readiness on an unknown migration (see services/postgres).
CREATE TABLE sketches (
    id uuid PRIMARY KEY,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE TABLE sketch_tags (
    id uuid PRIMARY KEY,
    slug text NOT NULL UNIQUE,
    label text NOT NULL,
    label_key text NOT NULL UNIQUE,
    search_key text NOT NULL,
    retired_at timestamptz
);

CREATE TABLE sketch_revisions (
    sketch_id uuid NOT NULL REFERENCES sketches,
    revision integer NOT NULL CHECK (revision > 0),
    title text NOT NULL,
    description text NOT NULL,
    lang text NOT NULL,
    slug text NOT NULL,
    opening text NOT NULL,
    frame_count smallint NOT NULL CHECK (frame_count BETWEEN 2 AND 8),
    tag_count smallint NOT NULL CHECK (tag_count BETWEEN 1 AND 4),
    document jsonb NOT NULL,
    digest text NOT NULL CHECK (digest ~ '^[0-9a-f]{64}$'),
    imported_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (sketch_id, revision)
);

CREATE TABLE sketch_revision_tags (
    sketch_id uuid NOT NULL,
    revision integer NOT NULL,
    position smallint NOT NULL CHECK (position BETWEEN 1 AND 4),
    tag_id uuid NOT NULL REFERENCES sketch_tags,
    PRIMARY KEY (sketch_id, revision, position),
    UNIQUE (sketch_id, revision, tag_id),
    FOREIGN KEY (sketch_id, revision) REFERENCES sketch_revisions
);

-- Seal the ordered list at import. UPDATE/DELETE guards alone would
-- still let a later transaction append a tag to an approved revision.
CREATE FUNCTION sketch_check_tags() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF (SELECT tag_count FROM sketch_revisions
         WHERE sketch_id = NEW.sketch_id AND revision = NEW.revision)
       <> (SELECT count(*) FROM sketch_revision_tags
            WHERE sketch_id = NEW.sketch_id AND revision = NEW.revision) THEN
        RAISE EXCEPTION 'sketch tag count mismatch' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER sketch_has_tags AFTER INSERT ON sketch_revisions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION sketch_check_tags();
CREATE CONSTRAINT TRIGGER sketch_tags_sealed AFTER INSERT ON sketch_revision_tags
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION sketch_check_tags();

CREATE TABLE sketch_publications (
    sketch_id uuid PRIMARY KEY REFERENCES sketches,
    revision integer NOT NULL,
    first_published_at timestamptz NOT NULL,
    published_at timestamptz NOT NULL,
    withdrawn_at timestamptz,
    FOREIGN KEY (sketch_id, revision) REFERENCES sketch_revisions
);

CREATE TABLE sketch_events (
    id uuid PRIMARY KEY,
    sketch_id uuid,
    revision integer,
    FOREIGN KEY (sketch_id, revision) REFERENCES sketch_revisions MATCH FULL,
    tag_id uuid REFERENCES sketch_tags,
    action text NOT NULL,
    actor_id uuid NOT NULL REFERENCES principals,
    actor_role text NOT NULL CHECK (actor_role IN ('admin','moderator')),
    reason text,
    database_role text NOT NULL DEFAULT session_user,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK ((sketch_id IS NOT NULL AND tag_id IS NULL AND action IN ('import','publish','withdraw'))
        OR (tag_id IS NOT NULL AND sketch_id IS NULL AND action IN ('tag_create','tag_rename','tag_retire'))),
    CHECK (actor_role = 'admin' OR action IN ('import','withdraw')),
    CHECK (CASE WHEN action = 'withdraw' THEN reason IS NOT NULL AND btrim(reason) <> ''
                ELSE reason IS NULL END)
);

CREATE FUNCTION sketch_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'immutable sketch history' USING ERRCODE = 'check_violation';
END;
$$;
CREATE TRIGGER sketch_revision_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON sketch_revisions
    FOR EACH STATEMENT EXECUTE FUNCTION sketch_immutable();
CREATE TRIGGER sketch_links_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON sketch_revision_tags
    FOR EACH STATEMENT EXECUTE FUNCTION sketch_immutable();
CREATE TRIGGER sketch_audit_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON sketch_events
    FOR EACH STATEMENT EXECUTE FUNCTION sketch_immutable();
CREATE TRIGGER sketch_slug_immutable BEFORE UPDATE OF slug, id ON sketch_tags
    FOR EACH ROW EXECUTE FUNCTION sketch_immutable();

-- One statement snapshot per public read. Never include the document,
-- audit fields or pending revision in a list row.
CREATE VIEW sketch_cards AS
SELECT r.sketch_id AS id, r.slug, r.title, r.description, r.lang, r.opening,
       r.frame_count, r.revision, p.first_published_at, p.published_at,
       (SELECT jsonb_agg(jsonb_build_object('id', t.id, 'slug', t.slug, 'label', t.label)
                         ORDER BY link.position)
          FROM sketch_revision_tags link JOIN sketch_tags t ON t.id = link.tag_id
         WHERE link.sketch_id = r.sketch_id AND link.revision = r.revision) AS tags
  FROM sketch_publications p JOIN sketch_revisions r USING (sketch_id, revision)
 WHERE p.withdrawn_at IS NULL;
