//! What a page says about reading and saving a draft. The editor and its tag panel
//! ([`super::work_info`]) use the same words, so they stand below both.

#[cfg(any(feature = "browser", test))]
use crate::contract::ApiError;
use crate::desk_state::Failure;
use crate::tag_state::TagStatus;

/// The read of the tags a draft already has. A draft the server never had needs none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
pub(crate) enum TagLoad {
    Loading,
    Ready,
    Failed(Failure),
}

pub(crate) fn failure_short_label(failure: Failure) -> &'static str {
    match failure {
        Failure::Offline => "Mất kết nối",
        Failure::Network | Failure::Unexpected => "Chưa rõ đã lưu",
        Failure::Unavailable => "Máy chủ lỗi",
        Failure::Unauthenticated => "Phiên hết hạn",
        Failure::Forbidden | Failure::NotFound | Failure::Invalid => "Bị từ chối",
        Failure::InvalidTitle => "Tiêu đề cần sửa",
        Failure::ImageUnusable => "Ảnh cần bỏ",
    }
}

pub(crate) fn failure_reason(failure: Failure) -> &'static str {
    match failure {
        Failure::Offline => "Trình duyệt báo mất kết nối.",
        Failure::Network => "Mất phản hồi từ máy chủ; chưa rõ bản nháp đã được lưu hay chưa.",
        Failure::Unavailable => "Máy chủ tạm không phục vụ.",
        Failure::Unauthenticated => {
            "Phiên đăng nhập đã hết nên chưa lưu được. Hãy đăng nhập lại ở mục Tôi trong một thẻ khác rồi lưu lại."
        }
        Failure::Forbidden => "Yêu cầu bị từ chối.",
        Failure::NotFound => "Không tìm thấy bản nháp.",
        Failure::Invalid => "Nội dung không hợp lệ.",
        Failure::InvalidTitle => "Tiêu đề chưa hợp lệ.",
        Failure::ImageUnusable => "Có ảnh không dùng được trong bài. Hãy bỏ ảnh được đánh dấu.",
        Failure::Unexpected => "Phản hồi không xác định; chưa rõ bản nháp đã được lưu hay chưa.",
    }
}

/// The short tag state shown in “Tùy chọn bài viết”; confirmed tags need no label (#593 AC-12).
pub(crate) fn tag_status_label(status: &TagStatus) -> Option<&'static str> {
    Some(match status {
        TagStatus::Saved { .. } => return None,
        TagStatus::Unsaved => "Chưa lưu thẻ",
        TagStatus::Saving => "Đang lưu thẻ…",
        TagStatus::Conflict { .. } => "Thẻ đã đổi ở nơi khác",
        TagStatus::Failed(failure) if crate::tag_state::uncertain(*failure) => {
            "Chưa xác nhận lưu thẻ"
        }
        TagStatus::Failed(_) | TagStatus::Refused(_) => "Thẻ chưa lưu được",
    })
}

pub(crate) fn tag_status_detail(status: &TagStatus) -> String {
    match status {
        TagStatus::Saved { .. } => "Thẻ đã lưu.".into(),
        TagStatus::Unsaved => "Thẻ có thay đổi chưa lưu.".into(),
        TagStatus::Saving => "Đang chờ máy chủ xác nhận thẻ đã gửi.".into(),
        TagStatus::Conflict { .. } => {
            "Thẻ đã được lưu khác ở nơi khác; chưa ghi đè lựa chọn nào.".into()
        }
        TagStatus::Refused(refusal) => crate::ui::adapters::tag_refusal_text(refusal),
        TagStatus::Failed(failure) => format!(
            "{} Lựa chọn còn trên trang này.",
            tag_failure_reason(*failure)
        ),
    }
}

pub(crate) fn tag_failure_reason(failure: Failure) -> &'static str {
    match failure {
        Failure::Network => "Mất phản hồi từ máy chủ; chưa rõ thẻ đã được lưu hay chưa.",
        Failure::Unexpected => "Phản hồi không xác định; chưa rõ thẻ đã được lưu hay chưa.",
        other => failure_reason(other),
    }
}

/// Why the draft could not be read or written, in the terms the author is told.
#[cfg(any(feature = "browser", test))]
pub(crate) fn failure(error: &ApiError) -> Failure {
    match error {
        ApiError::Network if is_offline() => Failure::Offline,
        ApiError::Network => Failure::Network,
        ApiError::Unavailable => Failure::Unavailable,
        ApiError::Unauthenticated => Failure::Unauthenticated,
        ApiError::Forbidden => Failure::Forbidden,
        ApiError::NotFound => Failure::NotFound,
        ApiError::Invalid { .. } | ApiError::InvalidSubmission { .. } => Failure::Invalid,
        ApiError::ImagesUnusable { .. } => Failure::ImageUnusable,
        // Draft routes never answer the discussion or endorsement codes; treat them like any
        // unexpected reply.
        ApiError::VersionConflict { .. }
        | ApiError::CommentsClosed
        | ApiError::TargetUnavailable
        | ApiError::KeyReused
        | ApiError::AuthorSuspended
        | ApiError::CommentRemoved
        | ApiError::SelfEndorsement
        | ApiError::EndorsementNotPermitted
        | ApiError::EndorsementConflict { .. }
        | ApiError::RevisionChanged { .. }
        | ApiError::TagConflict { .. }
        | ApiError::TagRefused(_)
        | ApiError::SnapshotConflict { .. }
        | ApiError::GenerationConflict { .. }
        | ApiError::RevisionRejected
        | ApiError::UnknownRevision
        | ApiError::WorkUnavailable
        | ApiError::SelfFollow
        | ApiError::RelationshipListPrivate
        | ApiError::ProfileGone
        | ApiError::FollowActorUnavailable
        | ApiError::FollowConflict { .. }
        | ApiError::FollowKeyReused
        | ApiError::CollectionLimit
        | ApiError::SavedWorksLimit
        | ApiError::HandleRefused(_)
        | ApiError::Unexpected { .. } => Failure::Unexpected,
    }
}

#[cfg(any(feature = "browser", test))]
fn is_offline() -> bool {
    #[cfg(feature = "browser")]
    {
        !leptos::prelude::window().navigator().on_line()
    }
    #[cfg(not(feature = "browser"))]
    {
        false
    }
}
