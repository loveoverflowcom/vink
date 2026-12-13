use super::*;
use crate::domain::analytics::period::DayRange;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Created {
    days: Vec<Day>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Day {
    day: String,
    count: u64,
}

impl IdentityClient {
    pub(crate) async fn accounts_created(&self, range: DayRange) -> Result<Vec<i64>, CallError> {
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        let until = range.last().next_day().ok_or(malformed)?;
        let path = format!(
            "/identity/v1/statistics/accounts-created?from={}&until={until}",
            range.first()
        );
        let (status, media, bytes) = self.call(Method::GET, &path, Vec::new()).await?;
        if status != StatusCode::OK {
            return Err(CallError::Unavailable(Failure::UnexpectedStatus));
        }
        decode(range, media.ok_or(malformed)?, &bytes).ok_or(malformed)
    }
}

pub(super) fn decode(range: DayRange, media: RpcCodec, bytes: &[u8]) -> Option<Vec<i64>> {
    let days = match media {
        RpcCodec::Json => serde_json::from_slice::<Created>(bytes).ok()?.days,
        RpcCodec::Protobuf => rpc_pb::AccountsCreatedResponse::decode(bytes)
            .ok()?
            .days
            .into_iter()
            .map(|row| {
                Some(Day {
                    day: row.day,
                    count: row.count?,
                })
            })
            .collect::<Option<_>>()?,
    };
    if days.len() != range.days() as usize {
        return None;
    }
    range
        .iter()
        .zip(days)
        .map(|(date, row)| {
            (row.day == date.to_string()).then_some(())?;
            i64::try_from(row.count).ok()
        })
        .collect()
}
