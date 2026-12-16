package vink.mobile.shared.ui.reader

import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.ui.Content
import vink.ui.PendingRecovery
import vink.ui.Phase
import vink.ui.Problem
import vink.ui.ProblemKind
import vink.ui.RecoveryIntent
import vink.ui.RegionState

internal data class ReaderAuthorUi(
    val name: String,
    val identityKey: String?,
    val linked: PublicAuthorRef?,
    val isModerator: Boolean,
)

internal data class ReplacementCopy(
    val badge: String,
    val authorName: String?,
    val heading: String,
    val detail: String,
    val tag: String,
)

internal fun displayTitle(rawTitle: String): String = rawTitle.trim().ifEmpty { "Chưa đặt tên" }

internal fun formatUtcDate(rfc3339: String): String {
    val parts = rfc3339.take(10).split('-')
    return if (parts.size == 3 && parts.all { it.isNotEmpty() }) {
        "${parts[2]}/${parts[1]}/${parts[0]}"
    } else {
        rfc3339
    }
}

internal fun resolveAuthorUi(publication: Publication): ReaderAuthorUi = when (val auth = publication.author) {
    is AuthorProjection.Linked -> ReaderAuthorUi(
        name = auth.author.penName.ifBlank { publication.authorDisplayName },
        identityKey = auth.author.handle.ifBlank { null },
        linked = auth.author,
        isModerator = auth.author.isModerator == true,
    )
    is AuthorProjection.Deleted -> ReaderAuthorUi(
        name = auth.label.ifBlank { "Tài khoản đã xóa" },
        identityKey = null,
        linked = null,
        isModerator = false,
    )
    is AuthorProjection.Unavailable -> ReaderAuthorUi(
        name = auth.label.ifBlank { publication.authorDisplayName },
        identityKey = null,
        linked = null,
        isModerator = false,
    )
    AuthorProjection.Unsupported -> ReaderAuthorUi(
        name = "Chưa xác nhận được tác giả",
        identityKey = null,
        linked = null,
        isModerator = false,
    )
    null -> ReaderAuthorUi(
        name = publication.authorDisplayName,
        identityKey = publication.authorDisplayName.takeIf { it.isNotBlank() },
        linked = null,
        isModerator = false,
    )
}

internal fun replacementCopy(outcome: ReaderOutcome.Replacement): ReplacementCopy = when (outcome) {
    is ReaderOutcome.Hidden -> ReplacementCopy(
        badge = "Không hiển thị",
        authorName = null,
        heading = "Nội dung đã được ẩn",
        detail = "Tác phẩm này không còn hiển thị với người đọc.",
        tag = "reader-hidden",
    )
    is ReaderOutcome.AuthorDeleted -> ReplacementCopy(
        badge = "Đã xóa",
        authorName = null,
        heading = "Tác phẩm đã bị xóa",
        detail = "Bạn vẫn có thể đọc các nhận xét còn hiển thị.",
        tag = "reader-author-deleted",
    )
    is ReaderOutcome.ReviewWithdrawn -> ReplacementCopy(
        badge = "Gỡ sau kiểm duyệt",
        authorName = outcome.authorName.takeIf { it.isNotBlank() },
        heading = "Bản này đã bị gỡ sau khi kiểm duyệt.",
        detail = "Bản công khai của tác phẩm đã được rút sau khi kiểm duyệt.",
        tag = "reader-review-withdrawn",
    )
}

internal fun failureProblem(failure: ReadFailure, canReturn: Boolean): Problem {
    val base = when (failure) {
        ReadFailure.NotFound -> Problem(
            kind = ProblemKind.NotFound,
            title = "Không tìm thấy trang này.",
            message = "Hãy kiểm tra lại đường dẫn.",
        )
        ReadFailure.Unavailable -> Problem(
            kind = ProblemKind.Unavailable,
            title = "Tạm thời chưa đọc được nội dung.",
            message = "Chưa thể tải nội dung lúc này.",
        ).withAction(RecoveryIntent.Retry, "Thử lại")!!
        ReadFailure.Unreadable -> Problem(
            kind = ProblemKind.Unknown,
            title = "Chưa thể hiển thị tác phẩm này.",
            message = "Phiên bản ứng dụng hiện tại chưa đọc được dữ liệu trả về.",
        )
    }
    return if (canReturn) {
        base.withAction(RecoveryIntent.Return, "Quay lại") ?: base
    } else {
        base
    }
}

internal fun regionStateFor(state: ReaderState, slow: Boolean): RegionState = if (state.content == null) {
    val phase = when {
        state.inFlight != null -> Phase.Loading(slow = slow)
        state.failure != null -> Phase.Failed(failureProblem(state.failure!!, canReturn = false).kind)
        else -> Phase.Cancelled
    }
    RegionState(Content.Absent, phase)
} else {
    val phase = if (state.inFlight != null) Phase.Loading(slow = false) else Phase.Idle
    RegionState(Content.Present(), phase)
}

internal fun pendingRecoveryFor(state: ReaderState): PendingRecovery? =
    if (state.content == null && state.inFlight != null && state.failure == ReadFailure.Unavailable) {
        PendingRecovery(RecoveryIntent.Retry, "Đang tải…")
    } else {
        null
    }
