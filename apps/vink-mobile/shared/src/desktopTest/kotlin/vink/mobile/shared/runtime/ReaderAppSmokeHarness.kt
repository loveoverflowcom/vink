package vink.mobile.shared.runtime

import kotlinx.coroutines.CoroutineScope
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.data.remote.ReaderAppProbe
import vink.mobile.shared.data.remote.ReaderAppSmokeOrigin
import vink.mobile.shared.data.remote.ReaderSmokeLoopbackMode
import vink.mobile.shared.data.remote.ReaderSmokeLoopbackServer

internal data class SmokePublishedExpectation(
    val workId: WorkId,
    val revisionId: RevisionId,
    val title: String,
    val authorDisplayName: String,
    val format: DocumentFormat,
    val source: String,
    val visibleLines: List<String>,
    val forbiddenDraftLine: String,
    val contentType: String,
)

internal data class SmokeHiddenEvidence(
    val workId: WorkId,
    val contentType: String,
    val cacheControl: String,
)

internal enum class SmokeLoopbackScenario {
    PublishedThenHidden,
    PublishedThenPendingUpdateThenHidden,
    AlreadyHidden,
    WrongRevision,
    WrongTitle,
    WrongMime,
    HiddenMissingNoStore,
}

internal interface SmokeLoopbackControl {
    val getReaderCalls: Int
    val setPrivateCalls: Int
    fun publishSecondRevisionForPendingUpdate()
}

/**
 * Runtime-layer test bridge for the Vink App Reader smoke test (`#1184`).
 * Keeps [ReaderAppProbe] and loopback HTTP servers inside `data.remote` so UI tests in
 * `vink.mobile.shared.ui.reader` only receive `:core` models, [ReaderRuntime] and callbacks.
 */
internal class ReaderAppSmokeSession(
    origin: String,
    val work: WorkId = ReaderAppSmokeHarness.SAMPLE_WORK,
    val canonicalUrl: String = ReaderAppSmokeHarness.SAMPLE_CANONICAL_URL,
) {
    private val probe = ReaderAppProbe(origin, work)

    val setPrivateCallCount: Int get() = probe.setPrivateCalls
    val getReaderCallCount: Int get() = probe.getReaderCalls

    fun verifyPublishedSeed(): SmokePublishedExpectation {
        val seed = probe.verifyPublishedSeed()
        return SmokePublishedExpectation(
            workId = seed.workId,
            revisionId = seed.revisionId,
            title = seed.title,
            authorDisplayName = seed.authorDisplayName,
            format = seed.format,
            source = seed.source,
            visibleLines = seed.expectedVisibleLines,
            forbiddenDraftLine = seed.forbiddenDraftLine,
            contentType = seed.contentType,
        )
    }

    fun hideAndVerifyHidden(): SmokeHiddenEvidence {
        val result = probe.hideAndVerifyHidden()
        return SmokeHiddenEvidence(
            workId = result.workId,
            contentType = result.contentType,
            cacheControl = result.cacheControl,
        )
    }

    fun verifyHidden(): SmokeHiddenEvidence {
        val result = probe.verifyHidden()
        return SmokeHiddenEvidence(
            workId = result.workId,
            contentType = result.contentType,
            cacheControl = result.cacheControl,
        )
    }

    fun openCanonicalLink(scope: CoroutineScope): ReaderLaunchResult =
        ReaderLinkEntry.open(canonicalUrl, probe.validatedOrigin, scope)
}

internal object ReaderAppSmokeHarness {
    val SAMPLE_WORK: WorkId = ReaderAppProbe.EXPECTED_SAMPLE_WORK
    const val SAMPLE_CANONICAL_URL: String =
        "https://vink.forum/w/33333333-3333-4333-8333-333333333333/mua-tren-pho-cu"
    val PENDING_UPDATE_REVISION_ID: RevisionId =
        RevisionId(ReaderSmokeLoopbackServer.SECOND_REVISION_ID)
    const val PENDING_UPDATE_TITLE: String = ReaderSmokeLoopbackServer.SECOND_REVISION_TITLE
    const val PENDING_UPDATE_LINE: String = ReaderSmokeLoopbackServer.SECOND_REVISION_LINE

    fun resolveOptInOrigin(raw: String? = System.getenv(ReaderAppSmokeOrigin.ENV_NAME)): String? =
        ReaderAppSmokeOrigin.resolveFromEnv(raw)

    fun createSession(
        origin: String,
        work: WorkId = SAMPLE_WORK,
    ): ReaderAppSmokeSession = ReaderAppSmokeSession(origin, work)

    fun openCanonicalLinkWithRead(
        scope: CoroutineScope,
        read: suspend (WorkId) -> ReaderResult,
        close: () -> Unit = {},
    ): ReaderLaunchResult = ReaderLinkEntry.open(
        rawUrl = SAMPLE_CANONICAL_URL,
        scope = scope,
        read = read,
        close = close,
    )

    fun withLoopbackServer(
        scenario: SmokeLoopbackScenario = SmokeLoopbackScenario.PublishedThenHidden,
        readDelayMillis: Long = 0L,
        block: (ReaderAppSmokeSession, SmokeLoopbackControl) -> Unit,
    ) {
        val mode = when (scenario) {
            SmokeLoopbackScenario.PublishedThenHidden -> ReaderSmokeLoopbackMode.PublishedThenHidden
            SmokeLoopbackScenario.PublishedThenPendingUpdateThenHidden ->
                ReaderSmokeLoopbackMode.PublishedThenPendingUpdateThenHidden
            SmokeLoopbackScenario.AlreadyHidden -> ReaderSmokeLoopbackMode.AlreadyHidden
            SmokeLoopbackScenario.WrongRevision -> ReaderSmokeLoopbackMode.WrongRevision
            SmokeLoopbackScenario.WrongTitle -> ReaderSmokeLoopbackMode.WrongTitle
            SmokeLoopbackScenario.WrongMime -> ReaderSmokeLoopbackMode.WrongMime
            SmokeLoopbackScenario.HiddenMissingNoStore -> ReaderSmokeLoopbackMode.HiddenMissingNoStore
        }
        ReaderSmokeLoopbackServer(mode = mode, readDelayMillis = readDelayMillis).use { server ->
            val session = createSession(server.origin)
            val control = object : SmokeLoopbackControl {
                override val getReaderCalls: Int get() = server.getReaderCalls
                override val setPrivateCalls: Int get() = server.setPrivateCalls
                override fun publishSecondRevisionForPendingUpdate() =
                    server.publishSecondRevisionForPendingUpdate()
            }
            block(session, control)
        }
    }
}
