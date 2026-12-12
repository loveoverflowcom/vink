package vink.ui

import androidx.compose.animation.core.SnapSpec
import androidx.compose.animation.core.TweenSpec
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.SystemFontFamily
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertTrue

/**
 * The reading states the UI system owns for the Reader (#1055): Material motion and type from
 * Vink tokens, the press morph, refresh geometry and retry focus. Desktop JVM only: no claim
 * about TalkBack/VoiceOver, OS reduced-motion settings or native touch.
 */
@OptIn(ExperimentalTestApi::class)
class ReaderStateTest {
    private val unavailable = Problem.fallback(ProblemKind.Unavailable).withAction(RecoveryIntent.Retry, "Thử lại")!!
    private val retrying = PendingRecovery(RecoveryIntent.Retry, "Đang thử lại…")

    @Test
    fun materialMotionComesFromTheTokensAndSnapsWhenReduced() = runComposeUiTest {
        val schemes = mutableMapOf<Boolean, MotionScheme>()
        setContent {
            Column {
                VinkTheme(VinkPreferences(), systemDark = false) { schemes[false] = MaterialTheme.motionScheme }
                VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = false) { schemes[true] = MaterialTheme.motionScheme }
            }
        }
        waitForIdle()
        val full = schemes.getValue(false)
        val spatial = assertIs<TweenSpec<Float>>(full.defaultSpatialSpec<Float>())
        assertEquals(VinkMotionTokens.DurationMediumMs, spatial.durationMillis)
        assertEquals(VinkMotionTokens.EaseSpatial, spatial.easing)
        val fast = assertIs<TweenSpec<Float>>(full.fastSpatialSpec<Float>())
        assertEquals(VinkMotionTokens.DurationShortMs, fast.durationMillis)
        val effects = assertIs<TweenSpec<Float>>(full.defaultEffectsSpec<Float>())
        assertEquals(VinkMotionTokens.DurationShortMs, effects.durationMillis)
        assertEquals(VinkMotionTokens.EaseEmphasized, effects.easing)
        val reduced = schemes.getValue(true)
        for (spec in listOf(
            reduced.defaultSpatialSpec<Float>(), reduced.fastSpatialSpec(), reduced.slowSpatialSpec(),
            reduced.defaultEffectsSpec(), reduced.fastEffectsSpec(), reduced.slowEffectsSpec(),
        )) assertIs<SnapSpec<Float>>(spec)
    }

    @Test
    fun everyMaterialTypeSlotUsesAVinkRoleAndFont() = runComposeUiTest {
        val fonts = VinkFonts(ui = FontFamily.Cursive, reading = FontFamily.Serif, code = FontFamily.Monospace)
        var typography: Typography? = null
        setContent { VinkTheme(VinkPreferences(), systemDark = false, fonts = fonts) { typography = MaterialTheme.typography } }
        waitForIdle()
        val t = typography!!
        val slots = mapOf(
            "displayLarge" to listOf(t.displayLarge, t.displayLargeEmphasized), "displayMedium" to listOf(t.displayMedium, t.displayMediumEmphasized),
            "displaySmall" to listOf(t.displaySmall, t.displaySmallEmphasized), "headlineLarge" to listOf(t.headlineLarge, t.headlineLargeEmphasized),
            "headlineMedium" to listOf(t.headlineMedium, t.headlineMediumEmphasized), "headlineSmall" to listOf(t.headlineSmall, t.headlineSmallEmphasized),
            "titleLarge" to listOf(t.titleLarge, t.titleLargeEmphasized), "titleMedium" to listOf(t.titleMedium, t.titleMediumEmphasized),
            "titleSmall" to listOf(t.titleSmall, t.titleSmallEmphasized), "bodyLarge" to listOf(t.bodyLarge, t.bodyLargeEmphasized),
            "bodyMedium" to listOf(t.bodyMedium, t.bodyMediumEmphasized), "bodySmall" to listOf(t.bodySmall, t.bodySmallEmphasized),
            "labelLarge" to listOf(t.labelLarge, t.labelLargeEmphasized), "labelMedium" to listOf(t.labelMedium, t.labelMediumEmphasized),
            "labelSmall" to listOf(t.labelSmall, t.labelSmallEmphasized),
        )
        assertEquals(MaterialTypeRoles.keys, slots.keys)
        for ((slot, styles) in slots) {
            val role = MaterialTypeRoles.getValue(slot)
            for (style in styles) {
                assertEquals(fonts.of(role.font), style.fontFamily, slot)
                assertEquals(role.size, style.fontSize, slot)
                assertEquals(role.lineHeight, style.lineHeight, slot)
                assertEquals(FontWeight(role.weight), style.fontWeight, slot)
            }
        }
        // Reading roles keep the reading face; nothing falls back to Material's default family.
        assertEquals(fonts.reading, t.headlineMedium.fontFamily)
        assertTrue(slots.values.flatten().none { it.fontFamily == null || it.fontFamily == FontFamily.Default }, "a slot fell back")
    }

    /** A pixel just inside the top-start corner: outside a pill, inside a `radius.md` corner. */
    private fun ComposeUiTest.cornerIsFilled(label: String): Boolean {
        val pixels = onNodeWithText(label).captureToImage().toPixelMap()
        val c = pixels[5, 5]
        return c.red + c.green + c.blue < 2.2f
    }

    private fun pressMorph(reduced: Boolean) = runComposeUiTest {
        var state by mutableStateOf<ActionState>(ActionState.Enabled)
        var presses = 0
        setContent {
            VinkTheme(VinkPreferences(theme = ThemePreference.Light, motion = if (reduced) MotionPreference.Reduce else MotionPreference.System), systemDark = false) {
                VinkButton("Thử lại", { presses++ }, state = state)
            }
        }
        assertTrue(!cornerIsFilled("Thử lại"), "a resting pill leaves the corner on the surface")
        onNodeWithText("Thử lại").performTouchInput { down(center) }
        mainClock.advanceTimeBy(if (reduced) 16 else (VinkMotionTokens.DurationMediumMs + 100).toLong())
        assertTrue(cornerIsFilled("Thử lại"), "pressed: the Expressive corner reaches radius.md")
        onNodeWithText("Thử lại").performTouchInput { up() }
        mainClock.advanceTimeBy(VinkMotionTokens.DurationMediumMs.toLong() + 100)
        assertTrue(!cornerIsFilled("Thử lại"), "released: back to the pill")
        assertEquals(1, presses)
        state = ActionState.Pending("Đang thử lại…")
        mainClock.advanceTimeBy(100)
        onNodeWithText("Thử lại").performTouchInput { down(center) }
        mainClock.advanceTimeBy(VinkMotionTokens.DurationMediumMs.toLong() + 100)
        assertTrue(!cornerIsFilled("Thử lại"), "a pending press dispatches nothing and gets no morph")
        onNodeWithText("Thử lại").performTouchInput { up() }
        assertEquals(1, presses)
        // The status stays visible text whatever the motion setting.
        onNodeWithText("Đang thử lại…").assertExists()
    }

    @Test
    fun anEnabledButtonAnswersAPressWithTheExpressiveShape() = pressMorph(reduced = false)

    @Test
    fun reducedMotionStillShowsThePressAndThePendingStatus() = pressMorph(reduced = true)

    @Test
    fun startingAndEndingARefreshDoesNotMoveTheBody() = runComposeUiTest {
        var phase by mutableStateOf<Phase>(Phase.Idle)
        var mounts = 0
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                VinkContentRegion(RegionState(Content.Present(), phase), "Bài đọc", {}, problem = unavailable) {
                    remember { mounts++ }
                    VinkText("[Mẫu] Gió heo may về sớm", Modifier.testTag("body"), role = TypeRole.Reading)
                }
            }
        }
        val idle = onNodeWithTag("body").getBoundsInRoot()
        onNodeWithTag("region-progress").assertDoesNotExist()
        phase = Phase.Loading()
        waitForIdle()
        onNodeWithTag("region-progress").assertExists()
        val refreshing = onNodeWithTag("body").getBoundsInRoot()
        assertTrue(abs((refreshing.top - idle.top).value) <= 1f, "refresh moved the body: ${idle.top} → ${refreshing.top}")
        assertEquals(idle.left, refreshing.left)
        phase = Phase.Idle
        waitForIdle()
        assertTrue(abs((onNodeWithTag("body").getBoundsInRoot().top - idle.top).value) <= 1f)
        assertEquals(1, mounts, "the body stays composed through the refresh")
    }

    @Composable
    private fun RetryRegion(state: RegionState, pending: PendingRecovery?, result: FocusRequester, onRecover: (RecoveryIntent) -> Unit) {
        VinkTheme(VinkPreferences(), systemDark = false) {
            Column {
                VinkContentRegion(state, "Bài đọc", onRecover, problem = unavailable, pending = pending, resultFocus = result) {
                    VinkHeading("[Mẫu] Ghi chép", HeadingLevel.H1, Modifier.focusRequester(result).focusable().testTag("result"))
                }
                VinkButton("Về Khám phá", {}, Modifier.testTag("elsewhere"), variant = ButtonVariant.Text)
            }
        }
    }

    @Test
    fun retryKeepsTheFailurePanelAndItsFocusThenHandsFocusToTheResult() = runComposeUiTest {
        var state by mutableStateOf(RegionState(Content.Absent, Phase.Failed(ProblemKind.Unavailable)))
        var pending by mutableStateOf<PendingRecovery?>(null)
        var retries = 0
        val result = FocusRequester()
        setContent {
            RetryRegion(state, pending, result) {
                assertEquals(RecoveryIntent.Retry, it)
                retries++
                pending = retrying
                state = RegionState(Content.Absent, Phase.Loading())
            }
        }
        val retry = onNode(hasText("Thử lại") and hasClickAction())
        retry.performSemanticsAction(SemanticsActions.RequestFocus)
        retry.assertIsFocused()
        retry.performClick()
        waitForIdle()
        assertEquals(1, retries)
        // Same card, same button, now pending: focus stays, no skeleton replaces it.
        retry.assertIsFocused()
        retry.assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "Đang thử lại…"))
        onNodeWithText("Đang thử lại…").assertExists()
        onNodeWithContentDescription("Đang tải… Bài đọc").assertDoesNotExist()
        retry.performClick()
        assertEquals(1, retries, "a pending retry ignores presses")
        // A second failure keeps the same button and focus.
        pending = null
        state = RegionState(Content.Absent, Phase.Failed(ProblemKind.Unavailable))
        waitForIdle()
        retry.assertIsFocused()
        retry.performClick()
        waitForIdle()
        assertEquals(2, retries)
        // The result replaces the card: focus the user left on the button moves to the result.
        pending = null
        state = RegionState(Content.Present(), Phase.Idle)
        waitForIdle()
        onNodeWithTag("result").assertIsFocused()
        onNode(hasText("Thử lại") and hasClickAction()).assertDoesNotExist()
    }

    @Test
    fun aResultDoesNotTakeFocusTheUserMovedAway() = runComposeUiTest {
        var state by mutableStateOf(RegionState(Content.Absent, Phase.Failed(ProblemKind.Unavailable)))
        var pending by mutableStateOf<PendingRecovery?>(null)
        val result = FocusRequester()
        setContent {
            RetryRegion(state, pending, result) {
                pending = retrying
                state = RegionState(Content.Absent, Phase.Loading())
            }
        }
        onNode(hasText("Thử lại") and hasClickAction()).performClick()
        waitForIdle()
        onNodeWithTag("elsewhere").performSemanticsAction(SemanticsActions.RequestFocus)
        onNodeWithTag("elsewhere").assertIsFocused()
        pending = null
        state = RegionState(Content.Present(), Phase.Idle)
        waitForIdle()
        onNodeWithTag("elsewhere").assertIsFocused()
        onNodeWithTag("result").assertIsNotFocused()
    }

    @Test
    fun aPendingIntentThePanelDoesNotOfferFallsBackToTheSkeleton() = runComposeUiTest {
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                VinkContentRegion(RegionState(Content.Absent, Phase.Loading()), "Bài đọc", {}, problem = unavailable,
                    pending = PendingRecovery(RecoveryIntent.Reconcile, "Đang đối chiếu…")) {}
            }
        }
        onNodeWithContentDescription("Đang tải… Bài đọc").assertExists()
        onNode(hasText("Thử lại") and hasClickAction()).assertDoesNotExist()
    }
}
