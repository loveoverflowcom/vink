//! The App executes only refreshes requested by the analytics worker. This keeps
//! the socket, UID check and call deadline with the existing Identity caller.
use crate::identity::IdentityClient;
use crate::persistence::analytics::{Failure, accounts};
use sqlx::PgPool;

pub async fn refresh(pool: &PgPool, client: Option<&IdentityClient>) -> Result<(), Failure> {
    if let Some(claim) = accounts::claim(pool).await? {
        let counts = match client {
            Some(client) => client.accounts_created(claim.range()).await.ok(),
            None => None,
        };
        if counts.is_none() {
            tracing::warn!("analytics account totals unavailable");
        }
        claim.finish(pool, counts).await?;
    }
    Ok(())
}

pub async fn run(pool: PgPool, client: Option<IdentityClient>) {
    loop {
        if let Err(failure) = refresh(&pool, client.as_ref()).await {
            tracing::warn!(%failure, "analytics account refresh failed");
        }
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
    }
}
