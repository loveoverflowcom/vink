package vink.ui.diagnostic

import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.junit.Assert.assertNotNull
import org.junit.Rule
import org.junit.Test
import vink.ui.preview.IME_SEED
import vink.ui.preview.ImeOp
import vink.ui.preview.VietnameseImeCases
import vink.ui.preview.describeIme

/**
 * Vietnamese IME replay on Android (#1056): the shared cases go through the InputConnection the
 * focused Compose view hands an input method, batch by batch as a keyboard sends them. This is
 * the field's side of the IME boundary; Gboard, Laban Key or Samsung Keyboard are not involved.
 */
class ImeReplayTest {
    @get:Rule val ui = createAndroidComposeRule<DiagnosticActivity>()

    private fun InputConnection.send(op: ImeOp): Boolean = when (op) {
        is ImeOp.Compose -> setComposingText(op.text, 1)
        is ImeOp.Commit -> commitText(op.text, 1)
        is ImeOp.DeleteBefore -> deleteSurroundingText(op.length, 0)
        ImeOp.Finish -> finishComposingText()
        is ImeOp.Region -> setComposingRegion(op.start, op.end)
        is ImeOp.Select -> setSelection(op.start, op.end)
    }

    /** The connection an IME would get from the focused view after a restartInput. */
    private fun connection(): InputConnection {
        var connection: InputConnection? = null
        ui.runOnUiThread {
            val focused = checkNotNull(ui.activity.window.decorView.findFocus()) { "no focused view" }
            connection = focused.onCreateInputConnection(EditorInfo())
        }
        assertNotNull("the focused field opened no InputConnection", connection)
        return connection!!
    }

    private fun SemanticsNodeInteraction.holds(value: TextFieldValue) = assert(
        SemanticsMatcher("EditableText is “${value.text}”") {
            SemanticsProperties.EditableText in it.config && it.config[SemanticsProperties.EditableText].text == value.text
        },
    ).assert(SemanticsMatcher.expectValue(SemanticsProperties.TextSelectionRange, value.selection))

    private fun open() {
        ui.runOnIdle {
            // Keep the focused view's InputConnection for replay, but prevent a second IME
            // from sending finishComposingText between our synthetic keystrokes.
            ui.activity.window.addFlags(WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM)
            ui.activity.model.update("ime") { it.copy(entry = "composition.interaction", scenario = "ime") }
        }
    }

    @Test fun everyCaseReachesItsHandWrittenResultThroughTheInputConnection() {
        open()
        val area = ui.onNodeWithTag("ime-area")
        for (case in VietnameseImeCases) {
            area.performScrollTo().performClick().assertIsFocused()
            area.performTextReplacement(case.start.text)
            area.performTextInputSelection(case.start.selection)
            ui.waitForIdle()
            val ic = connection()
            for (batch in case.batches) {
                ui.runOnUiThread {
                    ic.beginBatchEdit()
                    batch.forEach { ic.send(it) }
                    ic.endBatchEdit()
                }
                ui.waitForIdle()
            }
            area.holds(case.expected)
            ui.onNodeWithTag("ime-probe").assertTextEquals(describeIme(case.expected))
        }
    }

    @Test fun addingTitleCommitsTheBodyBeforeTypingInTheEmptyHeading() {
        ui.runOnIdle {
            ui.activity.window.addFlags(WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM)
            ui.activity.model.update("editor") { it.copy(entry = "screen.editor", scenario = "default") }
        }
        val field = ui.onNode(hasSetTextAction())
        field.performClick().performTextReplacement("# \nĐêm ")
        field.performTextInputSelection(TextRange(7))
        ui.onNode(hasText("Gửi duyệt") or hasContentDescription("Gửi duyệt")).performClick()
        val ic = connection()
        for (frame in listOf("m", "mư", "mưa")) {
            ui.runOnUiThread { ic.setComposingText(frame, 1) }
            ui.waitForIdle()
        }
        field.holds(TextFieldValue("# \nĐêm mưa", TextRange(10)))
        ui.onNodeWithContentDescription("Thêm tiêu đề").assertIsEnabled().performClick()
        field.assertIsFocused().holds(TextFieldValue("# \nĐêm mưa", TextRange(2)))
        val title = connection()
        ui.runOnUiThread { title.setComposingText("Gió", 1) }
        field.holds(TextFieldValue("# Gió\nĐêm mưa", TextRange(5)))
    }

    @Test fun compositionSurvivesThemeAndRecreationKeepsTheCommittedStanza() {
        open()
        val area = ui.onNodeWithTag("ime-area")
        area.performScrollTo().performClick().assertIsFocused()
        area.performTextInputSelection(TextRange(IME_SEED.length))
        ui.waitForIdle()
        val ic = connection()
        ui.runOnUiThread { ic.commitText("\n\n", 1) }
        val start = IME_SEED.length + 2
        for (frame in listOf("t", "th", "tho", "thơ")) {
            ui.runOnUiThread { ic.setComposingText(frame, 1) }
            ui.onNodeWithTag("ime-probe").assertTextContains("đang soạn $start–${start + frame.length} «$frame»", substring = true)
        }
        val end = start + "thơ".length
        // Theme is a host utility: the area keeps its owner, so the composition is still there.
        ui.onNodeWithText("Đổi sáng/tối").performScrollTo().performClick()
        ui.onNodeWithTag("ime-probe").assertTextContains("đang soạn $start–$end «thơ»", substring = true)
        // TextFieldValue.Saver keeps text and selection, not composition: “thơ” stays as committed text.
        ui.activityRule.scenario.recreate()
        area.holds(TextFieldValue("$IME_SEED\n\nthơ", TextRange(end)))
        ui.onNodeWithTag("ime-probe").assertTextContains("không soạn", substring = true)
    }
}
