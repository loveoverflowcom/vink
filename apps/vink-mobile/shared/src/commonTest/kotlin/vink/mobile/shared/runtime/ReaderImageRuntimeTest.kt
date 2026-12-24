package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.reader.ReaderImageAnswer
import vink.mobile.core.reader.ReaderImageTicket
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult

class ReaderImageRuntimeTest {
    private val a = WorkId("A")
    private val b = WorkId("B")
    private val picture = ReaderImage(assertNotNull(AssetId.parse("019b8000-0000-7000-8000-000000000001")), 48, 96)
    private val file = ReaderImageAnswer.Loaded(byteArrayOf(1, 2, 3))

    private fun published(work: WorkId, revision: String = "1") = ReaderOutcome.Published(
        Publication(
            work, RevisionId(revision), "Mưa", "Nhật Ánh", null, "2026-12-24T08:00:00Z",
            Document(DocumentFormat.Markdown, "Khổ thơ"), emptyList(), emptyList(), listOf(picture),
        ),
    )

    private fun TestScope.runtime(
        read: suspend (WorkId) -> ReaderResult = { published(it) },
        image: suspend (ReaderImageTicket) -> ReaderImageAnswer,
    ) = ReaderRuntime(a, backgroundScope, read, image = image).also { runCurrent() }

    private fun ReaderRuntime.ticket() = assertNotNull(state.value.imageTicket(picture))

    @Test
    fun aGrantedPictureReachesItsCallerAndAFailureCanBeTriedAgain() = runTest {
        val asked = mutableListOf<ReaderImageTicket>()
        val runtime = runtime { asked += it; if (asked.size == 1) ReaderImageAnswer.Failed else file }
        val ticket = runtime.ticket()
        assertEquals(ReaderImageAnswer.Failed, runtime.loadImage(ticket))
        assertTrue(runtime.state.value.accepts(ticket), "a failure is no refusal")
        assertSame(file, runtime.loadImage(ticket))
        assertEquals(listOf(ticket, ticket), asked)
    }

    @Test
    fun aSupersededRequestIsCancelledAndItsLateAnswerIsDropped() = runTest {
        for (leave in listOf<ReaderIntent>(ReaderIntent.Open(b), ReaderIntent.Dispose)) {
            var cancelled = false
            val late = CompletableDeferred<Unit>()
            var requests = 0
            val runtime = runtime {
                requests++
                try {
                    awaitCancellation()
                } finally {
                    cancelled = true
                    // The transport may still finish its work after it was told to stop.
                    withContext(NonCancellable) { late.await() }
                }
            }
            val ticket = runtime.ticket()
            val load = async { runtime.loadImage(ticket) }
            runCurrent()
            assertFalse(load.isCompleted)
            runtime.dispatch(leave)
            runCurrent()
            assertTrue(cancelled, "$leave")
            late.complete(Unit)
            runCurrent()
            assertNull(load.await(), "$leave")
            assertNull(runtime.loadImage(ticket), "an old ticket sends nothing")
            assertEquals(1, requests, "$leave")
        }
    }

    @Test
    fun aNewPointerStopsPicturesOfTheTextStillOpen() = runTest {
        var revision = "1"
        val answer = CompletableDeferred<ReaderImageAnswer>()
        val runtime = runtime(read = { published(it, revision) }) { answer.await() }
        val load = async { runtime.loadImage(runtime.ticket()) }
        runCurrent()
        revision = "2"
        runtime.dispatch(ReaderIntent.Refresh)
        runCurrent()
        assertEquals(RevisionId("2"), runtime.state.value.update)
        answer.complete(file)
        runCurrent()
        assertNull(load.await())
    }

    @Test
    fun aRefusalRemovesPicturesAndChecksTheWorkOnce() = runTest {
        var reads = 0
        val runtime = runtime(read = { if (++reads == 1) published(it) else ReaderOutcome.Hidden(it) }) { ReaderImageAnswer.Refused }
        val ticket = runtime.ticket()
        val loads = List(3) { async { runtime.loadImage(ticket) } }
        runCurrent()
        loads.forEach { assertNull(it.await()) }
        assertEquals(2, reads)
        assertIs<ReaderOutcome.Hidden>(runtime.state.value.content)
        assertFalse(runtime.state.value.accepts(ticket))
    }

    @Test
    fun aRefusalOfAWorkThatIsStillPublicDoesNotLoop() = runTest {
        var reads = 0
        var requests = 0
        val runtime = runtime(read = { reads++; published(it) }) { requests++; ReaderImageAnswer.Refused }
        assertNull(runtime.loadImage(runtime.ticket()))
        runCurrent()
        assertEquals(listOf(2, 1), listOf(reads, requests))
        assertIs<ReaderOutcome.Published>(runtime.state.value.content)
        assertNull(runtime.state.value.imageTicket(picture))
    }

    @Test
    fun aCallerThatLeavesCancelsOnlyItsOwnRequest() = runTest {
        var cancelled = 0
        val runtime = runtime { try { awaitCancellation() } finally { cancelled++ } }
        val ticket = runtime.ticket()
        val leaving = async { runtime.loadImage(ticket) }
        val staying = async { runtime.loadImage(ticket) }
        runCurrent()
        leaving.cancel()
        runCurrent()
        assertEquals(1, cancelled)
        assertFalse(staying.isCompleted)
        assertTrue(runtime.state.value.accepts(ticket))
        assertNull(runtime.state.value.failure as? ReadFailure)
        staying.cancel()
    }
}
