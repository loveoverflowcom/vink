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
    fun primaryFollowsThemeAndPenHoleStaysOpen() = runComposeUiTest {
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
            val ink = if (theme) Color(0xFFD4BBFF) else Color(0xFF6846A5)
            assertEquals(ink, pixels[center, center])
            assertNotEquals(ink, pixels[0, 0])
            assertEquals(pixels[0, 0], pixels[center, pixels.height * 64 / 100])
        }
    }
}
