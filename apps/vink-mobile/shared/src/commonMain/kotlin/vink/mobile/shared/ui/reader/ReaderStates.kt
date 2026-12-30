package vink.mobile.shared.ui.reader

import vink.mobile.core.reader.AccountKind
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
    val isBot: Boolean = false,
    val conflictingModeratorRole: Boolean = false,
)

internal data class ReplacementCopy(
    val authorName: String?,
    val isBot: Boolean = false,
    val heading: String,
    val tag: String,
)

internal fun displayTitle(rawTitle: String, copy: ReaderCopy = ReaderCopy.Vi): String =
    rawTitle.trim().ifEmpty { copy.untitled }

internal fun formatUtcDate(rfc3339: String): String {
    val parts = rfc3339.take(10).split('-')
    return if (parts.size == 3 && parts.all { it.isNotEmpty() }) {
        "${parts[2]}/${parts[1]}/${parts[0]}"
    } else {
        rfc3339
    }
}

internal fun resolveAuthorUi(publication: Publication, copy: ReaderCopy = ReaderCopy.Vi): ReaderAuthorUi = when (val auth = publication.author) {
    is AuthorProjection.Linked -> {
        val isBot = auth.author.accountKind == AccountKind.Bot && auth.author.penName.isNotBlank()
        val conflicting = isBot && auth.author.isModerator == true
        ReaderAuthorUi(
            name = auth.author.penName.ifBlank { publication.authorDisplayName },
            identityKey = auth.author.handle.ifBlank { null },
            linked = auth.author,
            // D1: at most one badge; when data conflicts, show Bot only and flag the conflict.
            isModerator = auth.author.isModerator == true && !isBot,
            isBot = isBot,
            conflictingModeratorRole = conflicting,
        )
    }
    is AuthorProjection.Deleted -> ReaderAuthorUi(
        name = auth.label.ifBlank { copy.deletedAccount },
        identityKey = null,
        linked = null,
        isModerator = false,
    )
    is AuthorProjection.Unavailable -> ReaderAuthorUi(
        name = auth.label.ifBlank { publication.authorDisplayName },
        identityKey = null,
        linked = null,
        isModerator = false,
        isBot = auth.accountKind == AccountKind.Bot && auth.label.isNotBlank(),
    )
    AuthorProjection.Unsupported -> ReaderAuthorUi(
        name = copy.unknownAuthor,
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

internal fun replacementCopy(outcome: ReaderOutcome.Replacement, copy: ReaderCopy = ReaderCopy.Vi): ReplacementCopy = when (outcome) {
    is ReaderOutcome.Hidden -> ReplacementCopy(
        authorName = null,
        isBot = false,
        heading = copy.hiddenTitle,
        tag = "reader-hidden",
    )
    is ReaderOutcome.AuthorDeleted -> ReplacementCopy(
        authorName = null,
        isBot = false,
        heading = copy.deletedTitle,
        tag = "reader-author-deleted",
    )
    is ReaderOutcome.ReviewWithdrawn -> {
        val visibleAuthor = outcome.authorName.takeIf { it.isNotBlank() }
        ReplacementCopy(
            authorName = visibleAuthor,
            isBot = visibleAuthor != null && outcome.accountKind == AccountKind.Bot,
            heading = copy.withdrawnTitle,
            tag = "reader-review-withdrawn",
        )
    }
}

internal fun failureProblem(failure: ReadFailure, copy: ReaderCopy = ReaderCopy.Vi): Problem = when (failure) {
    ReadFailure.NotFound -> Problem(
        kind = ProblemKind.NotFound,
        title = copy.notFoundTitle,
        message = copy.notFoundMessage,
    )
    ReadFailure.Unavailable -> Problem(
        kind = ProblemKind.Unavailable,
        title = copy.unavailableTitle,
        message = copy.unavailableMessage,
    ).withAction(RecoveryIntent.Retry, copy.retry)!!
    ReadFailure.Unreadable -> Problem(
        kind = ProblemKind.Unknown,
        title = copy.unreadableTitle,
        message = copy.unreadableMessage,
    )
}

internal fun regionStateFor(state: ReaderState, slow: Boolean): RegionState = if (state.content == null) {
    val phase = when {
        state.inFlight != null -> Phase.Loading(slow = slow)
        state.failure != null -> Phase.Failed(failureProblem(state.failure!!).kind)
        else -> Phase.Cancelled
    }
    RegionState(Content.Absent, phase)
} else {
    val phase = if (state.inFlight != null) Phase.Loading(slow = false) else Phase.Idle
    RegionState(Content.Present(), phase)
}

internal fun pendingRecoveryFor(state: ReaderState, copy: ReaderCopy = ReaderCopy.Vi): PendingRecovery? =
    if (state.content == null && state.inFlight != null && state.failure == ReadFailure.Unavailable) {
        PendingRecovery(RecoveryIntent.Retry, copy.loadingRetry)
    } else {
        null
    }
