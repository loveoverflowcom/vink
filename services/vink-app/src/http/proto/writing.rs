//! Provider mappings of the desk, tag, publication and collection operations (Epic #884 PR 04)
//! between HTTP contract DTOs and their Protobuf messages. The JSON representation stays the
//! DTO's serde form; these mappings carry the same facts field by field. Requests decode fail
//! closed: an omitted required field is `422 validation_failed` naming that field, never zero.

use serde::Serialize;
use uuid::Uuid;

use super::product::rfc3339;
use super::{collections_pb, publication_pb, tags_pb, writing_pb};
use crate::domain::document::DocumentData;
use crate::http::ApiError;
use crate::http::author_works::{
    AuthorWorkCard, AuthorWorkList, CurrentPublicSummary, PublicationSummary, WorkViews,
};
use crate::http::contract::collections as wire;
use crate::http::contract::{
    AppealDto, AuthorPublicationState, AuthorRevisionView, AuthorWorkDecisionView,
    AuthorWorkReviewView, CaptureSnapshotRequest, CapturedSnapshotResponse, Draft, DraftCard,
    DraftList, DraftTags, OpenTicketView, PublicPointerView, Publication, PublishIntentView,
    ReaderResponse, RequestPublicRequest, RequestPublicResponse, SaveDraftRequest,
    SaveDraftTagsRequest, SavedDraftResponse, SavedDraftTagsResponse, SetPrivateRequest,
    SetPrivateResponse, SubmittedRevisionView, TagList, TagRef, TagResolutionView,
    TagSuggestionList, TagView,
};
use crate::http::wire::{FromProto, ToProto, required};

fn invalid(field: &'static str, message: &str) -> ApiError {
    ApiError::Validation {
        field,
        message: message.into(),
    }
}

fn uuid(raw: Option<String>, field: &'static str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(&required(raw, field)?).map_err(|_| invalid(field, "must be a valid UUID"))
}

// ---------------------------------------------------------------------------------------------
// Drafts.

impl From<&DocumentData> for writing_pb::Document {
    fn from(document: &DocumentData) -> Self {
        Self {
            format: document.format.clone(),
            source: document.source.clone(),
        }
    }
}

impl From<writing_pb::Document> for DocumentData {
    fn from(document: writing_pb::Document) -> Self {
        Self {
            format: document.format,
            source: document.source,
        }
    }
}

impl From<&DraftCard> for writing_pb::DraftCard {
    fn from(card: &DraftCard) -> Self {
        Self {
            work_id: card.work_id.clone(),
            title: card.title.clone(),
            label: card.label.clone(),
            version: card.version,
            updated_at_rfc3339: rfc3339(card.updated_at),
        }
    }
}

impl ToProto for DraftList {
    type Proto = writing_pb::DraftList;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::DraftList {
            drafts: self.drafts.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for Draft {
    type Proto = writing_pb::Draft;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::Draft {
            work_id: self.work_id.clone(),
            title: self.title.clone(),
            label: Some(self.label.clone()),
            version: self.version,
            updated_at_rfc3339: rfc3339(self.updated_at),
            document: Some((&self.document).into()),
            images: self.images.iter().map(ToProto::to_proto).collect(),
        }
    }
}

impl ToProto for SavedDraftResponse {
    type Proto = writing_pb::SavedDraft;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::SavedDraft {
            work_id: self.work_id.clone(),
            version: self.version,
            updated_at_rfc3339: rfc3339(self.updated_at),
            image_ids: self.image_ids.clone(),
        }
    }
}

impl FromProto for super::super::contract::CreateDraftRequest {
    type Proto = writing_pb::CreateDraftRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_author: pb.expected_author,
            work_id: pb.work_id,
            document: required(pb.document, "document")?.into(),
        })
    }
}

impl FromProto for SaveDraftRequest {
    type Proto = writing_pb::SaveDraftRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
            title: pb.title,
            document: required(pb.document, "document")?.into(),
        })
    }
}

impl From<&WorkViews> for writing_pb::WorkViews {
    fn from(views: &WorkViews) -> Self {
        Self {
            state: views.state.to_owned(),
            count: views.count,
            counted_since_rfc3339: views.counted_since.map(rfc3339),
        }
    }
}

impl From<&CurrentPublicSummary> for writing_pb::CurrentPublicSummary {
    fn from(summary: &CurrentPublicSummary) -> Self {
        Self {
            revision_id: summary.revision_id.clone(),
            title: summary.title.clone(),
            tham: summary.tham,
            comments: summary.comments,
        }
    }
}

impl From<&PublicationSummary> for writing_pb::PublicationSummary {
    fn from(summary: &PublicationSummary) -> Self {
        Self {
            audience: summary.audience.clone(),
            lifecycle: summary.lifecycle.clone(),
            generation: summary.generation,
            intent_revision_id: summary.intent_revision_id.clone(),
            intent_moderation: summary.intent_moderation.clone(),
            latest_revision_id: summary.latest_revision_id.clone(),
            latest_moderation: summary.latest_moderation.clone(),
            review_withdrawn: summary.review_withdrawn,
            has_review_context: summary.has_review_context,
            has_draft_changes: summary.has_draft_changes,
            current_public: summary.current_public.as_ref().map(Into::into),
            review_context_present: Some(summary.has_review_context),
            review_level: summary.review_level.map(str::to_owned),
        }
    }
}

impl From<&AuthorWorkCard> for writing_pb::AuthorWorkCard {
    fn from(card: &AuthorWorkCard) -> Self {
        Self {
            work_id: card.work_id.clone(),
            title: card.title.clone(),
            label: card.label.clone(),
            draft_version: card.draft_version,
            updated_at_rfc3339: rfc3339(card.updated_at),
            created_at_rfc3339: Some(rfc3339(card.created_at)),
            first_published_at_rfc3339: card.first_published_at.map(rfc3339),
            publication: card.publication.as_ref().map(Into::into),
            views: Some((&card.views).into()),
            excerpt: card.excerpt.clone(),
        }
    }
}

impl ToProto for AuthorWorkList {
    type Proto = writing_pb::AuthorWorkList;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::AuthorWorkList {
            works: self.works.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
            tab_counts: self.tab_counts.map(|c| writing_pb::AuthorWorkTabCounts {
                published: c.published,
                drafts: c.drafts,
            }),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tags.

impl From<&TagRef> for tags_pb::TagRef {
    fn from(tag: &TagRef) -> Self {
        Self {
            tag_id: tag.tag_id.clone(),
            label: tag.label.clone(),
            slug: tag.slug.clone(),
        }
    }
}

impl From<&TagView> for tags_pb::Tag {
    fn from(tag: &TagView) -> Self {
        Self {
            tag_id: tag.tag_id.clone(),
            facet: tag.facet.to_owned(),
            label: tag.label.clone(),
            slug: tag.slug.clone(),
            description: tag.description.clone(),
            status: tag.status.to_owned(),
            successor: tag.successor.as_ref().map(Into::into),
            parent: tag.parent.as_ref().map(Into::into),
        }
    }
}

impl ToProto for TagList {
    type Proto = tags_pb::TagList;
    fn to_proto(&self) -> Self::Proto {
        tags_pb::TagList {
            tags: self.tags.iter().map(Into::into).collect(),
            truncated: self.truncated,
            next_cursor: self.next_cursor.clone(),
            parent: self.parent.as_ref().map(Into::into),
        }
    }
}

impl ToProto for TagSuggestionList {
    type Proto = tags_pb::TagSuggestionList;
    fn to_proto(&self) -> Self::Proto {
        tags_pb::TagSuggestionList {
            query: self.query.clone(),
            suggestions: self
                .suggestions
                .iter()
                .map(|suggestion| tags_pb::TagSuggestion {
                    tag: Some((&suggestion.tag).into()),
                    r#match: suggestion.matched.to_owned(),
                    via_alias: suggestion.via_alias.clone(),
                })
                .collect(),
        }
    }
}

impl ToProto for TagResolutionView {
    type Proto = tags_pb::TagResolution;
    fn to_proto(&self) -> Self::Proto {
        tags_pb::TagResolution {
            resolution: self.resolution.to_owned(),
            tag: Some((&self.tag).into()),
        }
    }
}

impl ToProto for DraftTags {
    type Proto = tags_pb::DraftTags;
    fn to_proto(&self) -> Self::Proto {
        tags_pb::DraftTags {
            work_id: self.work_id.clone(),
            version: self.version,
            form: self.form.as_ref().map(Into::into),
            themes: self.themes.iter().map(Into::into).collect(),
        }
    }
}

impl ToProto for SavedDraftTagsResponse {
    type Proto = tags_pb::SavedDraftTags;
    fn to_proto(&self) -> Self::Proto {
        tags_pb::SavedDraftTags {
            work_id: self.work_id.clone(),
            version: self.version,
            changed: self.changed,
            form: self.form.clone(),
            themes: self.themes.clone(),
        }
    }
}

/// `form` is a required choice: an id, or an explicit clear. Omitting it never clears the form.
impl FromProto for SaveDraftTagsRequest {
    type Proto = tags_pb::SaveDraftTagsRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        use tags_pb::save_draft_tags_request::FormChoice;
        let form = match required(pb.form_choice, "form")? {
            FormChoice::FormId(id) => Some(id),
            FormChoice::FormClear(true) => None,
            FormChoice::FormClear(false) => {
                return Err(invalid("form", "form_clear must be true to clear the form"));
            }
        };
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
            form,
            themes: pb.themes,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Publication reads.

impl From<&Publication> for publication_pb::Publication {
    fn from(work: &Publication) -> Self {
        Self {
            images: work.images.iter().map(ToProto::to_proto).collect(),
            work_id: work.work_id.clone(),
            revision_id: work.revision_id.clone(),
            title: work.title.clone(),
            author_display_name: work.author_display_name.clone(),
            author: Some((&work.author).into()),
            published_at_rfc3339: rfc3339(work.published_at),
            document: Some((&work.document).into()),
            tags: work.tags.iter().map(Into::into).collect(),
            child_tags: work.child_tags.iter().map(Into::into).collect(),
        }
    }
}

impl ToProto for Publication {
    type Proto = publication_pb::Publication;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl ToProto for ReaderResponse {
    type Proto = publication_pb::ReaderResponse;
    fn to_proto(&self) -> Self::Proto {
        use publication_pb::reader_response::Status;
        let status = match self {
            ReaderResponse::Published(work) => Status::Published(work.into()),
            ReaderResponse::Hidden { work_id } => Status::Hidden(publication_pb::ReaderWork {
                work_id: work_id.clone(),
            }),
            ReaderResponse::AuthorDeleted { work_id } => {
                Status::AuthorDeleted(publication_pb::ReaderWork {
                    work_id: work_id.clone(),
                })
            }
            ReaderResponse::ReviewWithdrawn {
                work_id,
                author_name,
                account_kind,
            } => Status::ReviewWithdrawn(publication_pb::ReaderReviewWithdrawn {
                work_id: work_id.clone(),
                author_name: author_name.clone(),
                account_kind: account_kind.map(|kind| kind.as_str().to_owned()),
            }),
        };
        publication_pb::ReaderResponse {
            status: Some(status),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Author publication commands.

impl FromProto for CaptureSnapshotRequest {
    type Proto = publication_pb::CaptureSnapshotRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            expected_draft_version: required(pb.expected_draft_version, "expected_draft_version")?,
            expected_metadata_version: required(
                pb.expected_metadata_version,
                "expected_metadata_version",
            )?,
        })
    }
}

impl ToProto for CapturedSnapshotResponse {
    type Proto = publication_pb::CapturedSnapshot;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::CapturedSnapshot {
            outcome: self.outcome.to_owned(),
            revision_id: self.revision_id.clone(),
            content_hash: self.content_hash.clone(),
            metadata_snapshot_id: self.metadata_snapshot_id.clone(),
            draft_version: self.draft_version,
            metadata_version: self.metadata_version,
            replayed: self.replayed,
        }
    }
}

impl FromProto for RequestPublicRequest {
    type Proto = publication_pb::RequestPublicRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            review_level: pb.review_level,
            command_key: required(pb.command_key, "command_key")?,
            revision_id: required(pb.revision_id, "revision_id")?,
            expected_generation: required(pb.expected_generation, "expected_generation")?,
        })
    }
}

impl ToProto for RequestPublicResponse {
    type Proto = publication_pb::RequestPublicReceipt;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::RequestPublicReceipt {
            review_level: self.review_level.map(str::to_owned),
            outcome: self.outcome.to_owned(),
            revision_id: self.revision_id.clone(),
            generation: self.generation,
            ticket_id: self.ticket_id.clone(),
            replayed: self.replayed,
        }
    }
}

impl FromProto for SetPrivateRequest {
    type Proto = publication_pb::AudienceCommandRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        let expected_generation = match (
            pb.expected_generation,
            pb.draft_version,
            pb.draft_generation,
        ) {
            (Some(g), None, None) | (None, Some(_), Some(g)) => g,
            _ => return Err(invalid("expected_generation", "invalid deletion scope")),
        };
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            draft_version: pb.draft_version,
            expected_generation,
        })
    }
}

impl ToProto for SetPrivateResponse {
    type Proto = publication_pb::AudienceCommandReceipt;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::AudienceCommandReceipt {
            outcome: self.outcome.to_owned(),
            generation: self.generation,
            replayed: self.replayed,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Author publication state and review.

impl From<&AuthorRevisionView> for publication_pb::AuthorRevision {
    fn from(revision: &AuthorRevisionView) -> Self {
        Self {
            can_appeal: revision.can_appeal,
            reason_kind: revision
                .reason_kind
                .map(|kind| super::common_pb::WorkRejectionKind::from(kind) as i32),
            decision_reason: revision.decision_reason.clone(),
            reason_message: revision.reason_message.clone(),
            reason_code: revision.reason_code.clone(),
            revision_id: revision.revision_id.clone(),
            title: revision.title.clone(),
            content_hash: revision.content_hash.clone(),
            moderation: revision.moderation.to_owned(),
            decision_version: revision.decision_version,
            metadata_snapshot_id: revision.metadata_snapshot_id.clone(),
            created_at_rfc3339: rfc3339(revision.created_at),
        }
    }
}

impl From<&AuthorPublicationState> for publication_pb::AuthorPublicationState {
    fn from(state: &AuthorPublicationState) -> Self {
        Self {
            work_id: state.work_id.clone(),
            review_level: state.review_level.map(str::to_owned),
            audience: state.audience.to_owned(),
            lifecycle: state.lifecycle.to_owned(),
            generation: state.generation,
            intent: state.intent.as_ref().map(|intent: &PublishIntentView| {
                publication_pb::PublishIntent {
                    revision_id: intent.revision_id.clone(),
                    generation: intent.generation,
                }
            }),
            pointer: state.pointer.as_ref().map(|pointer: &PublicPointerView| {
                publication_pb::PublicPointer {
                    revision_id: pointer.revision_id.clone(),
                    intent_generation: pointer.intent_generation,
                }
            }),
            revisions: state.revisions.iter().map(Into::into).collect(),
            open_ticket: state.open_ticket.as_ref().map(|ticket: &OpenTicketView| {
                publication_pb::OpenTicket {
                    evaluation_id: ticket.evaluation_id.clone(),
                    revision_id: ticket.revision_id.clone(),
                    policy_version: ticket.policy_version,
                }
            }),
        }
    }
}

impl ToProto for AuthorPublicationState {
    type Proto = publication_pb::AuthorPublicationState;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl From<&AppealDto> for publication_pb::Appeal {
    fn from(appeal: &AppealDto) -> Self {
        Self {
            id: appeal.id.clone(),
            work_id: appeal.work_id.clone(),
            revision_id: appeal.revision_id.clone(),
            decision_version: appeal.decision_version,
            state: appeal.state.clone(),
            notice: appeal.notice.to_owned(),
            resolution_reason: appeal.resolution_reason.clone(),
            author_reason: appeal.author_reason.clone(),
            resulting_decision_version: appeal.resulting_decision_version,
            created_at_rfc3339: rfc3339(appeal.created_at),
        }
    }
}

impl From<&AuthorWorkDecisionView> for publication_pb::AuthorWorkDecision {
    fn from(decision: &AuthorWorkDecisionView) -> Self {
        Self {
            revision_id: decision.revision_id.to_string(),
            decision_version: decision.decision_version,
            outcome: decision.outcome.to_owned(),
            is_current: decision.is_current,
            action_required: decision.action_required,
            can_appeal: decision.can_appeal,
            reason_kind: decision
                .reason_kind
                .map(|kind| super::common_pb::WorkRejectionKind::from(kind) as i32),
            reason: decision.reason.clone(),
            reason_message: decision.reason_message.clone(),
            reason_code: decision.reason_code.clone(),
            decided_at_rfc3339: rfc3339(decision.decided_at),
            decided_by: decision.decided_by.map(str::to_owned),
            reviewer: decision.reviewer.as_ref().map(|reviewer| {
                publication_pb::WorkDecisionReviewer {
                    pen_name: reviewer.pen_name.clone(),
                    avatar: reviewer.avatar.as_ref().map(Into::into),
                }
            }),
        }
    }
}

impl ToProto for AuthorWorkReviewView {
    type Proto = publication_pb::AuthorWorkReview;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::AuthorWorkReview {
            state: Some((&self.state).into()),
            decisions: self.decisions.iter().map(Into::into).collect(),
            appeals: self.appeals.iter().map(Into::into).collect(),
        }
    }
}

impl ToProto for SubmittedRevisionView {
    type Proto = publication_pb::SubmittedRevision;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::SubmittedRevision {
            images: self.images.iter().map(ToProto::to_proto).collect(),
            work_id: self.work_id.clone(),
            revision_id: self.revision_id.clone(),
            title: self.title.clone(),
            document: Some((&self.document).into()),
            tags: self.tags.iter().map(Into::into).collect(),
            created_at_rfc3339: rfc3339(self.created_at),
        }
    }
}

/// `GET /works/{work}/appeals`: a JSON array, a repeated field in Protobuf.
#[derive(Serialize)]
#[serde(transparent)]
pub(in crate::http) struct OwnAppeals(pub(in crate::http) Vec<AppealDto>);

impl ToProto for OwnAppeals {
    type Proto = publication_pb::OwnAppeals;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::OwnAppeals {
            appeals: self.0.iter().map(Into::into).collect(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Collections.

impl FromProto for wire::MetadataInput {
    type Proto = collections_pb::Metadata;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            name: required(pb.name, "name")?,
            description: pb.description,
        })
    }
}

fn parse_audience(
    raw: Option<String>,
    field: &'static str,
) -> Result<wire::CollectionAudience, ApiError> {
    match required(raw, field)?.as_str() {
        "private" => Ok(wire::CollectionAudience::Private),
        "public" => Ok(wire::CollectionAudience::Public),
        _ => Err(invalid(field, "must be private or public")),
    }
}

/// An empty `command` and a missing required field are refused like malformed JSON.
impl FromProto for wire::CommandRequest {
    type Proto = collections_pb::CommandRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        use collections_pb::command_request::Command;
        Ok(match required(pb.command, "command")? {
            Command::Edit(edit) => Self::Edit {
                expected_metadata_version: required(
                    edit.expected_metadata_version,
                    "expected_metadata_version",
                )?,
                expected_audience: Some(parse_audience(
                    edit.expected_audience,
                    "expected_audience",
                )?),
                name: required(edit.name, "name")?,
                description: edit.description,
            },
            Command::Delete(_) => Self::Delete,
            Command::Add(add) => Self::Add {
                work_id: uuid(add.work_id, "work_id")?,
            },
            Command::Remove(remove) => Self::Remove {
                work_id: uuid(remove.work_id, "work_id")?,
            },
            Command::Reorder(reorder) => Self::Reorder {
                expected_order_version: required(
                    reorder.expected_order_version,
                    "expected_order_version",
                )?,
                work_ids: reorder
                    .work_ids
                    .into_iter()
                    .map(|id| uuid(Some(id), "work_ids"))
                    .collect::<Result<_, _>>()?,
            },
            Command::SetAudience(set) => Self::SetAudience {
                expected_metadata_version: required(
                    set.expected_metadata_version,
                    "expected_metadata_version",
                )?,
                audience: parse_audience(set.audience, "audience")?,
            },
        })
    }
}

impl ToProto for wire::CommandReceipt {
    type Proto = collections_pb::CommandReceipt;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::CommandReceipt {
            collection_id: self.collection_id.to_string(),
            applied: self.applied,
        }
    }
}

impl From<&wire::Summary> for collections_pb::Summary {
    fn from(summary: &wire::Summary) -> Self {
        Self {
            collection_id: summary.collection_id.to_string(),
            name: summary.name.clone(),
            description: summary.description.clone(),
            member_count: None,
        }
    }
}

impl ToProto for wire::Page<wire::OwnerListing> {
    type Proto = collections_pb::SummaryPage;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::SummaryPage {
            items: self
                .items
                .iter()
                .map(|item| collections_pb::Summary {
                    member_count: Some(item.member_count as u64),
                    ..(&item.summary).into()
                })
                .collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

fn token<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(token)) => token,
        _ => String::new(),
    }
}

impl ToProto for wire::OwnerCollection {
    type Proto = collections_pb::OwnerCollection;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::OwnerCollection {
            summary: Some((&self.summary).into()),
            audience: token(&self.audience),
            metadata_version: self.metadata_version,
            order_version: self.order_version,
            members: self
                .members
                .iter()
                .map(|member| collections_pb::OwnerMember {
                    work_id: member.work_id.to_string(),
                    available: member.available,
                    title: member.title.clone(),
                    status: member.status.as_ref().map(token),
                })
                .collect(),
        }
    }
}

impl From<&wire::PublicListing> for collections_pb::PublicListing {
    fn from(listing: &wire::PublicListing) -> Self {
        Self {
            summary: Some((&listing.summary).into()),
            readable_count: listing.readable_count as u64,
        }
    }
}

impl ToProto for wire::Page<wire::PublicListing> {
    type Proto = collections_pb::PublicListingPage;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::PublicListingPage {
            items: self.items.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for wire::PublicCollection {
    type Proto = collections_pb::PublicCollection;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::PublicCollection {
            listing: Some((&self.listing).into()),
            members: Some(collections_pb::PublicMemberPage {
                items: self
                    .members
                    .items
                    .iter()
                    .map(|member| collections_pb::PublicMember {
                        work_id: member.work_id.to_string(),
                        revision_id: member.revision_id.to_string(),
                        title: member.title.clone(),
                    })
                    .collect(),
                next_cursor: self.members.next_cursor.clone(),
            }),
        }
    }
}

/// `…/context`: JSON `null` when the collection is not a readable context of the work.
#[derive(Serialize)]
#[serde(transparent)]
pub struct ReadingContextAnswer(pub Option<wire::ReadingContext>);

impl ToProto for ReadingContextAnswer {
    type Proto = collections_pb::ReadingContextResponse;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::ReadingContextResponse {
            context: self
                .0
                .as_ref()
                .map(|context| collections_pb::ReadingContext {
                    summary: Some((&context.summary).into()),
                    position: context.position as u64,
                    readable_count: context.readable_count as u64,
                    previous_work_id: context.previous_work_id.map(|id| id.to_string()),
                    next_work_id: context.next_work_id.map(|id| id.to_string()),
                }),
        }
    }
}
