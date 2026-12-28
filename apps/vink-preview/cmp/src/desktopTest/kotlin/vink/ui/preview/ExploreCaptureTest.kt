package vink.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.Test
import vink.ui.*

/**
 * Khám phá after its steps: search with an empty field, with results and the filtered list. A
 * 900dp viewport, density 1, 16dp padding and no OS insets or keyboard. Not a visual baseline.
 */
@OptIn(ExperimentalTestApi::class)
class ExploreCaptureTest {
    @Test
    fun capturesSearchAndTheFilteredList() {
        val fonts = PreviewFonts.load().fonts
        val out = File(System.getProperty("vink.captures") ?: "build/captures").apply { mkdirs() }
        val contexts = mutableListOf<String>()
        for (width in listOf(320, 390, 834)) runDesktopComposeUiTest(width, 900) {
            var theme by mutableStateOf(ThemePreference.Light)
            var scale by mutableStateOf(1f)
            var mount by mutableStateOf(0)
            setContent {
                CompositionLocalProvider(LocalDensity provides Density(1f, scale)) {
                    VinkTheme(VinkPreferences(theme = theme, motion = MotionPreference.Reduce), fonts = fonts) {
                        Box(Modifier.fillMaxSize().background(LocalVink.current.colors[ColorRole.BgPage]).padding(16.dp)) {
                            key(mount) { ScreenRecipe("screen.explore", "default") }
                        }
                    }
                }
            }
            for (t in listOf(ThemePreference.Light, ThemePreference.Dark)) for (s in listOf(1f, 2f)) {
                runOnIdle { theme = t; scale = s; mount++ }
                fun save(step: String) {
                    // Park the pointer: a hover state would tint whichever row is under the last press.
                    onRoot().performMouseInput { moveTo(Offset(1f, 899f)) }
                    waitForIdle()
                    val name = "screen.explore--driven-$step--${t.value}--$width--text${(s * 100).toInt()}"
                    ImageIO.write(onRoot().captureToImage().toAwtImage(), "png", File(out, "$name.png"))
                    contexts += """"$name":{"widthDp":$width,"heightDp":900,"density":1,"fontScale":$s,"theme":"${t.value}","paddingDp":16,"osInsetsDp":0}"""
                }
                onNodeWithText(VinkFixture.TITLE.removePrefix("[Mẫu] ")).performSemanticsAction(SemanticsActions.RequestFocus)
                save("focus")
                onNodeWithContentDescription("Tìm kiếm").performClick()
                save("browse")
                onNode(hasSetTextAction()).performTextInput("mai")
                onNode(hasSetTextAction()).performImeAction()
                save("results")
                onNodeWithContentDescription("Xóa chữ").performClick()
                onNodeWithText("Thơ").performScrollTo().performClick()
                save("filtered")
            }
        }
        File(out, "explore-contexts.json").writeText("{\"renderer\":\"CMP desktop test\",\"captures\":{${contexts.joinToString(",")}}}")
    }
}
