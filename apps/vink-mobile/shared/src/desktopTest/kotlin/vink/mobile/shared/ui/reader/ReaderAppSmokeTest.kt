package vink.mobile.shared.ui.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.dp
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotSame
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.junit.Assume.assumeTrue
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.mobile.shared.runtime.ReaderAppSmokeHarness
import vink.mobile.shared.runtime.ReaderAppSmokeSession
import vink.mobile.shared.runtime.ReaderLaunchResult
import vink.mobile.shared.runtime.ReaderRuntime
import vink.mobile.shared.runtime.SmokePublishedExpectation
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

internal data class ReaderAppSmokeJourneyResult(
    val workId: WorkId,
    val revisionId: RevisionId,
    val publishedTitle: String,
    val publishedContentType: String,
    val hiddenContentType: String,
    val hiddenCacheControl: String,
    val setPrivateCallCount: Int,
    val observedReopenStateCount: Int,
)

/**
 * Opt-in live Vink App Reader UI smoke test (`#1060`, `#1184`, `CHOICE-01 = A`).
 *
 * Run only against a fresh, disposable `dev-seed` PostgreSQL database (`VINK_PROFILE=local`,
 * `vink-app migrate`, `dev-seed`, `serve-api`, `VINK_DEV_PRINCIPAL=11111111-1111-4111-8111-111111111111`)
 * by setting `VINK_READER_SMOKE_ORIGIN=http://127.0.0.1:<port>`.
 *
 * Unmounting and reopening [ReaderRoute] with a fresh [ReaderRuntime] verifies client cache
 * absence across route remounts; OS process death remains scoped to Android `#1062` / iOS `#1063`.
 */
@OptIn(ExperimentalTestApi::class)
class ReaderAppSmokeTest {
    @Test
    fun publishedThenHiddenThroughUiAndReopen() {
        val origin = ReaderAppSmokeHarness.resolveOptInOrigin()
        assumeTrue(
            "Skipping live Vink App Reader UI smoke: VINK_READER_SMOKE_ORIGIN is not set",
            origin != null,
        )
        val session = ReaderAppSmokeHarness.createSession(origin!!)
        val result = runReaderPublishedToHiddenUiJourney(session)
        assertEquals(1, result.setPrivateCallCount, "Live smoke must call set-private exactly once")
        assertTrue(result.observedReopenStateCount >= 1, "Reopen must observe initial/settled states")
    }
}

@OptIn(ExperimentalTestApi::class)
internal fun runReaderPublishedToHiddenUiJourney(
    session: ReaderAppSmokeSession,
    timeoutMillis: Long = 15_000L,
    extraForbiddenAfterHide: List<String> = emptyList(),
    beforeHide: (ComposeUiTest.(ReaderRuntime, SmokePublishedExpectation) -> Unit)? = null,
    openRuntime: (CoroutineScope) -> ReaderLaunchResult = { scope -> session.openCanonicalLink(scope) },
    routeContent: @Composable (ReaderRuntime) -> Unit = { runtime -> ReaderRoute(runtime = runtime) },
): ReaderAppSmokeJourneyResult {
    // Step 1 (AC-01 / AC-02): Independent HTTP preflight & seed verification BEFORE any write.
    val probed = session.verifyPublishedSeed()
    assertEquals(0, session.setPrivateCallCount, "Step 1: no mutation allowed during seed verification")

    val scopes = mutableListOf<CoroutineScope>()
    val runtimes = mutableListOf<ReaderRuntime>()
    var result: ReaderAppSmokeJourneyResult? = null

    try {
        runComposeUiTest {
            val firstScope = CoroutineScope(SupervisorJob() + Dispatchers.IO).also { scopes += it }
            val firstLaunch = assertIs<ReaderLaunchResult.Native>(
                openRuntime(firstScope),
                "Step 2 (AC-02): canonical URL must launch native ReaderRuntime",
            )
            assertEquals(probed.workId, firstLaunch.workId, "Step 2 (AC-02): launch WorkId mismatch")
            val firstRuntime = firstLaunch.runtime.also { runtimes += it }

            var mounted by mutableStateOf(true)
            var activeRuntime by mutableStateOf(firstRuntime)

            setContent {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    Box(Modifier.size(360.dp, 640.dp)) {
                        if (mounted) {
                            routeContent(activeRuntime)
                        }
                    }
                }
            }

            try {
                // Step 2 (AC-02): Observe runtime state AND Compose semantics before hiding.
                awaitCondition(
                    timeoutMillis = timeoutMillis,
                    description = "Step 2 (AC-02): initial Published load & reader-paper semantics",
                ) {
                    val state = firstRuntime.state.value
                    state.inFlight == null &&
                        state.content is ReaderOutcome.Published &&
                        hasTaggedNode("reader-paper")
                }

                val initialState = firstRuntime.state.value
                assertNull(initialState.failure, "Step 2 (AC-02): initial Published load must not fail")
                assertNull(initialState.update, "Step 2 (AC-02): initial load must have no pending update")
                val shown = assertIs<ReaderOutcome.Published>(initialState.content).publication
                assertEquals(probed.workId, shown.workId, "Step 2 (AC-02): runtime WorkId mismatch vs probe")
                assertEquals(probed.revisionId, shown.revisionId, "Step 2 (AC-02): runtime RevisionId mismatch vs probe")
                assertEquals(probed.title, shown.title, "Step 2 (AC-02): runtime title mismatch vs probe")
                assertEquals(
                    probed.authorDisplayName,
                    shown.authorDisplayName,
                    "Step 2 (AC-02): runtime author mismatch vs probe",
                )
                assertEquals(probed.format, shown.document.format, "Step 2 (AC-02): runtime format mismatch vs probe")
                assertEquals(probed.source, shown.document.source, "Step 2 (AC-02): runtime source mismatch vs probe")

                onNodeWithTag("reader-paper").assertExists()
                onNodeWithTag("reader-title").assertIsDisplayed()
                onNodeWithText(probed.title).assertIsDisplayed()
                onNodeWithText(probed.authorDisplayName).assertIsDisplayed()
                for (line in probed.visibleLines) {
                    onNodeWithText(line, substring = true).performScrollTo().assertIsDisplayed()
                }
                onNodeWithText(probed.forbiddenDraftLine, substring = true).assertDoesNotExist()
                onNodeWithTag("reader-hidden").assertDoesNotExist()
                onNodeWithContentDescription("Làm mới").assertIsDisplayed().assertIsEnabled()

                beforeHide?.invoke(this, firstRuntime, probed)

                // Step 3 (AC-03): Mutate once via independent probe, verify HTTP 200 Hidden + no-store,
                // then trigger Refresh strictly through ReaderRoute's semantics button.
                val hiddenEvidence = session.hideAndVerifyHidden()
                assertEquals(1, session.setPrivateCallCount, "Step 3 (AC-03): set-private must run exactly once")
                assertEquals(probed.workId, hiddenEvidence.workId, "Step 3 (AC-03): probe Hidden WorkId mismatch")
                assertTrue(
                    hiddenEvidence.cacheControl.lowercase().contains("no-store"),
                    "Step 3 (AC-03): probe Hidden must carry Cache-Control: no-store",
                )

                val stateBeforeRefreshClick = firstRuntime.state.value
                onNodeWithContentDescription("Làm mới").assertIsEnabled().performClick()

                awaitCondition(
                    timeoutMillis = timeoutMillis,
                    description = "Step 3 (AC-03): clicking 'Làm mới' transitions ReaderRoute to Hidden",
                ) {
                    val current = firstRuntime.state.value
                    current !== stateBeforeRefreshClick &&
                        current.inFlight == null &&
                        current.content is ReaderOutcome.Hidden &&
                        hasTaggedNode("reader-hidden")
                }

                val afterRefresh = firstRuntime.state.value
                assertEquals(
                    ReaderOutcome.Hidden(probed.workId),
                    afterRefresh.content,
                    "Step 3 (AC-03): runtime content after Refresh click must be Hidden",
                )
                assertNull(afterRefresh.update, "Step 3 (AC-03): pending update must be cleared on Hidden")
                assertNull(afterRefresh.failure, "Step 3 (AC-03): Hidden replacement must clear failure")
                assertNull(afterRefresh.inFlight, "Step 3 (AC-03): Refresh must finish cleanly")
                assertHiddenOnlyInUiAndAccessibilityTree(probed, extraForbiddenAfterHide)

                // Step 4 (AC-04): Unmount ReaderRoute, verify dispose, reopen same canonical URL
                // with a fresh ReaderRuntime and assert no old article ever flashes from first display.
                mounted = false
                waitForIdle()
                awaitCondition(
                    timeoutMillis = timeoutMillis,
                    description = "Step 4 (AC-04): unmounting ReaderRoute disposes first runtime",
                ) {
                    val disposed = firstRuntime.state.value
                    disposed.inFlight == null && disposed.content == null && disposed.failure == null
                }
                onNodeWithTag("reader-hidden").assertDoesNotExist()
                onNodeWithTag("reader-paper").assertDoesNotExist()

                val reopenScope = CoroutineScope(SupervisorJob() + Dispatchers.IO).also { scopes += it }
                val reopenLaunch = assertIs<ReaderLaunchResult.Native>(
                    openRuntime(reopenScope),
                    "Step 4 (AC-04): reopening canonical URL must launch native ReaderRuntime",
                )
                assertEquals(probed.workId, reopenLaunch.workId, "Step 4 (AC-04): reopened WorkId mismatch")
                val reopenedRuntime = reopenLaunch.runtime.also { runtimes += it }
                assertNotSame(firstRuntime, reopenedRuntime, "Step 4 (AC-04): reopen must use a fresh ReaderRuntime")

                val observedReopenStates = CopyOnWriteArrayList<ReaderState>()
                observedReopenStates += reopenedRuntime.state.value
                reopenScope.launch(Dispatchers.Unconfined) {
                    reopenedRuntime.state.collect { observedReopenStates += it }
                }

                activeRuntime = reopenedRuntime
                mounted = true
                // Check from the very first composed frame before network settles.
                waitForIdle()
                assertNoOldContentInSemanticsTree(probed, extraForbiddenAfterHide)

                awaitCondition(
                    timeoutMillis = timeoutMillis,
                    description = "Step 4 (AC-04): reopened ReaderRoute settles to Hidden without showing old article",
                ) {
                    assertNoOldContentInSemanticsTree(probed, extraForbiddenAfterHide)
                    val current = reopenedRuntime.state.value
                    current.inFlight == null &&
                        current.content is ReaderOutcome.Hidden &&
                        hasTaggedNode("reader-hidden")
                }

                assertTrue(
                    observedReopenStates.none { it.content is ReaderOutcome.Published },
                    "Step 4 (AC-04): reopened runtime must never emit Published content",
                )
                assertTrue(
                    observedReopenStates.none { it.update != null },
                    "Step 4 (AC-04): reopened runtime must never emit a pending update",
                )

                val afterReopen = reopenedRuntime.state.value
                assertEquals(ReaderOutcome.Hidden(probed.workId), afterReopen.content)
                assertNull(afterReopen.update)
                assertNull(afterReopen.failure)
                assertHiddenOnlyInUiAndAccessibilityTree(probed, extraForbiddenAfterHide)
                assertEquals(1, session.setPrivateCallCount, "Journey must keep set-private count at 1")

                result = ReaderAppSmokeJourneyResult(
                    workId = probed.workId,
                    revisionId = probed.revisionId,
                    publishedTitle = probed.title,
                    publishedContentType = probed.contentType,
                    hiddenContentType = hiddenEvidence.contentType,
                    hiddenCacheControl = hiddenEvidence.cacheControl,
                    setPrivateCallCount = session.setPrivateCallCount,
                    observedReopenStateCount = observedReopenStates.size,
                )
            } finally {
                mounted = false
                runCatching { waitForIdle() }
            }
        }
    } finally {
        for (runtime in runtimes) {
            runCatching { runtime.dispatch(ReaderIntent.Dispose) }
        }
        for (scope in scopes) {
            runCatching { scope.cancel() }
        }
    }

    return checkNotNull(result) { "Reader smoke journey completed without producing a result" }
}

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.awaitCondition(
    timeoutMillis: Long,
    description: String,
    condition: () -> Boolean,
) {
    val deadlineNanos = System.nanoTime() + timeoutMillis * 1_000_000L
    while (true) {
        waitForIdle()
        if (condition()) return
        if (System.nanoTime() >= deadlineNanos) {
            throw AssertionError("Timed out after ${timeoutMillis}ms waiting for: $description")
        }
        Thread.sleep(20)
    }
}

@OptIn(ExperimentalTestApi::class)
private fun ComposeUiTest.hasTaggedNode(tag: String): Boolean =
    onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.TestTag, tag), useUnmergedTree = false)
        .fetchSemanticsNodes()
        .isNotEmpty()

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertHiddenOnlyInUiAndAccessibilityTree(
    probed: SmokePublishedExpectation,
    extraForbidden: List<String> = emptyList(),
) {
    onNodeWithTag("reader-hidden").assertIsDisplayed()
    onNodeWithTag("reader-replacement-title").assertIsDisplayed()
    onNodeWithText("Không hiển thị").assertIsDisplayed()
    onNodeWithText("Nội dung đã được ẩn").assertIsDisplayed()
    onNodeWithText("Tác phẩm này không còn hiển thị với người đọc.").assertIsDisplayed()

    onNodeWithTag("reader-paper").assertDoesNotExist()
    onNodeWithTag("reader-header").assertDoesNotExist()
    onNodeWithTag("reader-title").assertDoesNotExist()
    onNodeWithTag("reader-update").assertDoesNotExist()
    onNodeWithTag("reader-refresh-failed").assertDoesNotExist()

    assertNoOldContentInSemanticsTree(probed, extraForbidden)
}

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertNoOldContentInSemanticsTree(
    probed: SmokePublishedExpectation,
    extraForbidden: List<String> = emptyList(),
) {
    val forbidden = buildList {
        add(probed.title)
        add("Mưa trên phố cũ")
        add(probed.authorDisplayName)
        addAll(probed.visibleLines)
        add(probed.forbiddenDraftLine)
        add("Xem bản mới")
        add("Tác phẩm vừa có bản cập nhật.")
        addAll(extraForbidden)
    }.distinct()

    assertAbsentFromReaderSemantics(forbidden)
}

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertAbsentFromReaderSemantics(forbidden: List<String>) {
    for (useUnmergedTree in listOf(false, true)) {
        val treeName = if (useUnmergedTree) "unmerged" else "merged"
        val texts = collectAllSemanticsStrings(useUnmergedTree)
        for ((index, needle) in forbidden.withIndex()) {
            val leaked = texts.firstOrNull { it.contains(needle) }
            if (leaked != null) {
                val report = buildSanitizedUiFailureReport(
                    caseName = "assertAbsentFromReaderSemantics",
                    check = "forbidden content absent from $treeName semantics tree",
                    expected = "0 nodes matching forbidden[$index] (len=${needle.length})",
                    actual = "Old article or pending update leaked into $treeName semantics tree " +
                        "(forbidden[$index] len=${needle.length} matched node text len=${leaked.length})",
                    includeUnmerged = true,
                )
                throw vink.mobile.shared.testing.ReaderDiagnosticSanitizer.assertionError(report)
            }
        }
    }
}

@OptIn(ExperimentalTestApi::class)
private fun ComposeUiTest.collectAllSemanticsStrings(useUnmergedTree: Boolean): List<String> {
    val strings = mutableListOf<String>()
    val nodes = onAllNodes(SemanticsMatcher("any") { true }, useUnmergedTree = useUnmergedTree)
        .fetchSemanticsNodes()
    for (node in nodes) {
        node.config.getOrNull(SemanticsProperties.Text)?.forEach { strings += it.text }
        node.config.getOrNull(SemanticsProperties.EditableText)?.let { strings += it.text }
        node.config.getOrNull(SemanticsProperties.ContentDescription)?.forEach { strings += it }
        node.config.getOrNull(SemanticsProperties.StateDescription)?.let { strings += it }
    }
    return strings
}
