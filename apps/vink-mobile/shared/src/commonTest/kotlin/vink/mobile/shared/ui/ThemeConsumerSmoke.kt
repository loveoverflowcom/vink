package vink.mobile.shared.ui

import androidx.compose.runtime.Composable
import vink.ui.LocalVink
import vink.ui.ThemePreference
import vink.ui.VinkPreferences
import vink.ui.VinkScopeState
import vink.ui.VinkTheme

/**
 * The consumer path `:shared` → `:ui`: product UI themes itself with the real [VinkTheme] and
 * reads [LocalVink]. Lives in commonTest so every enabled target's test compilation (desktop,
 * Android unit, iOS) compiles it; the desktop test also runs it.
 */
@Composable
internal fun ThemeConsumerSmoke(systemDark: Boolean, onScope: (VinkScopeState) -> Unit) {
    VinkTheme(VinkPreferences(theme = ThemePreference.System), systemDark = systemDark) {
        onScope(LocalVink.current)
    }
}
