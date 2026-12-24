//! Private v1 saved memberships. No public representation depends on these DTOs.
use axum::{
    Router,
    extract::{Path, RawQuery, State, rejection::PathRejection},
    http::{HeaderMap, Method},
    routing::get,
};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

use super::proto::{common_pb, saved_works_pb};
use super::wire::{FromProto, ToProto, WireBody, Wired};
use super::{Actor, ApiError, AppState, contract::AuthorProjection, drafts::decode};
use crate::{
    application::saved_works::{ListItem, SavedWorksError},
    domain::{
        ids::{PrincipalId, WorkId},
        saved_work::{SaveError, SaveIntent, SavedGeneration, SavedWork},
    },
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/me/recent-reads",
            get(recent)
                .post(record)
                .layer(axum::extract::DefaultBodyLimit::max(1024)),
        )
        .route("/me/saved-works", get(list))
        .route("/me/saved-works/{work_id}", get(state).put(set).delete(set))
        .route_layer(axum::middleware::from_fn(super::wire::negotiate))
}

#[derive(Serialize)]
struct Membership {
    saved: bool,
    generation: i64,
}

impl From<SavedWork> for Membership {
    fn from(pair: SavedWork) -> Self {
        Self {
            saved: pair.saved_at().is_some(),
            generation: pair.generation().get(),
        }
    }
}

#[derive(Serialize)]
struct Page {
    items: Vec<Item>,
    next_cursor: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Item {
    Readable {
        work_id: Uuid,
        generation: i64,
        #[serde(with = "time::serde::rfc3339")]
        saved_at: OffsetDateTime,
        title: String,
        form: Option<String>,
        #[serde(with = "time::serde::rfc3339")]
        published_at: OffsetDateTime,
        excerpt: Option<String>,
        author: AuthorProjection,
    },
    Hidden {
        work_id: Uuid,
        generation: i64,
    },
    AuthorDeleted {
        work_id: Uuid,
        generation: i64,
        author: AuthorProjection,
        #[serde(
            with = "time::serde::rfc3339::option",
            skip_serializing_if = "Option::is_none"
        )]
        first_published_at: Option<OffsetDateTime>,
    },
}

impl From<ListItem> for Item {
    fn from(item: ListItem) -> Self {
        match item {
            ListItem::Readable {
                work_id,
                generation,
                saved_at,
                title,
                form,
                published_at,
                excerpt,
                author,
            } => Self::Readable {
                work_id,
                generation,
                saved_at,
                title,
                form,
                published_at,
                excerpt,
                author: AuthorProjection::from(&author),
            },
            ListItem::Hidden {
                work_id,
                generation,
            } => Self::Hidden {
                work_id,
                generation,
            },
            ListItem::AuthorDeleted {
                work_id,
                generation,
                author,
                first_published_at,
            } => Self::AuthorDeleted {
                work_id,
                generation,
                author: AuthorProjection::from(&author),
                first_published_at,
            },
        }
    }
}

impl ToProto for Membership {
    type Proto = saved_works_pb::SavedWorkState;
    fn to_proto(&self) -> Self::Proto {
        saved_works_pb::SavedWorkState {
            saved: self.saved,
            generation: self.generation,
        }
    }
}

impl ToProto for Page {
    type Proto = saved_works_pb::SavedWorksPage;
    fn to_proto(&self) -> Self::Proto {
        use saved_works_pb::saved_work_row::Kind;
        let unreadable = |work_id: &Uuid, generation: &i64| saved_works_pb::UnreadableSavedWork {
            work_id: work_id.to_string(),
            generation: *generation,
            author: None,
            first_published_at_rfc3339: None,
        };
        saved_works_pb::SavedWorksPage {
            items: self
                .items
                .iter()
                .map(|item| saved_works_pb::SavedWorkRow {
                    kind: Some(match item {
                        Item::Readable {
                            work_id,
                            generation,
                            saved_at,
                            title,
                            form,
                            published_at,
                            excerpt,
                            author,
                        } => Kind::Readable(saved_works_pb::ReadableSavedWork {
                            work_id: work_id.to_string(),
                            generation: *generation,
                            saved_at_rfc3339: super::proto::rfc3339(*saved_at),
                            title: title.clone(),
                            form: form.clone(),
                            published_at_rfc3339: Some(super::proto::rfc3339(*published_at)),
                            excerpt: excerpt.clone(),
                            author: Some(common_pb::AuthorProjection::from(author)),
                        }),
                        Item::Hidden {
                            work_id,
                            generation,
                        } => Kind::Hidden(unreadable(work_id, generation)),
                        Item::AuthorDeleted {
                            work_id,
                            generation,
                            author,
                            first_published_at,
                        } => Kind::AuthorDeleted(saved_works_pb::UnreadableSavedWork {
                            author: Some(common_pb::AuthorProjection::from(author)),
                            first_published_at_rfc3339: first_published_at
                                .map(super::proto::rfc3339),
                            ..unreadable(work_id, generation)
                        }),
                    }),
                })
                .collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

fn invalid(field: &'static str) -> ApiError {
    ApiError::Validation {
        field,
        message: format!("invalid {field}"),
    }
}

impl From<SavedWorksError> for ApiError {
    fn from(error: SavedWorksError) -> Self {
        match error {
            SavedWorksError::Store(e) => e.into(),
            SavedWorksError::InvalidCursor => invalid("cursor"),
            SavedWorksError::WrongPrincipal => Self::Forbidden,
            SavedWorksError::Decision(e) => match e {
                SaveError::Suspended => Self::PrincipalSuspended,
                SaveError::NotReadable => Self::NotFound,
                SaveError::Stale { current } => Self::SavedWorkConflict(current.get()),
                SaveError::LimitReached => Self::SavedWorksLimitReached,
                SaveError::WrongKey | SaveError::GenerationExhausted => Self::Internal,
            },
        }
    }
}

fn work_id(path: Result<Path<String>, PathRejection>) -> Result<WorkId, ApiError> {
    path.ok()
        .and_then(|Path(raw)| WorkId::parse(&raw))
        .ok_or(ApiError::NotFound)
}

fn parameter(raw: RawQuery, allowed: &'static str) -> Result<Option<String>, ApiError> {
    let raw = raw.0.as_deref().unwrap_or_default();
    if raw.is_empty() {
        return Ok(None);
    }
    if raw.len() > 512 {
        return Err(invalid("query"));
    }
    let mut result = None;
    for part in raw.split('&') {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        if allowed.is_empty() || decode(key)? != allowed {
            return Err(invalid("query"));
        }
        if result.is_some() || value.is_empty() {
            return Err(invalid(allowed));
        }
        result = Some(decode(value).map_err(|_| invalid(allowed))?);
    }
    Ok(result)
}

fn expected_principal(headers: &HeaderMap) -> Result<Option<PrincipalId>, ApiError> {
    let mut values = headers.get_all("x-vink-expected-principal").iter();
    values
        .next()
        .map(|value| {
            value
                .to_str()
                .ok()
                .and_then(PrincipalId::parse)
                .filter(|_| values.next().is_none())
                .ok_or_else(|| invalid("expected_principal"))
        })
        .transpose()
}

fn check_read_principal(headers: &HeaderMap, actor: PrincipalId) -> Result<(), ApiError> {
    if expected_principal(headers)?.is_some_and(|expected| expected != actor) {
        return Err(ApiError::Forbidden);
    }
    Ok(())
}

async fn state(
    State(app): State<AppState>,
    Actor(actor): Actor,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    raw: RawQuery,
) -> Result<Wired<Membership>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    check_read_principal(&headers, actor)?;
    parameter(raw, "")?;
    Ok(Wired(
        app.vink.saved_work(actor, work_id(path)?).await?.into(),
    ))
}

async fn set(
    State(app): State<AppState>,
    Actor(actor): Actor,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    method: Method,
    raw: RawQuery,
) -> Result<Wired<Membership>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let expected = expected_principal(&headers)?.ok_or_else(|| invalid("expected_principal"))?;
    let generation = parameter(raw, "expected_generation")?
        .and_then(|s| s.parse().ok())
        .and_then(SavedGeneration::new)
        .ok_or_else(|| invalid("expected_generation"))?;
    let intent = if method == Method::PUT {
        SaveIntent::Saved
    } else {
        SaveIntent::NotSaved
    };
    Ok(Wired(
        app.vink
            .set_saved_work(actor, expected, work_id(path)?, intent, generation)
            .await?
            .into(),
    ))
}

async fn list(
    State(app): State<AppState>,
    Actor(actor): Actor,
    headers: HeaderMap,
    raw: RawQuery,
) -> Result<Wired<Page>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    check_read_principal(&headers, actor)?;
    let cursor = parameter(raw, "cursor")?;
    let page = app.vink.saved_works(actor, cursor.as_deref()).await?;
    Ok(Wired(Page {
        items: page.items.into_iter().map(Item::from).collect(),
        next_cursor: page.next_cursor,
    }))
}

#[derive(serde::Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RecordRead {
    work_id: String,
    event_id: String,
}

impl FromProto for RecordRead {
    type Proto = saved_works_pb::RecordReadRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            work_id: pb.work_id,
            event_id: pb.event_id,
        })
    }
}

#[derive(Serialize)]
struct RecentItem {
    work_id: String,
    title: String,
    excerpt: Option<String>,
    author: AuthorProjection,
    #[serde(with = "time::serde::rfc3339")]
    opened_at: OffsetDateTime,
}

#[derive(Serialize)]
struct RecentPage {
    items: Vec<RecentItem>,
}

impl ToProto for RecentPage {
    type Proto = saved_works_pb::RecentReads;
    fn to_proto(&self) -> Self::Proto {
        saved_works_pb::RecentReads {
            items: self
                .items
                .iter()
                .map(|r| saved_works_pb::RecentRead {
                    work_id: r.work_id.clone(),
                    title: r.title.clone(),
                    author: Some((&r.author).into()),
                    opened_at_rfc3339: super::proto::rfc3339(r.opened_at),
                    excerpt: r.excerpt.clone(),
                })
                .collect(),
        }
    }
}

fn reader(
    actor: Option<PrincipalId>,
    headers: &HeaderMap,
    raw: RawQuery,
) -> Result<PrincipalId, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    if expected_principal(headers)?.ok_or_else(|| invalid("expected_principal"))? != actor {
        return Err(ApiError::Forbidden);
    }
    parameter(raw, "")?;
    Ok(actor)
}

async fn recent(
    State(app): State<AppState>,
    Actor(actor): Actor,
    headers: HeaderMap,
    raw: RawQuery,
) -> Result<Wired<RecentPage>, ApiError> {
    let actor = reader(actor, &headers, raw)?;
    let items = app
        .vink
        .recent_reads(actor)
        .await?
        .into_iter()
        .map(|r| RecentItem {
            work_id: r.work.to_string(),
            title: r.title,
            excerpt: r.excerpt,
            author: (&r.author).into(),
            opened_at: r.opened_at,
        })
        .collect();
    Ok(Wired(RecentPage { items }))
}

#[derive(Serialize)]
struct Recorded;
impl ToProto for Recorded {
    type Proto = common_pb::Empty;
    fn to_proto(&self) -> Self::Proto {
        common_pb::Empty {}
    }
}

async fn record(
    State(app): State<AppState>,
    Actor(actor): Actor,
    headers: HeaderMap,
    raw: RawQuery,
    body: Result<WireBody<RecordRead>, super::wire::WireBodyRejection>,
) -> Result<Wired<Recorded>, ApiError> {
    use crate::application::recent_reads::RecordError;
    let actor = reader(actor, &headers, raw)?;
    let WireBody(input) = body.map_err(super::wire::WireBodyRejection::into_api)?;
    let work = WorkId::parse(&input.work_id).ok_or(ApiError::NotFound)?;
    let event = Uuid::parse_str(&input.event_id).map_err(|_| invalid("event_id"))?;
    app.vink
        .record_read(actor, work, event)
        .await
        .map_err(|error| match error {
            RecordError::Store(e) => ApiError::from(e),
            RecordError::NotReadable => ApiError::NotFound,
            RecordError::InvalidEvent => invalid("event_id"),
        })?;
    Ok(Wired(Recorded))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::profile::AuthorAttribution;
    use serde_json::Value;
    use time::macros::datetime;

    #[test]
    fn recent_reads_contract() {
        use crate::http::proto_fixtures::{assert_pair, json_fixture, request};
        let req = request::<RecordRead>(
            "record-read.pb",
            saved_works_pb::RecordReadRequest {
                work_id: "33333333-3333-4333-8333-333333333333".into(),
                event_id: "019b0000-0000-7000-8000-000000000001".into(),
            },
        );
        assert_eq!(
            serde_json::to_value(&req).unwrap(),
            json_fixture("record-read.json")
        );
        assert_pair(
            "recent-reads.json",
            "recent-reads.pb",
            &RecentPage {
                items: vec![RecentItem {
                    work_id: req.work_id,
                    title: "Mưa trên phố cũ".into(),
                    excerpt: Some("Mưa rơi nhẹ qua phố cũ.".into()),
                    author: (&AuthorAttribution::project(
                        "Nhật Ánh".into(),
                        Some("ngay-nang".into()),
                        false,
                    ))
                        .into(),
                    opened_at: datetime!(2026-11-25 08:00 UTC),
                }],
            },
        );
    }

    #[test]
    fn saved_works_contract_fixtures() {
        let id = |s| Uuid::parse_str(s).unwrap();
        let page = Page {
            items: vec![
                ListItem::Readable {
                    work_id: id("33333333-3333-4333-8333-333333333333"),
                    generation: 2,
                    title: "Mưa trên phố cũ".into(),
                    form: Some("Thơ".into()),
                    saved_at: datetime!(2026-11-25 08:00 UTC),
                    published_at: datetime!(2026-11-20 07:30 UTC),
                    excerpt: Some("Mưa rơi nhẹ qua phố cũ.".into()),
                    author: AuthorAttribution::project(
                        "Nhật Ánh".into(),
                        Some("ngay-nang".into()),
                        false,
                    ),
                },
                ListItem::Hidden {
                    work_id: id("55555555-5555-4555-8555-555555555555"),
                    generation: 4,
                },
                ListItem::AuthorDeleted {
                    work_id: id("66666666-6666-4666-8666-666666666666"),
                    generation: 2,
                    author: AuthorAttribution::Deleted,
                    first_published_at: Some(datetime!(2026-01-05 07:30 UTC)),
                },
            ]
            .into_iter()
            .map(Item::from)
            .collect(),
            next_cursor: None,
        };
        crate::http::proto_fixtures::assert_pb("saved-works.page.pb", &page);
        crate::http::proto_fixtures::assert_pb(
            "saved-work.state.pb",
            &Membership {
                saved: true,
                generation: 2,
            },
        );
        for name in ["error.saved-work-conflict.pb", "error.saved-works-limit.pb"] {
            let error = if name.contains("conflict") {
                ApiError::SavedWorkConflict(3)
            } else {
                ApiError::SavedWorksLimitReached
            };
            crate::http::proto_fixtures::assert_error(name, error);
        }
        for (file, actual) in [
            (
                "saved-work.state.json",
                serde_json::to_value(Membership {
                    saved: true,
                    generation: 2,
                })
                .unwrap(),
            ),
            ("saved-works.page.json", serde_json::to_value(page).unwrap()),
            (
                "error.saved-work-conflict.json",
                serde_json::to_value(ApiError::SavedWorkConflict(3).envelope()).unwrap(),
            ),
            (
                "error.saved-works-limit.json",
                serde_json::to_value(ApiError::SavedWorksLimitReached.envelope()).unwrap(),
            ),
        ] {
            let bytes = std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("contracts/http/v1/fixtures")
                    .join(file),
            )
            .unwrap();
            assert_eq!(
                actual,
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                "{file}"
            );
        }
    }
}
