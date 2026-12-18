//! Public read contract. Only recipient handles and display scores cross this boundary.
use crate::application::ports::StoreError;
use serde::Serialize;
use time::OffsetDateTime;

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("disabled")]
    Disabled,
    #[error("unavailable")]
    Unavailable,
    #[error("incomplete")]
    Incomplete,
    #[error("expired")]
    Expired,
    #[error("forbidden")]
    Forbidden,
    #[error("deleted")]
    Deleted,
    #[error("not_found")]
    Missing,
    #[error("stale_cursor")]
    StaleCursor,
    #[error("invalid_query")]
    Invalid,
}

#[derive(Serialize)]
pub struct CurrentScore {
    pub state: &'static str,
    pub score: i64,
    pub formula_version: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
    pub rating_rank: RatingRank,
}

/// The author's place on the open week of the rating board, counted among the authors that
/// board shows. `Unranked` is a proven absence from the visible top; `Unavailable` proves nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatingRank {
    Ranked(u8),
    Unranked,
    Unavailable,
}

impl RatingRank {
    pub fn state(self) -> &'static str {
        match self {
            Self::Ranked(_) => "ranked",
            Self::Unranked => "unranked",
            Self::Unavailable => "unavailable",
        }
    }
    pub fn position(self) -> Option<i32> {
        match self {
            Self::Ranked(position) => Some(i32::from(position)),
            Self::Unranked | Self::Unavailable => None,
        }
    }
}

impl Serialize for RatingRank {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let position = self.position();
        let mut s =
            serializer.serialize_struct("RatingRank", 1 + usize::from(position.is_some()))?;
        s.serialize_field("state", self.state())?;
        if let Some(position) = position {
            s.serialize_field("position", &position)?;
        }
        s.end()
    }
}

#[derive(Serialize)]
pub struct BoardPage {
    pub snapshot: String,
    pub board: &'static str,
    pub calendar: &'static str,
    pub period: i64,
    pub generation: i64,
    pub version: i32,
    pub formula_version: i32,
    pub eligibility_policy_version: i32,
    pub metric_version: i32,
    pub correction_revision: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub period_ends_at: OffsetDateTime,
    pub coverage: &'static str,
    pub entries: Vec<Entry>,
    pub next_cursor: Option<String>,
}
#[derive(Serialize)]
pub struct Entry {
    pub handle: String,
    pub pen_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<super::profile::AvatarRef>,
    #[serde(flatten)]
    pub value: BoardValue,
}
#[derive(Serialize)]
#[serde(untagged)]
pub enum BoardValue {
    Rating {
        score: i64,
    },
    Growth {
        growth_tenths: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        score: Option<i64>,
    },
}

#[cfg(test)]
mod tests {
    use super::RatingRank;
    use serde_json::json;

    #[test]
    fn rank_keeps_ranked_unranked_and_unavailable_apart() {
        for (rank, wire) in [
            (
                RatingRank::Ranked(12),
                json!({"state":"ranked","position":12}),
            ),
            (RatingRank::Unranked, json!({"state":"unranked"})),
            (RatingRank::Unavailable, json!({"state":"unavailable"})),
        ] {
            assert_eq!(serde_json::to_value(rank).unwrap(), wire);
        }
    }
}
