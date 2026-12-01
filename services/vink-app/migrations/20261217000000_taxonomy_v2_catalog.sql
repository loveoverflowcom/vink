-- Taxonomy V2 catalog (Epic #734 PR 02, #736). Additive to #96/#97: a two-level theme tree,
-- merged identities, Admin overrides of one exact public revision, an indexed search key, and a
-- schema that keeps every structural rule against direct SQL and against an older App binary
-- still serving during a rolling deploy. The pure rules stay in Rust
-- (services/vink-app/src/domain/taxonomy/{catalog,tree,enrichment}.rs); this file only refuses
-- states no accepted decision produces. Choices, lock order, rolling runbook and evidence:
-- docs/domains/discovery/taxonomy-v2-catalog.md.
--
-- Upgrade: no existing row changes. Forms stay forms, every existing theme becomes a root
-- (`parent_id` NULL), and IDs, slugs, catalog/metadata versions, slots and digests keep their
-- bytes. Nothing is tagged, inferred or seeded; an empty catalog stays valid. The two STORED
-- search keys rewrite `tags` and `tag_names` once (both are small curated tables).

-- 1. Search key -------------------------------------------------------------------------------
-- Rust's `SearchKey::of` applied to a STORED SLUG. A valid slug holds only lowercase ASCII
-- letters (optionally with combining marks), `đ`, digits and single hyphens, so NFD, `đ` → `d`,
-- dropping every character outside [a-z0-9-] (only combining marks remain to drop) and hyphen →
-- space is exactly `SearchKey::of`. A label's key equals its slug's key. The regular expression
-- runs in the C collation so the result does not depend on the database locale. Parity with Rust
-- is a PostgreSQL test (`search_keys_and_rankings_match_the_rust_core`).
CREATE FUNCTION tag_search_key(slug text) RETURNS text
LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT AS $$
    SELECT replace(
        regexp_replace(replace(normalize(slug, NFD), 'đ', 'd') COLLATE "C", '[^a-z0-9-]', '', 'g'),
        '-', ' ')
$$;

-- 2. Tree and merge state --------------------------------------------------------------------
ALTER TABLE tags
    -- The root a child theme sits under (Q03). NULL for forms and roots; never changes.
    ADD COLUMN parent_id uuid,
    -- The identity a merged tag resolves to (Q21). Set once, with status 'merged'.
    ADD COLUMN merged_into uuid,
    ADD COLUMN search_key text GENERATED ALWAYS AS (tag_search_key(slug)) STORED;

ALTER TABLE tags
    DROP CONSTRAINT tags_status_check,
    ADD CONSTRAINT tags_status_check CHECK (status IN ('active', 'retired', 'merged')),
    ADD CONSTRAINT tags_parent_is_theme CHECK (parent_id IS NULL OR facet = 'theme'),
    ADD CONSTRAINT tags_parent_not_self CHECK (parent_id <> id),
    -- The parent is a theme (a child's facet is theme, so the composite key names a theme).
    ADD CONSTRAINT tags_parent_same_facet_fkey
        FOREIGN KEY (parent_id, facet) REFERENCES tags (id, facet),
    ADD CONSTRAINT tags_merged_into_only_when_merged
        CHECK ((status = 'merged') = (merged_into IS NOT NULL)),
    ADD CONSTRAINT tags_merged_into_not_self CHECK (merged_into <> id),
    -- A merge never crosses facets.
    ADD CONSTRAINT tags_merged_same_facet_fkey
        FOREIGN KEY (merged_into, facet) REFERENCES tags (id, facet);

COMMENT ON COLUMN tags.parent_id IS
    'Root theme of a child theme (Taxonomy V2, Q02/Q03); NULL for forms and roots. Immutable.';
COMMENT ON COLUMN tags.merged_into IS
    'Identity a merged tag resolves to (Q21). Only with status merged; the source keeps its slugs, snapshots and audit.';
COMMENT ON COLUMN tags.search_key IS
    'tag_search_key(slug): accent-folded lookup key; finds candidates, never decides identity.';

-- Every child row of a root, any state ("has children, history included").
CREATE INDEX tags_parent_idx ON tags (parent_id) WHERE parent_id IS NOT NULL;
-- Identities merged into a tag (one canonical group, used by the resolution chain and #737).
CREATE INDEX tags_merged_into_idx ON tags (merged_into) WHERE merged_into IS NOT NULL;
-- Bounded lists in the catalog order (facet, folded label, slug, id), roots/forms and children.
CREATE INDEX tags_active_roots_order ON tags
    (facet, search_key COLLATE "C", slug COLLATE "C", id)
    WHERE status = 'active' AND parent_id IS NULL;
CREATE INDEX tags_active_children_order ON tags
    (parent_id, search_key COLLATE "C", slug COLLATE "C", id)
    WHERE status = 'active' AND parent_id IS NOT NULL;

ALTER TABLE tag_names
    ADD COLUMN search_key text GENERATED ALWAYS AS (tag_search_key(slug)) STORED;

-- Identity, facet and parent never change; retirement and merge are terminal.
CREATE OR REPLACE FUNCTION guard_tag_update() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.facet IS DISTINCT FROM OLD.facet
        OR NEW.created_at IS DISTINCT FROM OLD.created_at
    THEN
        RAISE EXCEPTION 'tag % identity and facet are immutable', OLD.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF NEW.parent_id IS DISTINCT FROM OLD.parent_id THEN
        RAISE EXCEPTION 'tag % parent is immutable; themes are never re-parented', OLD.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF OLD.status = 'retired' THEN
        RAISE EXCEPTION 'tag % is retired; retirement is terminal', OLD.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF OLD.status = 'merged' THEN
        RAISE EXCEPTION 'tag % is merged; a merge is terminal', OLD.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- A retired or merged tag takes no new name, alias or rename.
CREATE OR REPLACE FUNCTION guard_tag_name_write() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (
        NEW.slug IS DISTINCT FROM OLD.slug
        OR NEW.tag_id IS DISTINCT FROM OLD.tag_id
        OR NEW.created_at IS DISTINCT FROM OLD.created_at
    ) THEN
        RAISE EXCEPTION 'slug % belongs to its tag forever', OLD.slug
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF EXISTS (SELECT 1 FROM tags WHERE id = NEW.tag_id AND status IN ('retired', 'merged')) THEN
        RAISE EXCEPTION 'names of retired tag % are frozen', NEW.tag_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- No third level: the parent of a new child is a root. A root stays a root forever (parent is
-- immutable), so checking at insert is enough and needs no lock.
CREATE FUNCTION guard_tag_placement() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.parent_id IS NOT NULL
        AND EXISTS (SELECT 1 FROM tags p WHERE p.id = NEW.parent_id AND p.parent_id IS NOT NULL)
    THEN
        RAISE EXCEPTION 'tag % would sit under child theme % (third level)', NEW.id, NEW.parent_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER tags_guard_placement
    BEFORE INSERT ON tags
    FOR EACH ROW EXECUTE FUNCTION guard_tag_placement();

-- Cross-row tree rules, checked at commit against committed state plus the transaction's own.
-- Every catalog writer steps the single `tag_catalog` row (section 3), so catalog writes are
-- serialized: by the time these checks run, no other catalog change can commit concurrently.
CREATE FUNCTION check_tag_tree() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    t tags%ROWTYPE;
    up tags%ROWTYPE;
    target tags%ROWTYPE;
BEGIN
    SELECT * INTO t FROM tags WHERE id = NEW.id;
    IF t.parent_id IS NOT NULL THEN
        SELECT * INTO up FROM tags WHERE id = t.parent_id;
        IF up.parent_id IS NOT NULL THEN
            RAISE EXCEPTION 'tag % sits under child theme % (third level)', t.id, up.id
                USING ERRCODE = 'integrity_constraint_violation';
        END IF;
        IF up.status = 'merged' THEN
            RAISE EXCEPTION 'tag % sits under merged root %', t.id, up.id
                USING ERRCODE = 'integrity_constraint_violation';
        END IF;
        IF t.status = 'active' AND up.status <> 'active' THEN
            RAISE EXCEPTION 'active tag % sits under inactive root %', t.id, up.id
                USING ERRCODE = 'integrity_constraint_violation';
        END IF;
    END IF;
    IF t.status <> 'active'
        AND EXISTS (SELECT 1 FROM tags c WHERE c.parent_id = t.id AND c.status = 'active')
    THEN
        RAISE EXCEPTION 'tag % still has active children', t.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF t.status = 'merged' THEN
        SELECT * INTO target FROM tags WHERE id = t.merged_into;
        IF target.status IS DISTINCT FROM 'active' THEN
            RAISE EXCEPTION 'tag % is merged into inactive tag %', t.id, t.merged_into
                USING ERRCODE = 'integrity_constraint_violation';
        END IF;
        IF target.parent_id IS DISTINCT FROM t.parent_id THEN
            RAISE EXCEPTION 'merge of % into % crosses levels or parents', t.id, t.merged_into
                USING ERRCODE = 'integrity_constraint_violation';
        END IF;
        IF EXISTS (SELECT 1 FROM tags c WHERE c.parent_id = t.id) THEN
            RAISE EXCEPTION 'merged tag % has children (history included)', t.id
                USING ERRCODE = 'integrity_constraint_violation';
        END IF;
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER tags_tree_checked
    AFTER INSERT OR UPDATE ON tags
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_tag_tree();

-- The identity `tag` resolves to after following merges: the end of the chain (active or
-- retired), NULL when unknown. Merges only target active tags and merged is terminal, so no
-- cycle exists; the depth bound only turns corruption into NULL instead of a runaway query.
CREATE FUNCTION tag_canonical(tag uuid) RETURNS uuid
LANGUAGE sql STABLE PARALLEL SAFE STRICT AS $$
    WITH RECURSIVE chain (id, next, depth) AS (
        SELECT id, merged_into, 0 FROM tags WHERE id = tag
        UNION ALL
        SELECT t.id, t.merged_into, c.depth + 1
          FROM chain c JOIN tags t ON t.id = c.next
         WHERE c.depth < 10000
    )
    SELECT id FROM chain WHERE next IS NULL
$$;

-- 3. Every catalog row write is a versioned, audited change -----------------------------------
-- #97 paired a version step with its audit row. This closes the remaining gap: a row of `tags`
-- or `tag_names` written by any transaction (direct SQL included) must belong to a transaction
-- that stepped `tag_catalog` itself and wrote an audit row naming that tag. A transaction's own
-- row version carries its transaction id in `xmin`; a step taken inside a savepoint carries the
-- subtransaction's id and is refused (fail closed).
ALTER TABLE tag_catalog_changes
    DROP CONSTRAINT tag_catalog_changes_operation_check,
    ADD CONSTRAINT tag_catalog_changes_operation_check
        CHECK (operation IN ('create', 'rename', 'describe', 'alias', 'retire', 'merge')),
    -- The root a created child sits under.
    ADD COLUMN parent_id uuid CONSTRAINT tag_catalog_changes_parent_id_fkey REFERENCES tags (id),
    -- The identity a merge resolves the subject to.
    ADD COLUMN target_id uuid CONSTRAINT tag_catalog_changes_target_id_fkey REFERENCES tags (id),
    ADD CONSTRAINT tag_catalog_changes_parent_only_on_create
        CHECK (operation = 'create' OR parent_id IS NULL),
    ADD CONSTRAINT tag_catalog_changes_target_on_merge
        CHECK ((operation = 'merge') = (target_id IS NOT NULL));

CREATE FUNCTION assert_catalog_step(subject uuid, what text) RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM tag_catalog WHERE xmin = pg_current_xact_id()::xid) THEN
        RAISE EXCEPTION '% of tag % was written without a catalog version step', what, subject
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM tag_catalog_changes c
         WHERE c.tag_id = subject AND c.xmin = pg_current_xact_id()::xid
    ) THEN
        RAISE EXCEPTION '% of tag % has no audit row in its transaction', what, subject
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
END;
$$;

CREATE FUNCTION require_tag_step() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_catalog_step(NEW.id, 'tag row');
    RETURN NULL;
END;
$$;

CREATE FUNCTION require_tag_name_step() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_catalog_step(NEW.tag_id, 'name row');
    RETURN NULL;
END;
$$;

-- Named after the foreign keys' internal triggers ("RI_…"), so a missing canonical name is still
-- reported as `tags_canonical_name_fkey` at commit.
CREATE CONSTRAINT TRIGGER tags_versioned
    AFTER INSERT OR UPDATE ON tags
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION require_tag_step();

CREATE CONSTRAINT TRIGGER tag_names_versioned
    AFTER INSERT OR UPDATE ON tag_names
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION require_tag_name_step();

-- An audit row states what its change did, checked at commit against the catalog: a create
-- names the new tag and its parent, a merge the subject's target, a retirement the subject's
-- successor, a rename or alias the claimed slug of the subject.
CREATE FUNCTION check_catalog_audit() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    t tags%ROWTYPE;
BEGIN
    SELECT * INTO t FROM tags WHERE id = NEW.tag_id;
    IF (NEW.operation = 'create' AND t.parent_id IS DISTINCT FROM NEW.parent_id)
        OR (NEW.operation = 'merge'
            AND (t.status <> 'merged' OR t.merged_into IS DISTINCT FROM NEW.target_id))
        OR (NEW.operation = 'retire'
            AND (t.status <> 'retired' OR t.successor_id IS DISTINCT FROM NEW.successor_id))
        OR (NEW.operation = 'rename' AND NOT EXISTS (
            SELECT 1 FROM tag_names n
             WHERE n.slug = NEW.slug AND n.tag_id = NEW.tag_id AND n.kind = 'canonical'))
        OR (NEW.operation = 'alias' AND NOT EXISTS (
            SELECT 1 FROM tag_names n
             WHERE n.slug = NEW.slug AND n.tag_id = NEW.tag_id AND n.kind = 'alias'))
        OR (NEW.operation = 'create' AND NOT EXISTS (
            SELECT 1 FROM tag_names n
             WHERE n.slug = NEW.slug AND n.tag_id = NEW.tag_id AND n.kind = 'canonical'))
    THEN
        RAISE EXCEPTION 'audit row % does not describe its change to tag %',
            NEW.catalog_version, NEW.tag_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NULL;
END;
$$;

-- Named to run after `tag_catalog_changes_versioned` (#97), so an audit row ahead of the version
-- is still reported as such.
CREATE CONSTRAINT TRIGGER tag_catalog_changes_writes_match
    AFTER INSERT ON tag_catalog_changes
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_catalog_audit();

-- 4. Authors choose root themes only (Q16), whatever the writer --------------------------------
-- An older binary does not know about children and would admit one into a theme slot; the
-- schema refuses it. Parent is immutable, so the check needs no lock. Status is not checked: a
-- retired root the author already had is deleted and inserted again by a save and must stay.
CREATE FUNCTION require_root_theme() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.facet = 'theme'
        AND EXISTS (SELECT 1 FROM tags WHERE id = NEW.tag_id AND parent_id IS NOT NULL)
    THEN
        RAISE EXCEPTION 'author slot % names child theme %; authors choose root themes only',
            NEW.slot, NEW.tag_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER work_draft_tags_root_theme
    BEFORE INSERT OR UPDATE ON work_draft_tags
    FOR EACH ROW EXECUTE FUNCTION require_root_theme();

CREATE TRIGGER work_metadata_snapshot_tags_root_theme
    BEFORE INSERT ON work_metadata_snapshot_tags
    FOR EACH ROW EXECUTE FUNCTION require_root_theme();

-- 5. Admin overrides of one exact revision (Q09, Q10, Q17, Q18) --------------------------------
-- A source of its own: its own version, writer and audit, never the author's draft, snapshot or
-- digest and never the AI result (#739 adds that source beside this one). The App reads these
-- rows only for the revision a publication currently serves (#737).

-- The override version of a revision (OverrideVersion). Created lazily by the first command; an
-- absent row is version 1 without overrides. Never deleted, so an old command cannot apply again.
CREATE TABLE revision_tag_override_heads (
    revision_id uuid PRIMARY KEY,
    work_id uuid NOT NULL,
    version bigint NOT NULL DEFAULT 1 CHECK (version >= 1),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT revision_tag_override_heads_revision_fkey
        FOREIGN KEY (work_id, revision_id) REFERENCES revisions (work_id, id)
);

CREATE INDEX revision_tag_override_heads_work_idx ON revision_tag_override_heads (work_id);

COMMENT ON TABLE revision_tag_override_heads IS
    'Override version of one revision (Taxonomy V2 Q09/Q10). Every accepted command advances it; rows are never deleted.';

-- The effective overrides: one row per identity, as the deciding command stored it. A later merge
-- may put two rows in one canonical group; the next command on that group replaces both.
CREATE TABLE revision_tag_overrides (
    revision_id uuid NOT NULL CONSTRAINT revision_tag_overrides_head_fkey
        REFERENCES revision_tag_override_heads (revision_id),
    tag_id uuid NOT NULL,
    facet text NOT NULL DEFAULT 'theme' CHECK (facet = 'theme'),
    action text NOT NULL CHECK (action IN ('add', 'exclude')),
    -- The command version that wrote this row.
    version bigint NOT NULL CHECK (version >= 2),
    CONSTRAINT revision_tag_overrides_pkey PRIMARY KEY (revision_id, tag_id),
    CONSTRAINT revision_tag_overrides_tag_fkey FOREIGN KEY (tag_id, facet) REFERENCES tags (id, facet)
);

COMMENT ON TABLE revision_tag_overrides IS
    'Effective Admin add/exclude of a child theme on one revision. Written only by a versioned, audited command; erased with the work.';

-- Append-only history: one row per accepted command (version step). Holds identities, the
-- authority and the database credential, and a short operator reason; never manuscript text.
CREATE TABLE revision_tag_override_changes (
    revision_id uuid NOT NULL,
    version bigint NOT NULL CHECK (version >= 2),
    work_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('add', 'exclude', 'clear')),
    -- The identity the command named, and the canonical group it decided.
    tag_id uuid NOT NULL CONSTRAINT revision_tag_override_changes_tag_id_fkey REFERENCES tags (id),
    group_id uuid NOT NULL
        CONSTRAINT revision_tag_override_changes_group_id_fkey REFERENCES tags (id),
    -- false for an accepted same-state command (the version still advanced).
    changed boolean NOT NULL,
    authority text NOT NULL CHECK (authority IN ('operator')),
    -- Who held the database credential: a credential, not a person.
    database_role text NOT NULL DEFAULT session_user,
    -- NULL only after the work was erased (account or work deletion).
    reason text CHECK (char_length(reason) BETWEEN 1 AND 200 AND reason !~ '[[:cntrl:]]'),
    recorded_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT revision_tag_override_changes_pkey PRIMARY KEY (revision_id, version),
    CONSTRAINT revision_tag_override_changes_revision_fkey
        FOREIGN KEY (work_id, revision_id) REFERENCES revisions (work_id, id)
);

COMMENT ON TABLE revision_tag_override_changes IS
    'Append-only audit of accepted override commands, one row per version step, written with the change.';

-- Whether the work of `revision` is terminal (author/account deletion or removal).
CREATE FUNCTION override_work_erased(revision uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT 1 FROM revision_tag_override_heads h
          JOIN work_publications wp ON wp.work_id = h.work_id
         WHERE h.revision_id = revision AND wp.lifecycle <> 'active')
$$;

CREATE FUNCTION guard_override_head() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.revision_id IS DISTINCT FROM OLD.revision_id OR NEW.work_id IS DISTINCT FROM OLD.work_id
    THEN
        RAISE EXCEPTION 'override head identity is immutable'
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF NEW.version <= OLD.version THEN
        RAISE EXCEPTION 'override version must advance (% -> %)', OLD.version, NEW.version
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER revision_tag_override_heads_guard
    BEFORE UPDATE ON revision_tag_override_heads
    FOR EACH ROW EXECUTE FUNCTION guard_override_head();

CREATE TRIGGER revision_tag_override_heads_retained
    BEFORE DELETE OR TRUNCATE ON revision_tag_override_heads
    FOR EACH STATEMENT EXECUTE FUNCTION reject_taxonomy_removal();

-- Overrides attach CHILD themes only; a new `add` needs an active child. The share lock waits for
-- a catalog change holding the row and makes a later retirement or merge wait for this commit.
CREATE FUNCTION guard_override_row() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    t tags%ROWTYPE;
BEGIN
    SELECT * INTO t FROM tags WHERE id = NEW.tag_id FOR SHARE;
    IF t.parent_id IS NULL THEN
        RAISE EXCEPTION 'override of % names a form or a root; overrides attach children only',
            NEW.tag_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF NEW.action = 'add' AND t.status <> 'active' THEN
        RAISE EXCEPTION 'override adds inactive tag %', NEW.tag_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER revision_tag_overrides_guard
    BEFORE INSERT OR UPDATE ON revision_tag_overrides
    FOR EACH ROW EXECUTE FUNCTION guard_override_row();

CREATE TRIGGER revision_tag_overrides_no_truncate
    BEFORE TRUNCATE ON revision_tag_overrides
    FOR EACH STATEMENT EXECUTE FUNCTION reject_taxonomy_removal();

-- A row is written or removed only by a command of this transaction: the head stepped here and
-- the history row of that step exists. Removal is also allowed when the work was erased.
CREATE FUNCTION assert_override_step(revision uuid) RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM revision_tag_override_heads h
          JOIN revision_tag_override_changes c
            ON c.revision_id = h.revision_id AND c.version = h.version
         WHERE h.revision_id = revision
           AND h.xmin = pg_current_xact_id()::xid
           AND c.xmin = pg_current_xact_id()::xid
    ) THEN
        RAISE EXCEPTION 'override of revision % changed without an audited version step', revision
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
END;
$$;

CREATE FUNCTION require_override_step() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_override_step(NEW.revision_id);
    RETURN NULL;
END;
$$;

CREATE FUNCTION require_override_removal() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NOT override_work_erased(OLD.revision_id) THEN
        PERFORM assert_override_step(OLD.revision_id);
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER revision_tag_overrides_versioned
    AFTER INSERT OR UPDATE ON revision_tag_overrides
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION require_override_step();

CREATE CONSTRAINT TRIGGER revision_tag_overrides_removed
    AFTER DELETE ON revision_tag_overrides
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION require_override_removal();

-- A version step has its history row and a history row is exactly the step of its transaction.
CREATE FUNCTION require_override_audit() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM revision_tag_override_changes
         WHERE revision_id = NEW.revision_id AND version = NEW.version
    ) THEN
        RAISE EXCEPTION 'override version % of revision % has no audit row',
            NEW.version, NEW.revision_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER revision_tag_override_heads_audited
    AFTER UPDATE ON revision_tag_override_heads
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION require_override_audit();

-- The history row states the result: the named identity resolves to the group, and the group
-- holds exactly the stored action afterwards (`add`/`exclude`) or nothing (`clear`).
CREATE FUNCTION check_override_audit() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    head revision_tag_override_heads%ROWTYPE;
    in_group bigint;
    matching bigint;
BEGIN
    SELECT * INTO head FROM revision_tag_override_heads WHERE revision_id = NEW.revision_id;
    IF head.version IS DISTINCT FROM NEW.version
        OR head.work_id IS DISTINCT FROM NEW.work_id
        OR head.xmin IS DISTINCT FROM pg_current_xact_id()::xid
    THEN
        RAISE EXCEPTION 'override audit % of revision % is not this transaction''s step',
            NEW.version, NEW.revision_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF tag_canonical(NEW.tag_id) IS DISTINCT FROM NEW.group_id THEN
        RAISE EXCEPTION 'override audit % names group % that % does not resolve to',
            NEW.version, NEW.group_id, NEW.tag_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    SELECT count(*), count(*) FILTER (WHERE o.tag_id = NEW.group_id AND o.action = NEW.kind)
      INTO in_group, matching
      FROM revision_tag_overrides o
     WHERE o.revision_id = NEW.revision_id AND tag_canonical(o.tag_id) = NEW.group_id;
    IF (NEW.kind = 'clear' AND in_group <> 0)
        OR (NEW.kind <> 'clear' AND (in_group <> 1 OR matching <> 1))
    THEN
        RAISE EXCEPTION 'override audit % does not describe group % of revision %',
            NEW.version, NEW.group_id, NEW.revision_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER revision_tag_override_changes_consistent
    AFTER INSERT ON revision_tag_override_changes
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_override_audit();

-- History is immutable, except that erasing a work clears the operator's reason.
CREATE FUNCTION guard_override_history() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'revision_tag_override_changes rows are immutable'
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF NEW.reason IS NULL
        AND (to_jsonb(NEW) - 'reason') = (to_jsonb(OLD) - 'reason')
        AND override_work_erased(OLD.revision_id)
    THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'revision_tag_override_changes rows are immutable'
        USING ERRCODE = 'integrity_constraint_violation';
END;
$$;

CREATE TRIGGER revision_tag_override_changes_immutable
    BEFORE UPDATE OR DELETE ON revision_tag_override_changes
    FOR EACH ROW EXECUTE FUNCTION guard_override_history();

CREATE TRIGGER revision_tag_override_changes_no_truncate
    BEFORE TRUNCATE ON revision_tag_override_changes
    FOR EACH STATEMENT EXECUTE FUNCTION reject_metadata_snapshot_change();
