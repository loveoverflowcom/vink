package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome

class ReaderRuntimeTest {
    private val a = WorkId("A")
    private val b = WorkId("B")

    @Test
    fun joinsRefreshAndRejectsLate404AfterReturningToSameWork() = runTest {
        val calls = mutableListOf<WorkId>()
        val late = CompletableDeferred<Unit>()
        var cancelled = false
        var closed = false
        val runtime = ReaderRuntime(a, this, { work ->
            calls += work
            when (calls.size) {
                1 -> {
                    withContext(NonCancellable) { late.await() }
                    ReadFailure.NotFound
                }
                2 -> try {
                    awaitCancellation()
                } finally {
                    cancelled = true
                }
                else -> ReaderOutcome.Hidden(work)
            }
        }, { closed = true })
        repeat(5) { runtime.dispatch(ReaderIntent.Refresh) }
        testScheduler.runCurrent()
        assertEquals(listOf(a), calls)
        runtime.dispatch(ReaderIntent.Open(b))
        testScheduler.runCurrent()
        runtime.dispatch(ReaderIntent.Open(a))
        testScheduler.runCurrent()
        assertTrue(cancelled)
        assertEquals(listOf(a, b, a), calls)
        late.complete(Unit)
        testScheduler.runCurrent()
        assertEquals(ReaderOutcome.Hidden(a), runtime.state.value.content)
        assertNull(runtime.state.value.failure)
        runtime.dispatch(ReaderIntent.Dispose)
        runtime.dispatch(ReaderIntent.Retry)
        testScheduler.runCurrent()
        assertTrue(closed)
        assertNull(runtime.state.value.content)
        assertEquals(3, calls.size)
    }

    @Test
    fun bothDisposeAndParentCancellationReclaimTheFlight() = runTest {
        for (dispose in listOf(true, false)) {
            var cancelled = false
            val runtime = ReaderRuntime(a, backgroundScope, {
                try {
                    awaitCancellation()
                } finally {
                    cancelled = true
                }
            })
            testScheduler.runCurrent()
            if (dispose) runtime.dispatch(ReaderIntent.Dispose) else backgroundScope.cancel()
            testScheduler.runCurrent()
            assertTrue(cancelled)
            assertNull(runtime.state.value.failure)
            assertNull(runtime.state.value.inFlight)
        }
    }
}
