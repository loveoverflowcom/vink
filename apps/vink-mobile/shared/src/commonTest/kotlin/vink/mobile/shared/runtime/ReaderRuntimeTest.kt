package vink.mobile.shared.runtime

import kotlin.coroutines.CoroutineContext
import kotlin.test.Test
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.Runnable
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
        val trace = ReaderRuntimeTrace("joinsRefreshAndRejectsLate404AfterReturningToSameWork").apply {
            aliases.registerWorkAlias(a, "A")
            aliases.registerWorkAlias(b, "B")
        }
        val calls = mutableListOf<WorkId>()
        val late = CompletableDeferred<Unit>()
        var cancelled = false
        var closed = false
        trace.attach(
            work = a,
            scope = this,
            read = { work ->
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
            },
            close = { closed = true },
        )
        repeat(5) { trace.dispatch(ReaderIntent.Refresh) }
        testScheduler.runCurrent()
        trace.assertRequestedWorks(listOf(a), "refresh joins initial in-flight request")
        trace.assertCondition(
            trace.duplicateLoadCount == 0,
            check = "refresh deduplication",
            expected = "duplicateLoads=0",
            actual = "duplicateLoads=${trace.duplicateLoadCount}",
        )
        trace.dispatch(ReaderIntent.Open(b))
        testScheduler.runCurrent()
        trace.dispatch(ReaderIntent.Open(a))
        testScheduler.runCurrent()
        trace.assertCondition(cancelled, "B flight cancelled on A->B->A", "cancelled=true", "cancelled=$cancelled")
        trace.assertRequestedWorks(listOf(a, b, a), "A -> B -> A request sequence")
        late.complete(Unit)
        testScheduler.runCurrent()
        trace.assertContent(ReaderOutcome.Hidden(a), "A->B->A keeps latest Hidden after late 404")
        trace.assertFailure(null, "late 404 from initial A must be ignored")
        trace.assertCondition(
            trace.lateIgnoredCount == 1 && trace.duplicateLoadCount == 0,
            check = "late 404 classified separately from duplicate load",
            expected = "lateIgnored=1, duplicateLoads=0",
            actual = "lateIgnored=${trace.lateIgnoredCount}, duplicateLoads=${trace.duplicateLoadCount}",
        )
        trace.dispatch(ReaderIntent.Dispose)
        trace.dispatch(ReaderIntent.Retry)
        testScheduler.runCurrent()
        trace.assertCondition(closed, "transport closed on Dispose", "closed=true", "closed=$closed")
        trace.assertCloseCount(1, "transport closed once")
        trace.assertContent(null, "content cleared on Dispose")
        trace.assertRequestCount(3, "Retry after Dispose starts no new request")
    }

    @Test
    fun bothDisposeAndParentCancellationReclaimTheFlight() = runTest {
        for (dispose in listOf(true, false)) {
            val mode = if (dispose) "dispose" else "parentCancel"
            val trace = ReaderRuntimeTrace("bothDisposeAndParentCancellationReclaimTheFlight[$mode]").apply {
                aliases.registerWorkAlias(a, "A")
            }
            var cancelled = false
            trace.attach(a, backgroundScope, {
                try {
                    awaitCancellation()
                } finally {
                    cancelled = true
                }
            })
            testScheduler.runCurrent()
            if (dispose) trace.dispatch(ReaderIntent.Dispose) else backgroundScope.cancel()
            testScheduler.runCurrent()
            trace.assertCondition(cancelled, "$mode cancels in-flight read", "cancelled=true", "cancelled=$cancelled")
            trace.assertFailure(null, "$mode never turns cancellation into failure")
            trace.assertInFlight(null, "$mode clears inFlight")
        }
    }

    @Test
    fun disposeBeforeActorStartsNeverOpensTransport() {
        // Delay the actor, then run its children immediately to exercise the race deterministically.
        var actor: Runnable? = null
        val dispatcher = object : CoroutineDispatcher() {
            override fun dispatch(context: CoroutineContext, block: Runnable) {
                if (actor == null) actor = block else block.run()
            }
        }
        val scope = CoroutineScope(dispatcher)
        val trace = ReaderRuntimeTrace("disposeBeforeActorStartsNeverOpensTransport").apply {
            aliases.registerWorkAlias(a, "A")
        }
        var reads = 0
        var closes = 0
        try {
            trace.attach(a, scope, { reads++; ReaderOutcome.Hidden(it) }, { closes++ })
            trace.dispatch(ReaderIntent.Dispose)
            actor!!.run()
            trace.assertRequestCount(0, "no transport request before actor starts after Dispose")
            trace.assertCondition(reads == 0, "read lambda count", "reads=0", "reads=$reads")
            trace.assertCondition(closes == 1, "close lambda count", "closes=1", "closes=$closes")
            trace.assertCloseCount(1, "close recorded once")
            trace.assertInFlight(null, "inFlight cleared after early Dispose")
            trace.assertContent(null, "content absent after early Dispose")
        } finally {
            scope.cancel()
        }
    }
}
