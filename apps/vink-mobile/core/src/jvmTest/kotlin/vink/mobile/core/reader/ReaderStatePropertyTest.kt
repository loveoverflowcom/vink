package vink.mobile.core.reader

import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadIntent
import vink.mobile.core.lifecycle.ReadTicket
import vink.mobile.core.testing.PropertyConfig
import vink.mobile.core.testing.PropertyRunner
import vink.mobile.core.testing.PropertyViolation
import vink.mobile.core.testing.ShrinkOutcome
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertTrue

/**
 * Property-based tests for [ReaderState] lifecycle, ticket fencing, visibility revocation,
 * transient error retention and late-404 controls (AC-01 & AC-02, #1197).
 */
class ReaderStatePropertyTest {
    private val workPool = listOf(WorkId("work-a"), WorkId("work-b"), WorkId("work-c"))
    private val revPool = listOf(RevisionId("rev-1"), RevisionId("rev-2"), RevisionId("rev-3"))

    private sealed interface DeliveryPayload {
        data class Published(val work: WorkId, val revision: RevisionId) : DeliveryPayload
        data class Hidden(val work: WorkId) : DeliveryPayload
        data class AuthorDeleted(val work: WorkId) : DeliveryPayload
        data class ReviewWithdrawn(val work: WorkId, val authorName: String) : DeliveryPayload
        data object NotFound : DeliveryPayload
        data object Unavailable : DeliveryPayload
        data object Unreadable : DeliveryPayload

        fun toResult(): ReaderResult = when (this) {
            is Published -> ReaderOutcome.Published(
                Publication(
                    workId = work,
                    revisionId = revision,
                    title = "Tựa ${work.value}/${revision.value}",
                    authorDisplayName = "Nhật Ánh",
                    author = null,
                    publishedAtRfc3339 = "2026-12-20T00:00:00Z",
                    document = Document(DocumentFormat.Markdown, "Thân bài ${work.value} ${revision.value}"),
                    tags = listOf(PublicTag("tag-1", "form", "Thơ", "tho")),
                    childTags = emptyList(),
                ),
            )
            is Hidden -> ReaderOutcome.Hidden(work)
            is AuthorDeleted -> ReaderOutcome.AuthorDeleted(work)
            is ReviewWithdrawn -> ReaderOutcome.ReviewWithdrawn(work, authorName)
            NotFound -> ReadFailure.NotFound
            Unavailable -> ReadFailure.Unavailable
            Unreadable -> ReadFailure.Unreadable
        }

        fun describe(): String = when (this) {
            is Published -> "Published(${work.value}, ${revision.value})"
            is Hidden -> "Hidden(${work.value})"
            is AuthorDeleted -> "AuthorDeleted(${work.value})"
            is ReviewWithdrawn -> "ReviewWithdrawn(${work.value})"
            NotFound -> "404(NotFound)"
            Unavailable -> "Unavailable"
            Unreadable -> "Unreadable"
        }
    }

    private sealed interface ReaderOp {
        val id: Int

        data class Mount(override val id: Int, val work: WorkId) : ReaderOp
        data class Open(override val id: Int, val work: WorkId) : ReaderOp
        data class Refresh(override val id: Int) : ReaderOp
        data class Retry(override val id: Int) : ReaderOp
        data class ShowUpdate(override val id: Int, val revision: RevisionId) : ReaderOp
        data class Dispose(override val id: Int) : ReaderOp
        data class Remount(override val id: Int, val work: WorkId) : ReaderOp
        data class Deliver(override val id: Int, val originStepId: Int, val payload: DeliveryPayload) : ReaderOp
    }

    private data class OracleTicket(
        val originStepId: Int,
        val mountId: Int,
        val scope: WorkId,
        val generation: Long,
        val intent: ReadIntent,
        var consumed: Boolean = false,
    )

    private data class ExpectedTransition(
        val expectedCancelOriginId: Int? = null,
        val expectedLoad: OracleTicket? = null,
    )

    /**
     * Independent reference model of [ReaderState] rules:
     * - Mounts have independent ticket identity (even for the same WorkId).
     * - Only one active flight per mount; duplicate Refresh/Retry/Open(sameWork) joins without new load.
     * - Wrong WorkId on active flight turns into Unreadable and clears content/pending.
     * - Current 404 / Hidden / AuthorDeleted / ReviewWithdrawn drops body & pending and advances fence.
     * - Unavailable keeps only currently permitted content/pending in the active scope/mount.
     * - Stale/duplicate/earlier-mount completions (including late 404 or late Published) are no-ops.
     */
    private class ReaderOracle {
        var mountId: Int = 0
        var work: WorkId = WorkId("work-a")
        var generation: Long = 0L
        var disposed: Boolean = false
        var activeOriginId: Int? = null
        var content: ReaderOutcome? = null
        var failure: ReadFailure? = null
        var pending: ReaderOutcome.Published? = null
        var totalLoads: Int = 0
        val tickets = LinkedHashMap<Int, OracleTicket>()

        val inFlight: ReadIntent?
            get() = activeOriginId?.let { tickets.getValue(it).intent }

        val update: RevisionId?
            get() = pending?.publication?.revisionId

        fun mount(stepId: Int, target: WorkId): ExpectedTransition {
            mountId++
            work = target
            generation = 0L
            disposed = false
            activeOriginId = null
            content = null
            failure = null
            pending = null
            return startFlight(stepId, ReadIntent.Initial)
        }

        fun accept(op: ReaderOp): ExpectedTransition {
            if (disposed) return ExpectedTransition()
            return when (op) {
                is ReaderOp.Open -> if (op.work == work) {
                    startFlight(op.id, ReadIntent.Refresh)
                } else {
                    val cancelled = activeOriginId
                    work = op.work
                    generation++
                    activeOriginId = null
                    content = null
                    failure = null
                    pending = null
                    startFlight(op.id, ReadIntent.Initial).copy(expectedCancelOriginId = cancelled)
                }
                is ReaderOp.Refresh, is ReaderOp.Retry -> startFlight(op.id, ReadIntent.Refresh)
                is ReaderOp.ShowUpdate -> {
                    val offered = pending
                    if (offered != null && offered.publication.revisionId == op.revision) {
                        content = offered
                        pending = null
                    }
                    ExpectedTransition()
                }
                is ReaderOp.Dispose -> {
                    val cancelled = activeOriginId
                    disposed = true
                    generation++
                    activeOriginId = null
                    content = null
                    failure = null
                    pending = null
                    ExpectedTransition(expectedCancelOriginId = cancelled)
                }
                is ReaderOp.Mount, is ReaderOp.Remount, is ReaderOp.Deliver ->
                    error("handled outside accept(): $op")
            }
        }

        fun deliver(originStepId: Int, result: ReaderResult): Boolean {
            val record = tickets[originStepId] ?: return false
            val isCurrent = !disposed &&
                !record.consumed &&
                activeOriginId == originStepId &&
                record.mountId == mountId &&
                record.scope == work &&
                record.generation == generation
            if (!isCurrent) return false

            record.consumed = true
            activeOriginId = null

            val effective = if (result is ReaderOutcome && result.workId != record.scope) {
                ReadFailure.Unreadable
            } else {
                result
            }

            val currentContent = content
            if (currentContent != null && effective != ReadFailure.Unavailable && currentContent::class != effective::class) {
                generation++
            }

            when (effective) {
                is ReadFailure.Unavailable -> {
                    failure = effective
                }
                is ReadFailure -> {
                    content = null
                    pending = null
                    failure = effective
                }
                is ReaderOutcome.Replacement -> {
                    content = effective
                    pending = null
                    failure = null
                }
                is ReaderOutcome.Published -> {
                    val shown = (currentContent as? ReaderOutcome.Published)?.publication
                    if (shown != null && shown.revisionId != effective.publication.revisionId) {
                        pending = effective
                        failure = null
                    } else {
                        content = effective
                        pending = null
                        failure = null
                    }
                }
            }
            return true
        }

        private fun startFlight(stepId: Int, intent: ReadIntent): ExpectedTransition {
            if (disposed || activeOriginId != null) return ExpectedTransition()
            totalLoads++
            val record = OracleTicket(stepId, mountId, work, generation, intent)
            tickets[stepId] = record
            activeOriginId = stepId
            return ExpectedTransition(expectedLoad = record)
        }
    }

    private fun sanitize(ops: List<ReaderOp>): List<ReaderOp> {
        if (ops.isEmpty() || ops.first() !is ReaderOp.Mount) return emptyList()
        val oracle = ReaderOracle()
        val kept = ArrayList<ReaderOp>(ops.size)
        for (op in ops) {
            when (op) {
                is ReaderOp.Mount -> {
                    oracle.mount(op.id, op.work)
                    kept += op
                }
                is ReaderOp.Remount -> {
                    oracle.mount(op.id, op.work)
                    kept += op
                }
                is ReaderOp.Open, is ReaderOp.Refresh, is ReaderOp.Retry, is ReaderOp.ShowUpdate, is ReaderOp.Dispose -> {
                    oracle.accept(op)
                    kept += op
                }
                is ReaderOp.Deliver -> {
                    if (op.originStepId in oracle.tickets) {
                        oracle.deliver(op.originStepId, op.payload.toResult())
                        kept += op
                    }
                }
            }
        }
        return kept
    }

    private fun evaluateSequence(
        ops: List<ReaderOp>,
        extraPostStepCheck: ((stepNo: Int, op: ReaderOp, before: ReaderState?, after: ReaderState, oracle: ReaderOracle, applied: Boolean) -> PropertyViolation?)? = null,
    ): PropertyViolation? {
        if (ops.isEmpty() || ops.first() !is ReaderOp.Mount) {
            return PropertyViolation(1, "valid-trace-start", "starts with Mount", "${ops.firstOrNull()}")
        }

        val oracle = ReaderOracle()
        var state: ReaderState? = null
        val realTickets = LinkedHashMap<Int, ReadTicket<WorkId>>()
        var realLoads = 0

        ops.forEachIndexed { index, op ->
            val stepNo = index + 1
            val before = state
            var appliedDelivery = false

            when (op) {
                is ReaderOp.Mount -> {
                    val expected = oracle.mount(op.id, op.work)
                    val transition = ReaderState.mount(op.work)
                    state = transition.state
                    verifyTransition(stepNo, expected, transition, realTickets)?.let { return it }
                    transition.load?.let {
                        realLoads++
                        realTickets[op.id] = it
                    }
                }
                is ReaderOp.Remount -> {
                    val expected = oracle.mount(op.id, op.work)
                    val transition = ReaderState.mount(op.work)
                    state = transition.state
                    verifyTransition(stepNo, expected, transition, realTickets)?.let { return it }
                    transition.load?.let {
                        realLoads++
                        realTickets[op.id] = it
                    }
                }
                is ReaderOp.Open, is ReaderOp.Refresh, is ReaderOp.Retry, is ReaderOp.ShowUpdate, is ReaderOp.Dispose -> {
                    val intent = when (op) {
                        is ReaderOp.Open -> ReaderIntent.Open(op.work)
                        is ReaderOp.Refresh -> ReaderIntent.Refresh
                        is ReaderOp.Retry -> ReaderIntent.Retry
                        is ReaderOp.ShowUpdate -> ReaderIntent.ShowUpdate(op.revision)
                        is ReaderOp.Dispose -> ReaderIntent.Dispose
                    }
                    val expected = oracle.accept(op)
                    val transition = state!!.accept(intent)
                    state = transition.state
                    verifyTransition(stepNo, expected, transition, realTickets)?.let { return it }
                    transition.load?.let {
                        realLoads++
                        realTickets[op.id] = it
                    }
                }
                is ReaderOp.Deliver -> {
                    val ticket = realTickets.getValue(op.originStepId)
                    val result = op.payload.toResult()
                    val beforeState = state!!
                    appliedDelivery = oracle.deliver(op.originStepId, result)
                    val afterState = beforeState.complete(ticket, result)
                    state = afterState

                    if (!appliedDelivery && afterState !== beforeState) {
                        return PropertyViolation(
                            stepNo,
                            "stale-delivery-no-op",
                            "same ReaderState instance (stale ${op.payload.describe()} ignored)",
                            "changed to work=${afterState.work}, gen=${afterState.generation}, content=${afterState.content}, failure=${afterState.failure}, update=${afterState.update}",
                        )
                    }
                }
            }

            val current = state
            if (realLoads != oracle.totalLoads) {
                return PropertyViolation(
                    stepNo,
                    "load-request-count",
                    "loads=${oracle.totalLoads}",
                    "loads=$realLoads",
                )
            }
            if (current.work != oracle.work ||
                current.generation != oracle.generation ||
                current.inFlight != oracle.inFlight ||
                current.content != oracle.content ||
                current.failure != oracle.failure ||
                current.update != oracle.update
            ) {
                return PropertyViolation(
                    stepNo,
                    "reader-state-matches-oracle",
                    "work=${oracle.work}, gen=${oracle.generation}, inFlight=${oracle.inFlight}, content=${oracle.content}, failure=${oracle.failure}, update=${oracle.update}",
                    "work=${current.work}, gen=${current.generation}, inFlight=${current.inFlight}, content=${current.content}, failure=${current.failure}, update=${current.update}",
                )
            }
            // Scope consistency invariant: shown content always belongs to current work.
            val shown = current.content
            if (shown != null && shown.workId != current.work) {
                return PropertyViolation(
                    stepNo,
                    "content-scope-match",
                    "content.workId == ${current.work}",
                    "content.workId == ${shown.workId}",
                )
            }

            extraPostStepCheck?.invoke(stepNo, op, before, current, oracle, appliedDelivery)?.let { return it }
        }
        return null
    }

    private fun verifyTransition(
        stepNo: Int,
        expected: ExpectedTransition,
        actual: ReaderTransition,
        realTickets: Map<Int, ReadTicket<WorkId>>,
    ): PropertyViolation? {
        val expectedCancel = expected.expectedCancelOriginId?.let { realTickets.getValue(it) }
        if (actual.cancel != expectedCancel) {
            return PropertyViolation(
                stepNo,
                "transition-cancel",
                "cancel=$expectedCancel",
                "cancel=${actual.cancel}",
            )
        }
        val expectedLoad = expected.expectedLoad
        if ((actual.load != null) != (expectedLoad != null)) {
            return PropertyViolation(
                stepNo,
                "transition-load-presence",
                "load=${expectedLoad != null}",
                "load=${actual.load != null} (${actual.load})",
            )
        }
        if (expectedLoad != null && actual.load != null) {
            val t = actual.load
            if (t.scope != expectedLoad.scope || t.generation != expectedLoad.generation || t.intent != expectedLoad.intent) {
                return PropertyViolation(
                    stepNo,
                    "transition-load-ticket",
                    "scope=${expectedLoad.scope}, gen=${expectedLoad.generation}, intent=${expectedLoad.intent}",
                    "scope=${t.scope}, gen=${t.generation}, intent=${t.intent}",
                )
            }
        }
        return null
    }

    private fun randomPayload(rng: Random, ticketScope: WorkId): DeliveryPayload {
        // 20% chance of wrong WorkId on ReaderOutcome to stress AC-01 contract check.
        val answerWork = if (rng.nextInt(100) < 20) {
            workPool.first { it != ticketScope }
        } else {
            ticketScope
        }
        return when (rng.nextInt(100)) {
            in 0..39 -> DeliveryPayload.Published(answerWork, revPool[rng.nextInt(revPool.size)])
            in 40..51 -> DeliveryPayload.Hidden(answerWork)
            in 52..61 -> DeliveryPayload.AuthorDeleted(answerWork)
            in 62..71 -> DeliveryPayload.ReviewWithdrawn(answerWork, "Nhật Ánh")
            in 72..83 -> DeliveryPayload.NotFound
            in 84..93 -> DeliveryPayload.Unavailable
            else -> DeliveryPayload.Unreadable
        }
    }

    private fun generateGeneralSequence(rng: Random, maxSteps: Int): List<ReaderOp> {
        val ops = ArrayList<ReaderOp>(maxSteps)
        val oracle = ReaderOracle()
        var nextId = 1

        val initial = workPool[rng.nextInt(workPool.size)]
        ops += ReaderOp.Mount(nextId++, initial)
        oracle.mount(1, initial)

        val targetLen = rng.nextInt(8, maxSteps + 1)
        while (ops.size < targetLen) {
            val issuedIds = oracle.tickets.keys.toList()
            val roll = rng.nextInt(100)
            val op: ReaderOp = when {
                roll < 36 && issuedIds.isNotEmpty() -> {
                    val targetId = if (oracle.activeOriginId != null && rng.nextInt(100) < 48) {
                        oracle.activeOriginId!!
                    } else {
                        issuedIds[rng.nextInt(issuedIds.size)]
                    }
                    val ticketScope = oracle.tickets.getValue(targetId).scope
                    val payload = randomPayload(rng, ticketScope)
                    ReaderOp.Deliver(nextId++, targetId, payload).also {
                        oracle.deliver(targetId, payload.toResult())
                    }
                }
                roll < 54 -> {
                    // Mix same-work Open(A) and scope-switch Open(B) for A -> B -> A.
                    val nextWork = workPool[rng.nextInt(workPool.size)]
                    ReaderOp.Open(nextId++, nextWork).also { oracle.accept(it) }
                }
                roll < 66 -> ReaderOp.Refresh(nextId++).also { oracle.accept(it) }
                roll < 74 -> ReaderOp.Retry(nextId++).also { oracle.accept(it) }
                roll < 82 -> {
                    val rev = if (oracle.update != null && rng.nextBoolean()) {
                        oracle.update!!
                    } else {
                        revPool[rng.nextInt(revPool.size)]
                    }
                    ReaderOp.ShowUpdate(nextId++, rev).also { oracle.accept(it) }
                }
                roll < 90 -> ReaderOp.Dispose(nextId++).also { oracle.accept(it) }
                else -> {
                    // Prefer remounting the same WorkId to exercise multi-mount ticket isolation.
                    val remountWork = if (rng.nextInt(100) < 65) oracle.work else workPool[rng.nextInt(workPool.size)]
                    ReaderOp.Remount(nextId++, remountWork).also { oracle.mount(it.id, remountWork) }
                }
            }
            ops += op
        }
        return ops
    }

    /**
     * Builds an AC-02 revocation scenario:
     * 1. Mount work A, collect stale tickets (optional earlier mount of A + A -> B -> A + refresh).
     * 2. Load Published(rev-1), optionally load pending update Published(rev-2).
     * 3. Trigger a current removal (404 / Hidden / AuthorDeleted / ReviewWithdrawn).
     * 4. Bombard with stale Published deliveries, stale Unavailable, ShowUpdate(oldRev), and Refresh+Unavailable.
     */
    private fun generateRemovalBarrageSequence(rng: Random, maxSteps: Int): Pair<Int, List<ReaderOp>> {
        val ops = ArrayList<ReaderOp>(maxSteps)
        val oracle = ReaderOracle()
        var nextId = 1
        val a = workPool[rng.nextInt(workPool.size)]
        val b = workPool.first { it != a }

        fun add(op: ReaderOp) {
            if (ops.size >= maxSteps) return
            when (op) {
                is ReaderOp.Mount -> oracle.mount(op.id, op.work)
                is ReaderOp.Remount -> oracle.mount(op.id, op.work)
                is ReaderOp.Deliver -> oracle.deliver(op.originStepId, op.payload.toResult())
                else -> oracle.accept(op)
            }
            ops += op
        }

        // Initial mount of A (optionally superseded by remount of same A or A -> B -> A).
        add(ReaderOp.Mount(nextId++, a))
        val firstTicketId = 1
        if (rng.nextBoolean()) {
            add(ReaderOp.Remount(nextId++, a))
        } else if (rng.nextBoolean()) {
            add(ReaderOp.Open(nextId++, b))
            add(ReaderOp.Open(nextId++, a))
        }

        // Current flight receives Published(rev-1).
        val activeLoad1 = oracle.activeOriginId!!
        add(ReaderOp.Deliver(nextId++, activeLoad1, DeliveryPayload.Published(a, revPool[0])))

        // Optionally produce a pending revision (rev-2).
        if (rng.nextBoolean()) {
            val refreshOp = ReaderOp.Refresh(nextId++)
            add(refreshOp)
            oracle.activeOriginId?.let { activeLoad2 ->
                add(ReaderOp.Deliver(nextId++, activeLoad2, DeliveryPayload.Published(a, revPool[1])))
            }
        }

        // Start a fresh refresh and deliver one of the 4 current removal outcomes.
        val removalRefresh = ReaderOp.Refresh(nextId++)
        add(removalRefresh)
        val removalTicketId = oracle.activeOriginId!!
        val removalPayload = when (rng.nextInt(4)) {
            0 -> DeliveryPayload.NotFound
            1 -> DeliveryPayload.Hidden(a)
            2 -> DeliveryPayload.AuthorDeleted(a)
            else -> DeliveryPayload.ReviewWithdrawn(a, "Nhật Ánh")
        }
        val removalStepId = nextId++
        add(ReaderOp.Deliver(removalStepId, removalTicketId, removalPayload))

        // Record all tickets issued up to and including the removal; none may restore body/pending.
        val preOrRemovalTickets = oracle.tickets.keys.toList()
        // Stale barrage + ShowUpdate attempts + Refresh -> Unavailable (transient error must NOT revive body).
        while (ops.size < maxSteps) {
            when (rng.nextInt(5)) {
                0, 1 -> {
                    val staleId = preOrRemovalTickets[rng.nextInt(preOrRemovalTickets.size)]
                    val rev = revPool[rng.nextInt(revPool.size)]
                    add(ReaderOp.Deliver(nextId++, staleId, DeliveryPayload.Published(a, rev)))
                }
                2 -> {
                    add(ReaderOp.ShowUpdate(nextId++, revPool[rng.nextInt(revPool.size)]))
                }
                3 -> {
                    add(ReaderOp.Deliver(nextId++, firstTicketId, DeliveryPayload.Published(a, revPool[0])))
                }
                else -> {
                    if (oracle.activeOriginId == null) {
                        add(ReaderOp.Refresh(nextId++))
                    } else {
                        add(ReaderOp.Deliver(nextId++, oracle.activeOriginId!!, DeliveryPayload.Unavailable))
                    }
                }
            }
        }
        return removalStepId to ops
    }

    /**
     * Builds an AC-02 transient-error & late-404 control scenario:
     * - Collects stale tickets via A -> B -> A and/or remount of A.
     * - Establishes live Published content (+ optional pending update) on A.
     * - Delivers late 404 (NotFound) on stale tickets -> must NOT disturb live content or pending.
     * - Triggers Refresh -> Unavailable -> must keep permitted live content and pending.
     * - Triggers current 404 (NotFound) -> must drop body and pending, and subsequent Unavailable must keep null.
     */
    private fun generateTransientAndLate404Sequence(rng: Random, maxSteps: Int): Pair<Set<Int>, List<ReaderOp>> {
        val ops = ArrayList<ReaderOp>(maxSteps)
        val oracle = ReaderOracle()
        var nextId = 1
        val a = workPool[rng.nextInt(workPool.size)]
        val b = workPool.first { it != a }
        val late404StepIds = linkedSetOf<Int>()

        fun add(op: ReaderOp) {
            if (ops.size >= maxSteps) return
            when (op) {
                is ReaderOp.Mount -> oracle.mount(op.id, op.work)
                is ReaderOp.Remount -> oracle.mount(op.id, op.work)
                is ReaderOp.Deliver -> oracle.deliver(op.originStepId, op.payload.toResult())
                else -> oracle.accept(op)
            }
            ops += op
        }

        // Create superseded tickets for A (via remount of same A or A -> B -> A).
        add(ReaderOp.Mount(nextId++, a))
        val staleTickets = mutableListOf(1)
        if (rng.nextBoolean()) {
            add(ReaderOp.Open(nextId++, b))
            oracle.activeOriginId?.let { staleTickets += it }
            add(ReaderOp.Open(nextId++, a))
        } else {
            add(ReaderOp.Remount(nextId++, a))
        }

        val liveTicket = oracle.activeOriginId!!
        add(ReaderOp.Deliver(nextId++, liveTicket, DeliveryPayload.Published(a, revPool[0])))
        staleTickets += liveTicket // already consumed: a late 404 replay on it is also stale!

        if (rng.nextBoolean()) {
            add(ReaderOp.Refresh(nextId++))
            oracle.activeOriginId?.let { pendingTicket ->
                add(ReaderOp.Deliver(nextId++, pendingTicket, DeliveryPayload.Published(a, revPool[1])))
                staleTickets += pendingTicket
            }
        }

        // Control 1: late 404s on stale tickets must NEVER wipe live content or pending update.
        repeat(rng.nextInt(1, 4)) {
            val staleId = staleTickets[rng.nextInt(staleTickets.size)]
            val stepId = nextId++
            late404StepIds += stepId
            add(ReaderOp.Deliver(stepId, staleId, DeliveryPayload.NotFound))
        }

        // Transient Unavailable during live session keeps permitted content + pending.
        add(ReaderOp.Refresh(nextId++))
        oracle.activeOriginId?.let { t ->
            add(ReaderOp.Deliver(nextId++, t, DeliveryPayload.Unavailable))
        }

        // Control 2: current 404 (or scope switch / remount) removes content; subsequent Unavailable keeps null.
        if (rng.nextBoolean()) {
            add(ReaderOp.Refresh(nextId++))
            oracle.activeOriginId?.let { t ->
                add(ReaderOp.Deliver(nextId++, t, DeliveryPayload.NotFound))
            }
            add(ReaderOp.Retry(nextId++))
            oracle.activeOriginId?.let { t ->
                add(ReaderOp.Deliver(nextId++, t, DeliveryPayload.Unavailable))
            }
        } else {
            if (rng.nextBoolean()) {
                add(ReaderOp.Open(nextId++, b))
            } else {
                add(ReaderOp.Remount(nextId++, a))
            }
            oracle.activeOriginId?.let { t ->
                add(ReaderOp.Deliver(nextId++, t, DeliveryPayload.Unavailable))
            }
            // Deliver a stale Published from before scope switch / remount -> must stay ignored.
            val staleId = staleTickets[rng.nextInt(staleTickets.size)]
            add(ReaderOp.Deliver(nextId++, staleId, DeliveryPayload.Published(a, revPool[0])))
        }

        return late404StepIds to ops
    }

    private fun formatSequence(ops: List<ReaderOp>, violation: PropertyViolation): String {
        val ticketLabels = LinkedHashMap<Int, String>()
        val oracle = ReaderOracle()
        var counter = 0
        return ops.mapIndexed { idx, op ->
            val mark = if (idx + 1 == violation.firstFailingStep) " <-- FAIL" else ""
            val desc = when (op) {
                is ReaderOp.Mount -> {
                    oracle.mount(op.id, op.work)
                    val label = "t${++counter}"
                    ticketLabels[op.id] = label
                    "Mount(${op.work.value}) -> $label"
                }
                is ReaderOp.Remount -> {
                    oracle.mount(op.id, op.work)
                    val label = "t${++counter}"
                    ticketLabels[op.id] = label
                    "Remount(${op.work.value}) -> $label"
                }
                is ReaderOp.Open -> {
                    val tr = oracle.accept(op)
                    val suffix = tr.expectedLoad?.let {
                        val label = "t${++counter}"
                        ticketLabels[op.id] = label
                        " -> $label"
                    } ?: " -> no-load"
                    "Open(${op.work.value})$suffix"
                }
                is ReaderOp.Refresh -> {
                    val tr = oracle.accept(op)
                    val suffix = tr.expectedLoad?.let {
                        val label = "t${++counter}"
                        ticketLabels[op.id] = label
                        " -> $label"
                    } ?: " -> joined/refused"
                    "Refresh$suffix"
                }
                is ReaderOp.Retry -> {
                    val tr = oracle.accept(op)
                    val suffix = tr.expectedLoad?.let {
                        val label = "t${++counter}"
                        ticketLabels[op.id] = label
                        " -> $label"
                    } ?: " -> joined/refused"
                    "Retry$suffix"
                }
                is ReaderOp.ShowUpdate -> {
                    oracle.accept(op)
                    "ShowUpdate(${op.revision.value})"
                }
                is ReaderOp.Dispose -> {
                    oracle.accept(op)
                    "Dispose"
                }
                is ReaderOp.Deliver -> {
                    oracle.deliver(op.originStepId, op.payload.toResult())
                    "Deliver(${ticketLabels[op.originStepId] ?: "step#${op.originStepId}"}, ${op.payload.describe()})"
                }
            }
            "${idx + 1}. $desc$mark"
        }.joinToString("\n")
    }

    @Test
    fun readerStateMachineMatchesIndependentOracleAcrossInterleavings() {
        val config = PropertyConfig.resolve(defaultCases = 150, defaultMaxSteps = 32, seedSalt = 0x11L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderStatePropertyTest.readerStateMachineMatchesIndependentOracleAcrossInterleavings",
            config = config,
            generate = { rng, _ -> generateGeneralSequence(rng, config.maxSteps) },
            stepCount = { it.size },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkSequence(orig, violation, budget, ::sanitize, eval)
            },
            format = ::formatSequence,
            evaluate = { ops -> evaluateSequence(ops) },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }

    @Test
    fun currentRemovalClearsBodyAndPendingAndBlocksStaleRecovery() {
        val config = PropertyConfig.resolve(defaultCases = 120, defaultMaxSteps = 24, seedSalt = 0x12L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderStatePropertyTest.currentRemovalClearsBodyAndPendingAndBlocksStaleRecovery",
            config = config,
            generate = { rng, _ -> generateRemovalBarrageSequence(rng, config.maxSteps) },
            stepCount = { it.second.size },
            shrink = { orig, violation, budget, eval ->
                val shrunk = PropertyRunner.shrinkSequence(
                    original = orig.second,
                    initialViolation = violation,
                    maxAttempts = budget,
                    sanitize = ::sanitize,
                    evaluate = { candidate -> eval(orig.first to candidate) },
                )
                ShrinkOutcome(orig.first to shrunk.value, shrunk.violation, shrunk.reductions, shrunk.attempts)
            },
            format = { pair, violation -> formatSequence(pair.second, violation) },
            evaluate = { (removalStepId, ops) ->
                var removalSeen = false
                evaluateSequence(ops) { stepNo, op, before, after, _, applied ->
                    if (op.id == removalStepId && applied) {
                        removalSeen = true
                        if (after.content is ReaderOutcome.Published || after.update != null) {
                            return@evaluateSequence PropertyViolation(
                                stepNo,
                                "removal-drops-body-and-pending",
                                "content != Published && update == null",
                                "content=${after.content}, update=${after.update}",
                            )
                        }
                        if (before?.content is ReaderOutcome.Published && after.generation == before.generation) {
                            return@evaluateSequence PropertyViolation(
                                stepNo,
                                "removal-advances-fence",
                                "generation > ${before.generation}",
                                "generation=${after.generation}",
                            )
                        }
                    } else if (removalSeen) {
                        if (after.content is ReaderOutcome.Published || after.update != null) {
                            return@evaluateSequence PropertyViolation(
                                stepNo,
                                "post-removal-no-resurrection",
                                "body and pending remain absent after removal",
                                "content=${after.content}, update=${after.update}",
                            )
                        }
                    }
                    null
                }
            },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }

    @Test
    fun transientErrorRetainsOnlyPermittedSessionContentAndLate404NeverClearsLiveRead() {
        val config = PropertyConfig.resolve(defaultCases = 120, defaultMaxSteps = 24, seedSalt = 0x13L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderStatePropertyTest.transientErrorRetainsOnlyPermittedSessionContentAndLate404NeverClearsLiveRead",
            config = config,
            generate = { rng, _ -> generateTransientAndLate404Sequence(rng, config.maxSteps) },
            stepCount = { it.second.size },
            shrink = { orig, violation, budget, eval ->
                val shrunk = PropertyRunner.shrinkSequence(
                    original = orig.second,
                    initialViolation = violation,
                    maxAttempts = budget,
                    sanitize = ::sanitize,
                    evaluate = { candidate -> eval(orig.first to candidate) },
                )
                ShrinkOutcome(orig.first to shrunk.value, shrunk.violation, shrunk.reductions, shrunk.attempts)
            },
            format = { pair, violation -> formatSequence(pair.second, violation) },
            evaluate = { (late404Ids, ops) ->
                evaluateSequence(ops) { stepNo, op, before, after, _, applied ->
                    if (op.id in late404Ids) {
                        if (applied || before == null || after.content != before.content || after.update != before.update || after.failure != before.failure) {
                            return@evaluateSequence PropertyViolation(
                                stepNo,
                                "late-404-control",
                                "late 404 ignored; live content/update/failure preserved",
                                "applied=$applied, content=${after.content}, update=${after.update}, failure=${after.failure}",
                            )
                        }
                    }
                    if (op is ReaderOp.Deliver && op.payload == DeliveryPayload.Unavailable && applied && before != null) {
                        if (before.content == null && after.content != null) {
                            return@evaluateSequence PropertyViolation(
                                stepNo,
                                "transient-error-no-fabrication",
                                "content remains null",
                                "content=${after.content}",
                            )
                        }
                        if (after.content != before.content || after.update != before.update) {
                            return@evaluateSequence PropertyViolation(
                                stepNo,
                                "transient-error-retention-boundary",
                                "content=${before.content}, update=${before.update}",
                                "content=${after.content}, update=${after.update}",
                            )
                        }
                    }
                    null
                }
            },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }
}
