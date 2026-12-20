package vink.ui.preview

import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.v2.runDesktopComposeUiTest
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue
import vink.mobile.core.reader.ReadFailure
import vink.mobile.shared.runtime.PreviewReaderBridge
import vink.ui.LoadingPolicy
import vink.ui.LoopRunning
import vink.ui.MotionPreference
import vink.ui.ThemePreference

@OptIn(ExperimentalTestApi::class)
class ReaderProductPreviewTest {
    private val fonts = PreviewFonts.load()
    private val fixtures = ReaderPreviewFixtures.load()
    private val captures = File(System.getProperty("vink.captures") ?: "build/captures", "reader-product")
    private val isHeading = SemanticsMatcher.keyIsDefined(SemanticsProperties.Heading)

    private fun ComposeUiTest.textUnder(tag: String, text: String) =
        onNode(hasText(text, substring = true) and hasAnyAncestor(hasTestTag(tag)), useUnmergedTree = true)
            .assertExists()

    private fun ComposeUiTest.saveCapture(name: String) {
        captures.mkdirs()
        val image = onAllNodes(isRoot())[0].captureToImage().toAwtImage()
        ImageIO.write(image, "png", File(captures, "$name.png"))
    }

    @Test
    fun missingFixtureFailsLoudlyWithoutFallback() {
        assertFailsWith<IllegalStateException> {
            ReaderPreviewFixtures.load { null }
        }
        assertFailsWith<IllegalStateException> {
            ReaderPreviewFixtures.load { ByteArray(0) }
        }
        // Negative control: hidden fixture bytes returned for published WorkId must be Unreadable.
        assertEquals(
            ReadFailure.Unreadable,
            PreviewReaderBridge.decode(READER_FIXTURE_PUBLISHED_ID, fixtures.hidden),
        )
    }

    @Test
    fun workbenchEntersProductReaderPreservesStateAndRestoresFocusOnBothBackPaths() = runDesktopComposeUiTest(1280, 900) {
        val model = PreviewModel(
            PreviewConfig(
                systemDark = false,
                entry = "screen.reader",
                scenario = "default",
                query = "reader",
            ),
        )
        setContent { PreviewApp(model, fonts, fixtures) }
        waitForIdle()

        // Existing Workbench `[Mẫu]` Reader recipe remains intact.
        onNodeWithTag("specimen:screen.reader:default").assertExists()

        // Open product Reader via keyboard on the host switcher tab.
        onNodeWithTag("host-tab:reader")
            .performSemanticsAction(SemanticsActions.RequestFocus) { it() }
            .performKeyInput { pressKey(Key.Enter) }
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }

        // `[Mẫu]` sits outside Reader's stage; Reader paper has no `[Mẫu]` tag and exactly one heading.
        textUnder("preview-host-bar", "[Mẫu] Preview")
        textUnder("reader-preview-controls", "[Mẫu] Đọc công khai")
        onAllNodes(hasText("[Mẫu]", substring = true) and hasAnyAncestor(hasTestTag("reader-paper")), useUnmergedTree = true)
            .assertCountEquals(0)
        onAllNodes(isHeading and hasAnyAncestor(hasTestTag("reader-preview-stage")), useUnmergedTree = true)
            .assertCountEquals(1)

        // Return via Preview control bar button → restores Workbench state and focus on `host-tab:reader`.
        onNodeWithTag("reader-preview-back").performClick()
        waitForIdle()
        onNodeWithTag("specimen:screen.reader:default").assertExists()
        assertEquals("reader", model.config.query)
        onNodeWithTag("host-tab:reader").assertIsFocused()

        // Re-enter via click and return via ReaderTopBar's own Back icon button.
        onNodeWithTag("host-tab:reader").performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithContentDescription("Quay lại").performClick()
        waitForIdle()
        onNodeWithTag("specimen:screen.reader:default").assertExists()
        onNodeWithTag("host-tab:reader").assertIsFocused()
    }

    @Test
    fun allFourFixturesUseOriginalWorkIdsAndWrongIdProducesUnreadable() = runDesktopComposeUiTest(1280, 900) {
        val model = PreviewModel(PreviewConfig(systemDark = false))
        setContent { PreviewApp(model, fonts, fixtures, initialSurface = PreviewSurface.ProductReader) }

        // 1. Published
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithTag("reader-paper").assertExists()
        textUnder("reader-paper", "Phố cũ mưa giăng sợi mỏng")
        textUnder("reader-paper", "Nhật Ánh")
        textUnder("reader-tags", "Thơ")
        textUnder("reader-preview-meta", "reader.published.pb")
        textUnder("reader-preview-meta", READER_FIXTURE_PUBLISHED_ID.value)
        textUnder("reader-preview-meta", "reads: 1")
        textUnder("reader-preview-meta", "outcome: Published")
        onAllNodes(isHeading and hasAnyAncestor(hasTestTag("reader-preview-stage")), useUnmergedTree = true)
            .assertCountEquals(1)
        saveCapture("product-reader--published--light--1280")

        // 2. Hidden (distinct original WorkId!)
        onNodeWithTag("reader-scenario:hidden").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Nội dung đã được ẩn").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithTag("reader-hidden").assertExists()
        onNodeWithTag("reader-paper").assertDoesNotExist()
        textUnder("reader-preview-meta", "reader.hidden.pb")
        textUnder("reader-preview-meta", "expected WorkId: ${READER_FIXTURE_HIDDEN_ID.value}")
        textUnder("reader-preview-meta", "reads: 1")
        textUnder("reader-preview-meta", "outcome: Hidden (${READER_FIXTURE_HIDDEN_ID.value})")
        onAllNodes(isHeading and hasAnyAncestor(hasTestTag("reader-preview-stage")), useUnmergedTree = true)
            .assertCountEquals(1)
        saveCapture("product-reader--hidden--light--1280")

        // 3. AuthorDeleted
        onNodeWithTag("reader-scenario:author_deleted").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Tác phẩm đã bị xóa").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithTag("reader-author-deleted").assertExists()
        onNodeWithTag("reader-paper").assertDoesNotExist()
        textUnder("reader-preview-meta", "reader.author_deleted.pb")
        textUnder("reader-preview-meta", "expected WorkId: ${READER_FIXTURE_PUBLISHED_ID.value}")
        textUnder("reader-preview-meta", "reads: 1")
        textUnder("reader-preview-meta", "outcome: AuthorDeleted (${READER_FIXTURE_PUBLISHED_ID.value})")
        saveCapture("product-reader--author-deleted--light--1280")

        // 4. ReviewWithdrawn
        onNodeWithTag("reader-scenario:review_withdrawn").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Bản này đã bị gỡ sau khi kiểm duyệt.").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithTag("reader-review-withdrawn").assertExists()
        textUnder("reader-review-withdrawn", "Nhật Ánh")
        onNodeWithTag("reader-paper").assertDoesNotExist()
        textUnder("reader-preview-meta", "reader.review_withdrawn.pb")
        textUnder("reader-preview-meta", READER_FIXTURE_PUBLISHED_ID.value)
        textUnder("reader-preview-meta", "reads: 1")
        textUnder("reader-preview-meta", "outcome: ReviewWithdrawn")
        saveCapture("product-reader--review-withdrawn--light--1280")

        // 5. Negative control: hidden fixture returned for published WorkId → Unreadable (no Retry, not Hidden)
        onNodeWithTag("reader-scenario:mismatched_id").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Chưa thể hiển thị tác phẩm này.").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithTag("reader-hidden").assertDoesNotExist()
        onNodeWithTag("reader-paper").assertDoesNotExist()
        onNode(hasText("Thử lại") and hasClickAction()).assertDoesNotExist()
        textUnder("reader-preview-meta", "expected WorkId: ${READER_FIXTURE_PUBLISHED_ID.value}")
        textUnder("reader-preview-meta", "payload WorkId: ${READER_FIXTURE_HIDDEN_ID.value}")
        textUnder("reader-preview-meta", "outcome: Unreadable")
        saveCapture("product-reader--mismatched-id--light--1280")
    }

    @Test
    fun retryCycleRefreshReplacementsAndScenarioSwitchNeverLeakStaleBody() = runDesktopComposeUiTest(1280, 900) {
        var nowMs = 0L
        val model = PreviewModel(PreviewConfig(systemDark = false))
        setContent {
            PreviewApp(
                model = model,
                fonts = fonts,
                readerFixtures = fixtures,
                initialSurface = PreviewSurface.ProductReader,
                initialReaderScenario = ReaderPreviewScenario.RetryRecovery,
                initialHoldMode = true,
                clockMillis = { nowMs },
                loadingPolicy = LoadingPolicy(delay = 0L, minVisible = 0L, slow = 8_000L),
            )
        }

        // Held initial load shows skeleton + label + enabled release button.
        waitUntil(timeoutMillis = 5_000) {
            onAllNodes(hasText("reads: 1", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
        nowMs = 100L
        waitForIdle()
        onNodeWithContentDescription("Đang mở tác phẩm… tác phẩm").assertExists()
        onNodeWithTag("reader-preview-release").assertIsEnabled()
        saveCapture("product-reader--loading--light--1280")

        // Release #1 → Unavailable error panel with Retry.
        onNodeWithTag("reader-preview-release").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Tạm thời chưa đọc được nội dung.").fetchSemanticsNodes().isNotEmpty() }
        textUnder("reader-preview-meta", "outcome: Unavailable")
        saveCapture("product-reader--unavailable--light--1280")

        // Click Retry → read #2 held in place with PendingRecovery.
        val retry = onNode(hasText("Thử lại") and hasClickAction())
        retry.performSemanticsAction(SemanticsActions.RequestFocus) { it() }
        retry.performClick()
        waitUntil(timeoutMillis = 5_000) {
            onAllNodes(hasText("reads: 2", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("reader-preview-release").assertIsEnabled()

        // Release #2 → Published succeeds.
        onNodeWithTag("reader-preview-release").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        textUnder("reader-preview-meta", "outcome: Published")
        onNodeWithTag("reader-preview-release").assertIsNotEnabled()

        // Turn off hold mode and verify Published → Refresh → AuthorDeleted removes old body from UI + semantics.
        onNodeWithTag("reader-preview-hold").performScrollTo().performClick()
        onNodeWithTag("reader-scenario:published_to_author_deleted").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithContentDescription("Làm mới").performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Tác phẩm đã bị xóa").fetchSemanticsNodes().isNotEmpty() }
        textUnder("reader-preview-meta", "reads: 2")
        onNodeWithTag("reader-paper").assertDoesNotExist()
        onAllNodes(hasText("Mưa trên phố cũ", substring = true), useUnmergedTree = true).assertCountEquals(0)
        onAllNodes(hasText("Phố cũ mưa giăng sợi mỏng", substring = true), useUnmergedTree = true).assertCountEquals(0)

        // Verify Published → Refresh → ReviewWithdrawn removes old body from UI + semantics.
        onNodeWithTag("reader-scenario:published_to_review_withdrawn").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithContentDescription("Làm mới").performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Bản này đã bị gỡ sau khi kiểm duyệt.").fetchSemanticsNodes().isNotEmpty() }
        textUnder("reader-preview-meta", "reads: 2")
        textUnder("reader-review-withdrawn", "Nhật Ánh")
        onNodeWithTag("reader-paper").assertDoesNotExist()
        onAllNodes(hasText("Mưa trên phố cũ", substring = true), useUnmergedTree = true).assertCountEquals(0)
        onAllNodes(hasText("Phố cũ mưa giăng sợi mỏng", substring = true), useUnmergedTree = true).assertCountEquals(0)

        // Switch away mid-flight: hold a load in RetryRecovery, switch to Hidden (auto) → no stale leak, reads == 1.
        onNodeWithTag("reader-preview-hold").performScrollTo().performClick()
        onNodeWithTag("reader-scenario:retry_recovery").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) {
            onAllNodes(hasText("reads: 1", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("reader-preview-hold").performScrollTo().performClick()
        onNodeWithTag("reader-scenario:hidden").performScrollTo().performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Nội dung đã được ẩn").fetchSemanticsNodes().isNotEmpty() }
        textUnder("reader-preview-meta", "reads: 1")
        textUnder("reader-preview-meta", "outcome: Hidden")
    }

    @Test
    fun appearanceChangesDoNotRereadAndReducedOrInactiveWindowStopsLoops() = runDesktopComposeUiTest(1280, 900) {
        val model = PreviewModel(PreviewConfig(systemDark = false, hostActive = true))
        setContent {
            PreviewApp(
                model = model,
                fonts = fonts,
                readerFixtures = fixtures,
                initialSurface = PreviewSurface.ProductReader,
                initialReaderScenario = ReaderPreviewScenario.Published,
                loadingPolicy = LoadingPolicy(delay = 0L, minVisible = 0L, slow = 8_000L),
            )
        }
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        textUnder("reader-preview-meta", "reads: 1")

        // Changing theme, frame, textScale and motion keeps the same session and read count.
        onNodeWithTag("reader-theme:Tối").performScrollTo().performClick()
        onNodeWithTag("reader-frame:Hẹp 360dp").performScrollTo().performClick()
        waitForIdle()
        textUnder("reader-preview-meta", "reads: 1")
        saveCapture("product-reader--published--dark--frame360")

        onNodeWithTag("reader-motion:Giảm").performScrollTo().performClick()
        waitForIdle()
        textUnder("reader-preview-meta", "loopsRun: false")
        textUnder("reader-preview-meta", "reads: 1")

        onNodeWithTag("reader-scale:200%").performScrollTo().performClick()
        waitForIdle()
        // At 200% text scale, wide layout collapses controls to keep Reader readable without
        // disposing the active ReaderRuntime.
        onNodeWithTag("reader-paper").assertExists()
        textUnder("reader-paper", "Mưa trên phố cũ")
        onNodeWithTag("reader-preview-controls-toggle").assertIsDisplayed().performClick()
        waitForIdle()
        textUnder("reader-preview-meta", "reads: 1")
        onNodeWithTag("reader-preview-controls-toggle").performClick()
        waitForIdle()
        saveCapture("product-reader--published--dark--frame360--text200")

        // Minimized window (`hostActive = false`) stops loops even with system motion.
        model.update("thu nhỏ") { it.copy(motion = MotionPreference.System, hostActive = false, textScale = 1f) }
        waitForIdle()
        textUnder("reader-preview-meta", "hostActive: false · loopsRun: false")
        onNode(hasText("hostActive: false", substring = true))
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "dừng"))
        assertTrue(model.config.theme == ThemePreference.Dark)
    }

    @Test
    fun narrow360ViewportLightDarkAnd200PercentKeepControlsAndSingleHeading() {
        for ((theme, scale) in listOf(
            ThemePreference.Light to 1f,
            ThemePreference.Dark to 1f,
            ThemePreference.Light to 2f,
        )) {
            runDesktopComposeUiTest(360, 800) {
                val model = PreviewModel(
                    PreviewConfig(
                        theme = theme,
                        systemDark = theme == ThemePreference.Dark,
                        textScale = scale,
                        motion = MotionPreference.Reduce,
                    ),
                )
                setContent {
                    PreviewApp(
                        model = model,
                        fonts = fonts,
                        readerFixtures = fixtures,
                        initialSurface = PreviewSurface.ProductReader,
                        initialReaderScenario = ReaderPreviewScenario.Published,
                    )
                }
                waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }

                // Narrow viewport starts with controls collapsed so Reader gets vertical room.
                onNodeWithTag("reader-preview-controls-toggle").assertIsDisplayed()
                onNodeWithTag("reader-preview-back").assertIsDisplayed()
                onNodeWithTag("reader-paper").assertIsDisplayed()
                onAllNodes(isHeading and hasAnyAncestor(hasTestTag("reader-preview-stage")), useUnmergedTree = true)
                    .assertCountEquals(1)
                val tag = "product-reader--published--${theme.value}--narrow360--text${(scale * 100).toInt()}"
                saveCapture(tag)

                // Expand controls drawer and ensure scenario chips are reachable.
                onNodeWithTag("reader-preview-controls-toggle").performClick()
                waitForIdle()
                onNodeWithTag("reader-scenario:hidden").performScrollTo().assertIsDisplayed()
            }
        }
    }

    @Test
    fun loadingLoopStopsWhenReducedOrWindowInactiveWhileKeepingLabel() = runDesktopComposeUiTest(1280, 900) {
        var nowMs = 0L
        val model = PreviewModel(PreviewConfig(systemDark = false, hostActive = true, motion = MotionPreference.System))
        setContent {
            PreviewApp(
                model = model,
                fonts = fonts,
                readerFixtures = fixtures,
                initialSurface = PreviewSurface.ProductReader,
                initialReaderScenario = ReaderPreviewScenario.RetryRecovery,
                initialHoldMode = true,
                clockMillis = { nowMs },
                loadingPolicy = LoadingPolicy(delay = 0L, minVisible = 0L, slow = 8_000L),
            )
        }
        waitUntil(timeoutMillis = 5_000) {
            onAllNodes(hasText("reads: 1", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
        nowMs = 100L
        waitForIdle()
        onNodeWithContentDescription("Đang mở tác phẩm… tác phẩm").assertExists()
        assertTrue(
            onAllNodes(SemanticsMatcher.expectValue(LoopRunning, true), useUnmergedTree = true)
                .fetchSemanticsNodes().isNotEmpty(),
            "expected active loading loop before minimizing window",
        )

        // Pause animations by simulating a minimized window.
        model.update("thu nhỏ") { it.copy(hostActive = false) }
        waitForIdle()
        onNodeWithContentDescription("Đang mở tác phẩm… tác phẩm").assertExists()
        onAllNodes(SemanticsMatcher.expectValue(LoopRunning, true), useUnmergedTree = true).assertCountEquals(0)
        assertTrue(
            onAllNodes(SemanticsMatcher.expectValue(LoopRunning, false), useUnmergedTree = true)
                .fetchSemanticsNodes().isNotEmpty(),
            "expected stopped loading loop while minimized",
        )
        onNode(hasText("hostActive: false", substring = true))
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "dừng"))

        // Restore window and enable reduced motion: loops stay stopped and label stays visible.
        model.update("giảm chuyển động") { it.copy(hostActive = true, motion = MotionPreference.Reduce) }
        waitForIdle()
        onNodeWithContentDescription("Đang mở tác phẩm… tác phẩm").assertExists()
        onAllNodes(SemanticsMatcher.expectValue(LoopRunning, true), useUnmergedTree = true).assertCountEquals(0)
        assertTrue(
            onAllNodes(SemanticsMatcher.expectValue(LoopRunning, false), useUnmergedTree = true)
                .fetchSemanticsNodes().isNotEmpty(),
            "expected stopped loading loop under reduced motion",
        )
        onNode(hasText("loopsRun: false", substring = true))
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "dừng"))
    }

    @Test
    fun narrowExpandedControlsWithHeldReadShowsSingleReleaseButton() = runDesktopComposeUiTest(360, 800) {
        val model = PreviewModel(PreviewConfig(systemDark = false, motion = MotionPreference.Reduce))
        setContent {
            PreviewApp(
                model = model,
                fonts = fonts,
                readerFixtures = fixtures,
                initialSurface = PreviewSurface.ProductReader,
                initialReaderScenario = ReaderPreviewScenario.RetryRecovery,
                initialHoldMode = true,
            )
        }
        waitUntil(timeoutMillis = 5_000) {
            onAllNodes(hasTestTag("reader-preview-release"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
        onAllNodes(hasTestTag("reader-preview-release"), useUnmergedTree = true).assertCountEquals(1)

        onNodeWithTag("reader-preview-release").assertIsDisplayed().assertIsEnabled()
        // Expanding the narrow drawer while a read is held must not render a duplicate release button.
        onNodeWithTag("reader-preview-controls-toggle").performClick()
        waitForIdle()
        onAllNodes(hasTestTag("reader-preview-release"), useUnmergedTree = true).assertCountEquals(1)
        model.update("chữ lớn") { it.copy(textScale = 2f) }
        waitForIdle()
        onAllNodes(hasTestTag("reader-preview-release"), useUnmergedTree = true).assertCountEquals(1)
        // The tagged group includes help text. Target the checkbox itself at large font scales.
        val hold = onNode(hasText("Giữ phản hồi đang tải") and hasClickAction())
        hold.performScrollTo().assertIsDisplayed().assertIsOn().performClick()
        hold.assertIsOff()
        onNodeWithTag("reader-preview-controls-toggle").performClick()
        onNodeWithTag("reader-preview-release").assertIsDisplayed().assertIsEnabled()
        onNodeWithTag("reader-preview-controls-toggle").performClick()
        onAllNodes(hasTestTag("reader-preview-release"), useUnmergedTree = true).assertCountEquals(1)
        onNodeWithTag("reader-preview-release").performScrollTo().assertIsDisplayed().performClick()
        waitUntil(timeoutMillis = 5_000) {
            onAllNodesWithText("Tạm thời chưa đọc được nội dung.").fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("reader-preview-release").assertIsNotEnabled()
        onNodeWithTag("reader-preview-controls-toggle").performClick()
        waitForIdle()
        onNodeWithTag("reader-preview-release").assertDoesNotExist()
        val retry = onNode(hasText("Thử lại") and hasClickAction())
        retry.performScrollTo().assertIsDisplayed().assertIsEnabled()
        onNodeWithContentDescription("Quay lại").assertIsDisplayed()
        saveCapture("product-reader--retry--narrow360--text200")
        retry.performClick()
        waitUntil(timeoutMillis = 5_000) { onAllNodesWithText("Mưa trên phố cũ").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithTag("reader-preview-release").assertDoesNotExist()
    }
}
