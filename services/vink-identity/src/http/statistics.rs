//! ANL-M-10. No account identifier crosses the socket.
use super::*;
use axum::extract::Query;
use time::Date;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Window {
    from: String,
    until: String,
}

#[derive(serde::Serialize)]
struct Day {
    day: String,
    count: u64,
}

#[derive(serde::Serialize)]
struct Created {
    days: Vec<Day>,
}

pub(super) async fn created(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    query: Result<Query<Window>, axum::extract::rejection::QueryRejection>,
) -> Response {
    wire::respond(&headers, async |format| {
        let invalid = ContractError::MalformedRequest;
        let Query(window) = query.map_err(|_| invalid)?;
        let parse = |s: &str| {
            Date::parse(s, time::macros::format_description!("[year]-[month]-[day]"))
                .ok()
                .filter(|day| day.year() > 0 && day.to_string() == s)
                .ok_or(invalid)
        };
        let from = parse(&window.from)?;
        let until = parse(&window.until)?;
        if !(1..=90).contains(&(until - from).whole_days()) {
            return Err(invalid);
        }
        // One MVCC snapshot, including registrations later disabled. Explicit zero days
        // distinguish an empty day from a truncated answer.
        let rows: Vec<(Date, i64)> = sqlx::query_as(
            "WITH totals AS (
                SELECT (created_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date AS day, count(*) AS n
                FROM accounts
                WHERE created_at >= ($1::date::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh')
                  AND created_at < ($2::date::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh')
                GROUP BY 1
             )
             SELECT $1::date + i, coalesce(n, 0)
             FROM generate_series(0, $2::date - $1::date - 1) AS i
             LEFT JOIN totals ON day = $1::date + i ORDER BY i",
        )
        .bind(from)
        .bind(until)
        .fetch_all(&state.inner.pool)
        .await
        .map_err(|_| ContractError::DependencyUnavailable)?;
        let days = rows
            .into_iter()
            .map(|(day, count)| Day {
                day: day.to_string(),
                count: count as u64,
            })
            .collect();
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &Created { days },
            |response| rpc_pb::AccountsCreatedResponse {
                days: response
                    .days
                    .iter()
                    .map(|row| rpc_pb::accounts_created_response::Day {
                        day: row.day.clone(),
                        count: Some(row.count),
                    })
                    .collect(),
            },
        ))
    })
    .await
}
