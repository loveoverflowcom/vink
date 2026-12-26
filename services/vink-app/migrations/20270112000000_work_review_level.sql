-- Work-level minimum review level and bot publication guard (#1282, EPIC #1269, MOD-17).
--
-- Keeps `min_review_level` on `work_publications` (monotonic per WorkId, Q6) and
-- `review_level` on `work_revision_moderation` / `work_revision_decision_history`.
-- Existing works default to `automatic`. Backout is in
-- `migrations-rollback/20270112000000_work_review_level.down.sql` and refuses once any
-- non-automatic level is stored.

CREATE FUNCTION review_level_rank(level text) RETURNS smallint
LANGUAGE sql IMMUTABLE STRICT AS $$
    SELECT CASE level
        WHEN 'automatic' THEN 0::smallint
        WHEN 'moderator' THEN 1::smallint
        WHEN 'admin' THEN 2::smallint
        ELSE -1::smallint
    END;
$$;

ALTER TABLE work_publications
    ADD COLUMN min_review_level text NOT NULL DEFAULT 'automatic'
        CHECK (min_review_level IN ('automatic', 'moderator', 'admin'));

COMMENT ON COLUMN work_publications.min_review_level IS
    'Monotonic minimum human review level for this work: automatic < moderator < admin (Q6, MOD-17).';

CREATE FUNCTION reject_work_review_level_downgrade() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    -- The runtime role can also DELETE and INSERT. Do not let a replacement
    -- row or a changed key reset the floor of an existing work.
    IF OLD.min_review_level <> 'automatic' AND
       ((TG_OP = 'DELETE' AND EXISTS (SELECT FROM works WHERE id = OLD.work_id))
        OR (TG_OP = 'UPDATE' AND (NEW.work_id <> OLD.work_id OR
            review_level_rank(NEW.min_review_level) < review_level_rank(OLD.min_review_level)))) THEN
        RAISE EXCEPTION 'work minimum review level cannot be lowered'
            USING ERRCODE = '23514', CONSTRAINT = 'work_publications_min_review_level_monotonic';
    END IF;
    IF TG_OP = 'DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER work_publications_min_review_level_monotonic
    BEFORE DELETE OR UPDATE OF work_id, min_review_level ON work_publications
    FOR EACH ROW
    EXECUTE FUNCTION reject_work_review_level_downgrade();

ALTER TABLE work_revision_moderation
    ADD COLUMN review_level text NOT NULL DEFAULT 'automatic'
        CHECK (review_level IN ('automatic', 'moderator', 'admin'));

COMMENT ON COLUMN work_revision_moderation.review_level IS
    'Monotonic review level required for this revision: automatic < moderator < admin (MOD-17).';

ALTER TABLE work_revision_decision_history
    ADD COLUMN review_level text NOT NULL DEFAULT 'automatic'
        CHECK (review_level IN ('automatic', 'moderator', 'admin'));

CREATE FUNCTION reject_revision_review_level_downgrade() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF review_level_rank(NEW.review_level) < review_level_rank(OLD.review_level) THEN
        RAISE EXCEPTION 'revision review level cannot be lowered'
            USING ERRCODE = '23514', CONSTRAINT = 'work_revision_moderation_review_level_monotonic';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER work_revision_moderation_review_level_monotonic
    BEFORE UPDATE OF review_level ON work_revision_moderation
    FOR EACH ROW
    EXECUTE FUNCTION reject_revision_review_level_downgrade();

-- Extend the pending-row check so reopening an under-level approval under policy v1 is valid.
ALTER TABLE work_revision_moderation
    DROP CONSTRAINT work_revision_moderation_pending_check,
    ADD CONSTRAINT work_revision_moderation_pending_check CHECK (
        CASE WHEN moderation = 'pending' THEN
            (decision_version = 1 OR (decision_version >= 3 AND (policy_version > 1 OR review_level <> 'automatic')))
            AND provenance_kind IS NULL AND policy_reason_code IS NULL
            AND needs_admin_cause IS NULL AND admin_actor IS NULL
            AND admin_verdict IS NULL AND admin_reason IS NULL AND moderator_grant_id IS NULL
        ELSE provenance_kind IS NOT NULL
            AND (provenance_kind NOT IN ('admin', 'moderator') OR admin_verdict IS NOT NULL)
        END
    );

-- Preserve PUB-06 checks and also allow reopening an AI/legacy approval when the required review
-- level rises strictly without a policy version bump.
CREATE OR REPLACE FUNCTION check_work_pending_transition() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.moderation <> 'pending' THEN
        IF TG_OP = 'INSERT' OR OLD.moderation <> 'pending' OR OLD.decision_version = 1
           OR ((NEW.work_id, NEW.revision_id) = (OLD.work_id, OLD.revision_id)
               AND NEW.decision_version - 1 = OLD.decision_version
               AND NEW.provenance_kind NOT IN ('legacy_bootstrap', 'policy_rereview')
               AND NEW.policy_version >= OLD.policy_version
               AND EXISTS (SELECT FROM work_publications p WHERE p.work_id = NEW.work_id
                           AND p.policy_version = NEW.policy_version)) THEN
            RETURN NULL;
        END IF;
    ELSIF TG_OP = 'INSERT' THEN
        IF NEW.decision_version = 1 THEN RETURN NULL; END IF;
    ELSIF (NEW.work_id, NEW.revision_id) = (OLD.work_id, OLD.revision_id) THEN
        IF OLD.moderation = 'pending' AND NEW.decision_version = OLD.decision_version
           AND NEW.policy_version = OLD.policy_version THEN
            RETURN NULL;
        END IF;
        IF OLD.moderation = 'approved' AND OLD.provenance_kind IN ('ai_approved', 'legacy_bootstrap')
           AND NEW.decision_version - 1 = OLD.decision_version
           AND (NEW.policy_version > OLD.policy_version
                OR (NEW.policy_version = OLD.policy_version
                    AND review_level_rank(NEW.review_level) > review_level_rank(OLD.review_level)
                    AND NEW.review_level <> 'automatic'
                    AND EXISTS (SELECT FROM work_publications wp
                                JOIN works w ON w.id = wp.work_id
                                JOIN principals pr ON pr.id = w.owner_id
                               WHERE wp.work_id = NEW.work_id AND pr.kind = 'bot'
                                 AND wp.min_review_level = NEW.review_level FOR SHARE OF wp)))
           AND EXISTS (SELECT FROM work_publications p WHERE p.work_id = NEW.work_id
                       AND p.policy_version = NEW.policy_version
                       AND p.intent_revision_id = NEW.revision_id
                       AND p.pointer_revision_id IS DISTINCT FROM NEW.revision_id) THEN
            RETURN NULL;
        END IF;
    END IF;
    RAISE EXCEPTION 'invalid pending work moderation transition'
        USING ERRCODE = '23514', CONSTRAINT = 'work_revision_moderation_pending_transition';
END
$$;

-- Preserve PUB-06 human re-review evidence checks, allow reopening a moderator approval when
-- the required level rises to admin, and refuse approving an admin-level rereview as non-admin.
-- The history check stays on the original 8 columns so raising review_level on a waiting row
-- never conflicts with append-only history rows written at the earlier level.
CREATE OR REPLACE FUNCTION check_work_rereview_evidence() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    decision work_revision_moderation;
    source_case uuid;
BEGIN
    IF TG_OP = 'INSERT' THEN
        RAISE EXCEPTION 'human re-review requires a prior human approval'
            USING ERRCODE = '23514', CONSTRAINT = 'work_human_rereview_transition';
    END IF;

    IF OLD.provenance_kind = 'policy_rereview' AND NEW.provenance_kind = 'policy_rereview' THEN
        IF (NEW.work_id, NEW.revision_id, NEW.decision_version, NEW.policy_version)
            <> (OLD.work_id, OLD.revision_id, OLD.decision_version, OLD.policy_version) THEN
            RAISE EXCEPTION 'human re-review identity changed on resubmission'
                USING ERRCODE = '23514', CONSTRAINT = 'work_human_rereview_transition';
        END IF;
    ELSIF NEW.provenance_kind = 'policy_rereview' THEN
        IF (OLD.moderation = 'approved' AND OLD.provenance_kind IN ('admin', 'moderator')
            AND (NEW.work_id, NEW.revision_id) = (OLD.work_id, OLD.revision_id)
            AND NEW.decision_version - 1 = OLD.decision_version
            AND (NEW.policy_version > OLD.policy_version
                 OR (NEW.policy_version = OLD.policy_version
                     AND OLD.provenance_kind = 'moderator'
                     AND EXISTS (SELECT FROM work_publications wp
                                 JOIN works w ON w.id = wp.work_id
                                 JOIN principals pr ON pr.id = w.owner_id
                                WHERE wp.work_id = NEW.work_id AND pr.kind = 'bot'
                                  AND wp.min_review_level = 'admin' FOR SHARE OF wp)
                     AND NEW.review_level = 'admin'
                     AND review_level_rank(NEW.review_level) > review_level_rank(OLD.review_level)))
            AND EXISTS (SELECT FROM work_publications p WHERE p.work_id = NEW.work_id
                        AND p.policy_version = NEW.policy_version
                        AND p.intent_revision_id = NEW.revision_id
                        AND p.pointer_revision_id IS DISTINCT FROM NEW.revision_id FOR SHARE)) IS NOT TRUE THEN
            RAISE EXCEPTION 'invalid human re-review predecessor'
                USING ERRCODE = '23514', CONSTRAINT = 'work_human_rereview_transition';
        END IF;
    ELSIF OLD.provenance_kind = 'policy_rereview' THEN
        IF (NEW.moderation IN ('approved', 'rejected') AND NEW.provenance_kind IN ('admin', 'moderator')
            AND NOT (OLD.review_level = 'admin' AND NEW.moderation = 'approved' AND NEW.provenance_kind <> 'admin')
            AND (NEW.work_id, NEW.revision_id) = (OLD.work_id, OLD.revision_id)
            AND NEW.decision_version - 1 = OLD.decision_version
            AND NEW.policy_version >= OLD.policy_version
            AND EXISTS (SELECT FROM work_publications p WHERE p.work_id = NEW.work_id
                        AND p.policy_version = NEW.policy_version
                        AND p.audience = 'public' AND p.lifecycle = 'active' FOR SHARE)) IS NOT TRUE THEN
            RAISE EXCEPTION 'invalid human re-review conclusion'
                USING ERRCODE = '23514', CONSTRAINT = 'work_human_rereview_transition';
        END IF;
    END IF;

    FOREACH decision IN ARRAY ARRAY[OLD::work_revision_moderation, NEW::work_revision_moderation] LOOP
        SELECT h.case_id INTO source_case FROM work_revision_decision_history h
         WHERE (h.work_id, h.revision_id, h.decision_version) =
               (decision.work_id, decision.revision_id, decision.decision_version)
           AND (h.moderation, h.policy_version, h.provenance_kind, h.policy_reason_code,
                h.needs_admin_cause, h.actor_id, h.moderator_grant_id, h.reason)
               IS NOT DISTINCT FROM
               (decision.moderation, decision.policy_version, decision.provenance_kind, decision.policy_reason_code,
                decision.needs_admin_cause, decision.admin_actor, decision.moderator_grant_id, decision.admin_reason)
           FOR SHARE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 're-review has missing or conflicting decision history'
                USING ERRCODE = '23514', CONSTRAINT = 'work_rereview_history_match';
        END IF;
    END LOOP;

    IF OLD.provenance_kind = 'policy_rereview' AND NEW.provenance_kind IN ('admin', 'moderator')
       AND NOT EXISTS (
           SELECT FROM moderation_cases c
             JOIN revisions r ON (r.work_id, r.id) = (c.work_id, c.revision_id)
            WHERE c.id = source_case AND c.subject_kind = 'work_revision' AND c.state = 'concluded'
              AND (c.work_id, c.revision_id, c.decision_version) =
                  (OLD.work_id, OLD.revision_id, OLD.decision_version)
              AND c.content_digest = r.content_hash
              AND c.concluded_by = NEW.admin_actor AND c.concluded_verdict = NEW.admin_verdict
              AND c.concluded_basis_kind = CASE NEW.provenance_kind WHEN 'admin' THEN 'admin' ELSE 'grant' END
              AND c.concluded_basis_grant_id IS NOT DISTINCT FROM NEW.moderator_grant_id FOR SHARE
       ) THEN
        RAISE EXCEPTION 'human re-review verdict has no matching concluded case'
            USING ERRCODE = '23514', CONSTRAINT = 'work_human_rereview_case';
    END IF;
    RETURN NULL;
END
$$;

-- Hard database invariant on the public pointer table (CHOICE-03 B).
-- A bot work or any work/revision requiring human review may only point to a revision with an
-- approved human decision of at least the required level.
CREATE FUNCTION check_publication_review_level() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    v_owner_kind text;
    v_work_level text;
    v_rev_mod text;
    v_rev_prov text;
    v_rev_verdict text;
    v_rev_level text;
    v_required smallint;
    v_granted smallint := 0;
BEGIN
    -- Serialize direct pointer writes with concurrent upgrades and decisions.
    SELECT min_review_level INTO v_work_level FROM work_publications
     WHERE work_id = NEW.work_id FOR SHARE;
    SELECT pr.kind INTO STRICT v_owner_kind FROM works w
      JOIN principals pr ON pr.id = w.owner_id WHERE w.id = NEW.work_id;

    v_required := review_level_rank(COALESCE(v_work_level, 'automatic'));
    IF v_owner_kind = 'bot' AND v_required < 1 THEN
        v_required := 1;
    END IF;

    SELECT m.moderation, m.provenance_kind, m.admin_verdict, m.review_level
      INTO v_rev_mod, v_rev_prov, v_rev_verdict, v_rev_level
      FROM work_revision_moderation m
     WHERE m.work_id = NEW.work_id AND m.revision_id = NEW.revision_id FOR SHARE;

    IF FOUND AND review_level_rank(v_rev_level) > v_required THEN
        v_required := review_level_rank(v_rev_level);
    END IF;

    IF v_required <= 0 THEN
        RETURN NEW;
    END IF;

    IF v_rev_mod = 'approved' THEN
        IF v_rev_prov = 'admin' AND v_rev_verdict = 'approve' THEN
            v_granted := 2;
        ELSIF v_rev_prov = 'moderator' AND v_rev_verdict = 'approve' THEN
            v_granted := 1;
        END IF;
    END IF;

    IF v_granted < v_required THEN
        RAISE EXCEPTION 'publication revision does not satisfy the required review level'
            USING ERRCODE = '23514', CONSTRAINT = 'publications_review_level_check';
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER publications_review_level_check
    BEFORE INSERT OR UPDATE ON publications
    FOR EACH ROW
    EXECUTE FUNCTION check_publication_review_level();
