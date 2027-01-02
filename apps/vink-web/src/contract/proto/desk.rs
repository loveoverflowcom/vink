//! Consumer mappings of the desk, tag, publication, saved-work and collection operations
//! (Epic #884 PR 04). A missing required message, an unknown document format or an out-of-range
//! number fails closed: the typed client treats the success as unreadable (reconcile, never
//! resend). Textual states map through their JSON token, so an unknown value is read exactly as
//! the JSON decoder reads it (`Unknown` where the DTO has one, a refusal where it has none).

use serde::de::DeserializeOwned;

use super::{collections_pb, publication_pb, saved_works_pb, tags_pb, writing_pb};
use crate::contract::author_works::{
    AuthorTabCounts, AuthorWorkCard, AuthorWorkList, CurrentPublicSummary, PublicationSummary,
    WorkViewsState, WorkViewsSummary,
};
use crate::contract::collections::{
    Command, Listing, Member, Metadata, OwnerCollection, OwnerListing, OwnerMember, Page,
    PublicCollection, ReadingContext, Receipt, Summary,
};
use crate::contract::moderation::{
    Appeal, AuthorWorkDecision, AuthorWorkReview, DecisionReviewer, FileAppealRequest, Filed,
};
use crate::contract::publication::{
    AuthorPublicationState, AuthorRevision, CaptureSnapshotRequest, CapturedSnapshot, OpenTicket,
    PublicPointer, PublishIntent, RequestPublicReceipt, RequestPublicRequest, SetPrivateReceipt,
    SetPrivateRequest, SubmittedRevision,
};
use crate::contract::wire::{WireDecode, WireEncode};
use crate::contract::{
    AuthorProjection, CreateDraftRequest, DocumentDto, DocumentFormatDto, Draft, DraftCard,
    DraftImage, DraftList, DraftTags, Publication, ReaderResponse, ReserveDraftImageRequest,
    SaveDraftRequest, SaveDraftTagsRequest, SavedDraft, SavedDraftTags, SavedWorkRow,
    SavedWorkState, SavedWorksPage, StoredImage, TagDto, TagList, TagRefDto, TagResolution,
    TagSuggestion, TagSuggestions,
};

type Refusal = &'static str;

/// A textual state read exactly as the JSON decoder reads the same token.
fn token<T: DeserializeOwned>(raw: String) -> Result<T, Refusal> {
    serde_json::from_value(serde_json::Value::String(raw)).map_err(|_| "unknown state token")
}

fn required<T>(value: Option<T>, what: Refusal) -> Result<T, Refusal> {
    value.ok_or(what)
}

// ---------------------------------------------------------------------------------------------
// Drafts.

impl TryFrom<writing_pb::Document> for DocumentDto {
    type Error = Refusal;
    fn try_from(pb: writing_pb::Document) -> Result<Self, Refusal> {
        Ok(Self {
            format: DocumentFormatDto::parse(&pb.format).ok_or("unknown document format")?,
            source: pb.source,
        })
    }
}

impl From<&DocumentDto> for writing_pb::Document {
    fn from(document: &DocumentDto) -> Self {
        Self {
            format: document.format.as_str().to_owned(),
            source: document.source.clone(),
        }
    }
}

impl TryFrom<writing_pb::DraftList> for DraftList {
    type Error = Refusal;
    fn try_from(pb: writing_pb::DraftList) -> Result<Self, Refusal> {
        Ok(Self {
            drafts: pb
                .drafts
                .into_iter()
                .map(|card| DraftCard {
                    work_id: card.work_id,
                    title: card.title,
                    label: card.label,
                    version: card.version,
                    updated_at: card.updated_at_rfc3339,
                })
                .collect(),
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for DraftList {
    type Proto = writing_pb::DraftList;
}

impl TryFrom<writing_pb::Draft> for Draft {
    type Error = Refusal;
    fn try_from(pb: writing_pb::Draft) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            title: pb.title,
            label: pb.label,
            version: pb.version,
            updated_at: pb.updated_at_rfc3339,
            document: required(pb.document, "missing draft document")?.try_into()?,
            images: pb
                .images
                .into_iter()
                .map(DraftImage::try_from)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl WireDecode for Draft {
    type Proto = writing_pb::Draft;
}

impl TryFrom<writing_pb::SavedDraft> for SavedDraft {
    type Error = Refusal;
    fn try_from(pb: writing_pb::SavedDraft) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            version: pb.version,
            updated_at: pb.updated_at_rfc3339,
            image_ids: pb.image_ids,
        })
    }
}

impl WireDecode for SavedDraft {
    type Proto = writing_pb::SavedDraft;
}

impl WireEncode for CreateDraftRequest {
    type Proto = writing_pb::CreateDraftRequest;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::CreateDraftRequest {
            expected_author: self.expected_author.clone(),
            work_id: self.work_id.clone(),
            document: Some((&self.document).into()),
        }
    }
}

/// The exact source bytes travel unchanged: Vietnamese marks, combining sequences, blank lines
/// and stanza indentation are the author's text, never normalized here.
impl WireEncode for SaveDraftRequest {
    type Proto = writing_pb::SaveDraftRequest;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::SaveDraftRequest {
            expected_version: Some(self.expected_version),
            title: self.title.clone(),
            document: Some((&self.document).into()),
        }
    }
}

impl WireEncode for ReserveDraftImageRequest {
    type Proto = writing_pb::ReserveDraftImageRequest;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::ReserveDraftImageRequest {
            command_key: Some(self.command_key.clone()),
            mime: Some(self.mime.clone()),
            bytes: Some(self.bytes),
            sha256: Some(self.sha256.clone()),
        }
    }
}

/// An unknown state fails closed: the same command is sent again and answers with a known one.
impl TryFrom<writing_pb::DraftImage> for DraftImage {
    type Error = Refusal;
    fn try_from(pb: writing_pb::DraftImage) -> Result<Self, Refusal> {
        Ok(Self {
            asset_id: pb.asset_id,
            state: token(pb.state)?,
            image: pb.image.map(|image| StoredImage {
                mime: image.mime,
                width: image.width,
                height: image.height,
                bytes: image.bytes,
            }),
        })
    }
}

impl WireDecode for DraftImage {
    type Proto = writing_pb::DraftImage;
}

/// A malformed metric hides the views only, never the card (as the JSON reader does).
fn views(pb: writing_pb::WorkViews) -> Option<WorkViewsSummary> {
    let state: WorkViewsState = token(pb.state).ok()?;
    if state == WorkViewsState::NeverPublic {
        return Some(WorkViewsSummary {
            state,
            count: None,
            counted_since: None,
        });
    }
    let count = match pb.count {
        Some(count) => Some(i64::try_from(count).ok()?),
        None => None,
    };
    Some(WorkViewsSummary {
        state,
        count,
        counted_since: pb.counted_since_rfc3339,
    })
}

impl TryFrom<writing_pb::PublicationSummary> for PublicationSummary {
    type Error = Refusal;
    fn try_from(pb: writing_pb::PublicationSummary) -> Result<Self, Refusal> {
        Ok(Self {
            audience: token(pb.audience)?,
            lifecycle: token(pb.lifecycle)?,
            generation: pb.generation,
            intent_revision_id: pb.intent_revision_id,
            intent_moderation: pb.intent_moderation.map(token).transpose()?,
            latest_revision_id: pb.latest_revision_id,
            latest_moderation: pb.latest_moderation.map(token).transpose()?,
            review_withdrawn: pb.review_withdrawn,
            has_review_context: match pb.review_context_present {
                Some(explicit) => Some(explicit),
                None if pb.has_review_context => Some(true),
                None => None,
            },
            has_draft_changes: pb.has_draft_changes,
            current_public: pb.current_public.map(|current| CurrentPublicSummary {
                revision_id: current.revision_id,
                title: current.title,
                tham: current.tham,
                comments: current.comments,
            }),
        })
    }
}

impl TryFrom<writing_pb::AuthorWorkList> for AuthorWorkList {
    type Error = Refusal;
    fn try_from(pb: writing_pb::AuthorWorkList) -> Result<Self, Refusal> {
        Ok(Self {
            works: pb
                .works
                .into_iter()
                .map(|card| {
                    Ok(AuthorWorkCard {
                        work_id: card.work_id,
                        title: card.title,
                        label: card.label,
                        draft_version: card.draft_version,
                        updated_at: card.updated_at_rfc3339,
                        created_at: card.created_at_rfc3339,
                        first_published_at: card.first_published_at_rfc3339,
                        publication: card.publication.map(TryInto::try_into).transpose()?,
                        views: card.views.and_then(views),
                        excerpt: card.excerpt.filter(|text| !text.is_empty()),
                    })
                })
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
            tab_counts: pb.tab_counts.map(|c| AuthorTabCounts {
                published: c.published,
                drafts: c.drafts,
            }),
        })
    }
}

impl WireDecode for AuthorWorkList {
    type Proto = writing_pb::AuthorWorkList;
}

// ---------------------------------------------------------------------------------------------
// Tags.

impl From<tags_pb::TagRef> for TagRefDto {
    fn from(pb: tags_pb::TagRef) -> Self {
        Self {
            tag_id: pb.tag_id,
            label: pb.label,
            slug: pb.slug,
        }
    }
}

impl From<tags_pb::Tag> for TagDto {
    fn from(pb: tags_pb::Tag) -> Self {
        Self {
            tag_id: pb.tag_id,
            facet: pb.facet,
            label: pb.label,
            slug: pb.slug,
            description: pb.description,
            status: pb.status,
            successor: pb.successor.map(Into::into),
            parent: pb.parent.map(Into::into),
        }
    }
}

impl TryFrom<tags_pb::TagList> for TagList {
    type Error = Refusal;
    fn try_from(pb: tags_pb::TagList) -> Result<Self, Refusal> {
        Ok(Self {
            tags: pb.tags.into_iter().map(Into::into).collect(),
            truncated: pb.truncated,
            next_cursor: pb.next_cursor,
            parent: pb.parent.map(Into::into),
        })
    }
}

impl WireDecode for TagList {
    type Proto = tags_pb::TagList;
}

impl TryFrom<tags_pb::TagSuggestionList> for TagSuggestions {
    type Error = Refusal;
    fn try_from(pb: tags_pb::TagSuggestionList) -> Result<Self, Refusal> {
        Ok(Self {
            query: pb.query,
            suggestions: pb
                .suggestions
                .into_iter()
                .map(|suggestion| {
                    Ok(TagSuggestion {
                        tag: required(suggestion.tag, "missing suggested tag")?.into(),
                        match_kind: suggestion.r#match,
                        via_alias: suggestion.via_alias,
                    })
                })
                .collect::<Result<_, Refusal>>()?,
        })
    }
}

impl WireDecode for TagSuggestions {
    type Proto = tags_pb::TagSuggestionList;
}

impl TryFrom<tags_pb::TagResolution> for TagResolution {
    type Error = Refusal;
    fn try_from(pb: tags_pb::TagResolution) -> Result<Self, Refusal> {
        Ok(Self {
            resolution: pb.resolution,
            tag: required(pb.tag, "missing resolved tag")?.into(),
        })
    }
}

impl WireDecode for TagResolution {
    type Proto = tags_pb::TagResolution;
}

impl TryFrom<tags_pb::DraftTags> for DraftTags {
    type Error = Refusal;
    fn try_from(pb: tags_pb::DraftTags) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            version: pb.version,
            form: pb.form.map(Into::into),
            themes: pb.themes.into_iter().map(Into::into).collect(),
        })
    }
}

impl WireDecode for DraftTags {
    type Proto = tags_pb::DraftTags;
}

impl TryFrom<tags_pb::SavedDraftTags> for SavedDraftTags {
    type Error = Refusal;
    fn try_from(pb: tags_pb::SavedDraftTags) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            version: pb.version,
            changed: pb.changed,
            form: pb.form,
            themes: pb.themes,
        })
    }
}

impl WireDecode for SavedDraftTags {
    type Proto = tags_pb::SavedDraftTags;
}

/// The whole desired state: a cleared form is sent as an explicit clear, never an omission.
impl WireEncode for SaveDraftTagsRequest {
    type Proto = tags_pb::SaveDraftTagsRequest;
    fn to_proto(&self) -> Self::Proto {
        use tags_pb::save_draft_tags_request::FormChoice;
        tags_pb::SaveDraftTagsRequest {
            expected_version: Some(self.expected_version),
            form_choice: Some(match &self.form {
                Some(id) => FormChoice::FormId(id.clone()),
                None => FormChoice::FormClear(true),
            }),
            themes: self.themes.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Publication reads.

impl TryFrom<publication_pb::Publication> for Publication {
    type Error = Refusal;
    fn try_from(pb: publication_pb::Publication) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            revision_id: pb.revision_id,
            title: pb.title,
            author_display_name: pb.author_display_name,
            author: pb.author.map(AuthorProjection::from),
            published_at: pb.published_at_rfc3339,
            images: pb
                .images
                .into_iter()
                .map(DraftImage::try_from)
                .collect::<Result<_, _>>()?,
            document: required(pb.document, "missing publication document")?.try_into()?,
            tags: pb.tags.into_iter().map(Into::into).collect(),
            child_tags: pb.child_tags.into_iter().map(Into::into).collect(),
        })
    }
}

impl WireDecode for Publication {
    type Proto = publication_pb::Publication;
}

impl TryFrom<publication_pb::ReaderResponse> for ReaderResponse {
    type Error = Refusal;
    fn try_from(pb: publication_pb::ReaderResponse) -> Result<Self, Refusal> {
        use publication_pb::reader_response::Status;
        Ok(match required(pb.status, "missing reader status")? {
            Status::Published(work) => Self::Published(work.try_into()?),
            Status::Hidden(work) => Self::Hidden {
                work_id: work.work_id,
            },
            Status::AuthorDeleted(work) => Self::AuthorDeleted {
                work_id: work.work_id,
            },
            Status::ReviewWithdrawn(work) => Self::ReviewWithdrawn {
                work_id: work.work_id,
                author_name: work.author_name,
                account_kind: crate::contract::AccountKind::from_wire(work.account_kind.as_deref()),
            },
        })
    }
}

impl WireDecode for ReaderResponse {
    type Proto = publication_pb::ReaderResponse;
}

// ---------------------------------------------------------------------------------------------
// Author publication commands, state and review.

impl WireEncode for CaptureSnapshotRequest {
    type Proto = publication_pb::CaptureSnapshotRequest;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::CaptureSnapshotRequest {
            command_key: Some(self.command_key.clone()),
            expected_draft_version: Some(self.expected_draft_version),
            expected_metadata_version: Some(self.expected_metadata_version),
        }
    }
}

impl TryFrom<publication_pb::CapturedSnapshot> for CapturedSnapshot {
    type Error = Refusal;
    fn try_from(pb: publication_pb::CapturedSnapshot) -> Result<Self, Refusal> {
        Ok(Self {
            outcome: pb.outcome,
            revision_id: pb.revision_id,
            content_hash: pb.content_hash,
            metadata_snapshot_id: pb.metadata_snapshot_id,
            draft_version: pb.draft_version,
            metadata_version: pb.metadata_version,
            replayed: pb.replayed,
        })
    }
}

impl WireDecode for CapturedSnapshot {
    type Proto = publication_pb::CapturedSnapshot;
}

impl WireEncode for RequestPublicRequest {
    type Proto = publication_pb::RequestPublicRequest;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::RequestPublicRequest {
            review_level: None,
            command_key: Some(self.command_key.clone()),
            revision_id: Some(self.revision_id.clone()),
            expected_generation: Some(self.expected_generation),
        }
    }
}

impl TryFrom<publication_pb::RequestPublicReceipt> for RequestPublicReceipt {
    type Error = Refusal;
    fn try_from(pb: publication_pb::RequestPublicReceipt) -> Result<Self, Refusal> {
        Ok(Self {
            outcome: pb.outcome,
            revision_id: pb.revision_id,
            generation: pb.generation,
            ticket_id: pb.ticket_id,
            replayed: pb.replayed,
        })
    }
}

impl WireDecode for RequestPublicReceipt {
    type Proto = publication_pb::RequestPublicReceipt;
}

impl WireEncode for SetPrivateRequest {
    type Proto = publication_pb::AudienceCommandRequest;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::AudienceCommandRequest {
            command_key: Some(self.command_key.clone()),
            draft_version: self.draft_version,
            draft_generation: self.draft_version.map(|_| self.expected_generation),
            expected_generation: self
                .draft_version
                .is_none()
                .then_some(self.expected_generation),
        }
    }
}

impl TryFrom<publication_pb::AudienceCommandReceipt> for SetPrivateReceipt {
    type Error = Refusal;
    fn try_from(pb: publication_pb::AudienceCommandReceipt) -> Result<Self, Refusal> {
        Ok(Self {
            outcome: pb.outcome,
            generation: pb.generation,
            replayed: pb.replayed,
        })
    }
}

impl WireDecode for SetPrivateReceipt {
    type Proto = publication_pb::AudienceCommandReceipt;
}

fn rejection_kind(raw: i32) -> crate::contract::publication::WorkRejectionKind {
    use super::common_pb::WorkRejectionKind as Wire;
    use crate::contract::publication::WorkRejectionKind;
    match Wire::try_from(raw) {
        Ok(Wire::Policy) => WorkRejectionKind::Policy,
        Ok(Wire::Editorial) => WorkRejectionKind::Editorial,
        _ => WorkRejectionKind::Unknown,
    }
}

impl TryFrom<publication_pb::AuthorRevision> for AuthorRevision {
    type Error = Refusal;
    fn try_from(pb: publication_pb::AuthorRevision) -> Result<Self, Refusal> {
        Ok(Self {
            can_appeal: pb.can_appeal,
            decision_reason: pb.decision_reason,
            reason_message: pb.reason_message,
            reason_code: pb.reason_code,
            reason_kind: pb.reason_kind.map(rejection_kind),
            revision_id: pb.revision_id,
            title: pb.title,
            content_hash: pb.content_hash,
            moderation: token(pb.moderation)?,
            decision_version: pb.decision_version,
            metadata_snapshot_id: pb.metadata_snapshot_id,
            created_at: pb.created_at_rfc3339,
        })
    }
}

impl TryFrom<publication_pb::AuthorPublicationState> for AuthorPublicationState {
    type Error = Refusal;
    fn try_from(pb: publication_pb::AuthorPublicationState) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            audience: token(pb.audience)?,
            lifecycle: token(pb.lifecycle)?,
            generation: pb.generation,
            intent: pb.intent.map(|intent| PublishIntent {
                revision_id: intent.revision_id,
                generation: intent.generation,
            }),
            pointer: pb.pointer.map(|pointer| PublicPointer {
                revision_id: pointer.revision_id,
                intent_generation: pointer.intent_generation,
            }),
            revisions: pb
                .revisions
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            open_ticket: pb.open_ticket.map(|ticket| OpenTicket {
                evaluation_id: ticket.evaluation_id,
                revision_id: ticket.revision_id,
                policy_version: ticket.policy_version,
            }),
        })
    }
}

impl WireDecode for AuthorPublicationState {
    type Proto = publication_pb::AuthorPublicationState;
}

impl From<publication_pb::Appeal> for Appeal {
    fn from(pb: publication_pb::Appeal) -> Self {
        Self {
            id: pb.id,
            work_id: pb.work_id,
            revision_id: pb.revision_id,
            decision_version: pb.decision_version,
            state: pb.state,
            notice: pb.notice,
            resolution_reason: pb.resolution_reason,
            author_reason: pb.author_reason,
            resulting_decision_version: pb.resulting_decision_version,
            created_at: pb.created_at_rfc3339,
        }
    }
}

impl TryFrom<publication_pb::AuthorWorkReview> for AuthorWorkReview {
    type Error = Refusal;
    fn try_from(pb: publication_pb::AuthorWorkReview) -> Result<Self, Refusal> {
        Ok(Self {
            state: required(pb.state, "missing review state")?.try_into()?,
            appeals: pb.appeals.into_iter().map(Into::into).collect(),
            decisions: pb
                .decisions
                .into_iter()
                .map(|decision| {
                    Ok(AuthorWorkDecision {
                        revision_id: decision.revision_id,
                        decision_version: decision.decision_version,
                        outcome: token(decision.outcome)?,
                        is_current: decision.is_current,
                        action_required: decision.action_required,
                        can_appeal: decision.can_appeal,
                        reason: decision.reason,
                        reason_message: decision.reason_message,
                        reason_code: decision.reason_code,
                        reason_kind: decision.reason_kind.map(rejection_kind),
                        decided_at: decision.decided_at_rfc3339,
                        decided_by: decision.decided_by.map(token).transpose()?,
                        reviewer: decision.reviewer.map(|reviewer| DecisionReviewer {
                            pen_name: reviewer.pen_name,
                            avatar: reviewer.avatar.map(Into::into),
                        }),
                    })
                })
                .collect::<Result<_, Refusal>>()?,
        })
    }
}

impl WireDecode for AuthorWorkReview {
    type Proto = publication_pb::AuthorWorkReview;
}

impl TryFrom<publication_pb::SubmittedRevision> for SubmittedRevision {
    type Error = Refusal;
    fn try_from(pb: publication_pb::SubmittedRevision) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            revision_id: pb.revision_id,
            title: pb.title,
            images: pb
                .images
                .into_iter()
                .map(DraftImage::try_from)
                .collect::<Result<_, _>>()?,
            document: required(pb.document, "missing submitted document")?.try_into()?,
            tags: pb.tags.into_iter().map(Into::into).collect(),
            created_at: pb.created_at_rfc3339,
        })
    }
}

impl WireDecode for SubmittedRevision {
    type Proto = publication_pb::SubmittedRevision;
}

impl WireEncode for FileAppealRequest {
    type Proto = publication_pb::FileAppealRequest;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::FileAppealRequest {
            expected_decision_version: Some(self.expected_decision_version),
            author_reason: self.author_reason.clone(),
        }
    }
}

impl TryFrom<publication_pb::FiledAppeal> for Filed {
    type Error = Refusal;
    fn try_from(pb: publication_pb::FiledAppeal) -> Result<Self, Refusal> {
        Ok(Self {
            appeal: required(pb.appeal, "missing filed appeal")?.into(),
            replayed: pb.replayed,
        })
    }
}

impl WireDecode for Filed {
    type Proto = publication_pb::FiledAppeal;
}

// ---------------------------------------------------------------------------------------------
// Saved works.

impl TryFrom<saved_works_pb::SavedWorkState> for SavedWorkState {
    type Error = Refusal;
    fn try_from(pb: saved_works_pb::SavedWorkState) -> Result<Self, Refusal> {
        Ok(Self {
            saved: pb.saved,
            generation: pb.generation,
        })
    }
}

impl WireDecode for SavedWorkState {
    type Proto = saved_works_pb::SavedWorkState;
}

impl From<saved_works_pb::UnreadableSavedWork> for crate::contract::UnreadableSavedWork {
    fn from(work: saved_works_pb::UnreadableSavedWork) -> Self {
        Self {
            work_id: work.work_id,
            generation: work.generation,
            author: work.author.map(AuthorProjection::from),
            first_published_at: work.first_published_at_rfc3339,
        }
    }
}

impl TryFrom<saved_works_pb::SavedWorksPage> for SavedWorksPage {
    type Error = Refusal;
    fn try_from(pb: saved_works_pb::SavedWorksPage) -> Result<Self, Refusal> {
        use saved_works_pb::saved_work_row::Kind;
        Ok(Self {
            items: pb
                .items
                .into_iter()
                .map(|row| {
                    Ok(match required(row.kind, "missing saved work kind")? {
                        Kind::Readable(work) => SavedWorkRow::Readable {
                            work_id: work.work_id,
                            generation: work.generation,
                            saved_at: work.saved_at_rfc3339,
                            title: work.title,
                            form: work.form,
                            published_at: work.published_at_rfc3339,
                            excerpt: work.excerpt,
                            author: work
                                .author
                                .map_or(AuthorProjection::Unsupported, AuthorProjection::from),
                        },
                        Kind::Hidden(work) => SavedWorkRow::Hidden(work.into()),
                        Kind::AuthorDeleted(work) => SavedWorkRow::AuthorDeleted(work.into()),
                    })
                })
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for SavedWorksPage {
    type Proto = saved_works_pb::SavedWorksPage;
}

// ---------------------------------------------------------------------------------------------
// Collections.

impl From<collections_pb::Summary> for Summary {
    fn from(pb: collections_pb::Summary) -> Self {
        Self {
            collection_id: pb.collection_id,
            name: pb.name,
            description: pb.description,
        }
    }
}

fn count(raw: u64) -> Result<usize, Refusal> {
    usize::try_from(raw).map_err(|_| "count out of range")
}

impl TryFrom<collections_pb::PublicListing> for Listing {
    type Error = Refusal;
    fn try_from(pb: collections_pb::PublicListing) -> Result<Self, Refusal> {
        Ok(Self {
            summary: required(pb.summary, "missing collection summary")?.into(),
            readable_count: count(pb.readable_count)?,
        })
    }
}

impl TryFrom<collections_pb::SummaryPage> for Page<OwnerListing> {
    type Error = Refusal;
    fn try_from(pb: collections_pb::SummaryPage) -> Result<Self, Refusal> {
        Ok(Self {
            items: pb
                .items
                .into_iter()
                .map(|item| {
                    Ok(OwnerListing {
                        member_count: item.member_count.map(count).transpose()?,
                        summary: item.into(),
                    })
                })
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for Page<OwnerListing> {
    type Proto = collections_pb::SummaryPage;
}

impl TryFrom<collections_pb::PublicListingPage> for Page<Listing> {
    type Error = Refusal;
    fn try_from(pb: collections_pb::PublicListingPage) -> Result<Self, Refusal> {
        Ok(Self {
            items: pb
                .items
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for Page<Listing> {
    type Proto = collections_pb::PublicListingPage;
}

impl TryFrom<collections_pb::PublicCollection> for PublicCollection {
    type Error = Refusal;
    fn try_from(pb: collections_pb::PublicCollection) -> Result<Self, Refusal> {
        let members = required(pb.members, "missing collection members")?;
        Ok(Self {
            listing: required(pb.listing, "missing collection listing")?.try_into()?,
            members: Page {
                items: members
                    .items
                    .into_iter()
                    .map(|member| Member {
                        work_id: member.work_id,
                        revision_id: member.revision_id,
                        title: member.title,
                    })
                    .collect(),
                next_cursor: members.next_cursor,
            },
        })
    }
}

impl WireDecode for PublicCollection {
    type Proto = collections_pb::PublicCollection;
}

impl TryFrom<collections_pb::ReadingContextResponse> for Option<ReadingContext> {
    type Error = Refusal;
    fn try_from(pb: collections_pb::ReadingContextResponse) -> Result<Self, Refusal> {
        pb.context
            .map(|context| {
                Ok(ReadingContext {
                    summary: required(context.summary, "missing context summary")?.into(),
                    position: count(context.position)?,
                    readable_count: count(context.readable_count)?,
                    previous_work_id: context.previous_work_id,
                    next_work_id: context.next_work_id,
                })
            })
            .transpose()
    }
}

impl WireDecode for Option<ReadingContext> {
    type Proto = collections_pb::ReadingContextResponse;
}

impl TryFrom<collections_pb::OwnerCollection> for OwnerCollection {
    type Error = Refusal;
    fn try_from(pb: collections_pb::OwnerCollection) -> Result<Self, Refusal> {
        Ok(Self {
            summary: required(pb.summary, "missing collection summary")?.into(),
            audience: token(pb.audience)?,
            metadata_version: pb.metadata_version,
            order_version: pb.order_version,
            members: pb
                .members
                .into_iter()
                .map(|member| {
                    Ok(OwnerMember {
                        work_id: member.work_id,
                        available: member.available,
                        title: member.title,
                        status: member.status.map(token).transpose()?,
                    })
                })
                .collect::<Result<_, Refusal>>()?,
        })
    }
}

impl WireDecode for OwnerCollection {
    type Proto = collections_pb::OwnerCollection;
}

impl TryFrom<collections_pb::CommandReceipt> for Receipt {
    type Error = Refusal;
    fn try_from(pb: collections_pb::CommandReceipt) -> Result<Self, Refusal> {
        Ok(Self {
            collection_id: pb.collection_id,
            applied: pb.applied,
        })
    }
}

impl WireDecode for Receipt {
    type Proto = collections_pb::CommandReceipt;
}

impl WireEncode for Metadata {
    type Proto = collections_pb::Metadata;
    fn to_proto(&self) -> Self::Proto {
        collections_pb::Metadata {
            name: Some(self.name.clone()),
            description: self.description.clone(),
        }
    }
}

impl WireEncode for Command {
    type Proto = collections_pb::CommandRequest;
    fn to_proto(&self) -> Self::Proto {
        use collections_pb::command_request::Command as Pb;
        let work = |work_id: &String| collections_pb::WorkCommand {
            work_id: Some(work_id.clone()),
        };
        let audience_token = |audience: &crate::contract::collections::Audience| match audience {
            crate::contract::collections::Audience::Private => "private".to_string(),
            crate::contract::collections::Audience::Public => "public".to_string(),
        };
        let command = match self {
            Self::Edit {
                expected_metadata_version,
                expected_audience,
                metadata,
            } => Pb::Edit(collections_pb::EditCommand {
                expected_metadata_version: Some(*expected_metadata_version),
                name: Some(metadata.name.clone()),
                description: metadata.description.clone(),
                expected_audience: Some(audience_token(expected_audience)),
            }),
            Self::Delete => Pb::Delete(collections_pb::BareCommand {}),
            Self::Add { work_id } => Pb::Add(work(work_id)),
            Self::Remove { work_id } => Pb::Remove(work(work_id)),
            Self::Reorder {
                expected_order_version,
                work_ids,
            } => Pb::Reorder(collections_pb::ReorderCommand {
                expected_order_version: Some(*expected_order_version),
                work_ids: work_ids.clone(),
            }),
            Self::SetAudience {
                expected_metadata_version,
                audience,
            } => Pb::SetAudience(collections_pb::SetAudienceCommand {
                expected_metadata_version: Some(*expected_metadata_version),
                audience: Some(audience_token(audience)),
            }),
        };
        collections_pb::CommandRequest {
            command: Some(command),
        }
    }
}

impl WireEncode for crate::contract::RecordRead {
    type Proto = saved_works_pb::RecordReadRequest;
    fn to_proto(&self) -> Self::Proto {
        saved_works_pb::RecordReadRequest {
            work_id: self.work_id.clone(),
            event_id: self.event_id.clone(),
        }
    }
}

impl TryFrom<saved_works_pb::RecentReads> for crate::contract::RecentReads {
    type Error = Refusal;
    fn try_from(pb: saved_works_pb::RecentReads) -> Result<Self, Refusal> {
        Ok(Self {
            items: pb
                .items
                .into_iter()
                .map(|r| {
                    Ok(crate::contract::RecentRead {
                        work_id: r.work_id,
                        title: r.title,
                        excerpt: r.excerpt,
                        author: required(r.author, "missing recent author")?.into(),
                        opened_at: r.opened_at_rfc3339,
                    })
                })
                .collect::<Result<_, Refusal>>()?,
        })
    }
}

impl WireDecode for crate::contract::RecentReads {
    type Proto = saved_works_pb::RecentReads;
}
