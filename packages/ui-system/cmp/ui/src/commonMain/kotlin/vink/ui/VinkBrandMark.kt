package vink.ui

import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

private fun brandMark(first: Long, second: Long) =
    ImageVector.Builder("Vink", 36.dp, 36.dp, 512f, 512f)
        .addPath(addPathNodes(BRAND_FIRST_PATH), fill = SolidColor(Color(first)))
        .addPath(addPathNodes(BRAND_SECOND_PATH), fill = SolidColor(Color(second)))
        .build()

private val lightMark by lazy { brandMark(BRAND_FIRST_LIGHT, BRAND_SECOND_LIGHT) }
private val darkMark by lazy { brandMark(BRAND_FIRST_DARK, BRAND_SECOND_DARK) }

/** Transparent navigation mark. Pass null beside an accessible Vink label. */
@Composable
fun VinkBrandMark(modifier: Modifier = Modifier, label: String? = "Vink") {
    val dark = LocalVink.current.theme == ResolvedTheme.Dark
    Image(if (dark) darkMark else lightMark, contentDescription = label, modifier = modifier)
}
