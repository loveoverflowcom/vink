//! Runs the local taxonomy provider outside storage transactions.
use crate::application::taxonomy_provider::{self as provider, Scenario};
use crate::persistence::taxonomy_jobs as jobs;
use sqlx::PgPool;

pub async fn process_one(pool: &PgPool) -> Result<bool, jobs::Error> {
    let Some(ticket) = jobs::claim(pool).await? else {
        return Ok(false);
    };
    if let Some(req) = jobs::dispatch(pool, &ticket).await? {
        let scenario = serde_json::from_value(serde_json::Value::String(ticket.scenario.clone()))
            .map_err(|_| jobs::Error::Storage)?;
        let (result, bytes) = match req {
            Ok(req) => {
                let result = provider::simulate(&req, scenario, &ticket.manual_ids);
                if scenario == Scenario::Late {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                (result, req.bytes())
            }
            Err(code) => (
                provider::Reply {
                    dispatch: ticket.dispatch_id(),
                    outcome: Err(code),
                },
                0,
            ),
        };
        jobs::complete(pool, &ticket, result, bytes).await?;
    }
    Ok(true)
}
