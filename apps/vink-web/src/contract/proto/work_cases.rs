//! Fail-closed Protobuf mappings of the Moderator work cases (#1298).
use super::moderation_pb;
use crate::contract::DraftImage;
use crate::contract::wire::{WireDecode, WireEncode};
use crate::contract::work_cases::{
    AddWorkCaseNote, ConcludeWorkCase, WorkCase, WorkCaseDetail, WorkCaseNote, WorkCaseOutcome,
    WorkCasePage, WorkCaseStatus, WorkCaseVerdict, WorkCaseVersion,
};

type Refusal = &'static str;

impl From<moderation_pb::CaseSummary> for WorkCase {
    fn from(pb: moderation_pb::CaseSummary) -> Self {
        Self {
            review_level: pb.review_level,
            author_kind: pb.author_kind,
            id: pb.id,
            title: pb.title,
            state: pb.state,
            claimed_by: pb.claimed_by,
            created_at: pb.created_at_rfc3339,
            author_name: pb.author_name,
            avatar: pb.avatar.map(Into::into),
            excerpt: pb.excerpt,
        }
    }
}

impl TryFrom<moderation_pb::WorkModerationPage> for WorkCasePage {
    type Error = Refusal;
    fn try_from(pb: moderation_pb::WorkModerationPage) -> Result<Self, Refusal> {
        Ok(Self {
            authority_key: pb.authority_key,
            items: pb.items.into_iter().map(Into::into).collect(),
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for WorkCasePage {
    type Proto = moderation_pb::WorkModerationPage;
}

impl TryFrom<moderation_pb::CaseDetail> for WorkCaseDetail {
    type Error = Refusal;
    fn try_from(pb: moderation_pb::CaseDetail) -> Result<Self, Refusal> {
        Ok(Self {
            images: pb
                .images
                .into_iter()
                .map(DraftImage::try_from)
                .collect::<Result<_, _>>()?,
            review_level: pb.review_level,
            author_kind: pb.author_kind,
            id: pb.id,
            revision_id: pb.revision_id,
            title: pb.title,
            document: pb.document.map(TryInto::try_into).transpose()?,
            author_name: pb.author_name,
            avatar: pb.avatar.map(Into::into),
            version: pb.version,
            state: pb.state,
            claimed_by: pb.claimed_by,
            notes: pb
                .notes
                .into_iter()
                .map(|note| WorkCaseNote {
                    id: note.id,
                    note: note.note,
                    created_at: note.created_at_rfc3339,
                })
                .collect(),
            created_at: pb.created_at_rfc3339,
        })
    }
}

impl WireDecode for WorkCaseDetail {
    type Proto = moderation_pb::CaseDetail;
}

impl TryFrom<moderation_pb::CaseStatus> for WorkCaseStatus {
    type Error = Refusal;
    fn try_from(pb: moderation_pb::CaseStatus) -> Result<Self, Refusal> {
        Ok(Self {
            version: pb.version,
        })
    }
}

impl WireDecode for WorkCaseStatus {
    type Proto = moderation_pb::CaseStatus;
}

impl TryFrom<moderation_pb::ConcludeCaseOutcome> for WorkCaseOutcome {
    type Error = Refusal;
    fn try_from(pb: moderation_pb::ConcludeCaseOutcome) -> Result<Self, Refusal> {
        let verdict = match pb.verdict.as_str() {
            "approved" => WorkCaseVerdict::Approved,
            "rejected" => WorkCaseVerdict::Rejected,
            _ => return Err("unknown case verdict"),
        };
        Ok(Self { verdict })
    }
}

impl WireDecode for WorkCaseOutcome {
    type Proto = moderation_pb::ConcludeCaseOutcome;
}

impl WireEncode for WorkCaseVersion {
    type Proto = moderation_pb::CaseExpectedVersionRequest;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::CaseExpectedVersionRequest {
            expected_version: Some(self.expected_version),
        }
    }
}

impl WireEncode for AddWorkCaseNote {
    type Proto = moderation_pb::AddCaseNoteRequest;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::AddCaseNoteRequest {
            expected_version: Some(self.expected_version),
            note: Some(self.note.clone()),
        }
    }
}

impl WireEncode for ConcludeWorkCase {
    type Proto = moderation_pb::ConcludeCaseRequest;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::ConcludeCaseRequest {
            reason_kind: None,
            expected_version: Some(self.expected_version),
            verdict: Some(self.verdict.as_str().to_owned()),
            reason: self.reason.clone(),
        }
    }
}
