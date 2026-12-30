//! Versioned bounded queue envelopes; legacy arrays remain bounded and advertise Link.
use super::ApiError;
use crate::domain::{
    ids::PrincipalId,
    moderation_queue::{QueueKind, QueueQuery, WorkQueueFilters, WorkQueueLevelFilter},
    principal::PrincipalKind,
};
use axum::{
    extract::RawQuery,
    http::{HeaderMap, HeaderValue, header},
};
use serde::Serialize;
#[derive(Serialize)]
pub struct QueuePage<T> {
    pub authority_key: String,
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}
pub fn query(
    actor: PrincipalId,
    kind: QueueKind,
    RawQuery(raw): RawQuery,
) -> Result<QueueQuery, ApiError> {
    let invalid = || ApiError::Validation {
        field: "query",
        message: "invalid queue query".into(),
    };
    let raw = raw.unwrap_or_default();
    if raw.len() > 1024 {
        return Err(invalid());
    }
    let (mut limit, mut cursor, mut review_level, mut author_kind) = (None, None, None, None);
    let allow_filters = kind == QueueKind::StaffWorks;
    if !raw.is_empty() {
        for part in raw.split('&') {
            let (key, value) = part.split_once('=').ok_or_else(invalid)?;
            let key = super::drafts::decode(key)?;
            let slot = match key.as_str() {
                "limit" => &mut limit,
                "cursor" => &mut cursor,
                "review_level" if allow_filters => &mut review_level,
                "author_kind" if allow_filters => &mut author_kind,
                _ => return Err(invalid()),
            };
            if slot.is_some() {
                return Err(invalid());
            }
            *slot = Some(super::drafts::decode(value)?);
        }
    }
    let review_level = match review_level.as_deref() {
        None => None,
        Some(raw) => Some(
            WorkQueueLevelFilter::parse(raw).ok_or(ApiError::Validation {
                field: "review_level",
                message: "invalid review level filter".into(),
            })?,
        ),
    };
    let author_kind = match author_kind.as_deref() {
        None => None,
        Some(raw) => Some(PrincipalKind::parse(raw).ok_or(ApiError::Validation {
            field: "author_kind",
            message: "invalid author kind filter".into(),
        })?),
    };
    let filters = WorkQueueFilters {
        review_level,
        author_kind,
    };
    QueueQuery::parse_filtered(actor, kind, limit.as_deref(), cursor.as_deref(), filters).map_err(
        |field| ApiError::Validation {
            field,
            message: "invalid queue position or limit; restart from first page".into(),
        },
    )
}

pub fn legacy_link_headers(next_cursor: Option<&str>, endpoint: &str, size: usize) -> HeaderMap {
    legacy_link_headers_filtered(next_cursor, endpoint, size, WorkQueueFilters::default())
}

pub fn legacy_link_headers_filtered(
    next_cursor: Option<&str>,
    endpoint: &str,
    size: usize,
    filters: WorkQueueFilters,
) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(cursor) = next_cursor {
        // Cursor is canonical lowercase hex, filter values are static enums, and endpoint is a server constant.
        let mut params = vec![format!("limit={size}"), format!("cursor={cursor}")];
        if let Some(level) = filters.review_level {
            params.push(format!("review_level={}", level.as_str()));
        }
        if let Some(author) = filters.author_kind {
            params.push(format!("author_kind={}", author.as_str()));
        }
        if let Ok(link) =
            HeaderValue::from_str(&format!("<{endpoint}?{}>; rel=\"next\"", params.join("&")))
        {
            headers.insert(header::LINK, link);
        }
    }
    headers
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_query_rejects_unknown_duplicate_and_malformed_inputs() {
        let actor = PrincipalId::from_uuid(uuid::Uuid::from_u128(1));
        for s in [
            "q=a",
            "limit=1&limit=2",
            "cursor=",
            "limit=%",
            "limit=%ff",
            "limit=+2",
            "limit=101",
            "review_level=admin",
            "author_kind=bot",
        ] {
            assert!(
                query(actor, QueueKind::Works, RawQuery(Some(s.into()))).is_err(),
                "{s}"
            );
        }
        assert!(
            query(
                actor,
                QueueKind::Appeals,
                RawQuery(Some("review_level=admin".into()))
            )
            .is_err()
        );
        assert!(
            query(
                actor,
                QueueKind::Appeals,
                RawQuery(Some("author_kind=bot".into()))
            )
            .is_err()
        );
        for (raw, expected) in [
            (
                "review_level=admin",
                WorkQueueFilters {
                    review_level: Some(WorkQueueLevelFilter::Admin),
                    author_kind: None,
                },
            ),
            (
                "review_level=moderator",
                WorkQueueFilters {
                    review_level: Some(WorkQueueLevelFilter::Moderator),
                    author_kind: None,
                },
            ),
            (
                "author_kind=bot",
                WorkQueueFilters {
                    review_level: None,
                    author_kind: Some(PrincipalKind::Bot),
                },
            ),
            (
                "review_level=admin&author_kind=bot&limit=25",
                WorkQueueFilters {
                    review_level: Some(WorkQueueLevelFilter::Admin),
                    author_kind: Some(PrincipalKind::Bot),
                },
            ),
        ] {
            let parsed = query(actor, QueueKind::StaffWorks, RawQuery(Some(raw.into()))).unwrap();
            assert_eq!(parsed.filters(), expected, "{raw}");
        }
        for (raw, expected_field) in [
            ("review_level=automatic", "review_level"),
            ("review_level=ADMIN", "review_level"),
            ("review_level=", "review_level"),
            ("author_kind=other", "author_kind"),
            ("author_kind=BOT", "author_kind"),
            ("author_kind=", "author_kind"),
            ("review_level=admin&review_level=moderator", "query"),
            ("author_kind=bot&author_kind=member", "query"),
        ] {
            match query(actor, QueueKind::StaffWorks, RawQuery(Some(raw.into()))) {
                Err(ApiError::Validation { field, .. }) => {
                    assert_eq!(field, expected_field, "{raw}")
                }
                other => {
                    panic!("expected validation error on {expected_field} for {raw}, got {other:?}")
                }
            }
        }
        let headers = legacy_link_headers_filtered(
            Some("abc"),
            "/api/v1/staff/moderation/works/queue",
            25,
            WorkQueueFilters {
                review_level: Some(WorkQueueLevelFilter::Admin),
                author_kind: Some(PrincipalKind::Bot),
            },
        );
        assert_eq!(
            headers[header::LINK],
            "</api/v1/staff/moderation/works/queue?limit=25&cursor=abc&review_level=admin&author_kind=bot>; rel=\"next\""
        );
    }
    #[test]
    fn moderation_queue_provider_envelope_and_legacy_continuation_match_fixture() {
        use crate::{domain::moderation_queue::*, http::contract::CaseSummaryDto};
        let at = time::OffsetDateTime::from_unix_timestamp(1794787200).unwrap();
        let actor = PrincipalId::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let id = "00000000-0000-4000-8000-000000000001";
        let q = QueueQuery::parse(actor, QueueKind::Works, None, None).unwrap();
        let cursor = q.cursor_after(at, uuid::Uuid::parse_str(id).unwrap());
        let page = QueuePage {
            authority_key: q.authority_key(true, &[]),
            items: vec![CaseSummaryDto {
                title: Some("[Mẫu] Hàng chờ ỹ ỷ".into()),
                id: id.into(),
                subject_kind: "work_revision".into(),
                work_id: "33333333-3333-4333-8333-333333333333".into(),
                revision_id: Some("44444444-4444-4444-8444-444444444444".into()),
                decision_version: 1,
                origin: "automation_paused".into(),
                version: 1,
                state: "queued".into(),
                claimed_by: None,
                created_at: at,
                author_name: "Nhật Ánh".into(),
                avatar: None,
                excerpt: Some("Phố cũ mưa giăng sợi mỏng.".into()),
                review_level: "moderator",
                author_kind: "bot",
                author_standing: None,
            }],
            next_cursor: Some(cursor.clone()),
        };
        let golden: serde_json::Value = serde_json::from_str(include_str!(
            "../../contracts/http/v1/fixtures/moderation.works.page.json"
        ))
        .unwrap();
        assert_eq!(serde_json::to_value(&page).unwrap(), golden);
        let headers = legacy_link_headers(
            page.next_cursor.as_deref(),
            "/api/v1/moderation/works/queue",
            50,
        );
        let array = page.items;
        assert_eq!(array.len(), 1);
        assert_eq!(
            headers[header::LINK],
            format!("</api/v1/moderation/works/queue?limit=50&cursor={cursor}>; rel=\"next\"")
        );

        // Last and empty pages retain the authority key and have no continuation.
        let mut last = QueuePage {
            authority_key: q.authority_key(true, &[]),
            items: array,
            next_cursor: None,
        };
        let golden = |raw| serde_json::from_str::<serde_json::Value>(raw).unwrap();
        assert_eq!(
            serde_json::to_value(&last).unwrap(),
            golden(include_str!(
                "../../contracts/http/v1/fixtures/moderation.works.end.json"
            ))
        );
        last.items.clear();
        assert_eq!(
            serde_json::to_value(&last).unwrap(),
            golden(include_str!(
                "../../contracts/http/v1/fixtures/moderation.queue.empty.json"
            ))
        );
        let appeals = QueueQuery::parse(actor, QueueKind::Appeals, None, None).unwrap();
        let page = QueuePage {
            authority_key: appeals.authority_key(true, &[]),
            items: golden(include_str!(
                "../../contracts/http/v1/fixtures/moderation.appeals.queue.json"
            ))
            .as_array()
            .unwrap()
            .clone(),
            next_cursor: None,
        };
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            golden(include_str!(
                "../../contracts/http/v1/fixtures/moderation.appeals.page.json"
            ))
        );
    }
}
