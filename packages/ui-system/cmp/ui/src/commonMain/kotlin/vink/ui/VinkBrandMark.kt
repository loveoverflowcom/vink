package vink.ui

import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// Original path from style6-mark-mono.svg (apps/vink-web/assets/brand/provenance.json).
// Translate the SVG viewBox (-448 -448 896 896) into Compose's zero-based viewport.
private const val MARK_PATH = """M 0 -109
    C -45 -216 -169 -310 -310 -338
    C -319 -340 -327 -333 -327 -324
    V -273 Q -350 -277 -377 -279
    C -390 -280 -397 -267 -390 -256
    L -143 109
    C -72 -21 -96 -100 -210 -168
    C -66 -113 -42 -18 -123 136
    C -87 189 -40 256 -20 331
    Q -18 338 -9.5 338
    V 158.5
    A 31 31 0 1 1 9.5 158.5
    V 338 Q 18 338 20 331
    C 40 256 87 189 123 136
    C 42 -18 66 -113 210 -168
    C 96 -100 72 -21 143 109
    L 390 -256
    C 397 -267 390 -280 377 -279
    Q 350 -277 327 -273
    V -324
    C 327 -333 319 -340 310 -338
    C 169 -310 45 -216 0 -109 Z
    M -300 -309 V -268
    C -186 -247 -93 -196 -37 -125
    C -89 -218 -191 -284 -300 -309 Z
    M 300 -309 V -268
    C 186 -247 93 -196 37 -125
    C 89 -218 191 -284 300 -309 Z"""

private val brandMark by lazy {
    ImageVector.Builder("Vink", 36.dp, 36.dp, 896f, 896f)
        .addGroup(translationX = 448f, translationY = 448f)
        .addPath(addPathNodes(MARK_PATH), pathFillType = PathFillType.EvenOdd, fill = SolidColor(Color.Black))
        .clearGroup()
        .build()
}

/** Style 6, for the navigation brand slot. Pass null beside an accessible Vink label. */
@Composable
fun VinkBrandMark(modifier: Modifier = Modifier, label: String? = "Vink") {
    Icon(brandMark, contentDescription = label, modifier = modifier, tint = MaterialTheme.colorScheme.primary)
}
