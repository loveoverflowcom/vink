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
    fun bothQuotesFollowTheThemeOnATransparentMark() = runComposeUiTest {
        val dark = mutableStateOf(false)
        setContent {
            VinkTheme(VinkPreferences(), systemDark = dark.value) {
                VinkBrandMark(Modifier.size(96.dp))
            }
        }
        for (theme in listOf(false, true)) {
            runOnIdle { dark.value = theme }
            val pixels = onNodeWithContentDescription("Vink").captureToImage().toPixelMap()
            val first = if (theme) Color(0xFFE3D2FF) else Color(0xFF4F2C93)
            val second = if (theme) Color(0xFFFF6FAE) else Color(0xFFC4166A)
            val row = pixels.height * 66 / 100
            assertEquals(first, pixels[pixels.width * 26 / 100, row])
            assertEquals(second, pixels[pixels.width * 73 / 100, row])
            // The gap keeps the two quotes apart on the same background as the corner.
            assertEquals(pixels[0, 0], pixels[pixels.width / 2, row])
            assertNotEquals(first, pixels[0, 0])
        }
    }
}
