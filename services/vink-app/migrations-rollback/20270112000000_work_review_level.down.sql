-- Schema backout of 20270112000000_work_review_level. Refused once any non-automatic review
-- level has been recorded so monotonic review-level requirements cannot be silently dropped.
BEGIN;

LOCK TABLE publications, work_publications, work_revision_moderation,
    work_revision_decision_history IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
    IF EXISTS (SELECT FROM work_publications WHERE min_review_level <> 'automatic')
       OR EXISTS (SELECT FROM work_revision_moderation WHERE review_level <> 'automatic')
       OR EXISTS (SELECT FROM work_revision_decision_history WHERE review_level <> 'automatic') THEN
        RAISE EXCEPTION 'rollback would drop recorded non-automatic work review levels';
    END IF;
END
$$;

DROP TRIGGER publications_review_level_check ON publications;
DROP FUNCTION check_publication_review_level();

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
            AND NEW.policy_version > OLD.policy_version
            AND EXISTS (SELECT FROM work_publications p WHERE p.work_id = NEW.work_id
                        AND p.policy_version = NEW.policy_version
                        AND p.intent_revision_id = NEW.revision_id
                        AND p.pointer_revision_id IS DISTINCT FROM NEW.revision_id FOR SHARE)) IS NOT TRUE THEN
            RAISE EXCEPTION 'invalid human re-review predecessor'
                USING ERRCODE = '23514', CONSTRAINT = 'work_human_rereview_transition';
        END IF;
    ELSIF OLD.provenance_kind = 'policy_rereview' THEN
        IF (NEW.moderation IN ('approved', 'rejected') AND NEW.provenance_kind IN ('admin', 'moderator')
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
           AND NEW.policy_version > OLD.policy_version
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

ALTER TABLE work_revision_moderation
    DROP CONSTRAINT work_revision_moderation_pending_check,
    ADD CONSTRAINT work_revision_moderation_pending_check CHECK (
        CASE WHEN moderation = 'pending' THEN
            (decision_version = 1 OR (decision_version >= 3 AND policy_version > 1))
            AND provenance_kind IS NULL AND policy_reason_code IS NULL
            AND needs_admin_cause IS NULL AND admin_actor IS NULL
            AND admin_verdict IS NULL AND admin_reason IS NULL AND moderator_grant_id IS NULL
        ELSE provenance_kind IS NOT NULL
            AND (provenance_kind NOT IN ('admin', 'moderator') OR admin_verdict IS NOT NULL)
        END
    );

DROP TRIGGER work_revision_moderation_review_level_monotonic ON work_revision_moderation;
DROP FUNCTION reject_revision_review_level_downgrade();
DROP TRIGGER work_publications_min_review_level_monotonic ON work_publications;
DROP FUNCTION reject_work_review_level_downgrade();

ALTER TABLE work_revision_decision_history DROP COLUMN review_level;
ALTER TABLE work_revision_moderation DROP COLUMN review_level;
ALTER TABLE work_publications DROP COLUMN min_review_level;

DROP FUNCTION review_level_rank(text);

DELETE FROM _sqlx_migrations WHERE version = 20270112000000;
COMMIT;
