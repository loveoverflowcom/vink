//! Only the URL key of each live public projection leaves PostgreSQL.
use super::{PgStore, postgres::classify};
use crate::application::ports::StoreError;

#[derive(Clone, Copy)]
pub(crate) enum SitemapSection {
    Works,
    Profiles,
    Tags,
    Collections,
}

impl PgStore {
    pub(crate) async fn sitemap_keys(
        &self,
        section: SitemapSection,
        limit: i64,
    ) -> Result<Vec<String>, StoreError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        sqlx::query("SET LOCAL statement_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        let sql = match section {
            SitemapSection::Works => {
                "SELECT work_id::text FROM readable_work_publications p ORDER BY p.work_id LIMIT $1"
            }
            SitemapSection::Profiles => {
                "SELECT a.handle FROM public_author_attribution a
                 JOIN author_handle_names n ON n.principal_id = a.id AND n.handle = a.handle
                 ORDER BY n.handle LIMIT $1"
            }
            SitemapSection::Tags => {
                "SELECT slug FROM tags WHERE status = 'active' ORDER BY id LIMIT $1"
            }
            SitemapSection::Collections => {
                "SELECT id::text FROM public_personal_collections c ORDER BY c.id LIMIT $1"
            }
        };
        let keys = sqlx::query_scalar(sql)
            .bind(limit)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        Ok(keys)
    }
}
