package vink.ui

import androidx.compose.foundation.layout.size
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.runComposeUiTest
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals

@OptIn(ExperimentalTestApi::class)
class VinkBrandMarkTest {
    @Test
    fun inkRingFollowsThemeAndKeepsAnOpenCenter() = runComposeUiTest {
        val dark = mutableStateOf(false)
        setContent {
            VinkTheme(VinkPreferences(), systemDark = dark.value) {
                VinkBrandMark(Modifier.size(96.dp))
            }
        }
        for (theme in listOf(false, true)) {
            runOnIdle { dark.value = theme }
            val pixels = onNodeWithContentDescription("Vink").captureToImage().toPixelMap()
            val center = pixels.width / 2
            val ink = if (theme) Color(0xFFF1EFFD) else Color(0xFF715D9D)
            // A transparent center, a solid right-hand stroke and the nib on the left.
            assertEquals(pixels[0, 0], pixels[center, center])
            assertEquals(ink, pixels[pixels.width * 88 / 100, center])
            assertEquals(ink, pixels[pixels.width * 10 / 100, pixels.height * 66 / 100])
            assertNotEquals(ink, pixels[0, 0])
        }
    }
}
