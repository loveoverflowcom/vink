package vink.ui.preview

import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.test.*
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertTrue
import vink.ui.MotionPreference
import vink.ui.ThemePreference

/** Actual diagnostic host with the account tab, including the space left above its bottom bar. */
@OptIn(ExperimentalTestApi::class)
class LegalCaptureTest {
    @Test fun accountEntryPoints() {
        val out = File(System.getProperty("vink.captures") ?: "build/captures", "legal").apply { mkdirs() }
        val contexts = mutableListOf<String>()
        for (width in listOf(320, 390)) for (scale in listOf(1f, 2f)) {
            for (theme in listOf(ThemePreference.Light, ThemePreference.Dark)) {
                runDesktopComposeUiTest(width, 844) {
                    val model = PreviewModel(PreviewConfig(entry = "screen.me", scenario = "default",
                        theme = theme, textScale = scale, motion = MotionPreference.Reduce))
                    setContent { DiagnosticHost(model) }
                    fun capture(page: String) {
                        waitForIdle()
                        val name = "$page--${theme.value}--$width--text${(scale * 100).toInt()}"
                        ImageIO.write(onRoot().captureToImage().toAwtImage(), "png", File(out, "$name.png"))
                        contexts += """"$name":{"widthDp":$width,"heightDp":844,"density":1,"fontScale":$scale,"theme":"${theme.value}","osInsetsDp":0}"""
                    }
                    fun checkFooter() {
                        onNodeWithText("Quyền riêng tư").performScrollTo().assertIsDisplayed()
                        val terms = onNodeWithText("Điều khoản").getUnclippedBoundsInRoot()
                        val privacy = onNodeWithText("Quyền riêng tư").getUnclippedBoundsInRoot()
                        val register = onNodeWithText("Tạo tài khoản").getUnclippedBoundsInRoot()
                        val tab = onNodeWithText("Tài khoản").getUnclippedBoundsInRoot()
                        assertTrue(register.bottom <= terms.top && privacy.bottom <= tab.top)
                        if (terms.top == privacy.top) {
                            assertTrue(terms.right <= privacy.left)
                        } else {
                            assertTrue(terms.bottom <= privacy.top)
                            onNodeWithText(" · ", useUnmergedTree = true).assertDoesNotExist()
                        }
                    }
                    onNodeWithText("Cài đặt").performScrollTo().performClick()
                    onNodeWithText("Đăng xuất").performScrollTo()
                    capture("settings")
                    onNodeWithText("Đăng xuất").performClick()
                    checkFooter()
                    capture("login")
                    onNodeWithText("Đăng nhập").performScrollTo().performClick()
                    checkFooter()
                    capture("login-error")
                }
            }
        }
        File(out, "contexts.json").writeText("{\"renderer\":\"CMP JVM DiagnosticHost\",\"entry\":\"screen.me/default\",\"captures\":{${contexts.joinToString(",")}}}")
    }
}
