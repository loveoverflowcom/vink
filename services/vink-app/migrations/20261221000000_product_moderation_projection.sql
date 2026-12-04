-- Product read projection. Commands still resolve and lock their own authority.
CREATE INDEX moderation_grants_live_grantee ON moderation_grants (grantee_kind, grantee_id)
    WHERE NOT revoked;
CREATE INDEX moderation_members_by_principal ON moderation_group_members (principal_id, group_id);

CREATE FUNCTION product_moderation(subject uuid)
RETURNS TABLE (works boolean, comments boolean, global_grant boolean)
LANGUAGE sql STABLE AS $$
    WITH grantees(kind, id) AS (
        SELECT 'principal', subject
        UNION ALL
        SELECT 'group', group_id FROM moderation_group_members WHERE principal_id = subject
    ), live AS (
        SELECT g.capability, g.scope_kind
        FROM grantees JOIN moderation_grants g ON (g.grantee_kind, g.grantee_id) = (grantees.kind, grantees.id)
        -- Root, preview and reply reads share one transaction and expiry cutoff.
        WHERE NOT g.revoked AND (g.expires_at IS NULL OR g.expires_at > CURRENT_TIMESTAMP)
        UNION ALL
        SELECT 'comments', 'global' FROM discussion_moderator_grants
        WHERE principal_id = subject AND revoked_at IS NULL
    )
    SELECT coalesce(bool_or(capability = 'works'), false),
           coalesce(bool_or(capability = 'comments'), false),
           coalesce(bool_or(scope_kind = 'global'), false)
    FROM live
    WHERE NOT EXISTS (SELECT FROM principal_suspensions WHERE principal_id = subject AND lifted_at IS NULL)
      AND NOT EXISTS (SELECT FROM account_deletions WHERE principal_id = subject)
$$;

-- OP-04 option A. Only this policy chooses the public badge's scope.
CREATE FUNCTION public_moderator_badge(subject uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT global_grant FROM product_moderation(subject)
$$;
