package vink.mobile.core.testing

import kotlin.random.Random

/**
 * Runtime bounds and seed for `:core` JVM property-based tests (#1197).
 *
 * Defaults are bounded and repeatable. Override from Gradle with:
 * `-Dvink.pbt.seed=<long> -Dvink.pbt.cases=<int> -Dvink.pbt.maxSteps=<int>`
 * (or equivalent `-P` properties forwarded by `:core:jvmTest`).
 */
internal data class PropertyConfig(
    val baseSeed: Long,
    val cases: Int,
    val maxSteps: Int,
    val maxShrinkAttempts: Int = DEFAULT_MAX_SHRINK_ATTEMPTS,
) {
    init {
        require(cases > 0) { "cases must be > 0, got $cases" }
        require(maxSteps > 0) { "maxSteps must be > 0, got $maxSteps" }
        require(maxShrinkAttempts >= 0) { "maxShrinkAttempts must be >= 0, got $maxShrinkAttempts" }
    }

    companion object {
        const val SEED_PROPERTY = "vink.pbt.seed"
        const val CASES_PROPERTY = "vink.pbt.cases"
        const val MAX_STEPS_PROPERTY = "vink.pbt.maxSteps"

        const val DEFAULT_SEED = 0x56494E4B_1197L
        const val DEFAULT_MAX_SHRINK_ATTEMPTS = 256

        fun resolve(
            defaultCases: Int,
            defaultMaxSteps: Int = 24,
            seedSalt: Long = 0L,
            overrideSeed: Long? = null,
            overrideCases: Int? = null,
            overrideMaxSteps: Int? = null,
        ): PropertyConfig {
            val rawSeed = System.getProperty(SEED_PROPERTY)?.trim()?.takeIf { it.isNotEmpty() }
            val seed = overrideSeed
                ?: rawSeed?.let { parseLongProp(SEED_PROPERTY, it) }
                ?: (DEFAULT_SEED xor seedSalt)
            val cases = overrideCases
                ?: parsePositiveIntProp(CASES_PROPERTY)
                ?: defaultCases
            val maxSteps = overrideMaxSteps
                ?: parsePositiveIntProp(MAX_STEPS_PROPERTY)
                ?: defaultMaxSteps
            return PropertyConfig(baseSeed = seed, cases = cases, maxSteps = maxSteps)
        }

        private fun parseLongProp(name: String, raw: String): Long =
            raw.toLongOrNull() ?: error("Invalid $name='$raw': expected signed 64-bit integer")

        private fun parsePositiveIntProp(name: String): Int? {
            val raw = System.getProperty(name)?.trim()?.takeIf { it.isNotEmpty() } ?: return null
            val parsed = raw.toIntOrNull()
                ?: error("Invalid $name='$raw': expected positive integer")
            require(parsed > 0) { "Invalid $name='$raw': must be > 0" }
            return parsed
        }
    }
}

/**
 * One concrete invariant breach observed while evaluating a generated input or command sequence.
 * [firstFailingStep] is 1-based (`1` for single-input properties, or the failing command index).
 */
internal data class PropertyViolation(
    val firstFailingStep: Int,
    val check: String,
    val expected: String,
    val actual: String,
    val failingSummary: String? = null,
)

/** Outcome of shrinking a failing input. */
internal data class ShrinkOutcome<T>(
    val value: T,
    val violation: PropertyViolation,
    val reductions: Int,
    val attempts: Int,
)

/** Summary of a passing property run, useful for bounds assertions and diagnostics. */
internal data class PropertyStats(
    val baseSeed: Long,
    val casesExecuted: Int,
    val totalSteps: Long,
    val elapsedMs: Long,
)

/**
 * Seeded, bounded property runner with deterministic replay and domain-aware shrinking.
 *
 * Case `0` uses `config.baseSeed` directly; subsequent cases derive independent seeds with
 * SplitMix64 mixing. That guarantees re-running with `-Dvink.pbt.seed=<caseSeed> -Dvink.pbt.cases=1`
 * immediately reproduces the exact failing case on iteration 0, while re-running with the original
 * `baseSeed` replays the exact full sequence in the exact same order.
 */
internal object PropertyRunner {
    private const val GRADLE_CMD_PREFIX =
        "packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :core:jvmTest"

    fun caseSeed(baseSeed: Long, caseIndex: Int): Long {
        if (caseIndex == 0) return baseSeed
        var z = baseSeed + (caseIndex.toLong() * -7046029254386353131L)
        z = (z xor (z ushr 30)) * -4658895280553007687L
        z = (z xor (z ushr 27)) * -7723592293110705685L
        return z xor (z ushr 31)
    }

    fun <T> check(
        propertyName: String,
        config: PropertyConfig,
        generate: (Random, Int) -> T,
        stepCount: (T) -> Int = { 1 },
        shrink: (T, PropertyViolation, Int, (T) -> PropertyViolation?) -> ShrinkOutcome<T>,
        format: (T, PropertyViolation) -> String,
        evaluate: (T) -> PropertyViolation?,
    ): PropertyStats {
        val startedNs = System.nanoTime()
        var totalSteps = 0L

        for (caseIndex in 0 until config.cases) {
            val seed = caseSeed(config.baseSeed, caseIndex)
            val input = generate(Random(seed), caseIndex)
            totalSteps += stepCount(input).toLong()

            val initialFailure = evaluate(input)
            if (initialFailure != null) {
                val shrunk = shrink(input, initialFailure, config.maxShrinkAttempts, evaluate)
                val message = formatFailureReport(
                    propertyName = propertyName,
                    config = config,
                    caseIndex = caseIndex,
                    caseSeed = seed,
                    originalSteps = stepCount(input),
                    minimizedSteps = stepCount(shrunk.value),
                    shrunk = shrunk,
                    formattedInput = format(shrunk.value, shrunk.violation),
                )
                throw AssertionError(message)
            }
        }

        val elapsedMs = (System.nanoTime() - startedNs) / 1_000_000L
        return PropertyStats(
            baseSeed = config.baseSeed,
            casesExecuted = config.cases,
            totalSteps = totalSteps,
            elapsedMs = elapsedMs,
        )
    }

    /**
     * Domain-aware sequence shrinker:
     * 1. Truncates anything after `firstFailingStep`.
     * 2. Runs delta-debugging chunk removals (halving chunks) while calling [sanitize] to drop
     *    dependent commands (for example `Deliver` referencing a ticket whose issuer was removed).
     * 3. Runs single-step removal passes until fixed point or [maxAttempts].
     *
     * Every accepted candidate is re-evaluated through [evaluate], guaranteeing that the returned
     * sequence is 100% valid and reproduces a failure.
     */
    fun <E> shrinkSequence(
        original: List<E>,
        initialViolation: PropertyViolation,
        maxAttempts: Int,
        sanitize: (List<E>) -> List<E> = { it },
        evaluate: (List<E>) -> PropertyViolation?,
    ): ShrinkOutcome<List<E>> {
        var best = original
        var bestViolation = initialViolation
        var reductions = 0
        var attempts = 0

        fun tryCandidate(rawCandidate: List<E>): Boolean {
            if (attempts >= maxAttempts) return false
            val candidate = sanitize(rawCandidate)
            if (candidate.isEmpty() || candidate.size >= best.size) return false
            attempts++
            val violation = evaluate(candidate) ?: return false
            best = candidate
            bestViolation = violation
            reductions++
            return true
        }

        // Step 1: drop tail strictly after the first failing step.
        if (bestViolation.firstFailingStep in 1 until best.size) {
            tryCandidate(best.subList(0, bestViolation.firstFailingStep))
        }

        // Step 2: delta-debugging chunk removals (always keeping index 0 if sanitize requires mount).
        var chunkSize = best.size / 2
        while (chunkSize >= 1 && attempts < maxAttempts) {
            var offset = 0
            var progressed = false
            while (offset < best.size && attempts < maxAttempts) {
                val end = minOf(offset + chunkSize, best.size)
                val withoutChunk = ArrayList<E>(best.size - (end - offset))
                withoutChunk.addAll(best.subList(0, offset))
                withoutChunk.addAll(best.subList(end, best.size))
                if (tryCandidate(withoutChunk)) {
                    progressed = true
                    if (bestViolation.firstFailingStep in 1 until best.size) {
                        tryCandidate(best.subList(0, bestViolation.firstFailingStep))
                    }
                    // Keep offset aligned after shrink.
                } else {
                    offset += chunkSize
                }
            }
            if (!progressed) {
                chunkSize /= 2
            } else if (chunkSize > best.size / 2) {
                chunkSize = maxOf(1, best.size / 2)
            }
        }

        return ShrinkOutcome(best, bestViolation, reductions, attempts)
    }

    /**
     * Generic candidate-based shrinker for structured single inputs (e.g. URL specs).
     * Repeatedly asks [candidates] for strictly simpler values and accepts the first that still fails.
     */
    fun <T> shrinkCandidates(
        original: T,
        initialViolation: PropertyViolation,
        maxAttempts: Int,
        candidates: (T) -> Sequence<T>,
        evaluate: (T) -> PropertyViolation?,
    ): ShrinkOutcome<T> {
        var best = original
        var bestViolation = initialViolation
        var reductions = 0
        var attempts = 0

        while (attempts < maxAttempts) {
            var improved = false
            for (candidate in candidates(best)) {
                if (attempts >= maxAttempts) break
                if (candidate == best) continue
                attempts++
                val violation = evaluate(candidate)
                if (violation != null) {
                    best = candidate
                    bestViolation = violation
                    reductions++
                    improved = true
                    break
                }
            }
            if (!improved) break
        }

        return ShrinkOutcome(best, bestViolation, reductions, attempts)
    }

    fun escapeForDiagnostic(text: String): String = buildString(text.length) {
        for (ch in text) {
            when {
                ch == '\n' -> append("\\n")
                ch == '\r' -> append("\\r")
                ch == '\t' -> append("\\t")
                ch == '\\' -> append("\\\\")
                ch.code <= 0x1F || ch.code == 0x7F || ch.isSurrogate() -> {
                    append("\\u")
                    append(ch.code.toString(16).padStart(4, '0'))
                }
                else -> append(ch)
            }
        }
    }

    private fun <T> formatFailureReport(
        propertyName: String,
        config: PropertyConfig,
        caseIndex: Int,
        caseSeed: Long,
        originalSteps: Int,
        minimizedSteps: Int,
        shrunk: ShrinkOutcome<T>,
        formattedInput: String,
    ): String {
        val replaySingle = "$GRADLE_CMD_PREFIX --tests '$propertyName' " +
            "-D${PropertyConfig.SEED_PROPERTY}=$caseSeed " +
            "-D${PropertyConfig.CASES_PROPERTY}=1 --rerun-tasks"
        val replaySuite = "$GRADLE_CMD_PREFIX --tests '$propertyName' " +
            "-D${PropertyConfig.SEED_PROPERTY}=${config.baseSeed} --rerun-tasks"

        return buildString {
            appendLine("[CoreProperty failure]")
            appendLine("property: $propertyName")
            appendLine("baseSeed: ${config.baseSeed} (case ${caseIndex + 1}/${config.cases}, maxSteps=${config.maxSteps})")
            appendLine("caseSeed: $caseSeed")
            appendLine(
                "shrinking: size $originalSteps -> $minimizedSteps " +
                    "(${shrunk.reductions} reductions, ${shrunk.attempts} attempts)",
            )
            appendLine("firstFailingStep: ${shrunk.violation.firstFailingStep}")
            appendLine("check: ${shrunk.violation.check}")
            appendLine("expected: ${shrunk.violation.expected}")
            appendLine("actual: ${shrunk.violation.actual}")
            shrunk.violation.failingSummary?.let { appendLine("failingDetail: $it") }
            appendLine("minimized:")
            for (line in formattedInput.lines()) {
                appendLine("  $line")
            }
            appendLine("replayCase: $replaySingle")
            append("replaySuite: $replaySuite")
        }
    }
}
