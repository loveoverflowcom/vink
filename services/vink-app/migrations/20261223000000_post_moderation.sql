-- Existing terminal removals have no approved hide record.
ALTER TABLE comment_moderation_decisions
    DROP CONSTRAINT comment_moderation_decisions_action_check,
    ADD COLUMN hidden_content_hash bytea,
    ADD COLUMN hidden_approved_version bigint,
    ADD CONSTRAINT comment_moderation_post_action_check CHECK (action IN ('approve', 'reject', 'remove', 'hide', 'restore')),
    ADD CHECK ((action = 'hide') = (hidden_content_hash IS NOT NULL)
               AND (action = 'hide') = (hidden_approved_version IS NOT NULL)
               AND (hidden_approved_version IS NULL OR hidden_approved_version BETWEEN 1 AND version - 1)
               AND (hidden_content_hash IS NULL OR octet_length(hidden_content_hash) = 32));

-- A binary from before post-moderation must not re-approve a hidden version
-- through the ordinary comment decisions route during a rolling upgrade.
CREATE FUNCTION guard_hidden_comment_decision() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.action NOT IN ('hide','restore') AND EXISTS (
        SELECT FROM comment_moderation_decisions WHERE comment_id = NEW.comment_id
          AND version = NEW.version - 1 AND action = 'hide'
    ) THEN
        RAISE EXCEPTION 'hidden approval requires restore' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER comment_moderation_hidden_guard BEFORE INSERT ON comment_moderation_decisions
    FOR EACH ROW EXECUTE FUNCTION guard_hidden_comment_decision();
