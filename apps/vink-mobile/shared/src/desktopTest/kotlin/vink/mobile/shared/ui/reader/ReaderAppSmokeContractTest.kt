package vink.mobile.shared.ui.reader

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.v2.runComposeUiTest
import java.util.concurrent.atomic.AtomicInteger
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.isActive
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.mobile.shared.runtime.ReaderAppSmokeHarness
import vink.mobile.shared.runtime.ReaderLaunchResult
import vink.mobile.shared.runtime.ReaderRuntime
import vink.mobile.shared.runtime.SmokeLoopbackScenario
import vink.mobile.shared.runtime.SmokePublishedExpectation
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

/**
 * Non-opt-in Compose Desktop + loopback HTTP contract & negative-control tests for the Reader
 * smoke journey (`#1184`). Never replaces live Vink App + PostgreSQL verification; verifies
 * oracle sensitivity (broken Refresh button, leaked semantics, pending update clearance, and
 * cleanup on assertion failure) on every `:shared:check`.
 */
@OptIn(ExperimentalTestApi::class)
class ReaderAppSmokeContractTest {
    @Test
    fun loopbackJourneyClearsPendingUpdateOnRefreshToHiddenAndStaysHiddenOnReopen() {
        ReaderAppSmokeHarness.withLoopbackServer(
            scenario = SmokeLoopbackScenario.PublishedThenPendingUpdateThenHidden,
            readDelayMillis = 40L,
        ) { session, server ->
            val result = runReaderPublishedToHiddenUiJourney(
                session = session,
                timeoutMillis = 10_000L,
                extraForbiddenAfterHide = listOf(
                    ReaderAppSmokeHarness.PENDING_UPDATE_TITLE,
                    ReaderAppSmokeHarness.PENDING_UPDATE_LINE,
                ),
                beforeHide = { runtime, probed ->
                    // Deliver a newer revision via real Refresh button so a live pending update
                    // ("Xem bản mới") is visible on screen right before the author hides the work.
                    server.publishSecondRevisionForPendingUpdate()
                    onNodeWithContentDescription("Làm mới").assertIsEnabled().performClick()
                    awaitCondition(
                        timeoutMillis = 10_000L,
                        description = "pending update notice appears after Refresh before set-private",
                    ) {
                        runtime.state.value.inFlight == null &&
                            runtime.state.value.update == ReaderAppSmokeHarness.PENDING_UPDATE_REVISION_ID
                    }
                    onNodeWithTag("reader-update").assertIsDisplayed()
                    onNode(hasText("Xem bản mới") and hasClickAction()).assertIsDisplayed()
                    // Old revision remains shown while update is pending.
                    assertEquals(
                        probed.revisionId,
                        (runtime.state.value.content as ReaderOutcome.Published).publication.revisionId,
                    )
                },
            )
            assertEquals(1, server.setPrivateCalls)
            assertEquals(1, result.setPrivateCallCount)
            assertTrue(result.hiddenCacheControl.lowercase().contains("no-store"))
            assertTrue(server.getReaderCalls >= 5)
        }
    }

    @Test
    fun negativeControlFailsWhenRefreshButtonDoesNotDispatchIntent() {
        ReaderAppSmokeHarness.withLoopbackServer(
            scenario = SmokeLoopbackScenario.PublishedThenHidden,
        ) { session, _ ->
            val failure = assertFailsWith<AssertionError> {
                runReaderPublishedToHiddenUiJourney(
                    session = session,
                    timeoutMillis = 1_200L,
                    routeContent = { runtime ->
                        // Broken UI wiring: swallows ReaderIntent.Refresh from the button.
                        val state by runtime.state.collectAsState()
                        ReaderScreen(
                            state = state,
                            onIntent = { intent ->
                                if (intent != ReaderIntent.Refresh) {
                                    runtime.dispatch(intent)
                                }
                            },
                        )
                    },
                )
            }
            assertTrue(
                failure.message.orEmpty().contains("Timed out") &&
                    failure.message.orEmpty().contains("Làm mới"),
                "Expected Refresh click timeout failure, got: ${failure.message}",
            )
        }
    }

    @Test
    fun negativeControlFailsWhenOldTitleOrPendingUpdateLeaksIntoHiddenSemantics() = runComposeUiTest {
        val work = ReaderAppSmokeHarness.SAMPLE_WORK
        val probed = SmokePublishedExpectation(
            workId = work,
            revisionId = RevisionId("44444444-4444-4444-8444-444444444444"),
            title = "[Mẫu] Mưa trên phố cũ",
            authorDisplayName = "Tác giả mẫu (dữ liệu phát triển)",
            format = DocumentFormat.Markdown,
            source = "# [Mẫu] Mưa trên phố cũ\n\nPhố cũ mưa giăng sợi mỏng,",
            visibleLines = listOf("Phố cũ mưa giăng sợi mỏng,"),
            forbiddenDraftLine = "Khổ đang viết dở — chưa công khai.",
            contentType = "application/protobuf",
        )
        val hiddenState = ReaderState.mount(work).let {
            it.state.complete(it.load!!, ReaderOutcome.Hidden(work))
        }

        var leakedText by mutableStateOf("[Mẫu] Mưa trên phố cũ")
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                Column {
                    Text(leakedText)
                    ReaderScreen(state = hiddenState, onIntent = {})
                }
            }
        }
        waitForIdle()

        val titleLeak = assertFailsWith<AssertionError> {
            assertHiddenOnlyInUiAndAccessibilityTree(probed)
        }
        assertTrue(
            titleLeak.message.orEmpty().contains("leaked"),
            "Expected old title leak failure, got: ${titleLeak.message}",
        )

        leakedText = "Xem bản mới"
        waitForIdle()

        val updateLeak = assertFailsWith<AssertionError> {
            assertHiddenOnlyInUiAndAccessibilityTree(probed)
        }
        assertTrue(
            updateLeak.message.orEmpty().contains("leaked"),
            "Expected pending update leak failure, got: ${updateLeak.message}",
        )
    }

    @Test
    fun resourcesAreDisposedAndScopeCancelledWhenAssertionFailsMidJourney() {
        val trackedScopes = mutableListOf<CoroutineScope>()
        val trackedRuntimes = mutableListOf<ReaderRuntime>()
        val closes = AtomicInteger(0)

        ReaderAppSmokeHarness.withLoopbackServer(
            scenario = SmokeLoopbackScenario.PublishedThenHidden,
        ) { session, server ->
            val failure = assertFailsWith<AssertionError> {
                runReaderPublishedToHiddenUiJourney(
                    session = session,
                    timeoutMillis = 10_000L,
                    openRuntime = { scope ->
                        trackedScopes += scope
                        val seed = session.verifyPublishedSeed()
                        val wrapped = ReaderAppSmokeHarness.openCanonicalLinkWithRead(
                            scope = scope,
                            read = { work ->
                                ReaderOutcome.Published(
                                    vink.mobile.core.reader.Publication(
                                        workId = work,
                                        revisionId = seed.revisionId,
                                        title = seed.title,
                                        authorDisplayName = seed.authorDisplayName,
                                        author = null,
                                        publishedAtRfc3339 = "2026-12-20T00:00:00Z",
                                        document = vink.mobile.core.Document(seed.format, seed.source),
                                        tags = emptyList(),
                                        childTags = emptyList(),
                                    ),
                                )
                            },
                            close = { closes.incrementAndGet() },
                        ) as ReaderLaunchResult.Native
                        trackedRuntimes += wrapped.runtime
                        wrapped
                    },
                    beforeHide = { _, _ ->
                        throw AssertionError("Simulated mid-journey assertion failure")
                    },
                )
            }
            assertEquals("Simulated mid-journey assertion failure", failure.message)
            assertEquals(0, server.setPrivateCalls, "Mid-journey failure before hide must not write")
        }

        assertEquals(1, trackedScopes.size)
        assertEquals(1, trackedRuntimes.size)
        assertFalse(trackedScopes.single().isActive, "CoroutineScope must be cancelled on assertion failure")
        val deadline = System.nanoTime() + 3_000_000_000L
        while (closes.get() == 0 && System.nanoTime() < deadline) {
            Thread.sleep(10)
        }
        assertEquals(1, closes.get(), "ReaderRuntime close() must run once on assertion failure")
        val finalState = trackedRuntimes.single().state.value
        assertNull(finalState.inFlight)
        assertNull(finalState.content)
        assertNull(finalState.failure)
    }
}
