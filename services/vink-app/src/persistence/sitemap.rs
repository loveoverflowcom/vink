//! Only the identity and public label of each live public projection leaves PostgreSQL.
use super::{PgStore, error::classify};
use crate::application::ports::StoreError;

#[derive(Clone, Copy)]
pub enum SitemapSection {
    Works,
    Profiles,
    Tags,
    Collections,
    Sketches,
}

impl PgStore {
    pub async fn sitemap_keys(
        &self,
        section: SitemapSection,
        limit: i64,
    ) -> Result<Vec<(String, String)>, StoreError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        sqlx::query("SET LOCAL statement_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        let sql = match section {
            SitemapSection::Works => {
                "SELECT p.work_id::text, r.title FROM readable_work_publications p
                 JOIN revisions r ON (r.work_id,r.id)=(p.work_id,p.revision_id)
                 ORDER BY p.work_id LIMIT $1"
            }
            SitemapSection::Profiles => {
                "SELECT a.handle, a.handle FROM public_author_attribution a
                 JOIN author_handle_names n ON n.principal_id = a.id AND n.handle = a.handle
                 ORDER BY n.handle LIMIT $1"
            }
            SitemapSection::Tags => {
                "SELECT id::text, label FROM tags WHERE status = 'active' ORDER BY id LIMIT $1"
            }
            SitemapSection::Sketches => {
                "SELECT id::text, slug FROM sketch_cards ORDER BY id LIMIT $1"
            }
            SitemapSection::Collections => {
                "SELECT id::text, name FROM public_personal_collections c ORDER BY c.id LIMIT $1"
            }
        };
        let keys = sqlx::query_as(sql)
            .bind(limit)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        Ok(keys)
    }
}

/// Lightweight document reads. Never select a draft, document body, pending name or list row.
impl PgStore {
    pub async fn public_sketch_slug(&self, id: uuid::Uuid) -> Result<Option<String>, StoreError> {
        sqlx::query_scalar("SELECT slug FROM sketch_cards WHERE id=$1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(classify)
    }

    pub async fn public_work_title(&self, id: uuid::Uuid) -> Result<Option<String>, StoreError> {
        sqlx::query_scalar(
            "SELECT r.title FROM readable_work_publications p
          JOIN revisions r ON (r.work_id,r.id)=(p.work_id,p.revision_id) WHERE p.work_id=$1",
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await
        .map_err(classify)
    }
    pub async fn public_collection_name(
        &self,
        id: uuid::Uuid,
    ) -> Result<Option<String>, StoreError> {
        sqlx::query_scalar("SELECT name FROM public_personal_collections WHERE id=$1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(classify)
    }
    pub async fn tag_key(&self, id: uuid::Uuid) -> Result<Option<String>, StoreError> {
        // Each Unicode name is permanently bound. The catalog owner resolves merges and retirement.
        sqlx::query_scalar("SELECT slug FROM tags WHERE id=$1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(classify)
    }
    pub async fn public_handle_target(
        &self,
        name: &str,
        direction: Option<crate::domain::follow::FollowDirection>,
    ) -> Result<Option<(Option<String>, bool)>, StoreError> {
        super::handle::ready(self.pool()).await?;
        let row: Option<(
            Option<String>,
            sqlx::types::Json<crate::domain::profile::ProfilePolicies>,
        )> = sqlx::query_as(
            "SELECT a.handle, s.policies FROM author_handle_names n
              JOIN author_profiles s USING(principal_id)
              JOIN public_author_attribution a ON a.id=s.principal_id WHERE n.handle=$1",
        )
        .bind(name)
        .fetch_optional(self.pool())
        .await
        .map_err(classify)?;
        Ok(row.map(|(current, policy)| {
            (
                current,
                direction.is_none_or(|d| crate::domain::follow::can_read_list(policy.0, d, false)),
            )
        }))
    }
}
