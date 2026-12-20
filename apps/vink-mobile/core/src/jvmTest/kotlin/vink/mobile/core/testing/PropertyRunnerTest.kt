package vink.mobile.core.testing

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

class PropertyRunnerTest {
    private sealed interface SyntheticStep {
        val id: Int

        data class Issue(override val id: Int, val tag: String) : SyntheticStep
        data class Noise(override val id: Int, val label: String) : SyntheticStep
        data class Deliver(override val id: Int, val originStepId: Int) : SyntheticStep
    }

    private fun sanitizeSynthetic(steps: List<SyntheticStep>): List<SyntheticStep> {
        val issued = LinkedHashSet<Int>()
        val out = ArrayList<SyntheticStep>(steps.size)
        for (step in steps) {
            when (step) {
                is SyntheticStep.Issue -> {
                    issued += step.id
                    out += step
                }
                is SyntheticStep.Noise -> out += step
                is SyntheticStep.Deliver -> if (step.originStepId in issued) {
                    out += step
                }
            }
        }
        return out
    }

    private fun runSyntheticBrokenTicketCheck(seed: Long, cases: Int = 20): AssertionError =
        assertFailsWith<AssertionError> {
            PropertyRunner.check(
                propertyName = "vink.mobile.core.testing.PropertyRunnerTest.synthetic",
                config = PropertyConfig(baseSeed = seed, cases = cases, maxSteps = 16),
                generate = { rng, _ ->
                    val steps = mutableListOf<SyntheticStep>()
                    val issued = mutableListOf<Int>()
                    var nextId = 1
                    repeat(16) {
                        val choice = rng.nextInt(3)
                        if (choice == 0 || issued.isEmpty()) {
                            val id = nextId++
                            val tag = if (rng.nextBoolean()) "A" else "B"
                            steps += SyntheticStep.Issue(id, tag)
                            issued += id
                        } else if (choice == 1) {
                            steps += SyntheticStep.Noise(nextId++, "n$nextId")
                        } else {
                            steps += SyntheticStep.Deliver(nextId++, issued[rng.nextInt(issued.size)])
                        }
                    }
                    steps.toList()
                },
                stepCount = { it.size },
                shrink = { orig, violation, budget, eval ->
                    PropertyRunner.shrinkSequence(orig, violation, budget, ::sanitizeSynthetic, eval)
                },
                format = { steps, violation ->
                    steps.mapIndexed { idx, step ->
                        val mark = if (idx + 1 == violation.firstFailingStep) " <-- FAIL" else ""
                        "${idx + 1}. $step$mark"
                    }.joinToString("\n")
                },
                evaluate = { steps ->
                    var latestIssued: Int? = null
                    val known = mutableSetOf<Int>()
                    steps.forEachIndexed { idx, step ->
                        when (step) {
                            is SyntheticStep.Issue -> {
                                known += step.id
                                latestIssued = step.id
                            }
                            is SyntheticStep.Noise -> Unit
                            is SyntheticStep.Deliver -> {
                                check(step.originStepId in known) {
                                    "shrunk sequence contained dangling ticket reference ${step.originStepId}"
                                }
                                // Synthetic fault: fail when an older ticket is delivered after a newer one.
                                if (step.originStepId != latestIssued) {
                                    return@check PropertyViolation(
                                        firstFailingStep = idx + 1,
                                        check = "stale-ticket-rejected",
                                        expected = "stale ticket ${step.originStepId} ignored (active=$latestIssued)",
                                        actual = "stale ticket ${step.originStepId} applied",
                                    )
                                }
                            }
                        }
                    }
                    null
                },
            )
        }

    @Test
    fun sameSeedProducesIdenticalDiagnosticAndReplayableCaseSeed() {
        val first = runSyntheticBrokenTicketCheck(seed = 119701L)
        val second = runSyntheticBrokenTicketCheck(seed = 119701L)

        assertEquals(first.message, second.message)
        val message = first.message!!
        assertTrue("[CoreProperty failure]" in message, message)
        assertTrue("baseSeed: 119701" in message, message)
        assertTrue("firstFailingStep: 3" in message, message)
        assertTrue("expected: stale ticket" in message, message)
        assertTrue("actual: stale ticket" in message, message)
        assertTrue("replayCase: packages/ui-system/cmp/gradlew" in message, message)
        // Minimized to exact 3 steps: Issue(old), Issue(new), Deliver(old).
        assertTrue("size 16 -> 3" in message, message)

        val caseSeedLine = message.lines().first { it.startsWith("caseSeed: ") }
        val caseSeed = caseSeedLine.removePrefix("caseSeed: ").trim().toLong()
        val replayed = runSyntheticBrokenTicketCheck(seed = caseSeed, cases = 1)
        assertTrue("firstFailingStep: 3" in replayed.message!!, replayed.message)
        assertTrue("size 16 -> 3" in replayed.message!!, replayed.message)
    }

    @Test
    fun diagnosticEscapingNeutralizesControlCharactersAndLoneSurrogates() {
        val raw = "a\r\nb\tc\u0000\uD800\\d"
        assertEquals("a\\r\\nb\\tc\\u0000\\ud800\\\\d", PropertyRunner.escapeForDiagnostic(raw))
    }
}
