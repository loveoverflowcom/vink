package vink.ui.diagnostic

import android.os.Build
import android.os.Debug
import android.os.SystemClock
import android.util.Log
import android.view.ViewGroup
import androidx.compose.ui.graphics.ImageBitmapConfig
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.IntSize
import androidx.lifecycle.Lifecycle
import java.io.File
import kotlinx.coroutines.runBlocking
import vink.ui.VinkIdentityVectors
import vink.ui.preview.DETAIL_WEBP_BASE64
import vink.ui.preview.decodeContentImage
import androidx.core.view.WindowCompat
import org.junit.Rule
import org.junit.Test
import org.junit.Assert.*

class DiagnosticTest {
    @get:Rule val ui = createAndroidComposeRule<DiagnosticActivity>()

    @Test fun controlledVietnameseTextSurvivesThemeAndRecreation() {
        val input = ui.onAllNodes(hasSetTextAction()).onFirst()
        input.assertIsNotFocused()
        ui.activityRule.scenario.recreate()
        input.assertIsNotFocused()
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            ui.runOnIdle { assertTrue(ui.activity.findViewById<ViewGroup>(android.R.id.content).isFocused) }
        }
        input.performClick().assertIsFocused().performTextReplacement("Đường về – một buổi chiều")
        // The device may start in either theme; the system bar icons have to follow the switch.
        fun lightBars() = ui.runOnIdle { WindowCompat.getInsetsController(ui.activity.window, ui.activity.window.decorView).isAppearanceLightStatusBars }
        val before = lightBars()
        ui.onNodeWithText("Đổi sáng/tối").performClick()
        input.assertTextContains("Đường về – một buổi chiều", substring = true)
        assertNotEquals(before, lightBars())
        ui.activityRule.scenario.recreate()
        input.assertTextContains("Đường về – một buổi chiều", substring = true)
    }

    @Test fun unsavedEditorSurvivesBackRecreationAndLargeText() {
        ui.runOnIdle { ui.activity.model.update("editor") { it.copy(entry = "screen.editor", scenario = "default") } }
        val text = "Đường về O\u0302\u0303\n\n  Còn nguyên khổ thơ"
        val editor = ui.onNode(hasSetTextAction())
        editor.performTextReplacement(text)
        ui.runOnIdle { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.onNodeWithText("Ở lại viết").performClick()
        editor.assertTextContains(text)
        ui.runOnIdle { ui.activity.model.update("scale") { it.copy(textScale = 2f) } }
        ui.activityRule.scenario.recreate()
        editor.assertTextContains(text)
        // A phone at 200% text shows the icon alone, a tablet the label.
        ui.onNode(hasContentDescription("Lưu") or (hasText("Lưu") and hasClickAction())).assertIsEnabled()
    }

    @Test fun hostStopsActivityInBackgroundAndResumes() {
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertFalse(ui.activity.model.config.hostActive)
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        ui.runOnIdle { assertTrue(ui.activity.model.config.hostActive) }
    }

    @Test fun pendingAndDisabledDoNotDispatchAgain() {
        ui.runOnIdle {
            ui.activity.model.update("test") { it.copy(entry = "action.button", scenario = "pending") }
        }
        ui.onNodeWithTag("pending-save").performClick()
        ui.onNodeWithTag("pending-save").performClick()
        ui.onNodeWithText("Đã nhận 1 lần kích hoạt").assertExists()
    }

    @Test fun interactionImeClearAndSheetKeepControlledText() {
        ui.runOnIdle { ui.activity.model.update("interaction") { it.copy(entry = "composition.interaction", scenario = "sheet") } }
        ui.onNodeWithTag("interaction-title").performImeAction()
        ui.onNodeWithTag("interaction-search").assertIsFocused().performTextReplacement("Tiếng Việt")
        ui.onNodeWithContentDescription("Xóa chữ tìm").performClick()
        ui.onNodeWithTag("interaction-search").assertIsFocused().assert(
            SemanticsMatcher.expectValue(androidx.compose.ui.semantics.SemanticsProperties.EditableText, androidx.compose.ui.text.AnnotatedString("")),
        )
        ui.onNodeWithTag("interaction-search").performTextReplacement("Thơ")
        ui.onNodeWithTag("interaction-search").performImeAction()
        ui.onNodeWithTag("interaction-count").assertTextContains("Đã tìm 1 lần")
        androidx.test.espresso.Espresso.closeSoftKeyboard()
        ui.onNodeWithTag("interaction-trigger").performScrollTo().performClick()
        ui.onNodeWithTag("interaction-close").performScrollTo().performClick()
        ui.onNodeWithTag("interaction-title").assertTextContains("Tiếng Việt [Mẫu]")
    }

    @Test fun dialogWindowBackDismissesOnceAndExplicitPolicyRefuses() {
        ui.runOnIdle { ui.activity.model.update("interaction") { it.copy(entry = "composition.interaction", scenario = "default") } }
        // Test keyboard focus in keyboard input mode; touch mode does not make buttons focusable.
        androidx.test.platform.app.InstrumentationRegistry.getInstrumentation()
            .sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_TAB)
        androidx.test.espresso.Espresso.closeSoftKeyboard()
        ui.onNodeWithTag("interaction-trigger").performScrollTo().performSemanticsAction(
            androidx.compose.ui.semantics.SemanticsActions.OnClick,
        ) { it() }
        // Opening the dialog can show the IME again before focus reaches the close button.
        // Back must reach the dialog window for both dismissal policies.
        ui.onNodeWithTag("interaction-close").assertExists().assertIsFocused()
        androidx.test.espresso.Espresso.closeSoftKeyboard()
        androidx.test.espresso.Espresso.pressBack()
        ui.onNodeWithTag("interaction-close").assertDoesNotExist()
        ui.onNodeWithTag("interaction-trigger").assertIsFocused()
        ui.runOnIdle { ui.activity.model.update("explicit") { it.copy(scenario = "explicit") } }
        ui.onNodeWithTag("interaction-trigger").performScrollTo().performClick()
        ui.onNodeWithTag("interaction-close").assertExists()
        androidx.test.espresso.Espresso.closeSoftKeyboard()
        androidx.test.espresso.Espresso.pressBack()
        ui.onNodeWithTag("interaction-close").assertExists().performScrollTo().performClick()
        ui.onNodeWithTag("interaction-close").assertDoesNotExist()
    }

    @Test fun webpSpecimenRendersPixelsAndReplacesThemWithFallback() {
        val alt = "[Mẫu] Ảnh nền lavender"
        val failed = "[Mẫu] Bìa tập thơ — Không tải được ảnh"
        ui.runOnIdle {
            ui.activity.model.update("test") { it.copy(entry = "identity.image-frame", scenario = "default") }
        }
        ui.waitUntil(10_000) { ui.onAllNodesWithContentDescription(alt).fetchSemanticsNodes().isNotEmpty() }
        val ready = ui.onNodeWithTag("frame:ready").assertExists()
        if (Build.VERSION.SDK_INT >= 26) {
            val frame = ready.captureToImage()
            val sky = frame.toPixelMap(frame.width / 4, frame.height / 5, 1, 1)[0, 0]
            assertTrue("expected lavender pixels, got $sky", sky.blue > sky.red && sky.red > sky.green)
        }
        ui.onNodeWithText("Đổi sáng/tối").performClick()
        ui.onNodeWithContentDescription(alt).assertExists()

        ui.runOnIdle { ui.activity.model.update("test") { it.copy(scenario = "image-error") } }
        ui.waitUntil(10_000) { ui.onAllNodesWithContentDescription(failed).fetchSemanticsNodes().size == 2 }
        ui.onNodeWithContentDescription(alt).assertDoesNotExist()
    }

    @Test fun webpAdapterRejectsInvalidBytesAndReportsBoundedOutput() = runBlocking<Unit> {
        val viewport = IntSize(192, 108)
        val sample = android.util.Base64.decode(VinkIdentityVectors.SAMPLE_WEBP_BASE64, android.util.Base64.DEFAULT)
        val damaged = sample.copyOf(348).apply {
            // Keep the VP8 keyframe header and first partition, but truncate the pixel partition.
            this[4] = 0x54 // RIFF size = 340 (0x154)
            this[5] = 0x01
            this[16] = 0x48 // VP8 chunk size = 328 (0x148)
            this[17] = 0x01
        }
        val wrongCodec = sample.copyOf().apply { this[15] = 'L'.code.toByte() }
        val oversize = sample.copyOf().apply { this[27] = 9 }
        for (bytes in listOf(damaged, wrongCodec, oversize, sample.copyOf(sample.size - 1))) {
            val base64 = android.util.Base64.encodeToString(bytes, android.util.Base64.NO_WRAP)
            assertNull(decodeContentImage(base64, viewport))
        }
        assertNull(decodeContentImage(VinkIdentityVectors.BROKEN_WEBP_BASE64, viewport))
        val pssBefore = Debug.getPss()
        val peakBefore = processPeakRssKiB()
        val times = List(7) {
            val start = SystemClock.elapsedRealtimeNanos()
            val result = checkNotNull(decodeContentImage(DETAIL_WEBP_BASE64, viewport))
            val elapsedMicros = (SystemClock.elapsedRealtimeNanos() - start) / 1_000
            assertEquals(192, result.width)
            assertEquals(128, result.height)
            assertEquals(ImageBitmapConfig.Argb8888, result.config)
            assertEquals(98_304, result.asAndroidBitmap().allocationByteCount)
            elapsedMicros
        }
        val pssAfter = Debug.getPss()
        Log.i("VinkWebP", "count=${times.size} elapsed_us=$times output=192x128 ARGB8888 allocation=98304 " +
            "process_pss_kib_before=$pssBefore process_pss_kib_after=$pssAfter " +
            "process_peak_rss_kib_before=$peakBefore process_peak_rss_kib_after=${processPeakRssKiB()}")
    }

    @Test fun exactDecorativeAlphaWebpDecodesAndKeepsRecovery() = runBlocking<Unit> {
        for (artwork in vink.ui.preview.EmptyArtwork.entries) {
            val image = checkNotNull(vink.ui.preview.decodeEmptyArtwork(artwork, IntSize(192, 161)))
            assertEquals(192, image.width)
            assertEquals(160, image.height)
            val pixels = image.toPixelMap()
            var transparent = 0
            var translucent = 0
            var opaque = 0
            var maxAlpha = 0f
            for (y in 0 until image.height) for (x in 0 until image.width) {
                val alpha = pixels[x, y].alpha
                maxAlpha = maxOf(maxAlpha, alpha)
                when {
                    alpha == 0f -> transparent++
                    alpha == 1f -> opaque++
                    else -> translucent++
                }
            }
            assertTrue("${artwork.id} alpha: $transparent/$translucent/$opaque", transparent > 0 && translucent > 0 && maxAlpha > 0.8f)
            Log.i("VinkEmptyWebP", "api=${Build.VERSION.SDK_INT} artwork=${artwork.id} output=192x160 transparent=$transparent translucent=$translucent opaque=$opaque max_alpha=$maxAlpha allocation=${image.asAndroidBitmap().allocationByteCount}")
        }
        ui.runOnIdle { ui.activity.model.update("empty artwork") { it.copy(entry = "screen.desk", scenario = "empty", textScale = 2f) } }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("empty-artwork-ready").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("Viết").performScrollTo().performClick()
        ui.onNodeWithTag("sample-result").assertTextEquals("Mẫu · Đích #screen.editor/default")
        ui.onNodeWithText("Đổi sáng/tối").performScrollTo().performClick()
        ui.onNodeWithTag("empty-artwork-ready").assertExists()
        ui.runOnIdle { ui.activity.model.update("search miss") { it.copy(scenario = "no-results") } }
        ui.onNodeWithText("Xóa tìm kiếm").performScrollTo().performClick()
        ui.onNodeWithTag("sample-result").assertTextEquals("Mẫu · Đã xóa tìm kiếm; không gọi dịch vụ.")
    }

    @Test fun artworkSearchKeepsQueryAndSelectionThroughThemeAndRecreation() {
        ui.runOnIdle {
            ui.activity.model.update("search miss") { it.copy(entry = "screen.explore", scenario = "no-results") }
        }
        val input = ui.onNode(hasSetTextAction())
        val query = "Đường về O\u0302\u0303"
        val selection = TextRange(2, 5)
        val selectedRange = SemanticsMatcher.expectValue(SemanticsProperties.TextSelectionRange, selection)
        input.performScrollTo().assertIsNotFocused().performClick()
        input.performTextReplacement(query)
        input.performTextInputSelection(selection)
        input.assertTextContains(query).assert(selectedRange)

        ui.onNodeWithText("Đổi sáng/tối").performScrollTo().performClick()
        input.assertIsFocused().assertTextContains(query).assert(selectedRange)
        ui.activityRule.scenario.recreate()
        input.assertTextContains(query).assert(selectedRange)

        ui.onNodeWithText("Xóa tìm kiếm").performScrollTo().performClick()
        input.assert(SemanticsMatcher.expectValue(SemanticsProperties.EditableText, AnnotatedString("")))
        ui.onNodeWithTag("sample-result").assertTextEquals("Mẫu · Đã xóa tìm kiếm; không gọi dịch vụ.")
    }

    @Test fun artworkRecoveryStaysAvailableWhileImageIsUnavailable() {
        ui.runOnIdle {
            ui.activity.model.update("artwork unavailable") {
                it.copy(entry = "screen.desk", scenario = "empty", textScale = 2f, hostActive = false)
            }
        }
        val status = ui.onNodeWithTag("empty-artwork-text")
        val action = ui.onNodeWithText("Viết")
        status.performScrollTo().assertIsDisplayed()
            .assertTextEquals("Chưa có tác phẩm nào")
        ui.onNodeWithTag("empty-artwork-ready").assertDoesNotExist()
        action.performScrollTo().assertIsDisplayed().performClick()
        ui.onNodeWithTag("sample-result").assertTextEquals("Mẫu · Đích #screen.editor/default")

        ui.runOnIdle { ui.activity.model.update("artwork available") { it.copy(hostActive = true) } }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("empty-artwork-ready").fetchSemanticsNodes().isNotEmpty() }
        status.assertTextEquals("Chưa có tác phẩm nào")
        action.assertExists()
    }

    private fun processPeakRssKiB(): Int? = File("/proc/self/status").useLines { lines ->
        lines.firstOrNull { it.startsWith("VmHWM:") }
            ?.removePrefix("VmHWM:")?.trimStart()?.substringBefore(' ')?.toIntOrNull()
    }
}
