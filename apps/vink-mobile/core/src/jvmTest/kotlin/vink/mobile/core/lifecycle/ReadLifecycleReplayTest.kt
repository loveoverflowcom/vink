package vink.mobile.core.lifecycle

import vink.mobile.core.WorkId
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * Replays the lifecycle projection of the Web read-lifecycle Quint vectors
 * (`apps/vink-web/behavior`) through [ReadOwner] (#1057). The model and Rust `ReadOwner` are the
 * oracle; there is no second model here. Model scope `n` is `WorkId("work-n")`, and a model
 * ticket number maps to the ticket this owner issued for it.
 *
 * | Model step | Here |
 * | --- | --- |
 * | `begin` initial/refresh without cursor; `scope`; `invalidate`; `dispose`; `remount` | lifecycle, replayed |
 * | `page` of a head ticket | lifecycle: fence decision; the accepted rows replace what is shown |
 * | `finish` of a head ticket | lifecycle, replayed |
 * | `begin` append/restart, or a head with a cursor | paging only, skipped |
 * | `page` with duplicate rows, or a next cursor on an empty page | page integrity, skipped |
 * | any step after a skipped step that changed the model state | skipped: the state carries paging |
 *
 * Compared after every replayed step: outcome, owner scope/generation/flight/disposed, the
 * issued tickets' scope/generation/intent, the ticket count, and from the page chain only the
 * shown rows, the count of committed heads and whether any is shown. Cursors and `next` are paging.
 */
class ReadLifecycleReplayTest {
    private val dir = File(
        System.getProperty("vink.readLifecycleVectors")
            ?: error("vink.readLifecycleVectors is set by the :core jvmTest task"),
    )

    @Suppress("UNCHECKED_CAST")
    private fun Any?.obj() = this as Map<String, Any?>

    @Suppress("UNCHECKED_CAST")
    private fun Any?.list() = this as List<Any?>

    private fun Any?.long() = this as Long

    private fun work(n: Long) = WorkId("work-$n")

    private fun number(work: WorkId) = work.value.removePrefix("work-").toLong()

    private class Command(raw: Map<String, Any?>) {
        val op = raw.getValue("op") as String
        val intent = raw.getValue("intent") as String
        val ticket = (raw.getValue("ticket") as Long).toInt()
        val scope = raw.getValue("scope") as Long
        val input = raw.getValue("input") as Long

        @Suppress("UNCHECKED_CAST")
        val rows = raw.getValue("rows") as List<Long>
        val next = raw.getValue("next") as Long

        init {
            assertEquals(setOf("op", "intent", "ticket", "scope", "input", "rows", "next"), raw.keys)
        }
    }

    /** One owner as a screen mounts it, and the answer it shows. */
    private inner class Shell {
        var owner = ReadOwner.mount(work(1))
        var shown: List<Long> = emptyList()
        var commits = 0L
        val tickets = LinkedHashMap<Int, ReadTicket<WorkId>>()

        /** `null` when the step is lifecycle; otherwise why it is paging only. */
        fun pagingReason(c: Command): String? = when (c.op) {
            "begin" -> when {
                c.intent == "append" || c.intent == "restart" -> "begin ${c.intent}"
                c.input != 0L -> "head read with a cursor"
                else -> null
            }
            "page" -> when {
                c.ticket !in tickets -> "answer to a paging ticket"
                c.rows.toSet().size != c.rows.size -> "duplicate rows in a page"
                c.next != 0L && c.rows.isEmpty() -> "next cursor on an empty page"
                else -> null
            }
            "finish" -> if (c.ticket !in tickets) "finish of a paging ticket" else null
            else -> null
        }

        fun apply(c: Command): String = when (c.op) {
            "begin" -> {
                val intent = when (c.intent) {
                    "initial" -> ReadIntent.Initial
                    "refresh" -> ReadIntent.Refresh
                    else -> error("not a head intent: ${c.intent}")
                }
                when (val start = owner.begin(intent)) {
                    is ReadStart.Started -> {
                        owner = start.owner
                        tickets[tickets.size + 1] = start.ticket
                        "started"
                    }
                    is ReadStart.Joined, ReadStart.Refused -> "blocked"
                }
            }
            "page" -> if (owner.accepts(tickets.getValue(c.ticket))) {
                shown = c.rows
                commits++
                "accepted"
            } else {
                "rejected"
            }
            "finish" -> owner.finish(tickets.getValue(c.ticket))?.let {
                owner = it
                "finished"
            } ?: "ignored"
            "scope" -> {
                owner = owner.changeScope(work(c.scope))
                "changed"
            }
            "invalidate" -> {
                owner = owner.invalidate()
                "changed"
            }
            "dispose" -> {
                owner = owner.dispose()
                "disposed"
            }
            "remount" -> {
                owner = ReadOwner.mount(work(c.scope))
                shown = emptyList()
                commits = 0
                "remounted"
            }
            else -> error("unknown command ${c.op}")
        }

        fun projection(): Map<String, Any?> {
            val flight = owner.flight?.let { f ->
                val issued = tickets.filterValues { it == f }.keys
                assertEquals(1, issued.size, "the flight must equal exactly one issued ticket, got model tickets $issued")
                issued.single()
            } ?: 0
            return mapOf(
                "owner" to mapOf(
                    "scope" to number(owner.scope),
                    "generation" to owner.generation,
                    "flight" to flight.toLong(),
                    "disposed" to owner.isDisposed,
                ),
                "tickets" to tickets.entries.associate { (id, t) ->
                    id.toString() to mapOf(
                        "scope" to number(t.scope),
                        "generation" to t.generation,
                        "intent" to t.intent.name.lowercase(),
                    )
                },
                "serial" to tickets.size.toLong(),
                "shown" to shown.sorted(),
                "commits" to commits,
                "showing" to (commits > 0),
            )
        }
    }

    /** The model state, reduced to what [Shell.projection] compares. */
    private fun expected(state: Any?): Map<String, Any?> {
        val current = state.obj().getValue("current").obj()
        val chain = current.getValue("chain").obj()
        val pages = chain.getValue("pages").long()
        assertTrue(pages <= 1, "a head read shows one answer")
        return mapOf(
            "owner" to current.getValue("owner"),
            "tickets" to current.getValue("tickets").obj().mapValues { (_, raw) ->
                val t = raw.obj()
                assertEquals(0L, t.getValue("input"), "a head ticket has no cursor")
                mapOf("scope" to t.getValue("scope"), "generation" to t.getValue("generation"), "intent" to t.getValue("intent"))
            },
            "serial" to current.getValue("serial"),
            "shown" to chain.getValue("ids").list().map { it.long() }.sorted(),
            "commits" to chain.getValue("generation"),
            "showing" to (pages == 1L),
        )
    }

    /** Which steps ran (1-based), and which were skipped with their reason. */
    private class Run(val replayed: List<Int>, val skipped: Map<Int, String>)

    /** Replays [steps]; with [refuseLast], the last step is the model's violation and must be refused. */
    private fun replay(name: String, steps: List<Any?>, refuseLast: Boolean = false): Run {
        val shell = Shell()
        val replayed = mutableListOf<Int>()
        val skipped = linkedMapOf<Int, String>()
        var diverged: String? = null
        steps.forEachIndexed { index, raw ->
            val number = index + 1
            val step = raw.obj()
            val command = Command(step.getValue("command").obj())
            val outcome = step.getValue("outcome") as String
            val reason = diverged ?: shell.pagingReason(command)
            if (reason != null) {
                skipped[number] = reason
                // A refusal leaves the model state as it was; anything else moves it beyond this projection.
                if (diverged == null && outcome !in setOf("blocked", "rejected", "ignored")) {
                    diverged = "after $reason at step $number"
                }
                return@forEachIndexed
            }
            val before = shell.projection()
            val actual = shell.apply(command)
            if (refuseLast && number == steps.size) {
                assertEquals("accepted", outcome, "$name: the model's violation")
                assertEquals("rejected", actual, "$name step $number: the owner must refuse it")
                assertEquals(before, shell.projection(), "$name step $number: a refusal changes nothing")
            } else {
                assertEquals(outcome, actual, "$name step $number")
                assertEquals(expected(step.getValue("state")), shell.projection(), "$name step $number")
            }
            replayed += number
        }
        return Run(replayed, skipped)
    }

    private fun fixture(file: String, format: String): Map<String, Any?> {
        val json = FixtureJson.parse(File(dir, file).readText()).obj()
        assertEquals(format, json["format"])
        assertEquals("PURE_CORE_CONFORMANCE", json["status"])
        assertEquals("0.33.1", json["quint_version"])
        return json
    }

    private fun groups(json: Map<String, Any?>, key: String) =
        json.getValue(key).list().map { it.obj() }.associate { it.getValue("name") as String to it.getValue("steps").list() }

    @Test
    fun lifecycleStepsOfTheVectorsReplayThroughTheOwner() {
        val scenarios = groups(fixture("read-lifecycle-vectors.json", "vink-target-spec-vectors-v1"), "scenarios")
        assertEquals(mapOf("aba_dispose_remount_invalidate" to 21, "paging_supersede_restart" to 31), scenarios.mapValues { it.value.size })

        val aba = replay("aba", scenarios.getValue("aba_dispose_remount_invalidate"))
        assertEquals((1..21).toList(), aba.replayed)
        assertEquals(emptyMap(), aba.skipped)

        val paging = replay("paging", scenarios.getValue("paging_supersede_restart"))
        // Open, a refresh that joins it, the head answer, finish. The rest needs a cursor.
        assertEquals(listOf(3, 4, 5, 6), paging.replayed)
        assertEquals(mapOf(1 to "begin append", 2 to "head read with a cursor"), paging.skipped.filterKeys { it < 3 })
        assertEquals((7..31).toList(), paging.skipped.keys.filter { it > 6 })
        assertEquals("begin append", paging.skipped[7])
        assertTrue(paging.skipped.filterKeys { it > 7 }.values.all { it == "after begin append at step 7" })

        println("read-lifecycle vectors: replayed ${aba.replayed.size + paging.replayed.size}/52 (aba 21/21, paging 4/31)")
    }

    @Test
    fun theRemountCounterexampleIsRefusedAndTheOverlapOneIsPaging() {
        val unfenced = fixture("read-lifecycle-unfenced-counterexample.json", "vink-target-spec-counterexample-v1")
        assertEquals("ticketFence", unfenced["invariant"])
        val remount = replay("unfenced", groups(unfenced, "violation").values.single(), refuseLast = true)
        assertEquals(listOf(1, 2, 3, 4), remount.replayed)

        val overlap = fixture("read-lifecycle-overlap-counterexample.json", "vink-target-spec-counterexample-v1")
        assertEquals("pageIntegrity", overlap["invariant"])
        val paging = replay("overlap", groups(overlap, "violation").values.single(), refuseLast = true)
        // The violation is an append overlapping the head: page integrity, outside one-work reads.
        assertEquals(listOf(1, 2, 3), paging.replayed)
        assertEquals(mapOf(4 to "begin append", 5 to "after begin append at step 4"), paging.skipped)

        println("read-lifecycle counterexamples: unfenced 4/4 refused at step 4; overlap 3/5, violation is paging")
    }
}
