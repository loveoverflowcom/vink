package vink.ui.preview

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.width
import kotlin.test.*
import vink.patterns.WorkRow
import vink.patterns.WorkStats
import vink.patterns.WorkSummary
import vink.ui.*

/** Khám phá, its search child screen and the flat work row (#1347). JVM semantics and layout only. */
@OptIn(ExperimentalTestApi::class)
class ExploreScreenTest {
    private val events = mutableListOf<String>()
    private val fonts = PreviewFonts.load().fonts
    private val heading = SemanticsMatcher.keyIsDefined(SemanticsProperties.Heading)
    private val street = VinkFixture.TITLE.removePrefix("[Mẫu] ")
    private var width by mutableStateOf(390)
    private var scale by mutableStateOf(1f)
    private var dark by mutableStateOf(false)
    private var scenario by mutableStateOf("default")
    private var shown by mutableStateOf(true)

    /** A bounded viewport, so the list owns its scroll as it does on a phone. */
    private fun ComposeUiTest.mount(initial: String = "default", height: Int = 700) {
        scenario = initial
        setContent {
            val saved = rememberSaveableStateHolder()
            CompositionLocalProvider(LocalPreviewLog provides { events.add(it) }, LocalDensity provides Density(1f, scale)) {
                VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = dark, fonts = fonts) {
                    if (shown) saved.SaveableStateProvider("explore") {
                        Box(Modifier.size(width.dp, height.dp).padding(16.dp)) { ScreenRecipe("screen.explore", scenario) }
                    }
                }
            }
        }
    }

    private fun ComposeUiTest.row(content: @Composable () -> Unit) = setContent {
        CompositionLocalProvider(LocalDensity provides Density(1f, scale)) {
            VinkTheme(VinkPreferences(), fonts = fonts) {
                Column(Modifier.width(width.dp).verticalScroll(rememberScrollState())) { content() }
            }
        }
    }

    private fun ComposeUiTest.search(text: String) {
        onNode(hasSetTextAction()).performTextReplacement(text)
        onNode(hasSetTextAction()).performImeAction()
    }

    private fun SemanticsNodeInteraction.label() = fetchSemanticsNode().config.let {
        it.getOrNull(SemanticsProperties.ContentDescription)?.single() ?: it[SemanticsProperties.Text].single().text
    }

    private fun full(author: String = "Lê Mai", title: String = "Ngõ chiều mưa", stats: WorkStats? = WorkStats(1_234, 0, 1_250_000)) =
        WorkSummary(title, "#work", Person("le-mai", author), "#author", "Thơ", "18/12/2026", "Mưa khẽ\nchạm ô cửa", stats)

    @Test fun rowReadsTitleFactsExcerptAuthorThenNamedTotals() = runComposeUiTest {
        val opened = mutableListOf<String>()
        row { WorkRow(full(), { opened += it }, first = true) }
        // Traversal order, not drawing order: form and date are drawn above the title.
        fun walk(node: SemanticsNode): List<SemanticsNode> = node.children
            .sortedBy { it.config.getOrElse(SemanticsProperties.TraversalIndex) { 0f } }.flatMap { listOf(it) + walk(it) }
        val spoken = walk(onRoot().fetchSemanticsNode()).mapNotNull {
            it.config.getOrNull(SemanticsProperties.ContentDescription)?.single() ?: it.config.getOrNull(SemanticsProperties.Text)?.single()?.text
        }
        assertEquals(
            listOf("Ngõ chiều mưa", "Thơ, 18/12/2026", "Mưa khẽ\nchạm ô cửa", "Lê Mai", "1.234 Thấm", "Chưa có nhận xét", "1.250.000 lượt xem"),
            spoken,
        )
        onNodeWithText("Ngõ chiều mưa").assert(heading).assert(hasClickAction())
        onAllNodes(hasClickAction()).assertCountEquals(2)
        // The row opens the work anywhere, including on the excerpt; the name opens the profile.
        onNodeWithText("Mưa khẽ\nchạm ô cửa").performTouchInput { click() }
        onNodeWithText("Lê Mai").assertHeightIsAtLeast(48.dp).performTouchInput { click() }
        onNodeWithContentDescription("1.234 Thấm").performTouchInput { click() }
        assertEquals(listOf("#work", "#author", "#work"), opened)
        // Short numbers are drawn; a zero keeps only its icon.
        assertTrue(onNodeWithContentDescription("Chưa có nhận xét").fetchSemanticsNode().boundsInRoot.width <= 21f)
    }

    @Test fun missingFactsLeaveNoGapAndRefusedLinksKeepTheText() = runComposeUiTest {
        var work by mutableStateOf(full(stats = null).copy(form = null, date = " ", excerpt = ""))
        row { WorkRow(work, { fail() }, first = true) }
        fun height() = onNodeWithText("Ngõ chiều mưa").getUnclippedBoundsInRoot().let { it.bottom - it.top }.value
        val row = height()
        // Without a link the title text itself carries the name: 8 above it, 6 to the author's 48dp target, 10 below.
        runOnIdle { work = work.copy(href = "") }
        assertEquals(8f + height() + 6f + 48f + 10f, row, 1f)
        onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.ContentDescription)).assertCountEquals(0)
        runOnIdle { work = full(stats = WorkStats(null, 4, -1)).copy(form = null) }
        onNodeWithContentDescription("18/12/2026").assertExists()
        onNodeWithContentDescription("4 nhận xét").assertExists()
        onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.ContentDescription)).assertCountEquals(2)
        runOnIdle { work = full(author = " ").copy(href = "javascript:bad", authorHref = "#author") }
        onNodeWithText("Ngõ chiều mưa").assert(heading)
        onNodeWithText("Chưa có tên tác giả").assertExists()
        onAllNodes(hasClickAction()).assertCountEquals(0)
    }

    @Test fun totalsKeepTheFarEdgeAndNeverShortenAName() = runComposeUiTest {
        var author by mutableStateOf("Lê Mai")
        row { WorkRow(full(author, stats = WorkStats(1_234_567, 2_500_000, 12_000_000)), {}, first = true) }
        fun bounds(name: String) = onNodeWithContentDescription(name).getUnclippedBoundsInRoot()
        for (w in listOf(288, 358, 672)) for (s in listOf(1f, 2f)) for (name in listOf("Lê Mai", VinkFixture.COMBINING)) {
            runOnIdle { width = w; scale = s; author = name }
            val person = onNodeWithText(name).getUnclippedBoundsInRoot()
            val total = listOf("1.234.567 Thấm", "2.500.000 nhận xét", "12.000.000 lượt xem").map(::bounds)
            val at = "${w}dp × $s · ${name.take(6)}"
            assertTrue(total.all { it.left >= 0.dp && it.right <= w.dp + .5.dp }, at)
            assertTrue(person.right <= w.dp && (total[0].top >= person.bottom - 1.dp || total[0].left >= person.right + 15.dp), at)
            // Below 320dp a second line starts at the left; from there on totals stay at the right.
            if (w >= 320) assertEquals(w.toFloat(), total.last().right.value, 1f, at)
            else if (total[0].top >= person.bottom - 1.dp) assertEquals(0f, total[0].left.value, 1f, at)
            if (w == 672 && s == 1f && name == "Lê Mai") {
                assertEquals(14f, (total[1].left - total[0].right).value, 1f)
                assertTrue(total[0].top < person.bottom && total[0].bottom > person.top, "one line when it fits")
            }
            if (total[0].top >= person.bottom - 1.dp) {
                // The 48dp target ends below a short name; a tall one still clears the totals.
                val text = onNodeWithText(name, useUnmergedTree = true).getUnclippedBoundsInRoot()
                assertTrue(total[0].top - text.bottom >= 3.5.dp, at)
            }
            val lines = mutableListOf<TextLayoutResult>()
            onNodeWithText(name, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action!!(lines)
            assertFalse(lines.single().hasVisualOverflow, at)
        }
    }

    @Test fun aZeroStaysOnTheLineOfTheOtherTotalsAtLargeText() = runComposeUiTest {
        width = 672
        scale = 2f
        row { WorkRow(full(stats = WorkStats(0, 12, 0)), {}) }
        val middle = listOf("Chưa có Thấm", "12 nhận xét", "Chưa có lượt xem").map { name ->
            onNodeWithContentDescription(name).getUnclippedBoundsInRoot().let { (it.top + it.bottom).value / 2 }
        }
        assertTrue(middle.max() - middle.min() <= 1f, "$middle")
    }

    @Test fun exploreStartsWithTheWorksAndNoFixedField() = runComposeUiTest {
        mount()
        onNodeWithContentDescription("Vink").assertExists()
        onNodeWithText("Khám phá").assert(heading)
        val search = onNodeWithContentDescription("Tìm kiếm").assertHasClickAction().fetchSemanticsNode()
        assertTrue(search.touchBoundsInRoot.let { it.width >= 48f && it.height >= 48f }, "${search.touchBoundsInRoot}")
        onNode(hasSetTextAction()).assertDoesNotExist()
        for (gone in listOf("Một nơi bạn nhớ", "Bắt đầu viết", "Đã hết danh sách")) onNodeWithText(gone).assertDoesNotExist()
        onNodeWithText("Những lá thư mẹ viết rồi cất trong hộp bánh quy thiếc").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        onNodeWithText("Đặng Minh Khuê").performScrollTo().performClick()
        assertEquals(listOf("screen → #screen.reader/letters (sample)", "screen → #author/minhkhue (sample)"), events)
    }

    @Test fun backFromResultsReturnsToTheSamePlaceWithAFreshSearch() = runComposeUiTest {
        mount()
        onNodeWithText("Mưa trên cầu Long Biên").performScrollTo()
        val place = onNodeWithText("Mưa trên cầu Long Biên").getUnclippedBoundsInRoot().top
        onNodeWithContentDescription("Tìm kiếm").performClick()
        val field = onNode(hasSetTextAction())
        field.assertIsFocused().assertHeightIsAtLeast(48.dp).assertContentDescriptionEquals("Tìm tác phẩm hoặc tác giả")
        onNodeWithText("Dạng bài").assert(heading)
        onNodeWithText("Chủ đề").assert(heading)
        onNodeWithText("Tất cả").assertDoesNotExist()
        onNodeWithContentDescription("Xóa chữ").assertDoesNotExist()
        field.performTextInput("mua")
        onNodeWithText("Dạng bài").assertDoesNotExist()
        for (scope in listOf("Tất cả", "Tác phẩm", "Tác giả")) onNodeWithText(scope).assertHeightIsAtLeast(48.dp)
        onNodeWithText("Ngõ chiều mưa").assertDoesNotExist()
        field.performImeAction()
        onNodeWithText("Ngõ chiều mưa").performSemanticsAction(SemanticsActions.OnClick)
        assertEquals("screen → #screen.reader/alley (sample)", events.single())
        onNodeWithContentDescription("Quay lại").performClick()
        onNode(hasSetTextAction()).assertDoesNotExist()
        assertEquals(place.value, onNodeWithText("Mưa trên cầu Long Biên").getUnclippedBoundsInRoot().top.value, 1f)
        onNodeWithContentDescription("Tìm kiếm").assertIsFocused().performClick()
        onNode(hasSetTextAction()).assert(SemanticsMatcher.expectValue(SemanticsProperties.EditableText, androidx.compose.ui.text.AnnotatedString("")))
        onNodeWithText("Dạng bài").assertExists()
    }

    @Test fun scopesGroupResultsAndMarkTheMatchedLetters() = runComposeUiTest {
        mount()
        onNodeWithContentDescription("Tìm kiếm").performClick()
        search("mai")
        onAllNodes(hasText("Tác phẩm") and heading).assertCountEquals(1)
        onAllNodes(hasText("Tác giả") and heading).assertCountEquals(1)
        onNodeWithText("Người đàn bà đi qua ba mùa nước nổi").assertExists()
        // Only the pen name matched, in the row and in the author list; the title stays plain.
        fun marks(text: String) = onAllNodesWithText(text, useUnmergedTree = true).fetchSemanticsNodes()
            .flatMap { it.config[SemanticsProperties.Text] }.flatMap { t -> t.spanStyles.filter { it.item.background != androidx.compose.ui.graphics.Color.Unspecified }.map { t.text.substring(it.start, it.end) } }
        assertEquals(listOf("Mai", "Mai"), marks("Lê Mai"))
        assertEquals(emptyList(), marks("Người đàn bà đi qua ba mùa nước nổi"))
        onNode(hasText("Tác giả") and hasClickAction()).performClick().assertIsSelected()
        onNodeWithText("Người đàn bà đi qua ba mùa nước nổi").assertDoesNotExist()
        onNode(hasText("@lemai")).assertHeightIsAtLeast(48.dp).performClick()
        assertEquals("screen → #author/lemai (sample)", events.single())
        onNode(hasText("Tác phẩm") and hasClickAction()).performClick()
        onNodeWithText("@lemai").assertDoesNotExist()
        onNodeWithText("Người đàn bà đi qua ba mùa nước nổi").assertExists()
        // A scope searches what is in the field, not the last submitted keyword.
        onNode(hasSetTextAction()).performTextReplacement("hàng đường")
        onNode(hasText("Tất cả") and hasClickAction()).performClick()
        onNodeWithText(street).assertExists()
        onNodeWithText("Người đàn bà đi qua ba mùa nước nổi").assertDoesNotExist()
        onNodeWithContentDescription("Xóa chữ").performClick()
        onNodeWithText("Dạng bài").assertExists()
        onNodeWithText(street).assertDoesNotExist()
    }

    @Test fun aTagFromSearchFiltersExploreUntilItIsPressedAgain() = runComposeUiTest {
        mount()
        onNodeWithContentDescription("Tìm kiếm").performClick()
        onNodeWithText("Truyện ngắn").performClick()
        onNode(hasSetTextAction()).assertDoesNotExist()
        val chip = onNode(hasText("Truyện ngắn") and hasClickAction())
        chip.assertIsSelected().assertHeightIsAtLeast(48.dp)
        assertEquals("Bỏ lọc", chip.fetchSemanticsNode().config[SemanticsActions.OnClick].label)
        onNodeWithText("Người đàn bà đi qua ba mùa nước nổi").assertExists()
        onNodeWithText(street).assertDoesNotExist()
        chip.performClick().assertDoesNotExist()
        onNodeWithText(street).assertExists()
    }

    @Test fun everyStateHasOneLineAndAtMostOneAction() = runComposeUiTest {
        mount("loading")
        onNodeWithContentDescription("Đang tải tác phẩm").assertExists()
        onNodeWithText(street).assertDoesNotExist()
        runOnIdle { scenario = "error" }
        onNodeWithText("Chưa tải được tác phẩm").assert(heading)
        onNodeWithText("Thử lại").performClick()
        assertEquals("screen → retry (sample)", events.single())
        onAllNodes(hasClickAction()).assertCountEquals(2)
        runOnIdle { scenario = "refresh" }
        onNodeWithText(street).assertExists()
        onNodeWithText("Chưa tải được tác phẩm").assertDoesNotExist()
        runOnIdle { scenario = "low" }
        onAllNodes(heading).assertCountEquals(2)
        onNodeWithContentDescription("Tìm kiếm").performClick()
        search("không có")
        onNodeWithText("Không tìm thấy kết quả").assertExists()
        onNodeWithText("Xóa tìm kiếm").performClick()
        onNodeWithText("Dạng bài").assertExists()
    }

    @Test fun typingSurvivesTextSizeWidthThemeAndRecreation() = runComposeUiTest {
        mount()
        onNodeWithContentDescription("Tìm kiếm").performClick()
        val text = "Đường về O\u0302\u0303"
        val field = onNode(hasSetTextAction())
        field.performTextReplacement(text)
        field.performTextInputSelection(TextRange(2, 5))
        for ((w, s) in listOf(320 to 2f, 834 to 1f, 390 to 2f)) {
            runOnIdle { width = w; scale = s; dark = !dark }
            field.assertIsFocused().assertTextContains(text)
            assertEquals(TextRange(2, 5), field.fetchSemanticsNode().config[SemanticsProperties.TextSelectionRange])
        }
        runOnIdle { shown = false }
        field.assertDoesNotExist()
        runOnIdle { shown = true }
        // A JVM disposal drops focus, and with it the selection, before saving; Android saves first (DiagnosticTest).
        field.assertTextContains(text)
    }

    @Test fun everyWidthAndTextSizeKeepsRowsInsideOneColumn() = runComposeUiTest {
        mount("long", height = 1200)
        for (w in listOf(320, 390, 834)) for (s in listOf(1f, 2f)) for (d in listOf(false, true)) {
            runOnIdle { width = w; scale = s; dark = d }
            val at = "${w}dp × $s"
            val column = minOf(w - 32, 672).dp
            val title = onNodeWithText(VinkFixture.LONG_TITLE).getUnclippedBoundsInRoot()
            assertEquals(column.value, title.width.value, 1f, at)
            assertEquals(w / 2f, (title.left + title.right).value / 2, 1f, "$at: centered")
            for (name in listOf("1.234.567 Thấm", "12.000.000 lượt xem")) {
                val total = onNodeWithContentDescription(name).getUnclippedBoundsInRoot()
                assertTrue(total.left >= title.left && total.right <= title.right + .5.dp, at)
            }
            onNodeWithText("Khám phá").assertIsDisplayed()
            onNodeWithContentDescription("Tìm kiếm").assertIsDisplayed()
        }
    }

    @Test fun keyboardOpensTheWorkThenTheAuthor() = runComposeUiTest {
        mount()
        onNodeWithText(street).performSemanticsAction(SemanticsActions.RequestFocus).performKeyInput { pressKey(Key.Enter) }
        onNodeWithText(street).assertIsFocused().performKeyInput { pressKey(Key.Tab) }
        onAllNodesWithText("Nguyễn Thị Ánh Tuyết")[0].assertIsFocused().performKeyInput { pressKey(Key.Enter) }
        assertEquals(listOf("screen → #screen.reader/street (sample)", "screen → #author/anhtuyet (sample)"), events)
    }

    @Test fun hostHidesTheBarInSearchAndKeepsTheRailOnATablet() = runDesktopComposeUiTest(834, 1112) {
        var host by mutableStateOf(390)
        val model = PreviewModel(PreviewConfig(entry = "screen.explore", systemReducedMotion = true))
        setContent { Box(Modifier.size(host.dp, 844.dp)) { DiagnosticHost(model) } }
        onNodeWithText("Bàn viết").assertExists()
        onNodeWithContentDescription("Tìm kiếm").performClick()
        onNodeWithText("Bàn viết").assertDoesNotExist()
        onNodeWithContentDescription("Quay lại").performClick()
        onNodeWithText("Bàn viết").assertExists()
        runOnIdle { host = 834 }
        onNodeWithContentDescription("Mở rộng").assertExists()
        assertTrue(onNodeWithText(street).getUnclippedBoundsInRoot().let { it.left >= 96.dp && it.width <= 672.dp })
        onNodeWithContentDescription("Tìm kiếm").performClick()
        onNodeWithText("Bàn viết").assertExists()
    }
}
