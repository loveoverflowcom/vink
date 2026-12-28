package vink.ui.preview

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.*
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.PlatformTextInputInterceptor
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import java.io.File
import java.text.Normalizer
import kotlin.test.*
import vink.patterns.FeedbackComposer
import vink.patterns.FeedbackIntent
import vink.ui.*

/**
 * Vietnamese IME replay through the real field's input session (#1056). An interceptor captures
 * the skiko [PlatformTextInputMethodRequest] that VinkTextArea opens on focus and feeds it the
 * edit commands an input method would send. Desktop/iOS share this request; the UIKit and AWT
 * adapters above it, Android's InputConnection and every real keyboard are outside this test.
 */
@OptIn(ExperimentalTestApi::class, ExperimentalComposeUiApi::class)
class VietnameseImeReplayTest {
    private val trace = mutableListOf<String>()

    private class Session {
        var request: PlatformTextInputMethodRequest? = null
        var starts = 0
        val interceptor = PlatformTextInputInterceptor { request, next ->
            this.request = request
            starts++
            next.startInputMethod(request)
        }
    }

    private fun ComposeUiTest.send(session: Session, batch: List<ImeOp>) {
        runOnUiThread { checkNotNull(session.request) { "no input session" }.onEditCommand(batch.map { it.toEditCommand() }) }
        waitForIdle()
    }

    /** EditableText carries the composition underline as a span, so compare its characters only. */
    private fun SemanticsNodeInteraction.holds(value: TextFieldValue) = assert(
        SemanticsMatcher("EditableText is “${value.text}”") { SemanticsProperties.EditableText in it.config && it.config[SemanticsProperties.EditableText].text == value.text },
    ).assert(SemanticsMatcher.expectValue(SemanticsProperties.TextSelectionRange, value.selection))

    private fun json(s: String) = buildString {
        s.forEach { c -> if (c == '"' || c == '\\') append('\\').append(c) else if (c < ' ' || c.code in 0x300..0x36F) append("\\u%04x".format(c.code)) else append(c) }
    }

    private fun record(case: String, step: String, value: TextFieldValue) {
        trace += """{"case":"$case","step":"${json(step)}","text":"${json(value.text)}","selection":[${value.selection.start},${value.selection.end}],"composition":${value.composition?.let { "[${it.start},${it.end}]" } ?: "null"}}"""
    }

    /** One JSON Lines file per case under build/captures/ime-replay: the replay a person can rerun and diff. */
    @AfterTest fun writeTrace() {
        val out = File(System.getProperty("vink.captures") ?: "build/captures", "ime-replay").apply { mkdirs() }
        trace.groupBy { it.substringAfter("\"case\":\"").substringBefore('"') }.forEach { (case, lines) ->
            File(out, case.replace(Regex("[^A-Za-z0-9.-]"), "_") + ".jsonl").writeText(lines.joinToString("\n", postfix = "\n"))
        }
    }

    /** A bare controlled area: the caller keeps exactly what the field returns. */
    private fun ComposeUiTest.area(start: TextFieldValue, session: Session, keep: (TextFieldValue) -> TextFieldValue = { it }): MutableState<TextFieldValue> {
        val value = mutableStateOf(start)
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    VinkTextArea("Khổ thơ thử bộ gõ [Mẫu]", value.value, { value.value = keep(it) },
                        rows = 6, inputModifier = Modifier.testTag("area"))
                }
            }
        }
        onNodeWithTag("area").performClick()
        waitForIdle()
        // A click places the caret; put it back where the case starts.
        runOnUiThread { value.value = start }
        waitForIdle()
        assertEquals(1, session.starts, "focus opens one input session")
        return value
    }

    @Test fun movingAcrossTheOpeningHeadingKeepsTheSameEditorSession() = runComposeUiTest {
        val session = Session()
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences()) { ScreenRecipe("screen.editor", "default") }
            }
        }
        onNode(hasSetTextAction()).performClick()
        waitForIdle()
        val title = "# Mùa"
        val prefix = "$title\n\n"
        val word = "tie\u0302\u0301ng"
        send(session, listOf(ImeOp.Commit(title)))
        onNode(hasSetTextAction()).assertTextContains(title)
        send(session, listOf(ImeOp.Commit("\n\n"), ImeOp.Compose(word)))
        val composing = TextFieldValue(prefix + word, TextRange(prefix.length + word.length), TextRange(prefix.length, prefix.length + word.length))
        assertEquals(composing, checkNotNull(session.request).value())
        record("editor-heading", "body composing", composing)
        send(session, listOf(ImeOp.Finish, ImeOp.Select(2, 2)))
        onNode(hasSetTextAction()).assertTextContains(prefix + word)
        send(session, listOf(ImeOp.Region(2, title.length), ImeOp.Compose("Mưa")))
        val result = checkNotNull(session.request).value()
        assertEquals("# Mưa\n\n$word", result.text)
        assertEquals(TextRange(2, 5), result.composition)
        record("editor-heading", "title composing", result)
        assertEquals(1, session.starts)
    }

    @Test fun savingEndsTheCompositionAndKeepsTheLastWord() = runComposeUiTest {
        val session = Session()
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences()) { ScreenRecipe("screen.editor", "default") }
            }
        }
        onNode(hasSetTextAction()).performClick()
        waitForIdle()
        send(session, listOf(ImeOp.Commit("# Mùa ")))
        send(session, listOf(ImeOp.Compose("mưa")))
        assertEquals(TextRange(6, 9), checkNotNull(session.request).value().composition)
        // Like a touch, the semantics press leaves focus in the field; a desktop click would blur
        // it and commit the word before the action runs.
        onNodeWithText("Lưu").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        onNodeWithText("Mẫu · Đã lưu").assertExists()
        onNode(hasSetTextAction()).holds(TextFieldValue("# Mùa mưa", TextRange(9)))
        onNodeWithContentDescription("Đậm").assertIsEnabled()
    }

    private fun ComposeUiTest.editor(): Session {
        val session = Session()
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences()) {
                    Box(Modifier.width(320.dp)) { ScreenRecipe("screen.editor", "default") }
                }
            }
        }
        onNode(hasSetTextAction()).performClick()
        waitForIdle()
        return session
    }

    private fun ComposeUiTest.checkEditor(session: Session, expected: TextFieldValue) {
        waitForIdle()
        onNode(hasSetTextAction()).assertIsFocused().holds(expected)
        assertEquals(expected, checkNotNull(session.request).value(), "the keyboard sees the same edit")
        assertEquals(1, session.starts)
    }

    @Test fun formattingEndsTheCompositionAndKeepsTheLastWord() {
        for ((label, before, after) in listOf(
            Triple("Tiêu đề mục", "## ", ""),
            Triple("Đậm", "**", "**"),
            Triple("Nghiêng", "*", "*"),
            Triple("Trích dẫn", "> ", ""),
            Triple("Liên kết", "[", "]()"),
            Triple("Ảnh", "![", "]()"),
        )) runComposeUiTest {
            val session = editor()
            send(session, listOf(ImeOp.Commit("# Mùa\n\n sau"), ImeOp.Select(7, 7)))
            send(session, listOf(ImeOp.Compose("mưa")))
            checkEditor(session, TextFieldValue("# Mùa\n\nmưa sau", TextRange(10), TextRange(7, 10)))
            onNodeWithContentDescription(label).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
            val caret = 10 + before.length
            checkEditor(session, TextFieldValue("# Mùa\n\nmưa$before$after sau", TextRange(caret)))
            send(session, listOf(ImeOp.Compose("to")))
            val next = TextFieldValue("# Mùa\n\nmưa${before}to$after sau", TextRange(caret + 2), TextRange(caret, caret + 2))
            checkEditor(session, next)
        }
    }

    @Test fun addingATitleWhileComposingKeepsTheBodyAndMovesTypingIntoTheHeading() {
        for (prefix in listOf("", "# \n", "#\n")) runComposeUiTest {
            val session = editor()
            val submit = onNodeWithContentDescription("Gửi duyệt")
            val add = onNodeWithContentDescription("Thêm tiêu đề")
            val start = prefix + "Đêm "
            send(session, listOf(ImeOp.Commit(start)))
            submit.performSemanticsAction(SemanticsActions.OnClick)
            onNodeWithText("Cần tiêu đề để gửi").assertExists()
            for (frame in listOf("m", "mư", "mưa")) send(session, listOf(ImeOp.Compose(frame)))
            val end = start.length + 3
            checkEditor(session, TextFieldValue(start + "mưa", TextRange(end), TextRange(start.length, end)))
            add.assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
            checkEditor(session, TextFieldValue("# \nĐêm mưa", TextRange(2)))
            add.assertDoesNotExist()
            // An empty marker is still not a title. Retrying must not insert another line.
            submit.performSemanticsAction(SemanticsActions.OnClick)
            add.assertIsEnabled()
            onNodeWithText("Dạng bài").assertDoesNotExist()
            send(session, listOf(ImeOp.Compose("Gió")))
            checkEditor(session, TextFieldValue("# Gió\nĐêm mưa", TextRange(5), TextRange(2, 5)))
            send(session, listOf(ImeOp.Commit("Gió")))
            checkEditor(session, TextFieldValue("# Gió\nĐêm mưa", TextRange(5)))
            submit.performSemanticsAction(SemanticsActions.OnClick)
            onNodeWithText("Dạng bài").assertExists()
            add.assertDoesNotExist()
        }
    }

    @Test fun sendingDuringCompositionEndsItAndSubmitsTheWholeTextOnce() = runComposeUiTest {
        val session = Session()
        val value = mutableStateOf(TextFieldValue(""))
        val sent = mutableListOf<TextFieldValue>()
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    FeedbackComposer(FeedbackIntent.Unspecified, value.value, { value.value = it }, ActionState.Enabled,
                        { sent += value.value }, inputModifier = Modifier.testTag("area"))
                }
            }
        }
        onNodeWithText("Gửi").assertIsNotEnabled()
        onNodeWithTag("area").performClick()
        waitForIdle()
        send(session, listOf(ImeOp.Commit("Hay ")))
        for (frame in listOf("q", "qu", "quá")) send(session, listOf(ImeOp.Compose(frame)))
        assertEquals(TextRange(4, 7), value.value.composition)
        onNodeWithText("Gửi").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        assertEquals(listOf(TextFieldValue("Hay quá", TextRange(7))), sent)
    }

    @Test fun everyCaseReachesItsHandWrittenResultThroughTheRealField() {
        for (case in VietnameseImeCases) runComposeUiTest {
            val session = Session()
            val value = area(case.start, session)
            record(case.id, "start", value.value)
            case.batches.forEachIndexed { i, batch ->
                send(session, batch)
                record(case.id, "${i + 1}: ${batch.joinToString()}", value.value)
                // The controlled loop is consistent: caller, field semantics and the IME's view agree.
                onNodeWithTag("area").holds(value.value)
                assertEquals(value.value, checkNotNull(session.request).value(), "${case.id} step ${i + 1}: IME view")
            }
            assertEquals(case.expected, value.value, case.id)
            assertEquals(1, session.starts, "${case.id}: no input restart")
        }
    }

    @Test fun telexAndVniFramesComposeThenCommitInBothUnicodeForms() {
        for (delivery in ImeDelivery.entries) for (form in listOf(Normalizer.Form.NFC, Normalizer.Form.NFD)) {
            for (word in VietnameseImeWords) runComposeUiTest {
                val id = "${word.telex}/${word.vni}/$delivery/$form"
                val frames = word.frames.map { Normalizer.normalize(it, form) }
                val session = Session()
                val value = area(TextFieldValue(""), session)
                val changes = mutableListOf<Boolean>()
                for (batch in word.keys(delivery, frames)) {
                    val before = value.value
                    send(session, batch)
                    if (value.value != before) changes += value.value.composition != null
                }
                val expected = Normalizer.normalize(word.word, form) + " "
                record(id, "final", value.value)
                assertEquals(TextFieldValue(expected, TextRange(expected.length)), value.value, id)
                // Composing delivery: one composition update per key, then one commit. Replace: commits only.
                val composing = if (delivery == ImeDelivery.Composing) word.frames.size else 0
                assertEquals(composing, changes.count { it }, "$id: composition updates")
                assertTrue(changes.last().not(), "$id: ends committed")
                if (form == Normalizer.Form.NFD) assertNotEquals(nfc(value.value.text), value.value.text, "$id: kept NFD")
            }
        }
    }

    @Test fun enterDuringCompositionCommitsTheWordThenBreaksTheLine() = runComposeUiTest {
        val session = Session()
        val start = TextFieldValue("Đường về\n\n", TextRange(10))
        val value = area(start, session)
        for (frame in listOf("t", "ti", "tie", "tiê", "tiên")) send(session, listOf(ImeOp.Compose(frame)))
        assertEquals(TextRange(10, 14), value.value.composition)
        onNodeWithTag("area").performKeyInput { pressKey(Key.Enter) }
        waitForIdle()
        record("enter-key", "Enter", value.value)
        assertEquals(TextFieldValue("Đường về\n\ntiên\n", TextRange(15)), value.value)
    }

    @Test fun undoAfterImeTypingRevertsToTheLastKeySnapshotAndRedoRestores() = runComposeUiTest {
        val session = Session()
        val value = area(TextFieldValue("Khổ một", TextRange(7)), session)
        onNodeWithTag("area").performKeyInput { pressKey(Key.Enter) }
        waitForIdle()
        for (batch in VietnameseImeWords.first { it.word == "tiếng" }.keys(ImeDelivery.Composing)) send(session, batch)
        for (batch in VietnameseImeWords.first { it.word == "Việt" }.keys(ImeDelivery.Composing)) send(session, batch)
        record("undo-redo", "typed", value.value)
        assertEquals("Khổ một\ntiếng Việt ", value.value.text)
        // Compose Desktop maps undo/redo to Cmd on macOS and to Ctrl elsewhere.
        val mac = System.getProperty("os.name").startsWith("Mac")
        val shortcut = if (mac) Key.MetaLeft else Key.CtrlLeft
        val name = if (mac) "Cmd" else "Ctrl"
        onNodeWithTag("area").performKeyInput { keyDown(shortcut); pressKey(Key.Z); keyUp(shortcut) }
        waitForIdle()
        record("undo-redo", "$name+Z", value.value)
        val undone = value.value
        onNodeWithTag("area").performKeyInput { keyDown(shortcut); keyDown(Key.ShiftLeft); pressKey(Key.Z); keyUp(Key.ShiftLeft); keyUp(shortcut) }
        waitForIdle()
        record("undo-redo", "$name+Shift+Z", value.value)
        // IME commands make no undo snapshot of their own: undo drops every word typed since the
        // last key command (Enter here), and redo brings them back together.
        assertEquals(TextFieldValue("Khổ một\n", TextRange(8)), undone)
        assertEquals(TextFieldValue("Khổ một\ntiếng Việt ", TextRange(19)), value.value)
    }

    @Test fun movingTheSelectionDuringCompositionEndsItAndKeepsTheText() = runComposeUiTest {
        val session = Session()
        val value = area(TextFieldValue("khổ ", TextRange(4)), session)
        send(session, listOf(ImeOp.Compose("t")))
        send(session, listOf(ImeOp.Compose("th")))
        onNodeWithTag("area").performTextInputSelection(TextRange(1))
        waitForIdle()
        record("select-during-composition", "select 1", value.value)
        assertEquals(TextFieldValue("khổ th", TextRange(1)), value.value)
        assertEquals(value.value, checkNotNull(session.request).value(), "the IME is told composition ended")
        // An IME that ignores that update and keeps sending its composing text inserts it at the
        // new caret: “th” stays behind and “tho” lands inside “khổ”. Real keyboards must reset.
        send(session, listOf(ImeOp.Compose("tho")))
        record("select-during-composition", "stale compose", value.value)
        assertEquals(TextFieldValue("kthohổ th", TextRange(4), TextRange(1, 4)), value.value)
    }

    @Test fun overlayBlurCommitsCompositionAndFocusReturnsWithANewSession() = runComposeUiTest {
        val session = Session()
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = false) { InteractionSpecimen("ime") }
            }
        }
        val area = onNodeWithTag("ime-area")
        area.performClick()
        waitForIdle()
        area.performTextInputSelection(TextRange(20))
        waitForIdle()
        send(session, listOf(ImeOp.Commit(" ")))
        for (frame in listOf("k", "kh", "khi")) send(session, listOf(ImeOp.Compose(frame)))
        onNodeWithTag("ime-probe").assertTextContains("đang soạn 21–24 «khi»", substring = true)
        // Opening the overlay takes focus: the field commits “khi” itself, the IME is not asked.
        onNodeWithTag("ime-overlay").performClick()
        waitForIdle()
        onNodeWithTag("ime-close").assertIsFocused()
        onNodeWithTag("ime-probe").assertTextContains("chọn 24–24 · không soạn", substring = true)
        onNodeWithTag("ime-log").assertTextContains("chốt vùng soạn", substring = true)
        onNodeWithTag("ime-close").performClick()
        waitForIdle()
        area.assertIsFocused()
        assertEquals(2, session.starts, "focus back on the area opens a new input session")
        // The keyboard comes back on the same word: it re-attaches composition and finishes it.
        send(session, listOf(ImeOp.Region(21, 24), ImeOp.Compose("khiê")))
        send(session, listOf(ImeOp.Compose("khiến")))
        send(session, listOf(ImeOp.Finish))
        area.holds(TextFieldValue(IME_SEED.replaceFirst("nhỏ\n", "nhỏ khiến\n"), TextRange(26)))
        onNodeWithTag("ime-probe").assertTextContains("chọn 26–26 · không soạn", substring = true)
    }

    @Test fun aStringRoundTripCallerDuplicatesTheComposingWord() = runComposeUiTest {
        val session = Session()
        // Negative control: the caller rebuilds the value from its text and drops selection and composition.
        val value = area(TextFieldValue(""), session) { TextFieldValue(it.text) }
        for (frame in listOf("t", "ti", "tie", "tiê", "tiên")) send(session, listOf(ImeOp.Compose(frame)))
        record("string-round-trip", "final", value.value)
        // Every frame lands at offset 0 and the previous ones stay: the word duplicates.
        assertEquals(TextFieldValue("tiêntiêtietit", TextRange(0)), value.value)
    }

    @Test fun anNfcNormalisingCallerBreaksAnNfdComposition() = runComposeUiTest {
        val session = Session()
        val value = area(TextFieldValue(""), session) { TextFieldValue(nfc(it.text), it.selection, it.composition) }
        val frames = VietnameseImeWords.first { it.word == "tiếng" }.frames.map { Normalizer.normalize(it, Normalizer.Form.NFD) }
        for (frame in frames) send(session, listOf(ImeOp.Compose(frame)))
        send(session, listOf(ImeOp.Commit(frames.last() + " ")))
        record("nfc-caller", "final", value.value)
        // NFC shortens “tie\u0302” to “tiê” under an NFD-sized composition, so frames pile up.
        assertEquals(TextFieldValue("tiêtiêntiêngtiếngtiếng ", TextRange(23)), value.value)
    }

    @Test fun themeChangeDuringCompositionKeepsTheSession() = runComposeUiTest {
        val session = Session()
        val dark = mutableStateOf(false)
        setContent {
            InterceptPlatformTextInput(session.interceptor) {
                VinkTheme(VinkPreferences(theme = if (dark.value) ThemePreference.Dark else ThemePreference.Light), systemDark = false) {
                    InteractionSpecimen("ime")
                }
            }
        }
        val area = onNodeWithTag("ime-area")
        area.performClick()
        waitForIdle()
        area.performTextInputSelection(TextRange(IME_SEED.length))
        waitForIdle()
        send(session, listOf(ImeOp.Commit("\n\n")))
        for (frame in listOf("t", "th", "tho", "thơ")) send(session, listOf(ImeOp.Compose(frame)))
        runOnUiThread { dark.value = true }
        waitForIdle()
        onNodeWithTag("ime-probe").assertTextContains("«thơ»", substring = true)
        send(session, listOf(ImeOp.Commit("thơ")))
        area.holds(TextFieldValue("$IME_SEED\n\nthơ", TextRange(IME_SEED.length + 5)))
        assertEquals(1, session.starts, "theme change does not restart input")
        onNodeWithTag("ime-log").assertTextContains("#8 chốt vùng soạn", substring = true)
    }
}
