-- Add nullable account_kind at the end of public_author_attribution (#1288, EPIC #1269).
-- Retired identities expose NULL so deletion never discloses whether the account was a bot.
CREATE OR REPLACE VIEW public_author_attribution AS
SELECT p.id,
       CASE WHEN visibility.retired THEN 'Tài khoản đã xóa' ELSE p.display_name END AS display_name,
       CASE WHEN NOT visibility.retired AND visibility.ready THEN profile.current_handle END AS handle,
       visibility.retired,
       CASE WHEN NOT visibility.retired THEN p.display_name_search_key END AS display_name_search_key,
       CASE WHEN NOT visibility.retired AND visibility.ready AND profile.current_handle IS NOT NULL
            THEN profile.avatar_id END AS avatar_id,
       CASE WHEN NOT visibility.retired THEN p.kind END AS account_kind
  FROM principals p
  LEFT JOIN author_profiles profile ON profile.principal_id = p.id
  LEFT JOIN social_retirements retirement ON retirement.principal_id = p.id
 CROSS JOIN LATERAL (SELECT retirement.principal_id IS NOT NULL OR
                            (profile.principal_id IS NOT NULL AND profile.current_handle IS NULL)
                            AS retired,
                            (SELECT ready FROM author_handle_rollout WHERE singleton) AS ready) visibility;
