package vink.mobile.shared.ui.reader

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.reader.ReaderImageAnswer
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.mobile.core.reader.ReaderState
import vink.mobile.shared.testing.SamplePictures
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

@OptIn(ExperimentalTestApi::class)
class ReaderPictureTest {
    private val work = WorkId("33333333-3333-4333-8333-333333333333")
    private fun picture(n: Int) = ReaderImage(checkNotNull(AssetId.parse("019b8000-0000-7000-8000-00000000000$n")), 48, 96)
    private fun reference(n: Int, alt: String = "Ảnh số $n") = "![$alt](vink-media:019b8000-0000-7000-8000-00000000000$n)"
    private val file = ReaderImageAnswer.Loaded(SamplePictures.portrait)

    private fun published(source: String, count: Int, revision: String = "1") = ReaderOutcome.Published(
        Publication(
            work, RevisionId(revision), "Mưa", "Nhật Ánh", null, "2026-12-24T08:00:00Z",
            Document(DocumentFormat.Markdown, source), emptyList(), emptyList(), (1..count).map(::picture),
        ),
    )

    private fun reading(outcome: ReaderOutcome) = ReaderState.mount(work).let { it.state.complete(it.load!!, outcome) }
    private fun ReaderState.refresh(result: ReaderResult) = accept(ReaderIntent.Refresh).let { it.state.complete(it.load!!, result) }

    private fun ComposeUiTest.show(
        scroll: ScrollState,
        fontScale: Float = 1f,
        state: () -> ReaderState,
        load: ReaderImageLoad?,
    ) = setContent {
        CompositionLocalProvider(LocalDensity provides Density(1f, fontScale)) {
            VinkTheme(VinkPreferences(), systemDark = false) {
                Box(Modifier.size(360.dp, 640.dp)) {
                    ReaderScreen(state = state(), onIntent = {}, scrollState = scroll, loadImage = load)
                }
            }
        }
    }

    private fun ComposeUiTest.bounds(text: String): Rect =
        onNodeWithText(text, substring = true).fetchSemanticsNode().let { Rect(it.positionInRoot, androidx.compose.ui.geometry.Size(it.size.width.toFloat(), it.size.height.toFloat())) }

    private fun ComposeUiTest.pixels() = onAllNodesWithTag("reader-picture-pixels", useUnmergedTree = true).fetchSemanticsNodes().size

    @Test
    fun theFrameHoldsItsPlaceFromWaitingThroughFailureToThePicture() = runComposeUiTest {
        val answers = List(3) { CompletableDeferred<ReaderImageAnswer>() }
        var asked = 0
        val state = reading(published("Khổ một\n\n${reference(1, "Bến sông")}\n\nKhổ hai", 1))
        show(ScrollState(0), state = { state }) { answers[asked++].await() }
        waitUntil { asked == 1 }
        val waiting = bounds("Khổ hai")
        onNodeWithContentDescription("Bến sông").assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Image))
        onNodeWithText("vink-media", substring = true).assertDoesNotExist()

        answers[0].complete(ReaderImageAnswer.Failed)
        waitUntil { runCatching { onNodeWithText("Chưa tải được ảnh này.").assertExists() }.isSuccess }
        onNodeWithText("Bến sông").assertExists()
        onNodeWithText("Khổ một").assertExists()
        // Read once, under a name of its own.
        onNodeWithContentDescription("Thử lại ảnh 1").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.Text))
        assertEquals(1, asked, "a failure waits for the reader")

        onNodeWithContentDescription("Thử lại ảnh 1").assertHasClickAction().performClick()
        waitUntil { asked == 2 }
        assertEquals(waiting, bounds("Khổ hai"))
        answers[1].complete(file)
        waitUntil { pixels() == 1 }
        assertEquals(waiting, bounds("Khổ hai"))
        onNodeWithText("Chưa tải được ảnh này.").assertDoesNotExist()
        onNodeWithContentDescription("Bến sông").assertExists()
    }

    @Test
    fun aFailureInsideATallFrameMovesNothing() = runComposeUiTest {
        val tall = ReaderImage(picture(1).asset, 1240, 1754)
        val source = published("Khổ một\n\n${reference(1)}\n\nKhổ hai", 0).publication
        val outcome = ReaderOutcome.Published(
            Publication(
                work, source.revisionId, source.title, source.authorDisplayName, null, source.publishedAtRfc3339,
                source.document, emptyList(), emptyList(), listOf(tall),
            ),
        )
        val answer = CompletableDeferred<ReaderImageAnswer>()
        val state = reading(outcome)
        show(ScrollState(0), state = { state }) { answer.await() }
        waitForIdle()
        val waiting = bounds("Khổ hai")
        val frame = onNodeWithTag("reader-picture-1", useUnmergedTree = true).fetchSemanticsNode().size
        answer.complete(ReaderImageAnswer.Failed)
        waitUntil { runCatching { onNodeWithTag("reader-picture-problem", useUnmergedTree = true).assertExists() }.isSuccess }
        val panel = onNodeWithTag("reader-picture-problem", useUnmergedTree = true).fetchSemanticsNode().size
        assertEquals(frame.height, panel.height)
        assertEquals(waiting, bounds("Khổ hai"))
    }

    @Test
    fun onlyPicturesNearTheReaderAreAskedForAndFarOnesLetGo() = runComposeUiTest {
        val gap = (1..60).joinToString("\n\n") { "Đoạn $it của phần giữa hai ảnh." }
        val state = reading(published("${reference(1)}\n\n$gap\n\n$gap\n\n${reference(2)}", 2))
        val asked = CopyOnWriteArrayList<ReaderImage>()
        val scroll = ScrollState(0)
        show(scroll, state = { state }) { asked += it.image; file }
        waitUntil { pixels() == 1 }
        assertEquals(listOf(picture(1)), asked.toList())
        runOnIdle { scroll.dispatchRawDelta(scroll.maxValue.toFloat()) }
        waitUntil { asked.size == 2 }
        assertEquals(picture(2), asked[1])
        waitUntil { pixels() == 1 }
        onNodeWithContentDescription("Ảnh số 1").assertExists()
        // Coming back asks the App again instead of trusting pixels kept from before.
        runOnIdle { scroll.dispatchRawDelta(-scroll.maxValue.toFloat()) }
        waitUntil { asked.size == 3 }
        assertEquals(picture(1), asked[2])
    }

    @Test
    fun aLostRightRemovesFrameAndDescriptionAndKeepsTheLineBeingRead() = runComposeUiTest {
        val tail = (1..40).joinToString("\n\n") { "Câu thứ $it." }
        val first = published("Mở đầu\n\n${reference(1)}\n\n${reference(2)}\n\nDòng đang đọc\n\n$tail", 2)
        var state by mutableStateOf(reading(first))
        val scroll = ScrollState(0)
        show(scroll, state = { state }) { file }
        waitUntil { pixels() == 2 }
        val offset = bounds("Dòng đang đọc").top - onNodeWithTag("reader-paper").fetchSemanticsNode().positionInRoot.y
        runOnIdle { scroll.dispatchRawDelta(offset) }
        waitForIdle()
        val before = bounds("Dòng đang đọc").top
        // Without a hold, the text would move up by both frames.
        assertTrue(scroll.value > 192, "scrolled past both pictures: ${scroll.value}")

        val ticket = checkNotNull(state.imageTicket(picture(1)))
        state = state.accept(ReaderIntent.RefuseImages(ticket)).state
        waitForIdle()
        assertEquals(0, pixels())
        for (n in 1..2) {
            onNodeWithTag("reader-picture-$n", useUnmergedTree = true).assertDoesNotExist()
            onNodeWithContentDescription("Ảnh số $n").assertDoesNotExist()
        }
        assertTrue(abs(bounds("Dòng đang đọc").top - before) <= 1f, "$before -> ${bounds("Dòng đang đọc").top}")
    }

    @Test
    fun aNewPointerRemovesOldPicturesWhileTheOldTextStays() = runComposeUiTest {
        var state by mutableStateOf(reading(published("Bản cũ\n\n${reference(1)}", 1)))
        show(ScrollState(0), state = { state }) { file }
        waitUntil { pixels() == 1 }
        state = state.refresh(published("Bản mới\n\n${reference(1)}", 1, revision = "2"))
        waitForIdle()
        onNodeWithText("Bản cũ").assertExists()
        onNodeWithTag("reader-update").assertExists()
        assertEquals(0, pixels())
        onNodeWithContentDescription("Ảnh số 1").assertDoesNotExist()
        state = state.accept(ReaderIntent.ShowUpdate(RevisionId("2"))).state
        waitUntil { pixels() == 1 }
        onNodeWithText("Bản mới").assertExists()
    }

    @Test
    fun unlistedPicturesAndHostsWithoutImagesKeepTheDescriptionInTheText() = runComposeUiTest {
        var asked = 0
        var load by mutableStateOf<ReaderImageLoad?>({ asked++; file })
        val source = "Trước ![Ngoài](https://preview-network.invalid/a.webp) và ${reference(7, "Không cấp")} sau\n\n`${reference(1)}`"
        val state = reading(published(source, 1))
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                Box(Modifier.size(360.dp, 640.dp)) { ReaderScreen(state, {}, loadImage = load) }
            }
        }
        waitForIdle()
        onNodeWithText("Trước Ngoài và Không cấp sau").assertExists()
        assertEquals(0, asked, "neither an outside URL nor code asks for anything")
        load = null
        waitForIdle()
        onNodeWithText("Trước Ngoài và Không cấp sau").assertExists()
    }

    @Test
    fun picturesInsideQuotesListsAndLinksLayOutAndRetryAtDoubleText() = runComposeUiTest {
        val source = "> Lời đề\n>\n> ${reference(1)}\n\n1. Mục\n\n   ${reference(2)}\n\n[xem ${reference(3)} thêm](https://vink.forum/)"
        val state = reading(published(source, 3))
        show(ScrollState(0), fontScale = 2f, state = { state }) { ReaderImageAnswer.Failed }
        for (n in 1..3) {
            waitUntil { onAllNodesWithTag("reader-picture-$n", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
            onNodeWithTag("reader-picture-$n", useUnmergedTree = true).performScrollTo()
            waitUntil { runCatching { onNodeWithContentDescription("Thử lại ảnh $n").assertExists() }.isSuccess }
            val frame = onNodeWithTag("reader-picture-$n", useUnmergedTree = true).fetchSemanticsNode()
            val button = onNodeWithContentDescription("Thử lại ảnh $n").performScrollTo().fetchSemanticsNode()
            assertTrue(button.size.height >= 48, "touch target ${button.size}")
            assertTrue(button.positionInRoot.x >= 0 && button.positionInRoot.x + button.size.width <= 360, "no horizontal overflow")
            assertTrue(frame.size.height >= 96, "the panel is never shorter than the frame")
            assertEquals(
                frame.size,
                onNode(hasTestTag("reader-picture-problem") and hasAnyAncestor(hasTestTag("reader-picture-$n")), useUnmergedTree = true).fetchSemanticsNode().size,
                "the panel covers the whole frame",
            )
        }
        onNodeWithText("xem").assertExists()
        onNodeWithText("thêm").assertExists()
    }

    @Test
    fun frameFollowsTheSharedSizeRule() {
        fun image(width: Int, height: Int) = picture(1).copy(width = width, height = height)
        with(Density(2f)) {
            // Column 656px = 328dp. A wide picture fills it; a small one keeps its size.
            assertEquals(IntSize(656, 328), pictureFrame(656, image(1200, 600), 800.dp))
            assertEquals(IntSize(400, 200), pictureFrame(656, image(200, 100), 800.dp))
            // From 90% of the column it meets both margins.
            assertEquals(IntSize(656, 328), pictureFrame(656, image(300, 150), 800.dp))
            assertEquals(IntSize(588, 294), pictureFrame(656, image(294, 147), 800.dp))
            // 65% of the height, never under 320dp or over 720dp, whatever the column allows.
            assertEquals(IntSize(520, 1040), pictureFrame(656, image(1000, 2000), 800.dp))
            assertEquals(IntSize(320, 640), pictureFrame(656, image(1000, 2000), 300.dp))
            assertEquals(IntSize(720, 1440), pictureFrame(1344, image(1000, 2000), 2000.dp))
            // Extreme shapes stay visible.
            assertEquals(IntSize(656, 1), pictureFrame(656, image(8192, 2), 800.dp))
        }
        assertEquals(IntSize(656, 328), decodeSize(IntSize(656, 328), image(1200, 600)))
        assertEquals(IntSize(48, 96), decodeSize(IntSize(400, 800), image(48, 96)), "never above the file")
    }
}
