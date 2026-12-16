package vink.mobile.shared.runtime

import kotlinx.coroutines.CoroutineScope
import vink.mobile.core.WorkId
import vink.mobile.core.reader.LinkRejection
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderLinkContext
import vink.mobile.core.reader.ReaderResult
import vink.mobile.core.reader.VinkLink
import vink.mobile.core.reader.VinkLinks

/** Outcome of routing a deep link or in-app Vink URL onto an existing [ReaderRuntime]. */
sealed interface LinkOpenResult {
    data class OpenedReader(val workId: WorkId, val context: ReaderLinkContext) : LinkOpenResult
    data class OpenedWeb(val safeWebUrl: String) : LinkOpenResult
    data class Rejected(val reason: LinkRejection) : LinkOpenResult
}

/** Outcome of a cold-start or standalone link launch into [ReaderRuntime] or safe Web fallback. */
sealed interface ReaderLaunchResult {
    data class Native(
        val runtime: ReaderRuntime,
        val workId: WorkId,
        val context: ReaderLinkContext,
    ) : ReaderLaunchResult

    data class Web(val safeWebUrl: String) : ReaderLaunchResult
    data class Rejected(val reason: LinkRejection) : ReaderLaunchResult
}

/**
 * Routes a raw link on an existing [ReaderRuntime] (warm start / new intent).
 * Canonical `/w/:id/:slug`, legacy `/tac-pham/:id` and stale slugs resolve straight to [WorkId]
 * without issuing an HTTP redirect check; non-Reader public links delegate to [openWeb].
 */
fun ReaderRuntime.openLink(
    rawUrl: String,
    openWeb: (String) -> Unit = {},
): LinkOpenResult = when (val parsed = VinkLinks.parse(rawUrl)) {
    is VinkLink.Reader -> {
        dispatch(ReaderIntent.Open(parsed.workId))
        LinkOpenResult.OpenedReader(parsed.workId, parsed.context)
    }
    is VinkLink.WebFallback -> {
        openWeb(parsed.safeWebUrl)
        LinkOpenResult.OpenedWeb(parsed.safeWebUrl)
    }
    is VinkLink.Rejected -> LinkOpenResult.Rejected(parsed.reason)
}

/**
 * Product entry point from a cold-start URL or platform host adapter (`#1062` Android / `#1063` iOS).
 * API requests always target the trusted configured [baseUrl], never a host parsed from [rawUrl].
 */
object ReaderLinkEntry {
    fun open(
        rawUrl: String,
        baseUrl: String,
        scope: CoroutineScope,
        openWeb: (String) -> Unit = {},
    ): ReaderLaunchResult = when (val parsed = VinkLinks.parse(rawUrl)) {
        is VinkLink.Reader -> ReaderLaunchResult.Native(
            runtime = ReaderRuntime(parsed.workId, baseUrl, scope),
            workId = parsed.workId,
            context = parsed.context,
        )
        is VinkLink.WebFallback -> {
            openWeb(parsed.safeWebUrl)
            ReaderLaunchResult.Web(parsed.safeWebUrl)
        }
        is VinkLink.Rejected -> ReaderLaunchResult.Rejected(parsed.reason)
    }

    internal fun open(
        rawUrl: String,
        scope: CoroutineScope,
        read: suspend (WorkId) -> ReaderResult,
        close: () -> Unit = {},
        openWeb: (String) -> Unit = {},
    ): ReaderLaunchResult = when (val parsed = VinkLinks.parse(rawUrl)) {
        is VinkLink.Reader -> ReaderLaunchResult.Native(
            runtime = ReaderRuntime(parsed.workId, scope, read, close),
            workId = parsed.workId,
            context = parsed.context,
        )
        is VinkLink.WebFallback -> {
            openWeb(parsed.safeWebUrl)
            ReaderLaunchResult.Web(parsed.safeWebUrl)
        }
        is VinkLink.Rejected -> ReaderLaunchResult.Rejected(parsed.reason)
    }
}
