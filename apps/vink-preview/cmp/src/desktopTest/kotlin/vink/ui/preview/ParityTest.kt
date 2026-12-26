package vink.ui.preview

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import kotlin.test.*
import vink.patterns.Author
import vink.patterns.WorkCard
import vink.ui.*

@OptIn(ExperimentalTestApi::class)
class ParityTest {
    @Test fun workAndDraftAreSingleNamedTargets() = runComposeUiTest {
        val events = mutableListOf<String>()
        var entry by mutableStateOf("screen.explore")
        setContent {
            CompositionLocalProvider(LocalPreviewLog provides { events.add(it) }) {
                VinkTheme(VinkPreferences()) {
                    Column(Modifier.width(320.dp).verticalScroll(rememberScrollState())) {
                        ScreenRecipe(entry, "default")
                    }
                }
            }
        }
        for ((id, route) in listOf("screen.explore" to "#screen.reader/default", "screen.desk" to "#screen.reader/street")) {
            runOnIdle { entry = id; events.clear() }
            onAllNodesWithText(VinkFixture.TITLE.removePrefix("[Mẫu] ")).assertCountEquals(1)
            onNode(hasText(VinkFixture.TITLE.removePrefix("[Mẫu] ")) and hasClickAction())
                .assertHeightIsAtLeast(48.dp).performScrollTo()
                .performSemanticsAction(SemanticsActions.RequestFocus)
                .performKeyInput { pressKey(Key.Enter) }
            runOnIdle { assertEquals(listOf("screen → $route (sample)"), events) }
        }
    }

    @Test fun unsafeWorkLinkKeepsTheHeadingWithoutAnAction() = runComposeUiTest {
        setContent {
            VinkTheme(VinkPreferences()) {
                WorkCard("Nhan đề", Author("Tác giả", null, ""), "javascript:bad", { fail() }, true)
            }
        }
        onNodeWithText("Nhan đề").assert(SemanticsMatcher.keyIsDefined(SemanticsProperties.Heading))
        onAllNodes(hasClickAction()).assertCountEquals(0)
    }

    @Test fun resizeKeepsEditorFocusSelectionAndLineBreaks() = runComposeUiTest {
        var width by mutableStateOf(320)
        var scale by mutableStateOf(2f)
        var dark by mutableStateOf(false)
        val text = "Ô cửa ấm\n\n  Nắng bên thềm Ỗ"
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, scale)) {
                VinkTheme(VinkPreferences(), systemDark = dark) {
                    Column(Modifier.width(width.dp).height(600.dp).verticalScroll(rememberScrollState())) {
                        ScreenRecipe("screen.editor", "dirty")
                    }
                }
            }
        }
        val body = onNode(hasSetTextAction())
        body.performScrollTo().performTextReplacement(text)
        body.performTextInputSelection(TextRange(2, 5))
        for (w in listOf(700, 1000, 320)) {
            runOnIdle { width = w; scale = if (w == 320) 2f else 1f; dark = !dark }
            body.performScrollTo().assertIsFocused().assertTextContains(text)
            assertEquals(TextRange(2, 5), body.fetchSemanticsNode().config[SemanticsProperties.TextSelectionRange])
            assertTrue(body.getUnclippedBoundsInRoot().let { it.right - it.left } <= 672.dp)
        }
    }

    @Test fun bottomTargetsStayAlignedWithWrappedVietnameseLabels() = runComposeUiTest {
        val routes = listOf(
            NavDestination("explore", "Khám phá", IconName.Explore),
            NavDestination("desk", "Bàn viết", IconName.Edit),
            NavDestination("me", "Tài khoản", IconName.Person),
        )
        var selected by mutableStateOf("desk")
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                VinkTheme(VinkPreferences()) {
                    VinkBottomNavigation(routes, selected, { selected = it }, Modifier.width(320.dp))
                }
            }
        }
        val targets = routes.map { onNode(hasText(it.label) and hasClickAction()) }
        val bounds = targets.map { it.assertHeightIsAtLeast(48.dp).getUnclippedBoundsInRoot() }
        assertEquals(1, bounds.map { it.top }.distinct().size)
        assertEquals(1, bounds.map { it.bottom }.distinct().size)
        assertTrue(bounds.zipWithNext().all { (a, b) -> a.right <= b.left })
        targets[1].assertIsSelected()
        targets[2].performClick().assertIsSelected()
        targets[1].assertIsNotSelected()
    }

    @Test fun wideAccountDoesNotReserveAnEmptyThirdColumn() = runComposeUiTest {
        setContent {
            VinkTheme(VinkPreferences()) {
                VinkGrid(Modifier.width(768.dp), gap = Space.S3) {
                    repeat(2) { Box(Modifier.testTag("cell-$it").height(56.dp)) }
                }
            }
        }
        val first = onNodeWithTag("cell-0").getUnclippedBoundsInRoot()
        val last = onNodeWithTag("cell-1").getUnclippedBoundsInRoot()
        assertEquals(12.dp, last.left - first.right)
        assertEquals(768.dp, last.right - first.left)
    }

    @Test fun titlePastePreservesVietnameseAndReaderBackHasAnAccessibleName() = runComposeUiTest {
        var id by mutableStateOf("screen.editor")
        val events = mutableListOf<String>()
        setContent {
            CompositionLocalProvider(LocalPreviewLog provides { events.add(it) }) {
                VinkTheme(VinkPreferences()) {
                    Column(Modifier.width(320.dp).verticalScroll(rememberScrollState())) {
                        key(id) { ScreenRecipe(id, "default") }
                    }
                }
            }
        }
        onAllNodes(hasSetTextAction())[0].performTextReplacement("Cửa sổ\nnhà tôi Ỗ")
        onAllNodes(hasSetTextAction())[0].assertTextContains("Cửa sổ\nnhà tôi Ỗ")
        runOnIdle { id = "screen.reader" }
        onNodeWithContentDescription("Quay lại Khám phá").assertHasClickAction().performClick()
        runOnIdle { assertEquals(listOf("screen → #screen.explore/default (sample)"), events) }
    }

    @Test fun bothThemesMeetTextContrastOnEveryNewSurface() {
        for (theme in ResolvedTheme.entries) {
            val colors = VinkColors(theme)
            for ((fg, bg) in listOf(
                ColorRole.OnSurface to ColorRole.BgPage,
                ColorRole.OnSurfaceVariant to ColorRole.BgPage,
                ColorRole.Primary to ColorRole.BgPage,
                ColorRole.Primary to ColorRole.BgContent,
                ColorRole.OnSurface to ColorRole.ErrorContainer,
                ColorRole.Primary to ColorRole.ErrorContainer,
                ColorRole.OnSecondaryContainer to ColorRole.SecondaryContainer,
                ColorRole.ActionPrimaryContent to ColorRole.ActionPrimaryContainer,
                ColorRole.ActionTonalContent to ColorRole.ActionTonalContainer,
                ColorRole.OnPrimary to ColorRole.Primary,
                ColorRole.OnSurface to ColorRole.SurfaceContainerHigh,
                ColorRole.OnSurfaceVariant to ColorRole.Surface,
                ColorRole.OnPrimaryContainer to ColorRole.PrimaryContainer,
                ColorRole.OnTertiaryContainer to ColorRole.TertiaryContainer,
            )) assertTrue(contrast(colors.argb(fg), colors.argb(bg)) >= 4.5, "$theme $fg on $bg")
        }
    }
}
