package vink.mobile.core.lifecycle

import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.isAnsweredBy
import vink.mobile.core.testing.PropertyConfig
import vink.mobile.core.testing.PropertyRunner
import vink.mobile.core.testing.PropertyViolation
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertTrue

/**
 * Property-based tests for [ReadOwner], [ReadTicket] and [isAnsweredBy] (AC-01, #1197).
 *
 * Every generated sequence is verified step-by-step against an independent reference model
 * ([OwnerOracle]) that tracks mount identity, scope, generation, active flight, disposal,
 * total started request count and ticket consumption without calling [ReadOwner].
 */
class ReadOwnerPropertyTest {
    private val workPool = listOf(WorkId("work-a"), WorkId("work-b"), WorkId("work-c"))

    private sealed interface OwnerOp {
        val id: Int

        data class Mount(override val id: Int, val work: WorkId) : OwnerOp
        data class Begin(override val id: Int, val intent: ReadIntent) : OwnerOp
        data class ChangeScope(override val id: Int, val work: WorkId) : OwnerOp
        data class Invalidate(override val id: Int) : OwnerOp
        data class Dispose(override val id: Int) : OwnerOp
        data class Remount(override val id: Int, val work: WorkId) : OwnerOp
        data class Complete(override val id: Int, val originStepId: Int) : OwnerOp
        data class CheckAnswer(
            override val id: Int,
            val originStepId: Int,
            val outcomeWork: WorkId,
            val kind: OutcomeKind,
        ) : OwnerOp
    }

    private enum class OutcomeKind {
        Published,
        Hidden,
        AuthorDeleted,
        ReviewWithdrawn,
    }

    private data class OracleTicket(
        val originStepId: Int,
        val mountId: Int,
        val scope: WorkId,
        val generation: Long,
        val intent: ReadIntent,
        val serial: Long,
        var consumed: Boolean = false,
    )

    /** Independent model of one mounted ReadOwner and all tickets ever issued across remounts. */
    private class OwnerOracle {
        var mountId: Int = 0
        var scope: WorkId = WorkId("work-a")
        var generation: Long = 0L
        var isDisposed: Boolean = false
        var activeOriginId: Int? = null
        var mountSerial: Long = 0L
        var totalRequestsStarted: Int = 0
        val tickets = LinkedHashMap<Int, OracleTicket>()

        fun mount(work: WorkId) {
            mountId++
            scope = work
            generation = 0L
            isDisposed = false
            activeOriginId = null
            mountSerial = 0L
        }

        fun begin(stepId: Int, intent: ReadIntent): ExpectedStart {
            if (isDisposed) return ExpectedStart.Refused
            activeOriginId?.let { return ExpectedStart.Joined(it) }
            mountSerial++
            totalRequestsStarted++
            val record = OracleTicket(
                originStepId = stepId,
                mountId = mountId,
                scope = scope,
                generation = generation,
                intent = intent,
                serial = mountSerial,
            )
            tickets[stepId] = record
            activeOriginId = stepId
            return ExpectedStart.Started(record)
        }

        fun changeScope(work: WorkId) {
            scope = work
            generation++
            activeOriginId = null
        }

        fun invalidate() {
            generation++
            activeOriginId = null
        }

        fun dispose() {
            generation++
            activeOriginId = null
            isDisposed = true
        }

        fun canAccept(originStepId: Int): Boolean {
            val record = tickets[originStepId] ?: return false
            return !isDisposed &&
                !record.consumed &&
                activeOriginId == originStepId &&
                record.mountId == mountId &&
                record.scope == scope &&
                record.generation == generation
        }

        fun finish(originStepId: Int): Boolean {
            if (!canAccept(originStepId)) return false
            tickets.getValue(originStepId).consumed = true
            activeOriginId = null
            return true
        }
    }

    private sealed interface ExpectedStart {
        data class Started(val ticket: OracleTicket) : ExpectedStart
        data class Joined(val activeOriginId: Int) : ExpectedStart
        data object Refused : ExpectedStart
    }

    private fun outcomeFor(work: WorkId, kind: OutcomeKind): ReaderOutcome = when (kind) {
        OutcomeKind.Published -> ReaderOutcome.Published(
            Publication(
                workId = work,
                revisionId = RevisionId("rev-1"),
                title = "Tác phẩm",
                authorDisplayName = "Tác giả",
                author = null,
                publishedAtRfc3339 = "2026-12-20T00:00:00Z",
                document = Document(DocumentFormat.Markdown, "Nội dung"),
                tags = emptyList(),
                childTags = emptyList(),
            ),
        )
        OutcomeKind.Hidden -> ReaderOutcome.Hidden(work)
        OutcomeKind.AuthorDeleted -> ReaderOutcome.AuthorDeleted(work)
        OutcomeKind.ReviewWithdrawn -> ReaderOutcome.ReviewWithdrawn(work, "Tác giả")
    }

    /**
     * Keeps only valid commands whose ticket references actually exist in the candidate trace.
     * Guarantees every shrunk counterexample is 100% valid and directly executable.
     */
    private fun sanitize(ops: List<OwnerOp>): List<OwnerOp> {
        if (ops.isEmpty()) return emptyList()
        val first = ops.first()
        if (first !is OwnerOp.Mount) return emptyList()

        val oracle = OwnerOracle()
        val kept = ArrayList<OwnerOp>(ops.size)
        for (op in ops) {
            when (op) {
                is OwnerOp.Mount -> {
                    oracle.mount(op.work)
                    kept += op
                }
                is OwnerOp.Remount -> {
                    oracle.mount(op.work)
                    kept += op
                }
                is OwnerOp.Begin -> {
                    oracle.begin(op.id, op.intent)
                    kept += op
                }
                is OwnerOp.ChangeScope -> {
                    oracle.changeScope(op.work)
                    kept += op
                }
                is OwnerOp.Invalidate -> {
                    oracle.invalidate()
                    kept += op
                }
                is OwnerOp.Dispose -> {
                    oracle.dispose()
                    kept += op
                }
                is OwnerOp.Complete -> {
                    if (op.originStepId in oracle.tickets) {
                        oracle.finish(op.originStepId)
                        kept += op
                    }
                }
                is OwnerOp.CheckAnswer -> {
                    if (op.originStepId in oracle.tickets) {
                        kept += op
                    }
                }
            }
        }
        return kept
    }

    private fun evaluateSequence(ops: List<OwnerOp>): PropertyViolation? {
        if (ops.isEmpty() || ops.first() !is OwnerOp.Mount) {
            return PropertyViolation(1, "valid-trace-start", "starts with Mount", "${ops.firstOrNull()}")
        }

        val oracle = OwnerOracle()
        var owner: ReadOwner<WorkId>? = null
        val realTickets = LinkedHashMap<Int, ReadTicket<WorkId>>()
        var realRequestsStarted = 0

        ops.forEachIndexed { index, op ->
            val stepNo = index + 1
            when (op) {
                is OwnerOp.Mount -> {
                    oracle.mount(op.work)
                    owner = ReadOwner.mount(op.work)
                }
                is OwnerOp.Remount -> {
                    oracle.mount(op.work)
                    owner = ReadOwner.mount(op.work)
                }
                is OwnerOp.Begin -> {
                    val current = owner!!
                    val expected = oracle.begin(op.id, op.intent)
                    val actual = current.begin(op.intent)
                    when (expected) {
                        is ExpectedStart.Started -> {
                            if (actual !is ReadStart.Started) {
                                return PropertyViolation(
                                    stepNo,
                                    "begin-started",
                                    "Started(scope=${expected.ticket.scope}, gen=${expected.ticket.generation}, intent=${expected.ticket.intent}, serial=${expected.ticket.serial})",
                                    actual.toString(),
                                )
                            }
                            realRequestsStarted++
                            owner = actual.owner
                            realTickets[op.id] = actual.ticket
                            val t = actual.ticket
                            if (t.scope != expected.ticket.scope ||
                                t.generation != expected.ticket.generation ||
                                t.intent != expected.ticket.intent ||
                                t.request.serial != expected.ticket.serial
                            ) {
                                return PropertyViolation(
                                    stepNo,
                                    "ticket-fields",
                                    "scope=${expected.ticket.scope}, gen=${expected.ticket.generation}, intent=${expected.ticket.intent}, serial=${expected.ticket.serial}",
                                    "scope=${t.scope}, gen=${t.generation}, intent=${t.intent}, serial=${t.request.serial}",
                                )
                            }
                        }
                        is ExpectedStart.Joined -> {
                            val expectedTicket = realTickets.getValue(expected.activeOriginId)
                            if (actual != ReadStart.Joined(expectedTicket)) {
                                return PropertyViolation(
                                    stepNo,
                                    "begin-joined",
                                    "Joined($expectedTicket)",
                                    actual.toString(),
                                )
                            }
                        }
                        ExpectedStart.Refused -> {
                            if (actual != ReadStart.Refused) {
                                return PropertyViolation(
                                    stepNo,
                                    "begin-refused",
                                    "Refused",
                                    actual.toString(),
                                )
                            }
                        }
                    }
                    if (realRequestsStarted != oracle.totalRequestsStarted) {
                        return PropertyViolation(
                            stepNo,
                            "request-count",
                            "startedRequests=${oracle.totalRequestsStarted}",
                            "startedRequests=$realRequestsStarted",
                        )
                    }
                }
                is OwnerOp.ChangeScope -> {
                    oracle.changeScope(op.work)
                    owner = owner!!.changeScope(op.work)
                }
                is OwnerOp.Invalidate -> {
                    oracle.invalidate()
                    owner = owner!!.invalidate()
                }
                is OwnerOp.Dispose -> {
                    oracle.dispose()
                    owner = owner!!.dispose()
                }
                is OwnerOp.Complete -> {
                    val current = owner!!
                    val ticket = realTickets.getValue(op.originStepId)
                    val expectedAccept = oracle.canAccept(op.originStepId)
                    val actualAccept = current.accepts(ticket)
                    if (actualAccept != expectedAccept) {
                        return PropertyViolation(
                            stepNo,
                            "owner-accepts",
                            "accepts=$expectedAccept for ticket#${op.originStepId} ($ticket)",
                            "accepts=$actualAccept on $current",
                        )
                    }
                    val expectedFinished = oracle.finish(op.originStepId)
                    val nextOwner = current.finish(ticket)
                    if ((nextOwner != null) != expectedFinished) {
                        return PropertyViolation(
                            stepNo,
                            "owner-finish",
                            "finishApplied=$expectedFinished for ticket#${op.originStepId}",
                            "finishApplied=${nextOwner != null} on $current",
                        )
                    }
                    if (nextOwner != null) {
                        owner = nextOwner
                        // Duplicate completion of the exact same ticket must always be refused.
                        if (nextOwner.accepts(ticket) || nextOwner.finish(ticket) != null) {
                            return PropertyViolation(
                                stepNo,
                                "duplicate-finish-refused",
                                "duplicate finish returns null",
                                "duplicate finish accepted on $nextOwner",
                            )
                        }
                    }
                }
                is OwnerOp.CheckAnswer -> {
                    val ticket = realTickets.getValue(op.originStepId)
                    val expectedMatch = oracle.tickets.getValue(op.originStepId).scope == op.outcomeWork
                    val outcome = outcomeFor(op.outcomeWork, op.kind)
                    val actualMatch = ticket.isAnsweredBy(outcome)
                    if (actualMatch != expectedMatch) {
                        return PropertyViolation(
                            stepNo,
                            "ticket-is-answered-by",
                            "isAnsweredBy=$expectedMatch (ticketScope=${ticket.scope}, outcomeWork=${op.outcomeWork})",
                            "isAnsweredBy=$actualMatch",
                        )
                    }
                }
            }

            // Verify full observable ReadOwner state against oracle after every single step.
            val current = owner!!
            val expectedFlight = oracle.activeOriginId?.let { realTickets.getValue(it) }
            if (current.scope != oracle.scope ||
                current.generation != oracle.generation ||
                current.isDisposed != oracle.isDisposed ||
                current.flight != expectedFlight
            ) {
                return PropertyViolation(
                    stepNo,
                    "owner-state-projection",
                    "scope=${oracle.scope}, gen=${oracle.generation}, disposed=${oracle.isDisposed}, flight=$expectedFlight",
                    "scope=${current.scope}, gen=${current.generation}, disposed=${current.isDisposed}, flight=${current.flight}",
                )
            }

            // Cross-check every previously issued ticket's accepts() predicate against the oracle.
            for ((originId, ticket) in realTickets) {
                val expectedAccept = oracle.canAccept(originId)
                val actualAccept = current.accepts(ticket)
                if (actualAccept != expectedAccept) {
                    return PropertyViolation(
                        stepNo,
                        "all-tickets-fence-invariant",
                        "ticket#$originId accepts=$expectedAccept",
                        "ticket#$originId accepts=$actualAccept on $current",
                    )
                }
            }
        }

        return null
    }

    private fun generateGeneralSequence(rng: Random, maxSteps: Int): List<OwnerOp> {
        val steps = ArrayList<OwnerOp>(maxSteps)
        val oracle = OwnerOracle()
        var nextId = 1

        val initialWork = workPool[rng.nextInt(workPool.size)]
        steps += OwnerOp.Mount(nextId++, initialWork)
        oracle.mount(initialWork)

        val targetLength = rng.nextInt(6, maxSteps + 1)
        while (steps.size < targetLength) {
            val issuedIds = oracle.tickets.keys.toList()
            val roll = rng.nextInt(100)
            val op: OwnerOp = when {
                roll < 24 -> {
                    val intent = if (rng.nextBoolean()) ReadIntent.Initial else ReadIntent.Refresh
                    OwnerOp.Begin(nextId++, intent).also { oracle.begin(it.id, it.intent) }
                }
                roll < 42 && issuedIds.isNotEmpty() -> {
                    // Mix current flight (40%) and stale/earlier-mount tickets (60%).
                    val targetId = if (oracle.activeOriginId != null && rng.nextInt(100) < 40) {
                        oracle.activeOriginId!!
                    } else {
                        issuedIds[rng.nextInt(issuedIds.size)]
                    }
                    OwnerOp.Complete(nextId++, targetId).also { oracle.finish(targetId) }
                }
                roll < 58 -> {
                    // Include both scope switch (A -> B) and same-scope changeScope (A -> A).
                    val nextWork = workPool[rng.nextInt(workPool.size)]
                    OwnerOp.ChangeScope(nextId++, nextWork).also { oracle.changeScope(nextWork) }
                }
                roll < 68 -> {
                    OwnerOp.Invalidate(nextId++).also { oracle.invalidate() }
                }
                roll < 77 -> {
                    OwnerOp.Dispose(nextId++).also { oracle.dispose() }
                }
                roll < 89 -> {
                    // Often remount the exact same WorkId to stress multi-mount ticket isolation.
                    val remountWork = if (rng.nextInt(100) < 65) oracle.scope else workPool[rng.nextInt(workPool.size)]
                    OwnerOp.Remount(nextId++, remountWork).also { oracle.mount(remountWork) }
                }
                issuedIds.isNotEmpty() -> {
                    val targetId = issuedIds[rng.nextInt(issuedIds.size)]
                    val ticketScope = oracle.tickets.getValue(targetId).scope
                    val outcomeWork = if (rng.nextInt(100) < 65) {
                        workPool.first { it != ticketScope }
                    } else {
                        ticketScope
                    }
                    val kind = OutcomeKind.entries[rng.nextInt(OutcomeKind.entries.size)]
                    OwnerOp.CheckAnswer(nextId++, targetId, outcomeWork, kind)
                }
                else -> {
                    OwnerOp.Begin(nextId++, ReadIntent.Initial).also { oracle.begin(it.id, it.intent) }
                }
            }
            steps += op
        }
        return steps
    }

    private fun generateAbaAndRemountBurst(rng: Random, maxSteps: Int): List<OwnerOp> {
        val steps = ArrayList<OwnerOp>(maxSteps)
        val oracle = OwnerOracle()
        var nextId = 1

        val a = workPool[rng.nextInt(workPool.size)]
        val b = workPool.first { it != a }

        fun add(op: OwnerOp) {
            if (steps.size >= maxSteps) return
            when (op) {
                is OwnerOp.Mount -> oracle.mount(op.work)
                is OwnerOp.Remount -> oracle.mount(op.work)
                is OwnerOp.Begin -> oracle.begin(op.id, op.intent)
                is OwnerOp.ChangeScope -> oracle.changeScope(op.work)
                is OwnerOp.Invalidate -> oracle.invalidate()
                is OwnerOp.Dispose -> oracle.dispose()
                is OwnerOp.Complete -> oracle.finish(op.originStepId)
                is OwnerOp.CheckAnswer -> Unit
            }
            steps += op
        }

        // Open A -> duplicate Refresh -> switch B -> switch back A -> optionally remount A or Dispose.
        add(OwnerOp.Mount(nextId++, a))
        add(OwnerOp.Begin(nextId++, ReadIntent.Initial))
        add(OwnerOp.Begin(nextId++, ReadIntent.Refresh))
        add(OwnerOp.ChangeScope(nextId++, b))
        add(OwnerOp.Begin(nextId++, ReadIntent.Initial))
        add(OwnerOp.ChangeScope(nextId++, a))
        add(OwnerOp.Begin(nextId++, ReadIntent.Initial))
        if (rng.nextBoolean()) {
            // Re-open the exact same WorkId in a brand-new mount while old tickets remain pending.
            add(OwnerOp.Dispose(nextId++))
            add(OwnerOp.Remount(nextId++, a))
            add(OwnerOp.Begin(nextId++, ReadIntent.Initial))
            add(OwnerOp.Begin(nextId++, ReadIntent.Refresh))
        }
        // Deliver all issued tickets in a random permutation, plus wrong-WorkId checks.
        val shuffled = oracle.tickets.keys.shuffled(rng)
        for (ticketId in shuffled) {
            if (steps.size >= maxSteps) break
            val wrongWork = if (rng.nextBoolean()) b else a
            add(OwnerOp.CheckAnswer(nextId++, ticketId, wrongWork, OutcomeKind.entries[rng.nextInt(OutcomeKind.entries.size)]))
            add(OwnerOp.Complete(nextId++, ticketId))
        }
        return steps
    }

    private fun formatSequence(ops: List<OwnerOp>, violation: PropertyViolation): String {
        val ticketLabels = LinkedHashMap<Int, String>()
        val oracle = OwnerOracle()
        var counter = 0
        return ops.mapIndexed { idx, op ->
            val mark = if (idx + 1 == violation.firstFailingStep) " <-- FAIL" else ""
            val desc = when (op) {
                is OwnerOp.Mount -> {
                    oracle.mount(op.work)
                    "Mount(${op.work.value})"
                }
                is OwnerOp.Remount -> {
                    oracle.mount(op.work)
                    "Remount(${op.work.value})"
                }
                is OwnerOp.Begin -> when (oracle.begin(op.id, op.intent)) {
                    is ExpectedStart.Started -> {
                        val label = "t${++counter}"
                        ticketLabels[op.id] = label
                        "Begin(${op.intent}) -> $label"
                    }
                    is ExpectedStart.Joined -> "Begin(${op.intent}) -> Joined"
                    ExpectedStart.Refused -> "Begin(${op.intent}) -> Refused"
                }
                is OwnerOp.ChangeScope -> {
                    oracle.changeScope(op.work)
                    "ChangeScope(${op.work.value})"
                }
                is OwnerOp.Invalidate -> {
                    oracle.invalidate()
                    "Invalidate"
                }
                is OwnerOp.Dispose -> {
                    oracle.dispose()
                    "Dispose"
                }
                is OwnerOp.Complete -> {
                    oracle.finish(op.originStepId)
                    "Complete(${ticketLabels[op.originStepId] ?: "step#${op.originStepId}"})"
                }
                is OwnerOp.CheckAnswer ->
                    "CheckAnswer(${ticketLabels[op.originStepId] ?: "step#${op.originStepId}"}, work=${op.outcomeWork.value}, kind=${op.kind})"
            }
            "${idx + 1}. $desc$mark"
        }.joinToString("\n")
    }

    @Test
    fun ownerLifecycleAndMultiMountMatchesIndependentOracle() {
        val config = PropertyConfig.resolve(defaultCases = 150, defaultMaxSteps = 32, seedSalt = 0x01L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.lifecycle.ReadOwnerPropertyTest.ownerLifecycleAndMultiMountMatchesIndependentOracle",
            config = config,
            generate = { rng, _ -> generateGeneralSequence(rng, config.maxSteps) },
            stepCount = { it.size },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkSequence(orig, violation, budget, ::sanitize, eval)
            },
            format = ::formatSequence,
            evaluate = ::evaluateSequence,
        )
        assertTrue(stats.casesExecuted == config.cases)
    }

    @Test
    fun abaSameWorkRemountAndDuplicateRefreshOnlyCommitValidTicket() {
        val config = PropertyConfig.resolve(defaultCases = 100, defaultMaxSteps = 24, seedSalt = 0x02L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.lifecycle.ReadOwnerPropertyTest.abaSameWorkRemountAndDuplicateRefreshOnlyCommitValidTicket",
            config = config,
            generate = { rng, _ -> generateAbaAndRemountBurst(rng, config.maxSteps) },
            stepCount = { it.size },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkSequence(orig, violation, budget, ::sanitize, eval)
            },
            format = ::formatSequence,
            evaluate = ::evaluateSequence,
        )
        assertTrue(stats.casesExecuted == config.cases)
    }
}
