//! Public, no-store representations used by the three open board views.
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Score {
    pub score: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Row {
    pub handle: String,
    pub pen_name: String,
    #[serde(default)]
    pub avatar: Option<super::profile::AvatarRef>,
    pub score: i64,
    pub growth_tenths: Option<i64>,
}

#[cfg(any(feature = "browser", test))]
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Page {
    pub snapshot: String,
    pub board: String,
    pub calendar: String,
    pub period_ends_at: String,
    pub entries: Vec<Row>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "browser"),
    allow(
        dead_code,
        reason = "SSR renders the initial state before the browser read"
    )
)]
pub(crate) enum Fault {
    Network,
    Unavailable,
    Disabled,
    Hidden,
    Incomplete,
    Stale,
}

#[cfg(any(feature = "browser", test))]
impl Fault {
    pub fn from_response(status: u16, state: &str) -> Self {
        match (status, state) {
            (403, _) | (404, _) | (410, _) => Self::Hidden,
            (503, "disabled") => Self::Disabled,
            (409, "incomplete") => Self::Incomplete,
            (409, "stale_cursor") => Self::Stale,
            _ => Self::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reputation_consumer_reads_the_provider_fixtures() {
        let score: Score = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/reputation-score.json"
        ))
        .unwrap();
        assert_eq!(score.score, 1_000);
        for (raw, metric) in [
            (
                include_str!(
                    "../../../../services/vink-app/contracts/http/v1/fixtures/reputation-rating.json"
                ),
                "rating",
            ),
            (
                include_str!(
                    "../../../../services/vink-app/contracts/http/v1/fixtures/reputation-growth.json"
                ),
                "growth",
            ),
        ] {
            let page: Page = serde_json::from_str(raw).unwrap();
            assert_eq!(page.board, metric);
            assert!(!page.snapshot.is_empty());
            assert_eq!(page.calendar, "week");
            assert!(vink_intl::utc_instant(&page.period_ends_at).is_some());
            assert_eq!(page.next_cursor.is_none(), metric == "growth");
            assert_eq!(page.entries.len(), 1);
            assert_eq!(page.entries[0].growth_tenths.is_some(), metric == "growth");
        }
        for (status, state, result) in [
            (503, "disabled", Fault::Disabled),
            (503, "unavailable", Fault::Unavailable),
            (409, "incomplete", Fault::Incomplete),
            (409, "stale_cursor", Fault::Stale),
            (403, "forbidden", Fault::Hidden),
            (404, "not_found", Fault::Hidden),
            (410, "deleted", Fault::Hidden),
        ] {
            assert_eq!(Fault::from_response(status, state), result);
        }
    }
}
