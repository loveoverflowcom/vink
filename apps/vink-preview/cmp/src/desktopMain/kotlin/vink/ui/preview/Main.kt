package vink.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.toPainter
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import vink.ui.ColorRole
import vink.ui.LoadingPolicy
import vink.ui.LocalMotionActive
import vink.ui.LocalVink
import vink.ui.TypeRole
import vink.ui.VinkDimens
import vink.ui.VinkPreferences
import vink.ui.VinkText
import vink.ui.VinkTheme

enum class PreviewSurface {
    Workbench,
    ProductReader,
}

/**
 * `cargo xtask ui-preview cmp run`: the desktop window. In-memory state; no service is called.
 * Lifecycle adapter: a minimized window is inactive, so no loading loop runs while it is hidden.
 */
fun main(args: Array<String>) = application {
    val fonts = remember { PreviewFonts.load() }
    val readerFixtures = remember { ReaderPreviewFixtures.load() }
    val model = remember { PreviewModel(if (args.isEmpty()) PreviewConfig() else replay(args.toList())) }
    val windowState = rememberWindowState(width = 1280.dp, height = 900.dp)
    LaunchedEffect(windowState) {
        snapshotFlow { windowState.isMinimized }.collect { minimized ->
            if (model.config.hostActive == minimized) {
                model.update(if (minimized) "cửa sổ thu nhỏ → không hoạt động" else "cửa sổ hiện lại → hoạt động") { it.copy(hostActive = !minimized) }
            }
        }
    }
    val icon = remember { PreviewIcon.load().also(PreviewIcon::showInDock).toPainter() }
    Window(onCloseRequest = ::exitApplication, title = "Vink UI · preview CMP", state = windowState, icon = icon) {
        PreviewApp(model, fonts, readerFixtures)
    }
}

/**
 * Desktop Preview host keeping the existing [Workbench] recipes untouched while letting reviewers
 * switch into the real product `ReaderRoute` → `ReaderScreen` backed by original Protobuf fixtures.
 */
@Composable
fun PreviewApp(
    model: PreviewModel,
    fonts: LoadedFonts,
    readerFixtures: ReaderPreviewFixtures,
    initialSurface: PreviewSurface = PreviewSurface.Workbench,
    initialReaderScenario: ReaderPreviewScenario = ReaderPreviewScenario.Published,
    initialHoldMode: Boolean = false,
    clockMillis: (() -> Long)? = null,
    loadingPolicy: LoadingPolicy = LoadingPolicy(),
) {
    val config = model.config
    val baseDensity = LocalDensity.current
    val scaledDensity = Density(baseDensity.density, baseDensity.fontScale * config.textScale)
    val preferences = VinkPreferences(theme = config.theme, motion = config.motion)
    var surface by remember { mutableStateOf(initialSurface) }
    var returnFocusTick by remember { mutableIntStateOf(0) }
    val readerTabFocus = remember { FocusRequester() }

    LaunchedEffect(surface, returnFocusTick) {
        if (surface == PreviewSurface.Workbench && returnFocusTick > 0) {
            readerTabFocus.requestFocus()
        }
    }

    val returnToWorkbench: () -> Unit = {
        surface = PreviewSurface.Workbench
        returnFocusTick += 1
        model.record("preview-host → quay lại Workbench")
    }

    val themed: @Composable (@Composable () -> Unit) -> Unit = { body ->
        val systemDark = config.systemDark
        if (systemDark == null) {
            VinkTheme(preferences, systemReducedMotion = config.systemReducedMotion, fonts = fonts.fonts, content = body)
        } else {
            VinkTheme(
                preferences,
                systemDark = systemDark,
                systemReducedMotion = config.systemReducedMotion,
                fonts = fonts.fonts,
                content = body,
            )
        }
    }

    Column(Modifier.fillMaxSize()) {
        themed {
            CompositionLocalProvider(
                LocalDensity provides scaledDensity,
                LocalPreviewLog provides model::record,
                LocalMotionActive provides config.hostActive,
            ) {
                PreviewHostBar(
                    surface = surface,
                    readerTabFocus = readerTabFocus,
                    onSelect = { next ->
                        if (next != surface) {
                            surface = next
                            model.record("preview-host → ${if (next == PreviewSurface.ProductReader) "Đọc công khai" else "Workbench"}")
                        }
                    },
                )
            }
        }
        when (surface) {
            // Workbench applies `config.textScale` itself, so it receives the unscaled base density.
            PreviewSurface.Workbench -> Box(Modifier.weight(1f).fillMaxWidth()) {
                Workbench(model, fonts)
            }
            PreviewSurface.ProductReader -> Box(Modifier.weight(1f).fillMaxWidth()) {
                themed {
                    CompositionLocalProvider(
                        LocalDensity provides scaledDensity,
                        LocalPreviewLog provides model::record,
                        LocalMotionActive provides config.hostActive,
                    ) {
                        ReaderPreviewScreen(
                            model = model,
                            fixtures = readerFixtures,
                            onBackToWorkbench = returnToWorkbench,
                            initialScenario = initialReaderScenario,
                            initialHoldMode = initialHoldMode,
                            clockMillis = clockMillis,
                            loadingPolicy = loadingPolicy,
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PreviewHostBar(
    surface: PreviewSurface,
    readerTabFocus: FocusRequester,
    onSelect: (PreviewSurface) -> Unit,
) {
    val vink = LocalVink.current
    FlowRow(
        modifier = Modifier
            .fillMaxWidth()
            .background(vink.colors[ColorRole.SurfaceContainer])
            .border(1.dp, vink.colors[ColorRole.OutlineVariant])
            .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space2)
            .selectableGroup()
            .testTag("preview-host-bar"),
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        VinkText("[Mẫu] Preview", role = TypeRole.Label)
        HostTab(
            label = "Workbench · Mẫu",
            selected = surface == PreviewSurface.Workbench,
            modifier = Modifier.testTag("host-tab:workbench"),
            onClick = { onSelect(PreviewSurface.Workbench) },
        )
        HostTab(
            label = "Đọc công khai",
            selected = surface == PreviewSurface.ProductReader,
            modifier = Modifier.focusRequester(readerTabFocus).testTag("host-tab:reader"),
            onClick = { onSelect(PreviewSurface.ProductReader) },
        )
    }
}

@Composable
private fun HostTab(
    label: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val vink = LocalVink.current
    Box(
        modifier = modifier
            .heightIn(min = VinkDimens.SizeHitTarget)
            .background(
                vink.colors[if (selected) ColorRole.PrimaryContainer else ColorRole.Surface],
                RoundedCornerShape(VinkDimens.RadiusFull),
            )
            .border(
                1.dp,
                vink.colors[if (selected) ColorRole.Primary else ColorRole.OutlineVariant],
                RoundedCornerShape(VinkDimens.RadiusFull),
            )
            .selectable(selected, role = Role.Tab, onClick = onClick)
            .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space2),
        contentAlignment = Alignment.Center,
    ) {
        VinkText(label, role = TypeRole.Label)
    }
}
