package vink.mobile.shared.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.v2.runComposeUiTest
import vink.ui.ColorRole
import vink.ui.ResolvedTheme
import vink.ui.VinkScopeState
import kotlin.test.Test
import kotlin.test.assertEquals

@OptIn(ExperimentalTestApi::class)
class ThemeConsumerTest {
    private fun scope(systemDark: Boolean): VinkScopeState {
        var seen: VinkScopeState? = null
        runComposeUiTest {
            setContent { ThemeConsumerSmoke(systemDark) { seen = it } }
            waitForIdle()
        }
        return checkNotNull(seen) { "VinkTheme did not compose its content" }
    }

    @Test
    fun productUiResolvesTheRealVinkTheme() {
        val dark = scope(systemDark = true)
        assertEquals(ResolvedTheme.Dark, dark.theme)
        assertEquals(ColorRole.Surface.dark, dark.colors.argb(ColorRole.Surface))
        val light = scope(systemDark = false)
        assertEquals(ResolvedTheme.Light, light.theme)
        assertEquals(ColorRole.Surface.light, light.colors.argb(ColorRole.Surface))
    }
}
