package vink.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.jetbrains.compose.resources.Font
import vink.ui.*
import vink.ui.preview.resources.*

/** Bounded launch recipe. Unknown IDs/options fail visibly; no arbitrary screen schema or I/O. */
fun replay(args: List<String>): PreviewConfig {
    val options = args.filter { it.startsWith("--") }.associate {
        val pair = it.removePrefix("--").split('=', limit = 2)
        require(pair.size == 2) { "Expected --key=value" }
        pair[0] to pair[1]
    }
    require(options.keys.all { it in setOf("entry", "scenario", "theme", "motion", "scale") }) { "Unknown replay option" }
    val entry = options["entry"] ?: "field.text-field"
    val scenario = options["scenario"] ?: "default"
    require(VinkCatalog.entries.any { it.id == entry && it.scenarios.any { s -> s.id == scenario } }) { "Unknown catalog scenario" }
    val theme = when (options["theme"] ?: "system") {
        "light" -> ThemePreference.Light
        "dark" -> ThemePreference.Dark
        "system" -> ThemePreference.System
        else -> error("Unknown theme")
    }
    val motion = when (options["motion"] ?: "system") {
        "system" -> MotionPreference.System
        "reduce" -> MotionPreference.Reduce
        else -> error("Unknown motion")
    }
    val scale = when (options["scale"] ?: "100") {
        "100" -> 1f
        "200" -> 2f
        else -> error("Scale must be 100 or 200; separate from OS text scaling")
    }
    return PreviewConfig(entry = entry, scenario = scenario, theme = theme, motion = motion, textScale = scale)
}

/** Compose Resources resolves the pinned TTFs on Android and iOS. No network or system lookup. */
@Composable
private fun diagnosticFonts(): VinkFonts {
    val ui = FontFamily(
        Font(Res.font.be_vietnam_pro_400, FontWeight.Normal),
        Font(Res.font.be_vietnam_pro_500, FontWeight.Medium),
        Font(Res.font.be_vietnam_pro_600, FontWeight.SemiBold),
    )
    val reading = FontFamily(
        Font(Res.font.literata_variable, FontWeight.Normal),
        Font(Res.font.literata_variable, FontWeight.Medium),
        Font(Res.font.literata_variable, FontWeight.SemiBold),
    )
    return remember(ui, reading) { VinkFonts(ui, reading) }
}

/** Adaptive native host. Uses exactly the desktop specimens and exported library components. */
@Composable
fun DiagnosticHost(model: PreviewModel) {
    val config = model.config
    val density = LocalDensity.current
    // Appearance belongs to this sample only. Leaving the entry restores the host preference.
    val accountChoice = remember(config.entry, config.scenario) { mutableStateOf(ThemePreference.System) }
    val theme = accountChoice.value.takeUnless { it == ThemePreference.System } ?: config.theme
    VinkTheme(VinkPreferences(theme = theme, motion = config.motion), systemReducedMotion = config.systemReducedMotion, fonts = diagnosticFonts()) {
        CompositionLocalProvider(
            LocalDensity provides androidx.compose.ui.unit.Density(density.density, density.fontScale * config.textScale),
            LocalMotionActive provides config.hostActive,
            LocalPreviewLog provides model::record,
        ) {
            var controls by remember { mutableStateOf(false) }
            val entry = VinkCatalog.entries.first { it.id == config.entry }
            val current = sampleDestinations.firstOrNull { entry.id == "screen.${it.key}" }
            val navigate: (String) -> Unit = { key ->
                if (key != current?.key) model.update("entry → screen.$key") {
                    it.copy(entry = "screen.$key", scenario = "default")
                }
            }
            var rail by remember { mutableStateOf<RailPreference?>(null) }
            var childScreen by remember { mutableStateOf(false) }
            BoxWithConstraints(Modifier.fillMaxSize().background(LocalVink.current.colors[ColorRole.BgPage])
                .safeDrawingPadding().imePadding()) {
                val window = WindowClass.fromDp(maxWidth.value.toDouble())
                val layout = if (current == null) NavLayout.BarHidden else NavLayout.resolve(window, NavContext(hideBar = childScreen), rail)
                VinkAdaptiveScaffold(
                    layout = layout,
                    rail = {
                        VinkNavigationRail(
                            layout.railExpanded, { rail = layout.nextPreference },
                            sampleDestinations, current?.key, navigate, "Mở rộng", "Thu gọn",
                        )
                    },
                    bar = { VinkBottomNavigation(sampleDestinations, current?.key, navigate) },
                ) {
                    // Give the paper, work lists and account form the remaining viewport above the bar.
                    // The editor keeps its actions and format bar in view over a touch keyboard on a short
                    // phone too, as long as two lines of the paper still fit between them.
                    val bounded = !controls && when (entry.id) {
                        "screen.editor" -> maxHeight >= (240 + 80 * LocalDensity.current.fontScale).dp
                        "screen.me" -> maxHeight >= 480.dp
                        "screen.explore", "screen.desk" -> maxHeight >= 480.dp && config.scenario in listOf("default", "long")
                        else -> false
                    }
                    // A child screen scrolls on its own, so leaving it finds the page where it was.
                    val page = rememberScrollState()
                    val child = key(childScreen) { rememberScrollState() }
                    val scroll = if (childScreen) child else page
                    Column(
                        Modifier.fillMaxSize().then(if (bounded) Modifier else Modifier.verticalScroll(scroll))
                            .padding(
                                start = VinkDimens.Space4, top = VinkDimens.Space4, end = VinkDimens.Space4,
                                bottom = if (bounded && entry.id == "screen.me") 0.dp else VinkDimens.Space4,
                            )
                            .testTag("diagnostic-root"),
                        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        FlowRow(
                            Modifier.widthIn(max = VinkDimens.SizePageColumn).fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            VinkButton("Vink · Mẫu", { controls = !controls }, variant = ButtonVariant.Text, leading = IconName.ExpandMore)
                            val dark = LocalVink.current.theme == ResolvedTheme.Dark
                            VinkButton("Đổi sáng/tối", {
                                accountChoice.value = ThemePreference.System
                                model.update("theme") { it.copy(theme = if (dark) ThemePreference.Light else ThemePreference.Dark) }
                            }, variant = ButtonVariant.Text)
                        }
                        if (controls) {
                            VinkText("${entry.id}/${config.scenario} · tokens ${VinkTokens.VERSION} · catalog ${VinkCatalog.VERSION}", role = TypeRole.Caption)
                            VinkText("Be Vietnam Pro · Literata · Không kết nối dịch vụ", role = TypeRole.Caption)
                            VinkSelect("Thành phần", VinkCatalog.entries.map { ChoiceOption(it.id, it.label) }, config.entry, { id ->
                                if (id != null) model.update("entry → $id") { it.copy(entry = id, scenario = "default") }
                            })
                            VinkSelect("Kịch bản", entry.scenarios.map { ChoiceOption(it.id, it.label) }, config.scenario, { id ->
                                if (id != null) model.update("scenario → $id") { it.copy(scenario = id) }
                            })
                        }
                        // One call site across size, appearance and inspector changes.
                        CompositionLocalProvider(LocalChildScreen provides { childScreen = it }) {
                            Specimen(entry.id, config.scenario, accountChoice)
                        }
                        if (controls) {
                            VinkText("Hoạt động: ${config.hostActive} · Giảm chuyển động hệ thống: ${config.systemReducedMotion}", role = TypeRole.Caption, modifier = Modifier.testTag("host-activity"))
                            VinkText("Đồng hồ ${VinkFixture.CLOCK} · seed ${VinkFixture.SEED}", role = TypeRole.Caption)
                            WorkbenchInspector(model)
                        }
                    }
                }
            }
        }
    }
}
