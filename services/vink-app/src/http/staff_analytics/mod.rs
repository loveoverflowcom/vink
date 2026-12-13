//! `GET /api/v1/staff/analytics/overview` (#1029, Epic #971; ANL-01..12; VDR-ADMIN-ANALYTICS@r1
//! PENDING; ADM-01@r3).
//!
//! Admission is the Staff router's: a Staff-purpose session and a current admin seat, re-read on
//! every request ([`StaffAdmin`]), `Cache-Control: no-store`. A refused admission refuses the
//! whole response; once admitted, each block is built on its own, so a failing source changes
//! only its block. One module per block lets the source slices (#1031–#1035) work side by side.
//! The search block reads the samples `vink-app serve` flushes itself (#1035), not the job's.
//!
//! Analytics reads go through at most [`StaffAnalytics::READ_SLOTS`] permits on the App's
//! existing pool, so they never hold more than two connections and add none to its budget. A
//! read that waits too long for a permit, the pool or the database publishes its block as
//! `unavailable` with a finite reason. `VINK_STAFF_ANALYTICS=disabled` stops serving numbers
//! without reading the database.

mod accounts;
mod content;
mod dto;
mod groups;
mod members;
mod responses;
mod search;
mod views;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, State, rejection::QueryRejection};
use axum::{Router, routing::get};
use serde::Deserialize;
use time::OffsetDateTime;
use tokio::sync::Semaphore;

pub(crate) use dto::*;

use super::wire::Wired;
use super::{ApiError, AppState, StaffAdmin};

use crate::domain::analytics::period::Period;
use crate::persistence::analytics::accounts::AccountsRead;
use crate::persistence::analytics::{self, Failure};
use content::ContentInput;
use members::ContributorsInput;
use responses::ResponsesInput;
use search::SearchInput;
use views::ViewsInput;

/// How long a read waits for one of the analytics permits.
const PERMIT_WAIT: Duration = Duration::from_secs(1);
/// The bound of one block's read: pool acquisition, statements and commit.
const READ_BOUND: Duration = Duration::from_secs(3);
/// `statement_timeout` of each analytics statement.
const STATEMENT_TIMEOUT_MS: u32 = 2_000;

/// The Staff analytics read's configuration and its two read permits.
#[derive(Clone, Debug)]
pub struct StaffAnalytics {
    serving: bool,
    traffic_url: Option<Arc<str>>,
    permits: Arc<Semaphore>,
    clock: Option<OffsetDateTime>,
}

impl Default for StaffAnalytics {
    fn default() -> Self {
        Self::new(true, None)
    }
}

impl StaffAnalytics {
    /// Concurrent analytics reads, each on one connection of the App's pool.
    pub const READ_SLOTS: usize = 2;

    /// `serving`: `VINK_STAFF_ANALYTICS`; `traffic_url`: `VINK_STAFF_ANALYTICS_TRAFFIC_URL`,
    /// already validated by the configuration.
    pub fn new(serving: bool, traffic_url: Option<String>) -> Self {
        Self {
            serving,
            traffic_url: traffic_url.map(Arc::from),
            permits: Arc::new(Semaphore::new(Self::READ_SLOTS)),
            clock: None,
        }
    }

    /// Fewer read permits (tests of a saturated read); never more than [`Self::READ_SLOTS`].
    pub fn with_read_slots(mut self, slots: usize) -> Self {
        self.permits = Arc::new(Semaphore::new(slots.min(Self::READ_SLOTS)));
        self
    }

    /// A fixed request clock instead of the system's (tests on a dated fixture).
    pub fn at(mut self, now: OffsetDateTime) -> Self {
        self.clock = Some(now);
        self
    }

    fn now(&self) -> OffsetDateTime {
        self.clock.unwrap_or_else(OffsetDateTime::now_utc)
    }
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/analytics/overview", get(overview))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OverviewParams {
    period: Option<String>,
}

async fn overview(
    State(state): State<AppState>,
    _admin: StaffAdmin,
    params: Result<Query<OverviewParams>, QueryRejection>,
) -> Result<Wired<OverviewDto>, ApiError> {
    let invalid = || ApiError::Validation {
        field: "period",
        message: "expected period=today, 7d or 30d".into(),
    };
    let Query(params) = params.map_err(|_| invalid())?;
    let period_dto = params
        .period
        .as_deref()
        .and_then(PeriodDto::parse)
        .ok_or_else(invalid)?;
    let analytics = &state.staff_analytics;
    let now = analytics.now();
    let period = Period::resolve(period_dto.kind(), now).ok_or(ApiError::Internal)?;
    let range = views::read_range(period).ok_or(ApiError::Internal)?;
    let pool = state.vink.store().pool();
    // One block at a time: a request never holds both permits.
    let views_input = match read_block(analytics, "views", || {
        analytics::read_views(pool, range, STATEMENT_TIMEOUT_MS)
    })
    .await
    {
        Read::Off => ViewsInput::Off,
        Read::Failed(reason) => ViewsInput::Failed(reason),
        Read::Done(read) => ViewsInput::Read(read),
    };
    let windows = content::windows(period);
    let content_input = match read_block(analytics, "content", || {
        analytics::read_content(pool, &windows, STATEMENT_TIMEOUT_MS)
    })
    .await
    {
        Read::Off => ContentInput::Off,
        Read::Failed(reason) => ContentInput::Failed(reason),
        Read::Done(read) => ContentInput::Read(read),
    };
    let responses_input = match read_block(analytics, "responses", || {
        analytics::responses::read_responses(pool, range, STATEMENT_TIMEOUT_MS)
    })
    .await
    {
        Read::Off => ResponsesInput::Off,
        Read::Failed(reason) => ResponsesInput::Failed(reason),
        Read::Done(read) => ResponsesInput::Read(read),
    };
    let contributors_input = match read_block(analytics, "contributors", || {
        analytics::contributors::read_contributors(pool, STATEMENT_TIMEOUT_MS)
    })
    .await
    {
        Read::Off => ContributorsInput::Off,
        Read::Failed(reason) => ContributorsInput::Failed(reason),
        Read::Done(read) => ContributorsInput::Read(read),
    };
    let search_days = views::days_of(period).ok_or(ApiError::Internal)?;
    let search_input = match read_block(analytics, "search", || {
        analytics::search::read_search(pool, search_days, STATEMENT_TIMEOUT_MS)
    })
    .await
    {
        Read::Off => SearchInput::Off,
        Read::Failed(reason) => SearchInput::Failed(reason),
        Read::Done(read) => SearchInput::Read(read),
    };
    let accounts_input = read_block(analytics, "identity_accounts", || {
        analytics::accounts::read(pool, STATEMENT_TIMEOUT_MS)
    })
    .await;
    let inputs = Inputs {
        accounts: &accounts_input,
        views: &views_input,
        content: &content_input,
        responses: &responses_input,
        contributors: &contributors_input,
        search: &search_input,
    };
    Ok(Wired(overview_dto(
        period_dto,
        period,
        inputs,
        analytics.traffic_url.as_deref(),
        now,
    )))
}

/// What one block's read obtained.
enum Read<T> {
    Off,
    Failed(ReasonDto),
    Done(T),
}

/// Read one block under one permit; a failure becomes the block's reason.
async fn read_block<T, F>(
    analytics: &StaffAnalytics,
    block: &'static str,
    read: impl FnOnce() -> F,
) -> Read<T>
where
    F: std::future::Future<Output = Result<T, Failure>>,
{
    if !analytics.serving {
        return Read::Off;
    }
    let permit = tokio::time::timeout(PERMIT_WAIT, analytics.permits.clone().acquire_owned()).await;
    let Ok(Ok(_permit)) = permit else {
        tracing::warn!(block, reason = "read_capacity", "analytics read refused");
        return Read::Failed(ReasonDto::ReadCapacity);
    };
    let (reason, label) = match tokio::time::timeout(READ_BOUND, read()).await {
        Ok(Ok(read)) => return Read::Done(read),
        Ok(Err(Failure::Timeout)) | Err(_) => (ReasonDto::ReadTimeout, "read_timeout"),
        Ok(Err(_)) => (ReasonDto::ReadFailed, "read_failed"),
    };
    tracing::warn!(block, reason = label, "analytics read failed");
    Read::Failed(reason)
}

/// What each block's read obtained.
#[derive(Clone, Copy)]
struct Inputs<'a> {
    accounts: &'a Read<AccountsRead>,
    views: &'a ViewsInput,
    content: &'a ContentInput,
    responses: &'a ResponsesInput,
    contributors: &'a ContributorsInput,
    search: &'a SearchInput,
}

/// The response for `period`, given what the block reads obtained.
fn overview_dto(
    period_dto: PeriodDto,
    period: Period,
    inputs: Inputs<'_>,
    traffic_url: Option<&str>,
    now: OffsetDateTime,
) -> OverviewDto {
    let (first, last) = match period {
        Period::Whole(range) => (range.first(), range.last()),
        Period::Today(today) => (today, today),
    };
    let previous = match period.previous() {
        Some(Period::Whole(range)) => Some(range),
        _ => None,
    };
    OverviewDto {
        period: period_dto,
        first_day: day(first),
        last_day: day(last),
        previous_first_day: previous.map(|range| day(range.first())),
        previous_last_day: previous.map(|range| day(range.last())),
        views: views::block(period, inputs.views, now),
        content: content::block(period, inputs.content, now),
        responses: responses::block(period, inputs.responses, now),
        members: members::block(
            period,
            accounts::count(period, inputs.accounts, now),
            inputs.contributors,
            now,
        ),
        search: search::block(period, inputs.search, now),
        traffic: TrafficLinkDto {
            dashboard_url: traffic_url.map(str::to_owned),
        },
    }
}

#[cfg(test)]
mod tests;
