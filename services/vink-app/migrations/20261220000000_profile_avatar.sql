-- Preserve all legacy policy values. A profile has no preset until its owner sets one.
ALTER TABLE author_profiles
    ADD COLUMN avatar_id text CHECK (
        char_length(avatar_id) <= 64 AND avatar_id ~ '^[a-z0-9]+(-[a-z0-9]+)*$'
    ),
    ADD COLUMN avatar_notice_acknowledged boolean NOT NULL DEFAULT false,
    ADD COLUMN avatar_command_id uuid,
    ADD COLUMN avatar_command_digest bytea,
    ADD COLUMN avatar_accepted_version bigint,
    ADD CONSTRAINT avatar_receipt_complete CHECK (
        (avatar_command_id IS NULL AND avatar_command_digest IS NULL AND avatar_accepted_version IS NULL)
        OR (avatar_command_id IS NOT NULL AND avatar_command_digest IS NOT NULL
            AND octet_length(avatar_command_digest) = 32 AND avatar_accepted_version IS NOT NULL
            AND avatar_accepted_version BETWEEN 1 AND profile_version)
    );

-- Add one nullable fact after the existing columns. Unlinked and retired identities have none.
CREATE OR REPLACE VIEW public_author_attribution AS
SELECT p.id,
       CASE WHEN visibility.retired THEN 'Tài khoản đã xóa' ELSE p.display_name END AS display_name,
       CASE WHEN NOT visibility.retired AND visibility.ready THEN profile.current_handle END AS handle,
       visibility.retired,
       CASE WHEN NOT visibility.retired THEN p.display_name_search_key END AS display_name_search_key,
       CASE WHEN NOT visibility.retired AND visibility.ready AND profile.current_handle IS NOT NULL
            THEN profile.avatar_id END AS avatar_id
  FROM principals p
  LEFT JOIN author_profiles profile ON profile.principal_id = p.id
  LEFT JOIN social_retirements retirement ON retirement.principal_id = p.id
 CROSS JOIN LATERAL (SELECT retirement.principal_id IS NOT NULL OR
                            (profile.principal_id IS NOT NULL AND profile.current_handle IS NULL)
                            AS retired,
                            (SELECT ready FROM author_handle_rollout WHERE singleton) AS ready) visibility;
