//! Two anonymous GETs. Availability and visibility are resolved before
//! conditional handling, including for a previously valid ETag.
use axum::{
    extract::{Path, RawQuery, State},
    http::HeaderMap,
    response::Response,
};
use uuid::Uuid;

use super::{
    ApiError, AppState, conditional, proto::vink::product::sketches::v1 as pb, wire::ToProto,
};
use crate::application::sketches::{Detail, List, Summary};
use crate::domain::sketches::{EndingKind, Voice};

fn no_params(query: Option<String>) -> Result<(), ApiError> {
    if query.is_some_and(|q| !q.is_empty()) {
        return Err(ApiError::Validation {
            field: "query",
            message: "unexpected query parameters".into(),
        });
    }
    Ok(())
}

pub(super) async fn list(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    no_params(query)?;
    let list = state
        .vink
        .sketches()
        .await
        .map_err(|_| ApiError::DependencyUnavailable)?;
    conditional::respond_wired(&headers, &list)
}

pub(super) async fn detail(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    no_params(query)?;
    let id = Uuid::parse_str(&raw).map_err(|_| ApiError::Validation {
        field: "id",
        message: "expected a UUID".into(),
    })?;
    let detail = state
        .vink
        .sketch(id)
        .await
        .map_err(|_| ApiError::DependencyUnavailable)?
        .ok_or(ApiError::NotFound)?;
    conditional::respond_wired(&headers, &detail)
}

impl From<&Summary> for pb::Summary {
    fn from(s: &Summary) -> Self {
        Self {
            id: s.id.to_string(),
            slug: s.slug.clone(),
            title: s.title.clone(),
            description: s.description.clone(),
            lang: s.lang.clone(),
            opening: s.opening.clone(),
            frame_count: s.frame_count.into(),
            tags: s
                .tags
                .iter()
                .map(|t| pb::Tag {
                    id: t.id.to_string(),
                    slug: t.slug.clone(),
                    label: t.label.clone(),
                })
                .collect(),
        }
    }
}

impl ToProto for List {
    type Proto = pb::List;
    fn to_proto(&self) -> Self::Proto {
        pb::List {
            sketches: self.sketches.iter().map(Into::into).collect(),
        }
    }
}

impl ToProto for Detail {
    type Proto = pb::Detail;
    fn to_proto(&self) -> Self::Proto {
        let d = &self.document;
        pb::Detail {
            summary: Some((&self.summary).into()),
            revision: self.revision,
            published_on: self.published_on.clone(),
            corrected_on: self.corrected_on.clone(),
            schema_version: d.schema_version.into(),
            frames: d
                .frames
                .iter()
                .map(|f| pb::Frame {
                    id: f.id.clone(),
                    blocks: f
                        .blocks
                        .iter()
                        .map(|b| pb::Block {
                            voice: match b.voice {
                                Voice::Work => "work",
                                Voice::Editor => "editor",
                            }
                            .into(),
                            verse: b.verse,
                            text: b.text.clone(),
                            source: b.source.clone(),
                        })
                        .collect(),
                })
                .collect(),
            sources: d
                .sources
                .iter()
                .map(|s| pb::Source {
                    id: s.id.clone(),
                    credit: s.credit.clone(),
                    url: s.url.clone(),
                })
                .collect(),
            ai_assistance: d.ai_assistance.clone(),
            ending: Some(pb::Ending {
                kind: match d.ending.kind {
                    EndingKind::WritePrompt => "write_prompt",
                }
                .into(),
                text: d.ending.text.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::proto_fixtures::{assert_pair, json_fixture};

    #[test]
    fn sketches_json_and_protobuf_share_a_projection() {
        let list: List = serde_json::from_value(json_fixture("sketches.list.json")).unwrap();
        let detail: Detail = serde_json::from_value(json_fixture("sketches.detail.json")).unwrap();
        assert_eq!(
            detail.to_proto().summary.as_ref(),
            list.to_proto().sketches.first()
        );
        assert_pair("sketches.list.json", "sketches.list.pb", &list);
        assert_pair("sketches.detail.json", "sketches.detail.pb", &detail);
    }
}
