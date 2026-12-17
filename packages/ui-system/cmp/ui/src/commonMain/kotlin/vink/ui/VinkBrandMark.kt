package vink.ui

import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

private val brandMark by lazy {
    ImageVector.Builder("Vink", 36.dp, 36.dp, 512f, 512f)
        .addPath(addPathNodes(BRAND_MARK_PATH), pathFillType = PathFillType.EvenOdd, fill = SolidColor(Color.Black))
        .build()
}

/** Transparent navigation mark. Pass null beside an accessible Vink label. */
@Composable
fun VinkBrandMark(modifier: Modifier = Modifier, label: String? = "Vink") {
    val dark = LocalVink.current.theme == ResolvedTheme.Dark
    val ink = Color(if (dark) BRAND_MARK_DARK else BRAND_MARK_LIGHT)
    Icon(brandMark, contentDescription = label, modifier = modifier, tint = ink)
}
