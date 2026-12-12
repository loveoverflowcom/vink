package vink.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.runDesktopComposeUiTest
import androidx.compose.ui.unit.Density
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertEquals
import org.jetbrains.skia.EncodedImageFormat
import vink.ui.ColorRole
import vink.ui.LocalVink
import vink.ui.MotionPreference
import vink.ui.ThemePreference
import vink.ui.VinkDimens
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

/**
 * The Reader specimen (#1055) inside the real VinkTheme with the host fonts: light/dark, 360dp narrow,
 * text 100%/200% and reduced motion. The same names before and after a theme change make the
 * comparison; `reader-contexts.json` records each context. Not a visual baseline.
 */
@OptIn(ExperimentalTestApi::class)
class ReaderCaptureTest {
    private val out = File(System.getProperty("vink.captures") ?: "build/captures", "reader")
    private val fonts = PreviewFonts.load()
    private val contexts = mutableListOf<String>()

    @Composable
    private fun Themed(theme: ThemePreference, scale: Float, motion: MotionPreference, scenario: String) {
        VinkTheme(VinkPreferences(theme = theme, motion = motion), systemDark = false, fonts = fonts.fonts) {
            CompositionLocalProvider(LocalDensity provides Density(1f, scale)) {
                Box(Modifier.fillMaxSize().background(LocalVink.current.colors[ColorRole.Surface]).padding(VinkDimens.Space4)) {
                    Specimen("screen.reader", scenario)
                }
            }
        }
    }

    private fun capture(scenario: String, theme: ThemePreference, scale: Float, motion: MotionPreference) {
        val width = 360
        val height = if (scale > 1f) 5200 else 2600
        val name = "screen.reader--$scenario--${theme.value}--narrow--text${(scale * 100).toInt()}" +
            if (motion == MotionPreference.Reduce) "--reduced" else ""
        val scene = ImageComposeScene(width, height, Density(1f, 1f)) { Themed(theme, scale, motion, scenario) }
        try {
            val png = scene.render().encodeToData(EncodedImageFormat.PNG) ?: error("no PNG for $name")
            out.mkdirs()
            File(out, "$name.png").writeBytes(png.bytes)
            contexts += """"$name": {"widthDp": $width, "heightDp": $height, "density": 1.0, "fontScale": $scale, "theme": "${theme.value}", "motion": "${motion.name}", "systemDark": false, "fonts": "${fonts.status}"}"""
        } finally {
            scene.close()
        }
    }

    @Test
    fun capturesReaderStatesInBothThemesAtNarrowWidthAndLargeText() {
        val scenarios = listOf("default", "loading", "error", "long")
        for (scenario in scenarios) {
            for (theme in listOf(ThemePreference.Light, ThemePreference.Dark)) {
                for (scale in listOf(1f, 2f)) capture(scenario, theme, scale, MotionPreference.System)
            }
        }
        for (scenario in listOf("loading", "error")) capture(scenario, ThemePreference.Dark, 1f, MotionPreference.Reduce)
        File(out, "reader-contexts.json").writeText(
            "{\n  \"renderer\": \"Compose Multiplatform desktop (Skia, offscreen ImageComposeScene)\",\n" +
                "  \"captures\": {\n    ${contexts.joinToString(",\n    ")}\n  }\n}\n",
        )
        assertEquals(scenarios.size * 4 + 2, contexts.size)
    }

    /**
     * The error specimen driven through its retry: keyboard focus on "Thử lại", activation, the
     * same button Pending with its status (captured), then the sample response hands focus to
     * the title. Light and dark-reduced at 360dp.
     */
    @Test
    fun retryStaysInPlaceThenHandsFocusToTheTitle() {
        for ((theme, motion) in listOf(ThemePreference.Light to MotionPreference.System, ThemePreference.Dark to MotionPreference.Reduce)) {
            runDesktopComposeUiTest(360, 1200) {
                setContent { Themed(theme, 1f, motion, "error") }
                val retry = onNode(hasText("Thử lại") and hasClickAction())
                retry.performSemanticsAction(SemanticsActions.RequestFocus)
                retry.performClick()
                waitForIdle()
                retry.assertIsFocused()
                onNodeWithText("Mẫu · Đang thử lại…").assertExists()
                val name = "screen.reader--error-pending--${theme.value}--narrow--text100" + if (motion == MotionPreference.Reduce) "--reduced" else ""
                out.mkdirs()
                ImageIO.write(onAllNodes(isRoot())[0].captureToImage().toAwtImage(), "png", File(out, "$name.png"))
                onNodeWithTag("reader-sample-response").performSemanticsAction(SemanticsActions.OnClick)
                waitForIdle()
                onNodeWithTag("reader-heading").assertIsFocused()
            }
        }
    }
}
