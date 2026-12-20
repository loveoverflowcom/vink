package vink.mobile.shared.runtime

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadIntent
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.mobile.core.reader.ReaderState
import vink.mobile.shared.testing.DiagnosticAliases
import vink.mobile.shared.testing.ReaderDiagnosticSanitizer

/**
 * Test-only lifecycle and request recorder for [ReaderRuntime] (`#1196`, AC-03, AC-04).
 *
 * Wraps [ReaderRuntime] strictly inside test source sets without altering product APIs,
 * runtime behavior, or production artifacts. Never logs on passing runs; builds a sanitized,
 * allowlisted failure report only when an assertion fails or when explicitly formatted.
 */
internal class ReaderRuntimeTrace(
    val caseName: String,
    val aliases: DiagnosticAliases = DiagnosticAliases(),
) {
    private data class ActiveFlight(
        val serial: Int,
        val ticketAlias: String,
        val work: WorkId,
        val generation: Long,
    )

    private data class PendingAnswer(
        val serial: Int,
        val ticketAlias: String,
        val work: WorkId,
        val generation: Long,
        val resultSummary: String,
        val stateAtReturn: ReaderState,
    )

    private val events = mutableListOf<String>()
    private val activeFlights = LinkedHashMap<Int, ActiveFlight>()
    private val pendingAnswers = mutableListOf<PendingAnswer>()
    private var runtimeRef: ReaderRuntime? = null
    private var disposed = false
    private var previousStateSummary = "unmounted"
    private var lastObservedStateSummary = "unmounted"
    private var lastObservedState: ReaderState? = null

    var requestCount: Int = 0
        private set
    var appliedCount: Int = 0
        private set
    var cancelledCount: Int = 0
        private set
    var lateIgnoredCount: Int = 0
        private set
    var duplicateLoadCount: Int = 0
        private set
    var joinedIntentCount: Int = 0
        private set
    var closeCount: Int = 0
        private set

    val runtime: ReaderRuntime
        get() = checkNotNull(runtimeRef) { "ReaderRuntimeTrace '$caseName' has not mounted a runtime yet" }

    fun attach(
        work: WorkId,
        scope: CoroutineScope,
        read: suspend (WorkId) -> ReaderResult,
        close: () -> Unit = {},
    ): ReaderRuntime {
        val created = ReaderRuntime(
            work = work,
            scope = scope,
            read = wrapRead(read),
            close = wrapClose(close),
        )
        bindMountedRuntime(created, "MOUNT")
        return created
    }

    fun openColdLink(
        rawUrl: String,
        scope: CoroutineScope,
        read: suspend (WorkId) -> ReaderResult,
        close: () -> Unit = {},
        openWeb: (String) -> Unit = {},
    ): ReaderLaunchResult {
        val result = ReaderLinkEntry.open(
            rawUrl = rawUrl,
            scope = scope,
            read = wrapRead(read),
            close = wrapClose(close),
            openWeb = openWeb,
        )
        when (result) {
            is ReaderLaunchResult.Native -> bindMountedRuntime(result.runtime, "COLD_LINK_NATIVE")
            is ReaderLaunchResult.Web -> record("COLD_LINK outcome=Web")
            is ReaderLaunchResult.Rejected -> record("COLD_LINK outcome=Rejected(${result.reason.name})")
        }
        return result
    }

    private fun bindMountedRuntime(created: ReaderRuntime, source: String) {
        runtimeRef = created
        disposed = false
        val initial = created.state.value
        val summary = aliases.summarizeState(initial)
        previousStateSummary = "unmounted"
        lastObservedStateSummary = summary
        lastObservedState = initial
        record("$source ${aliases.mount(created)} work=${aliases.work(initial.work)} -> $summary")
    }

    private fun wrapRead(
        delegate: suspend (WorkId) -> ReaderResult,
    ): suspend (WorkId) -> ReaderResult = { work ->
        syncState()
        val stateAtStart = runtimeRef?.state?.value
        val gen = stateAtStart?.generation ?: 0L
        val intent = stateAtStart?.inFlight ?: ReadIntent.Initial
        val serial = ++requestCount
        val ticketAlias = aliases.ticket(serial, work, gen, intent)
        val overlap = activeFlights.values.firstOrNull { it.work == work && it.generation == gen }
        if (overlap != null) {
            duplicateLoadCount++
            record(
                "READ_START req#$serial $ticketAlias requests=$requestCount " +
                    "flag=DUPLICATE_LOAD(overlapWith=${overlap.ticketAlias})",
            )
        } else {
            record("READ_START req#$serial $ticketAlias requests=$requestCount")
        }
        activeFlights[serial] = ActiveFlight(serial, ticketAlias, work, gen)
        try {
            val result = delegate(work)
            activeFlights.remove(serial)
            val stateAtReturn = runtimeRef?.state?.value
            val resultSummary = aliases.summarizeResult(result)
            val superseded = disposed || (
                stateAtReturn != null && (
                    stateAtReturn.generation != gen ||
                        stateAtReturn.work != work ||
                        stateAtReturn.inFlight == null
                    )
                )
            if (superseded) {
                lateIgnoredCount++
                val currentGen = stateAtReturn?.generation?.let(aliases::generation) ?: "none"
                val currentWork = stateAtReturn?.work?.let(aliases::work) ?: "none"
                record(
                    "READ_ANSWERED req#$serial $ticketAlias result=$resultSummary " +
                        "disposition=LATE_IGNORED(ticket=${aliases.work(work)}/${aliases.generation(gen)}," +
                        "current=$currentWork/$currentGen,disposed=$disposed)",
                )
            } else if (stateAtReturn != null) {
                pendingAnswers += PendingAnswer(serial, ticketAlias, work, gen, resultSummary, stateAtReturn)
                record("READ_RETURNED req#$serial $ticketAlias result=$resultSummary disposition=PENDING_APPLY")
            } else {
                record("READ_RETURNED req#$serial $ticketAlias result=$resultSummary disposition=UNBOUND")
            }
            result
        } catch (cancelled: CancellationException) {
            activeFlights.remove(serial)
            cancelledCount++
            record("READ_CANCELLED req#$serial $ticketAlias requests=$requestCount")
            throw cancelled
        } catch (other: Throwable) {
            activeFlights.remove(serial)
            record(
                "READ_EXCEPTION req#$serial $ticketAlias error=${ReaderDiagnosticSanitizer.sanitizeThrowable(other)}",
            )
            throw other
        }
    }

    private fun wrapClose(delegate: () -> Unit): () -> Unit = {
        closeCount++
        disposed = true
        syncState()
        record("CLOSE closes=$closeCount")
        delegate()
    }

    fun dispatch(intent: ReaderIntent) {
        val current = runtimeRef ?: error("ReaderRuntimeTrace '$caseName' has no mounted runtime")
        syncState()
        val before = current.state.value
        val beforeSummary = aliases.summarizeState(before)
        val note = when {
            disposed -> "REFUSED_DISPOSED"
            intent == ReaderIntent.Dispose -> {
                disposed = true
                "DISPOSE"
            }
            before.inFlight != null && (
                intent == ReaderIntent.Refresh ||
                    intent == ReaderIntent.Retry ||
                    (intent is ReaderIntent.Open && intent.work == before.work)
                ) -> {
                joinedIntentCount++
                val joinedTicket = activeFlights.values.lastOrNull()?.ticketAlias ?: "inFlight"
                "JOINED_INFLIGHT($joinedTicket)"
            }
            else -> "DISPATCHED"
        }
        record("INTENT ${aliases.summarizeIntent(intent)} disposition=$note before=$beforeSummary")
        current.dispatch(intent)
        syncState()
    }

    fun openLink(rawUrl: String, openWeb: (String) -> Unit = {}): LinkOpenResult {
        val current = runtimeRef ?: error("ReaderRuntimeTrace '$caseName' has no mounted runtime")
        syncState()
        val before = current.state.value
        val result = current.openLink(rawUrl, openWeb)
        val outcomeSummary = when (result) {
            is LinkOpenResult.OpenedReader -> {
                if (before.inFlight != null && result.workId == before.work) {
                    joinedIntentCount++
                    "OpenedReader(${aliases.work(result.workId)},JOINED_INFLIGHT)"
                } else {
                    "OpenedReader(${aliases.work(result.workId)})"
                }
            }
            is LinkOpenResult.OpenedWeb -> "OpenedWeb"
            is LinkOpenResult.Rejected -> "Rejected(${result.reason.name})"
        }
        record("WARM_LINK outcome=$outcomeSummary before=${aliases.summarizeState(before)}")
        syncState()
        return result
    }

    /** Records an explicit duplicate-load event when verifying harness diagnostics directly. */
    internal fun recordSyntheticDuplicateLoad(work: WorkId, generation: Long) {
        duplicateLoadCount++
        val serial = ++requestCount
        val ticketAlias = aliases.ticket(serial, work, generation, ReadIntent.Refresh)
        record("READ_START req#$serial $ticketAlias requests=$requestCount flag=DUPLICATE_LOAD(synthetic)")
    }

    fun syncState() {
        val current = runtimeRef ?: return
        val now = current.state.value
        val nowSummary = aliases.summarizeState(now)

        if (pendingAnswers.isNotEmpty()) {
            val iterator = pendingAnswers.iterator()
            while (iterator.hasNext()) {
                val pending = iterator.next()
                val sameRef = now === pending.stateAtReturn
                if (!sameRef) {
                    iterator.remove()
                    val appliedByScope = now.work == pending.work &&
                        (now.generation == pending.generation || now.generation == pending.generation + 1) &&
                        !disposed
                    if (appliedByScope) {
                        appliedCount++
                        val beforeSummary = aliases.summarizeState(pending.stateAtReturn)
                        previousStateSummary = beforeSummary
                        lastObservedStateSummary = nowSummary
                        lastObservedState = now
                        record(
                            "ANSWER_APPLIED req#${pending.serial} ${pending.ticketAlias} " +
                                "result=${pending.resultSummary} before=$beforeSummary -> after=$nowSummary",
                        )
                    } else {
                        lateIgnoredCount++
                        record(
                            "ANSWER_DISPOSITION req#${pending.serial} ${pending.ticketAlias} " +
                                "result=${pending.resultSummary} disposition=LATE_IGNORED(" +
                                "ticket=${aliases.work(pending.work)}/${aliases.generation(pending.generation)}," +
                                "current=${aliases.work(now.work)}/${aliases.generation(now.generation)},disposed=$disposed)",
                        )
                    }
                } else if (disposed) {
                    iterator.remove()
                    lateIgnoredCount++
                    record(
                        "ANSWER_DISPOSITION req#${pending.serial} ${pending.ticketAlias} " +
                            "result=${pending.resultSummary} disposition=LATE_IGNORED(disposed=true)",
                    )
                }
            }
        }

        if (nowSummary != lastObservedStateSummary) {
            previousStateSummary = lastObservedStateSummary
            lastObservedStateSummary = nowSummary
            lastObservedState = now
            record("STATE_CHANGE before=$previousStateSummary -> after=$nowSummary")
        }
    }

    fun assertRequestCount(expected: Int, check: String = "request count") {
        syncState()
        if (requestCount != expected) {
            fail(check = check, expected = "requests=$expected", actual = "requests=$requestCount")
        }
    }

    fun assertRequestedWorks(expected: List<WorkId>, check: String = "requested works") {
        syncState()
        val actualAliases = requestedWorkAliases()
        val expectedAliases = expected.map(aliases::work)
        if (actualAliases != expectedAliases) {
            fail(
                check = check,
                expected = "works=$expectedAliases (count=${expectedAliases.size})",
                actual = "works=$actualAliases (count=${actualAliases.size})",
            )
        }
    }

    fun assertContent(expected: ReaderOutcome?, check: String = "runtime.state.content") {
        syncState()
        val actual = runtime.state.value.content
        if (actual != expected) {
            fail(
                check = check,
                expected = aliases.summarizeOutcome(expected),
                actual = aliases.summarizeOutcome(actual),
            )
        }
    }

    fun assertFailure(expected: ReadFailure?, check: String = "runtime.state.failure") {
        syncState()
        val actual = runtime.state.value.failure
        if (actual != expected) {
            fail(
                check = check,
                expected = aliases.summarizeFailure(expected),
                actual = aliases.summarizeFailure(actual),
            )
        }
    }

    fun assertInFlight(expected: ReadIntent?, check: String = "runtime.state.inFlight") {
        syncState()
        val actual = runtime.state.value.inFlight
        if (actual != expected) {
            fail(
                check = check,
                expected = expected?.name ?: "none",
                actual = actual?.name ?: "none",
            )
        }
    }

    fun assertUpdate(expected: RevisionId?, check: String = "runtime.state.update") {
        syncState()
        val actual = runtime.state.value.update
        if (actual != expected) {
            fail(
                check = check,
                expected = expected?.let(aliases::revision) ?: "none",
                actual = actual?.let(aliases::revision) ?: "none",
            )
        }
    }

    fun assertCloseCount(expected: Int, check: String = "transport close count") {
        syncState()
        if (closeCount != expected) {
            fail(check = check, expected = "closes=$expected", actual = "closes=$closeCount")
        }
    }

    fun assertCondition(condition: Boolean, check: String, expected: String, actual: String) {
        syncState()
        if (!condition) {
            fail(check = check, expected = expected, actual = actual)
        }
    }

    fun fail(check: String, expected: String, actual: String, cause: Throwable? = null): Nothing {
        syncState()
        val report = formatReport(check = check, expected = expected, actual = actual)
        throw ReaderDiagnosticSanitizer.assertionError(report, cause)
    }

    fun formatSummaryBlock(): String {
        syncState()
        return buildString {
            appendLine(
                "counts: requests=$requestCount (active=${activeFlights.size}, applied=$appliedCount, " +
                    "cancelled=$cancelledCount, lateIgnored=$lateIgnoredCount, " +
                    "duplicateLoads=$duplicateLoadCount, joinedIntents=$joinedIntentCount, closes=$closeCount)",
            )
            appendLine("state.before: $previousStateSummary")
            appendLine("state.after: $lastObservedStateSummary")
            appendLine("lastEvent: ${events.lastOrNull() ?: "none"}")
            appendLine("trace (${events.size} events):")
            events.forEachIndexed { idx, line ->
                appendLine("  #${idx + 1} $line")
            }
        }.trimEnd()
    }

    fun formatReport(check: String, expected: String, actual: String): String {
        syncState()
        return buildString {
            appendLine("[ReaderRuntime failure] case=$caseName")
            appendLine("check: $check")
            appendLine("expected: $expected")
            appendLine("actual: $actual")
            append(formatSummaryBlock())
        }
    }

    private fun requestedWorkAliases(): List<String> = events
        .filter { it.startsWith("READ_START ") }
        .mapNotNull { line ->
            val start = line.indexOf("ticket#")
            if (start < 0) return@mapNotNull null
            val paren = line.indexOf('(', start)
            val comma = line.indexOf(',', paren + 1)
            if (paren < 0 || comma < 0) null else line.substring(paren + 1, comma)
        }

    private fun record(entry: String) {
        events += ReaderDiagnosticSanitizer.sanitizeSingleLine(entry, maxChars = 480)
    }
}
