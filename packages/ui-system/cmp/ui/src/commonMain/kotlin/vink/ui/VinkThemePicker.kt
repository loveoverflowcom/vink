package vink.ui

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp

/** One selection, controlled by the host. Keep connected edges and a readable label at large type. */
@Composable
fun VinkThemePicker(value: ThemePreference, onChange: (ThemePreference) -> Unit, modifier: Modifier = Modifier) {
    BoxWithConstraints(modifier.fillMaxWidth().selectableGroup()) {
        val vertical = maxWidth < 312.dp * LocalDensity.current.fontScale
        val gap = Arrangement.spacedBy(2.dp)
        if (vertical) {
            Column(verticalArrangement = gap) {
                ThemePreference.entries.forEach {
                    ThemeOption(it, value == it, { onChange(it) }, vertical, Modifier.fillMaxWidth())
                }
            }
        } else {
            Row(horizontalArrangement = gap) {
                ThemePreference.entries.forEach {
                    ThemeOption(it, value == it, { onChange(it) }, vertical, Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun ThemeOption(option: ThemePreference, selected: Boolean, choose: () -> Unit, vertical: Boolean, modifier: Modifier) {
    val scope = LocalVink.current
    val colors = scope.colors
    val fill by rememberEffectColor(colors[if (selected) ColorRole.Primary else ColorRole.SurfaceContainerHigh])
    val ink by rememberEffectColor(colors[if (selected) ColorRole.OnPrimary else ColorRole.OnSurface])
    val inside by animateDpAsState(
        if (selected) VinkDimens.RadiusXl else VinkDimens.RadiusSm,
        animationSpec = scope.motion.spatial(),
    )
    val start = if (option == ThemePreference.entries.first()) VinkDimens.RadiusXl else inside
    val end = if (option == ThemePreference.entries.last()) VinkDimens.RadiusXl else inside
    val shape = if (vertical) RoundedCornerShape(start, start, end, end) else RoundedCornerShape(start, end, end, start)
    var focused by remember { mutableStateOf(false) }
    Row(
        modifier.heightIn(min = 56.dp).clip(shape).background(fill)
            .onFocusChanged { focused = it.isFocused }
            .selectable(selected, role = Role.RadioButton, onClick = choose)
            .then(if (focused) Modifier.border(VinkDimens.SizeFocusRing, ink, shape) else Modifier)
            .padding(horizontal = VinkDimens.Space1, vertical = VinkDimens.Space2),
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space1, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        when {
            selected -> VinkIcon(IconName.Check, size = IconSize.Small, tint = ink)
            option == ThemePreference.System -> VinkIcon(IconName.Devices, size = IconSize.Small, tint = ink)
            else -> Box(Modifier.size(VinkDimens.SizeIconSm).background(VinkColors(option.resolve(false))[ColorRole.Surface], CircleShape))
        }
        val label = when (option) {
            ThemePreference.Light -> "Sáng"
            ThemePreference.Dark -> "Tối"
            ThemePreference.System -> "Hệ thống"
        }
        Text(label, style = scope.text(VinkTextRoles.Label), color = ink)
    }
}
