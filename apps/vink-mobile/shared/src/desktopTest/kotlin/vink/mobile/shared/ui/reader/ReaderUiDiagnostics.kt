package vink.mobile.shared.ui.reader

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import vink.mobile.shared.runtime.ReaderRuntimeTrace
import vink.mobile.shared.testing.ReaderDiagnosticSanitizer
import vink.ui.LoopRunning

/**
 * Seam for collecting Compose semantics nodes in tests so AC-02 can deterministically verify
 * that tree-collection failures never mask the original assertion failure.
 */
internal fun interface SemanticsTreeCollector {
    fun collect(useUnmergedTree: Boolean): List<SemanticsNode>
}

@OptIn(ExperimentalTestApi::class)
private fun ComposeUiTest.defaultCollector(): SemanticsTreeCollector = SemanticsTreeCollector { useUnmerged ->
    onAllNodes(SemanticsMatcher("any") { true }, useUnmergedTree = useUnmerged)
        .fetchSemanticsNodes(atLeastOneRootRequired = false)
}

internal sealed interface SanitizedTreeSnapshot {
    data class Ok(
        val treeText: String,
        val focusedSummary: String,
        val totalNodes: Int,
    ) : SanitizedTreeSnapshot

    data class Failed(val sanitizedError: String) : SanitizedTreeSnapshot
}

/**
 * Allowlisted, privacy-preserving semantics tree formatter for Reader UI tests (`#1196`, AC-02, AC-04).
 *
 * Extracts only structural properties (`tag`, `role`, `heading`, `focused`, `enabled`, `clickable`,
 * `liveRegion`, `loopRunning`) and allowlisted static Reader chrome labels. Any non-allowlisted
 * text (article body, title, author, tags, or sensitive markers) is replaced by `<redacted-text len=N>`.
 */
internal object ReaderSemanticsFormatter {
    fun captureSafely(
        collector: SemanticsTreeCollector,
        useUnmergedTree: Boolean,
        maxNodes: Int = 60,
    ): SanitizedTreeSnapshot = try {
        val nodes = collector.collect(useUnmergedTree)
        val focused = nodes.firstOrNull { it.config.getOrNull(SemanticsProperties.Focused) == true }
        val focusedSummary = focused?.let(::summarizeNode) ?: "none"
        val rendered = formatTree(nodes, maxNodes)
        SanitizedTreeSnapshot.Ok(
            treeText = rendered,
            focusedSummary = focusedSummary,
            totalNodes = nodes.size,
        )
    } catch (t: Throwable) {
        if (t is Error && t !is AssertionError) throw t
        SanitizedTreeSnapshot.Failed(ReaderDiagnosticSanitizer.sanitizeThrowable(t))
    }

    fun summarizeNode(node: SemanticsNode): String {
        val attrs = nodeAttributes(node)
        return if (attrs.isEmpty()) "Node(empty)" else "Node(${attrs.joinToString(", ")})"
    }

    fun formatTree(nodes: List<SemanticsNode>, maxNodes: Int = 60): String {
        if (nodes.isEmpty()) return "  <empty>"
        val roots = nodes.filter { it.parent == null }.ifEmpty { listOf(nodes.first()) }
        val lines = mutableListOf<String>()
        var emitted = 0
        var omitted = 0

        fun visit(node: SemanticsNode, depth: Int) {
            val attrs = nodeAttributes(node)
            val nextDepth = if (attrs.isNotEmpty() || depth == 0) {
                if (emitted < maxNodes) {
                    val indent = "  ".repeat(depth + 1)
                    val body = if (attrs.isEmpty()) "Root" else attrs.joinToString(", ")
                    lines += "$indent- $body"
                    emitted++
                } else {
                    omitted++
                }
                depth + 1
            } else {
                depth
            }
            for (child in node.children) {
                visit(child, nextDepth)
            }
        }

        for (root in roots) {
            visit(root, 0)
        }
        if (omitted > 0) {
            lines += "  ... (+$omitted more nodes omitted)"
        }
        return if (lines.isEmpty()) "  <empty>" else lines.joinToString("\n")
    }

    private fun nodeAttributes(node: SemanticsNode): List<String> {
        val config = node.config
        val attrs = mutableListOf<String>()
        config.getOrNull(SemanticsProperties.TestTag)?.let { tag ->
            attrs += "tag=${ReaderDiagnosticSanitizer.sanitizeSingleLine(tag, maxChars = 64)}"
        }
        config.getOrNull(SemanticsProperties.Role)?.let { role ->
            attrs += "role=$role"
        }
        if (config.contains(SemanticsProperties.Heading)) {
            attrs += "heading=true"
        }
        val focused = config.getOrNull(SemanticsProperties.Focused)
        if (focused != null) {
            attrs += "focused=$focused"
        }
        val disabled = config.contains(SemanticsProperties.Disabled)
        val clickable = config.contains(SemanticsActions.OnClick)
        if (disabled) {
            attrs += "enabled=false"
        } else if (clickable) {
            attrs += "enabled=true"
        }
        if (clickable) {
            attrs += "clickable=true"
        }
        config.getOrNull(SemanticsProperties.LiveRegion)?.let { region ->
            attrs += "liveRegion=$region"
        }
        config.getOrNull(LoopRunning)?.let { running ->
            attrs += "loopRunning=$running"
        }
        config.getOrNull(SemanticsProperties.StateDescription)?.let { desc ->
            attrs += "stateDesc=${ReaderDiagnosticSanitizer.formatUiText(desc)}"
        }
        config.getOrNull(SemanticsProperties.ContentDescription)?.takeIf { it.isNotEmpty() }?.let { list ->
            val safe = list.joinToString(", ", prefix = "[", postfix = "]") {
                ReaderDiagnosticSanitizer.formatUiText(it)
            }
            attrs += "contentDesc=$safe"
        }
        config.getOrNull(SemanticsProperties.Text)?.takeIf { it.isNotEmpty() }?.let { list ->
            val safe = list.joinToString(", ", prefix = "[", postfix = "]") {
                ReaderDiagnosticSanitizer.formatUiText(it.text)
            }
            attrs += "label=$safe"
        }
        config.getOrNull(SemanticsProperties.EditableText)?.let { editable ->
            attrs += "editable=${ReaderDiagnosticSanitizer.formatUiText(editable.text)}"
        }
        return attrs
    }
}

private val QUOTED_MATCHER_VALUE = Regex("""'([^']*)'""")

internal fun sanitizeComposeAssertionSummary(raw: String?): String {
    if (raw.isNullOrBlank()) return "AssertionError"
    val sanitized = ReaderDiagnosticSanitizer.sanitizeText(raw)
    val lines = sanitized.lineSequence()
        .map { it.trim() }
        .filter { it.isNotEmpty() && it != "[compose-raw-tree-omitted]" }
        .take(2)
        .joinToString(" | ")
    val redactedQuotes = QUOTED_MATCHER_VALUE.replace(lines) { match ->
        val value = match.groupValues[1]
        if (value in ReaderDiagnosticSanitizer.ALLOWLISTED_UI_LABELS ||
            value == "true" ||
            value == "false" ||
            value.all { it.isDigit() }
        ) {
            "'$value'"
        } else {
            "'<redacted-text len=${value.length}>'"
        }
    }
    return ReaderDiagnosticSanitizer.sanitizeSingleLine(redactedQuotes, maxChars = 240)
}

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.buildSanitizedUiFailureReport(
    caseName: String,
    check: String,
    expected: String,
    actual: String,
    includeUnmerged: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
    originalFailureSummary: String? = null,
): String {
    val activeCollector = collector ?: defaultCollector()
    val merged = ReaderSemanticsFormatter.captureSafely(activeCollector, useUnmergedTree = false)
    val unmerged = if (includeUnmerged) {
        ReaderSemanticsFormatter.captureSafely(activeCollector, useUnmergedTree = true)
    } else {
        null
    }

    return buildString {
        appendLine("[ReaderUI failure] case=${ReaderDiagnosticSanitizer.sanitizeSingleLine(caseName, 120)}")
        appendLine("check: ${ReaderDiagnosticSanitizer.sanitizeSingleLine(check, 160)}")
        appendLine("expected: ${ReaderDiagnosticSanitizer.sanitizeSingleLine(expected, 200)}")
        appendLine("actual: ${ReaderDiagnosticSanitizer.sanitizeSingleLine(actual, 240)}")
        if (!originalFailureSummary.isNullOrBlank()) {
            appendLine("causeSummary: ${sanitizeComposeAssertionSummary(originalFailureSummary)}")
        }
        when (merged) {
            is SanitizedTreeSnapshot.Ok -> appendLine("focusedNode(merged): ${merged.focusedSummary}")
            is SanitizedTreeSnapshot.Failed -> appendLine("focusedNode(merged): unavailable (${merged.sanitizedError})")
        }
        if (runtimeTrace != null) {
            appendLine("runtime:")
            runtimeTrace.formatSummaryBlock().lineSequence().forEach { line ->
                appendLine("  $line")
            }
        }
        appendLine("semantics (merged):")
        when (merged) {
            is SanitizedTreeSnapshot.Ok -> appendLine(merged.treeText)
            is SanitizedTreeSnapshot.Failed -> appendLine("  <tree-collection-failed: ${merged.sanitizedError}>")
        }
        if (unmerged != null) {
            appendLine("semantics (unmerged):")
            when (unmerged) {
                is SanitizedTreeSnapshot.Ok -> appendLine(unmerged.treeText)
                is SanitizedTreeSnapshot.Failed -> appendLine("  <tree-collection-failed: ${unmerged.sanitizedError}>")
            }
        }
    }.trimEnd()
}

/**
 * Executes a Compose UI assertion block and replaces any raw Compose semantics tree failure
 * with an allowlisted, sanitized Reader UI diagnostic report (including merged & unmerged trees
 * and optional [ReaderRuntimeTrace]). On pass, zero tree traversal or logging runs.
 */
@OptIn(ExperimentalTestApi::class)
internal inline fun <T> ComposeUiTest.withReaderUiDiagnostics(
    caseName: String,
    check: String,
    expected: String,
    includeUnmerged: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
    block: () -> T,
): T {
    return try {
        block()
    } catch (error: AssertionError) {
        val summary = sanitizeComposeAssertionSummary(error.message)
        val report = buildSanitizedUiFailureReport(
            caseName = caseName,
            check = check,
            expected = expected,
            actual = summary,
            includeUnmerged = includeUnmerged,
            runtimeTrace = runtimeTrace,
            collector = collector,
            originalFailureSummary = summary,
        )
        throw ReaderDiagnosticSanitizer.assertionError(report)
    }
}

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertReaderNode(
    caseName: String,
    check: String,
    matcher: SemanticsMatcher,
    expected: String,
    useUnmergedTree: Boolean = false,
    includeUnmergedOnFail: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
    verify: (SemanticsNodeInteraction) -> Unit,
) {
    val interaction = onNode(matcher, useUnmergedTree = useUnmergedTree)
    try {
        verify(interaction)
    } catch (error: AssertionError) {
        val matchedSummary = try {
            val activeCollector = collector ?: defaultCollector()
            val matches = activeCollector.collect(useUnmergedTree).filter { matcher.matches(it) }
            when (matches.size) {
                0 -> "0 matching nodes"
                1 -> ReaderSemanticsFormatter.summarizeNode(matches.single())
                else -> "${matches.size} matching nodes: ${matches.take(3).joinToString("; ") { ReaderSemanticsFormatter.summarizeNode(it) }}"
            }
        } catch (collectError: Throwable) {
            if (collectError is Error && collectError !is AssertionError) throw collectError
            "matching-node-lookup-failed(${ReaderDiagnosticSanitizer.sanitizeThrowable(collectError)})"
        }
        val report = buildSanitizedUiFailureReport(
            caseName = caseName,
            check = check,
            expected = expected,
            actual = matchedSummary,
            includeUnmerged = includeUnmergedOnFail,
            runtimeTrace = runtimeTrace,
            collector = collector,
            originalFailureSummary = error.message,
        )
        throw ReaderDiagnosticSanitizer.assertionError(report)
    }
}

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertReaderNodeExists(
    caseName: String,
    check: String,
    matcher: SemanticsMatcher,
    expected: String,
    useUnmergedTree: Boolean = false,
    includeUnmergedOnFail: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
) = assertReaderNode(
    caseName = caseName,
    check = check,
    matcher = matcher,
    expected = expected,
    useUnmergedTree = useUnmergedTree,
    includeUnmergedOnFail = includeUnmergedOnFail,
    runtimeTrace = runtimeTrace,
    collector = collector,
) { it.assertExists() }

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertReaderNodeDisplayed(
    caseName: String,
    check: String,
    matcher: SemanticsMatcher,
    expected: String,
    useUnmergedTree: Boolean = false,
    includeUnmergedOnFail: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
) = assertReaderNode(
    caseName = caseName,
    check = check,
    matcher = matcher,
    expected = expected,
    useUnmergedTree = useUnmergedTree,
    includeUnmergedOnFail = includeUnmergedOnFail,
    runtimeTrace = runtimeTrace,
    collector = collector,
) { it.assertIsDisplayed() }

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertReaderNodeFocused(
    caseName: String,
    check: String,
    matcher: SemanticsMatcher,
    expected: String,
    useUnmergedTree: Boolean = false,
    includeUnmergedOnFail: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
) = assertReaderNode(
    caseName = caseName,
    check = check,
    matcher = matcher,
    expected = expected,
    useUnmergedTree = useUnmergedTree,
    includeUnmergedOnFail = includeUnmergedOnFail,
    runtimeTrace = runtimeTrace,
    collector = collector,
) { it.assertIsFocused() }

@OptIn(ExperimentalTestApi::class)
internal fun ComposeUiTest.assertReaderNodeMatches(
    caseName: String,
    check: String,
    matcher: SemanticsMatcher,
    expected: String,
    requirement: SemanticsMatcher,
    useUnmergedTree: Boolean = false,
    includeUnmergedOnFail: Boolean = true,
    runtimeTrace: ReaderRuntimeTrace? = null,
    collector: SemanticsTreeCollector? = null,
) = assertReaderNode(
    caseName = caseName,
    check = check,
    matcher = matcher,
    expected = expected,
    useUnmergedTree = useUnmergedTree,
    includeUnmergedOnFail = includeUnmergedOnFail,
    runtimeTrace = runtimeTrace,
    collector = collector,
) { it.assert(requirement) }
