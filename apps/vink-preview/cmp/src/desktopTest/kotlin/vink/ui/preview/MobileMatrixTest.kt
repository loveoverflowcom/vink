package vink.ui.preview

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.test.*
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import kotlin.test.*
import vink.ui.*

/** The widths, text sizes and states a mobile screen has to hold (#1348 AC-08), shared by the checks and the captures. */
internal object MobileMatrix {
    val widths = listOf(320, 390, 834)
    val scales = listOf(1f, 2f)
    val themes = listOf(ThemePreference.Light, ThemePreference.Dark)
    val states = mapOf(
        "screen.reader" to listOf("default", "long", "feedback", "loading", "error", "not-found"),
        "screen.desk" to listOf("default", "long", "empty", "no-results", "error", "auth-required", "forbidden"),
        "screen.editor" to listOf("default", "dirty", "error", "conflict", "pending", "uncertain", "long"),
        "screen.me" to listOf("default", "auth-required", "long"),
    )

    /** Tabs, sheets and child pages a person reaches from a state, by the names of the controls pressed. */
    val opened = listOf(
        Triple("screen.reader", "default", listOf("Lưu")),
        Triple("screen.reader", "default", listOf("Làm mới")),
        Triple("screen.reader", "default", listOf("Làm mới", "Xem bản mới của tác phẩm", "Làm mới")),
        Triple("screen.desk", "default", listOf("Bản nháp 3")),
        Triple("screen.desk", "default", listOf("Lọc và sắp xếp")),
        Triple("screen.desk", "default", listOf("Tìm")),
        Triple("screen.editor", "dirty", listOf("Gửi duyệt")),
        Triple("screen.editor", "dirty", listOf("Về Bàn viết")),
        Triple("screen.editor", "dirty", listOf("Tùy chọn")),
        Triple("screen.me", "default", listOf("Cài đặt")),
        Triple("screen.me", "default", listOf("Hồ sơ")),
        Triple("screen.me", "default", listOf("Tất cả")),
    )
}

/** Taller than any page here, so every action is on screen and its target is not clipped. */
private const val PAGE = 6000

/**
 * Layout of the four mobile screens over the whole [MobileMatrix]: nothing leaves the page, no text is
 * cut or split inside a word, and no two 48dp targets share space. The window is as wide as the page, so
 * sheets are measured too. JVM layout only; system insets, the touch keyboard and the OS font setting
 * belong to the native hosts.
 */
@OptIn(ExperimentalTestApi::class)
class MobileMatrixTest {
    private val fonts = PreviewFonts.load().fonts
    private var visit by mutableStateOf(0)
    private var entry by mutableStateOf("screen.reader")
    private var scenario by mutableStateOf("default")
    private var width by mutableStateOf(390)
    private var scale by mutableStateOf(1f)
    private var theme by mutableStateOf(ThemePreference.Light)

    private fun page(window: Int, block: SkikoComposeUiTest.() -> Unit) = runSkikoComposeUiTest(Size(window.toFloat(), PAGE.toFloat())) {
        width = window
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, scale)) {
                VinkTheme(VinkPreferences(theme = theme, motion = MotionPreference.Reduce), fonts = fonts) {
                    Box(Modifier.width(width.dp).padding(16.dp)) {
                        // The editor paper takes the height it is given; the other screens scroll as a page.
                        key(entry, scenario, visit) {
                            if (entry == "screen.editor") ScreenRecipe(entry, scenario)
                            else Column(Modifier.verticalScroll(rememberScrollState())) { ScreenRecipe(entry, scenario) }
                        }
                    }
                }
            }
        }
        block()
    }

    private fun SemanticsNode.name() = (config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString()
        ?: config.getOrNull(SemanticsProperties.Text)?.joinToString { it.text }
        ?: config.getOrNull(SemanticsProperties.EditableText)?.text ?: "#$id").take(40).replace('\n', ' ')

    private fun textProblems(node: SemanticsNode): List<String> {
        val read = node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action ?: return emptyList()
        val layout = mutableListOf<TextLayoutResult>().also { read(it) }.singleOrNull() ?: return emptyList()
        val text = layout.layoutInput.text.text
        if (text.isEmpty()) return emptyList()
        fun inWord(at: Int) = text.getOrNull(at)?.let { it.isLetter() || it.category.code.startsWith("M") } == true
        return buildList {
            for (line in 0 until layout.lineCount) {
                if (layout.getLineRight(line) - layout.getLineLeft(line) > layout.size.width + 1f) add("too wide")
                val end = layout.getLineEnd(line)
                if (line < layout.lineCount - 1 && inWord(end - 1) && inWord(end)) add("splits “${text.substring(maxOf(0, end - 6), minOf(text.length, end + 6))}”")
            }
            // Only the two-line excerpt of a work row is allowed to end early.
            if (layout.didOverflowHeight && layout.layoutInput.maxLines == Int.MAX_VALUE) add("cut below")
        }
    }

    /**
     * Compose widens a small control's target to 48dp, so its size alone proves nothing. The target is
     * short only when a neighbour's target covers part of it. “Viết” floats over the list on purpose,
     * and the scrim behind a sheet fills its window.
     */
    private fun crowded(actions: List<SemanticsNode>): List<String> {
        fun SemanticsNode.holds(other: SemanticsNode) = generateSequence(other.parent) { it.parent }.any { it.id == id }
        val targets = actions.filter { it.name() != "Viết" && it.size.height < PAGE - 1 && !it.touchBoundsInRoot.isEmpty }
        return targets.flatMapIndexed { i, a ->
            targets.drop(i + 1).filter { it.root === a.root && !a.holds(it) && !it.holds(a) }.mapNotNull { b ->
                val shared = a.touchBoundsInRoot.intersect(b.touchBoundsInRoot)
                if (shared.width > 1f && shared.height > 1f) "${a.name()}: target meets “${b.name()}” by ${shared.width}×${shared.height}" else null
            }
        }
    }

    private fun ComposeUiTest.problems(at: String): List<String> {
        val nodes = onAllNodes(SemanticsMatcher("any node") { true }, useUnmergedTree = true).fetchSemanticsNodes()
        val found = nodes.flatMap { node ->
            val left = node.positionInRoot.x
            val right = left + node.size.width
            val scrolls = generateSequence(node.parent) { it.parent }.any { SemanticsProperties.HorizontalScrollAxisRange in it.config }
            val outside = !scrolls && (left < -.5f || right > width + .5f)
            (textProblems(node) + if (outside) listOf("leaves the page: $left–$right") else emptyList()).map { "${node.name()}: $it" }
        }
        return (found + crowded(onAllNodes(hasClickAction()).fetchSemanticsNodes())).map { "$at · $it" }
    }

    @Test fun everyStateFitsEveryWidthTextSizeAndTheme() {
        val problems = mutableListOf<String>()
        val states = MobileMatrix.states.flatMap { (screen, all) -> all.map { Triple(screen, it, emptyList<String>()) } } + MobileMatrix.opened
        for (w in MobileMatrix.widths) page(w) {
            for ((screen, state, presses) in states) {
                runOnIdle { visit++; entry = screen; scenario = state; scale = 1f; theme = ThemePreference.Light }
                for (name in presses) onAllNodes((hasText(name) or hasContentDescription(name)) and hasClickAction()).onFirst().performClick()
                for (s in MobileMatrix.scales) for (t in MobileMatrix.themes) {
                    runOnIdle { scale = s; theme = t }
                    waitForIdle()
                    problems += problems("$screen/${(listOf(state) + presses).joinToString(">").replace(' ', '_')} ${w}dp ×$s ${t.value}")
                }
            }
        }
        assertEquals("", problems.joinToString("\n"))
    }

    /** The same checks in the host, where the bottom bar or the narrow rail stands beside the page. */
    @Test fun theNavigationFitsEveryWidthAndTextSize() {
        val problems = mutableListOf<String>()
        for (w in MobileMatrix.widths) for (s in MobileMatrix.scales) runDesktopComposeUiTest(w, if (w < 600) 844 else 1194) {
            width = w
            val model = PreviewModel(PreviewConfig(entry = "screen.desk", textScale = s, motion = MotionPreference.Reduce))
            setContent { DiagnosticHost(model) }
            onNode(hasText("Tài khoản") and hasClickAction()).assertExists()
            problems += problems("host ${w}dp ×$s")
        }
        assertEquals("", problems.joinToString("\n"))
    }

    /** The checks above pass by finding nothing, so prove that each one finds a layout that is wrong. */
    @Test fun theChecksReportABrokenLayout() = runSkikoComposeUiTest(Size(320f, 400f)) {
        width = 320
        setContent {
            Column(Modifier.width(320.dp)) {
                Text("Nghiêng", Modifier.width(24.dp))
                Text("Một dòng\nHai dòng\nBa dòng", Modifier.height(20.dp))
                Text("Ra ngoài trang", Modifier.offset(x = 300.dp))
                Row { for (name in listOf("Nút nhỏ", "Nút kề")) Box(Modifier.size(30.dp).semantics { contentDescription = name }.clickable {}) }
            }
        }
        val found = problems("control").map { it.substringAfter(" · ") }
        for ((name, problem) in listOf("Nghiêng" to "splits", "Một dòng" to "cut below", "Ra ngoài" to "leaves the page", "Nút nhỏ" to "target meets “Nút kề”")) {
            assertTrue(found.any { it.startsWith(name) && problem in it }, "$name should report “$problem”: $found")
        }
    }

    @Test fun unsavedTextAndSelectionSurviveEverySizeAndTheme() = page(1024) {
        val text = "# Đường về O\u0302\u0303\n\n  Còn nguyên khổ thơ\nvà chữ chưa lưu"
        for ((screen, state) in listOf("screen.editor" to "dirty", "screen.reader" to "feedback")) {
            runOnIdle { entry = screen; scenario = state; width = 390; scale = 1f; theme = ThemePreference.Light }
            val field = onNode(hasSetTextAction())
            field.performTextReplacement(text)
            field.performTextInputSelection(TextRange(4, 9))
            for (w in MobileMatrix.widths) for (s in MobileMatrix.scales) for (t in MobileMatrix.themes) {
                runOnIdle { width = w; scale = s; theme = t }
                field.assertTextContains(text).assertIsFocused()
                assertEquals(TextRange(4, 9), field.fetchSemanticsNode().config[SemanticsProperties.TextSelectionRange], "$screen $w $s ${t.value}")
            }
        }
    }

    /** What a touch keyboard leaves of a 667dp phone at both text sizes and of a 568dp one, then a whole tablet. */
    @Test fun theEditorKeepsItsActionsAndFormatBarAboveAKeyboard() {
        for ((w, h, s) in listOf(Triple(375, 414, 1f), Triple(375, 414, 2f), Triple(320, 320, 1f), Triple(834, 1194, 1f))) runDesktopComposeUiTest(w, h) {
            val model = PreviewModel(PreviewConfig(entry = "screen.editor", scenario = "dirty", textScale = s, motion = MotionPreference.Reduce))
            setContent { DiagnosticHost(model) }
            val field = onNode(hasSetTextAction())
            field.performClick().performTextInput(" Viết tiếp")
            for (name in listOf("Về Bàn viết", "Lưu", "Đậm", "Ảnh")) {
                val bounds = onNode(hasText(name) or hasContentDescription(name)).fetchSemanticsNode().run { positionInRoot.y to positionInRoot.y + size.height }
                assertTrue(bounds.first >= 0f && bounds.second <= h, "$name at $bounds in ${w}×$h ×$s")
                if (name == "Đậm") assertTrue(h - bounds.second <= 32f, "the format bar should end the screen: $bounds in ${w}×$h ×$s")
            }
            val line = mutableListOf<TextLayoutResult>().also { field.fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action!!(it) }
                .single().run { getLineBottom(lineCount - 1) - getLineTop(lineCount - 1) }
            val paper = field.fetchSemanticsNode().size.height
            assertTrue(paper >= 2 * line, "paper ${paper}dp for ${line}dp lines in ${w}×$h ×$s")
        }
    }
}
