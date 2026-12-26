//! Current identity of the people named by a Staff read. One statement serves a whole page.
use std::collections::HashMap;

use sqlx::{PgConnection, query_as};
use uuid::Uuid;

use crate::application::moderation::StaffPerson;
use crate::application::ports::StoreError;
use crate::application::profile::AvatarRef;
use crate::persistence::postgres::classify;

/// The standing a Staff read shows for principal `p`: `deleted`, `suspended` or `active`.
macro_rules! standing_sql {
    () => {
        "CASE WHEN EXISTS(SELECT FROM account_deletions d WHERE d.principal_id=p.id) THEN 'deleted'
              WHEN EXISTS(SELECT FROM principal_suspensions s WHERE s.principal_id=p.id AND s.lifted_at IS NULL) THEN 'suspended'
              ELSE 'active' END"
    };
}
pub(super) use standing_sql;

#[derive(sqlx::FromRow)]
struct PersonRow {
    id: Uuid,
    display_name: String,
    current_handle: Option<String>,
    avatar_id: Option<String>,
    standing: String,
}

#[derive(Default)]
pub struct People(HashMap<Uuid, StaffPerson>);

impl People {
    /// `None` for an event without an actor.
    pub fn get(&self, id: Option<Uuid>) -> Option<StaffPerson> {
        self.0.get(&id?).cloned()
    }
}

/// Call inside the transaction that admitted the Admin and read the rows, never from Product.
pub(crate) async fn load(
    conn: &mut PgConnection,
    ids: impl IntoIterator<Item = Option<Uuid>>,
) -> Result<People, StoreError> {
    let mut ids: Vec<Uuid> = ids.into_iter().flatten().collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(People::default());
    }
    let rows: Vec<PersonRow> = query_as(concat!(
        "SELECT p.id, p.display_name, h.current_handle, h.avatar_id, ",
        standing_sql!(),
        " AS standing FROM principals p LEFT JOIN author_profiles h ON h.principal_id = p.id
         WHERE p.id = ANY($1)"
    ))
    .bind(&ids)
    .fetch_all(conn)
    .await
    .map_err(classify)?;
    Ok(People(
        rows.into_iter()
            .map(|row| {
                let avatar = AvatarRef::resolve(row.avatar_id.as_deref());
                let (name, handle) = (row.display_name, row.current_handle);
                (
                    row.id,
                    StaffPerson::new(row.id, name, handle, avatar, row.standing),
                )
            })
            .collect(),
    ))
}
