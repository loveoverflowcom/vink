package vink.ui.preview

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.CommitTextCommand
import androidx.compose.ui.text.input.DeleteSurroundingTextCommand
import androidx.compose.ui.text.input.EditCommand
import androidx.compose.ui.text.input.FinishComposingTextCommand
import androidx.compose.ui.text.input.SetComposingRegionCommand
import androidx.compose.ui.text.input.SetComposingTextCommand
import androidx.compose.ui.text.input.SetSelectionCommand
import androidx.compose.ui.text.input.TextFieldValue
import vink.ui.nfc

/**
 * Vietnamese IME replay (#1056). Each [ImeOp] is one call an input method makes on the focused
 * field, named after Android's InputConnection (iOS UITextInput in brackets). A replay drives the
 * real field below the keyboard: it shows how the field handles composition and commit, never
 * how a named keyboard (Gboard, Laban Key, Samsung, iOS) behaves. Synthetic text, no I/O.
 */
sealed interface ImeOp {
    /** `setComposingText(text, 1)` [setMarkedText]: replaces the composing region, or inserts at the selection. */
    data class Compose(val text: String) : ImeOp

    /** `commitText(text, 1)` [insertText]: replaces the composing region or selection and ends composition. */
    data class Commit(val text: String) : ImeOp

    /** `deleteSurroundingText(length, 0)` [deleteBackward × length]. */
    data class DeleteBefore(val length: Int) : ImeOp

    /** `finishComposingText()` [unmarkText]: keeps the text and ends composition. */
    data object Finish : ImeOp

    /** `setComposingRegion(start, end)`: re-attaches composition to existing text, e.g. a word the caret entered. */
    data class Region(val start: Int, val end: Int) : ImeOp

    /** `setSelection(start, end)`. */
    data class Select(val start: Int, val end: Int) : ImeOp
}

/** The Compose edit command the skiko (Desktop/iOS) input session applies for [op]. */
fun ImeOp.toEditCommand(): EditCommand = when (this) {
    is ImeOp.Compose -> SetComposingTextCommand(text, 1)
    is ImeOp.Commit -> CommitTextCommand(text, 1)
    is ImeOp.DeleteBefore -> DeleteSurroundingTextCommand(length, 0)
    ImeOp.Finish -> FinishComposingTextCommand()
    is ImeOp.Region -> SetComposingRegionCommand(start, end)
    is ImeOp.Select -> SetSelectionCommand(start, end)
}

/**
 * A word and the text a Vietnamese keyboard displays after each key. Telex and VNI use different
 * keys but show the same frames, so a replay below the keyboard cannot tell them apart.
 */
data class ImeWord(val word: String, val telex: String, val vni: String, val frames: List<String>) {
    init {
        require(frames.last() == word) { "The last frame is the word" }
        require(frames.size == telex.length && frames.size == vni.length) { "One frame per key" }
    }
}

val VietnameseImeWords: List<ImeWord> = listOf(
    ImeWord("tiếng", "tieengs", "tie6ng1", listOf("t", "ti", "tie", "tiê", "tiên", "tiêng", "tiếng")),
    ImeWord("Việt", "Vieetj", "Vie6t5", listOf("V", "Vi", "Vie", "Viê", "Viêt", "Việt")),
    ImeWord("đường", "dduwowngf", "d9u7o7ng2", listOf("d", "đ", "đu", "đư", "đưo", "đươ", "đươn", "đương", "đường")),
    ImeWord("khổ", "khoor", "kho63", listOf("k", "kh", "kho", "khô", "khổ")),
    ImeWord("thơ", "thow", "tho7", listOf("t", "th", "tho", "thơ")),
)

/** How a keyboard delivers each key. Two shapes seen at the InputConnection boundary. */
enum class ImeDelivery(val label: String) {
    /** Every key replaces the composing region; space commits the word. */
    Composing("Vùng soạn cập nhật theo phím, dấu cách chốt từ"),

    /** No composing region: every key deletes the previous frame and commits the next one. */
    Replace("Không vùng soạn: xóa khung trước rồi chốt khung mới"),
}

/** One batch per key, as an IME wraps each key in beginBatchEdit/endBatchEdit. */
fun ImeWord.keys(delivery: ImeDelivery, frames: List<String> = this.frames, separator: String = " "): List<List<ImeOp>> =
    when (delivery) {
        ImeDelivery.Composing -> frames.map { listOf(ImeOp.Compose(it)) } + listOf(listOf(ImeOp.Commit(frames.last() + separator)))
        ImeDelivery.Replace -> frames.mapIndexed { i, frame ->
            if (i == 0) listOf(ImeOp.Commit(frame)) else listOf(ImeOp.DeleteBefore(frames[i - 1].length), ImeOp.Commit(frame))
        } + listOf(listOf(ImeOp.Commit(separator)))
    }

/**
 * An AC-02 case for the field: [start] state, IME batches, and the [expected] text, selection and
 * composition written out by hand (not computed by the edit processor under test).
 */
data class ImeCase(
    val id: String,
    val label: String,
    val startText: String,
    val startCaret: Int,
    val batches: List<List<ImeOp>>,
    val expectedText: String,
    val expectedCaret: Int,
) {
    // TextFieldValue clamps an out-of-range selection; check the hand-written offsets instead.
    init { require(startCaret in 0..startText.length && expectedCaret in 0..expectedText.length) { "$id: caret outside the text" } }

    val start: TextFieldValue get() = TextFieldValue(startText, TextRange(startCaret))

    /** Committed text with a collapsed caret; composition is null. */
    val expected: TextFieldValue get() = TextFieldValue(expectedText, TextRange(expectedCaret))
}

/** “Gió đưa hương ổi” fully decomposed (NFD): marks follow their base letters; đ has no decomposition. */
const val NFD_LINE: String = "Gio\u0301 đu\u031Ba hu\u031Bo\u031Bng o\u0302\u0309i"

private fun words(delivery: ImeDelivery, vararg word: String): List<List<ImeOp>> =
    word.flatMap { w -> VietnameseImeWords.first { it.word == w }.keys(delivery) }

/** Cases replayed identically through the skiko request (Desktop) and Android InputConnection. */
val VietnameseImeCases: List<ImeCase> = listOf(
    ImeCase(
        "composing-words", "Gõ từng phím có vùng soạn rồi chốt bằng dấu cách",
        "", 0, words(ImeDelivery.Composing, "tiếng", "Việt", "đường"),
        "tiếng Việt đường ", 17,
    ),
    ImeCase(
        "replace-words", "Gõ từng phím không vùng soạn: xóa rồi chốt lại",
        "", 0, words(ImeDelivery.Replace, "tiếng", "Việt", "đường"),
        "tiếng Việt đường ", 17,
    ),
    ImeCase(
        "tone-mid-word", "Thêm dấu nặng giữa từ khi con trỏ nằm trong “Viêt”",
        "Tiếng Viêt", 9,
        listOf(listOf(ImeOp.Region(6, 10), ImeOp.Compose("Việt")), listOf(ImeOp.Finish)),
        "Tiếng Việt", 10,
    ),
    ImeCase(
        "retone-word", "Đổi dấu huyền thành sắc trong từ đã chốt",
        "Tiềng Việt", 5,
        listOf(listOf(ImeOp.Region(0, 5), ImeOp.Compose("Tiếng")), listOf(ImeOp.Finish)),
        "Tiếng Việt", 5,
    ),
    ImeCase(
        "paste-nfc-nfd", "Dán một dòng NFC rồi một dòng NFD qua commitText",
        "Khổ một\n", 8,
        listOf(listOf(ImeOp.Commit("Gió đưa hương ổi\n")), listOf(ImeOp.Commit(NFD_LINE))),
        "Khổ một\nGió đưa hương ổi\n$NFD_LINE", 47,
    ),
    ImeCase(
        "caret-move-insert", "Bộ gõ dời con trỏ vào giữa dòng rồi gõ “mới”",
        "khổ thơ", 7,
        listOf(listOf(ImeOp.Select(4, 4))) + listOf("m", "mo", "mơ", "mơi", "mới").map { listOf(ImeOp.Compose(it)) } +
            listOf(listOf(ImeOp.Commit("mới "))),
        "khổ mới thơ", 8,
    ),
    ImeCase(
        "stanza-break", "Chốt từ, xuống dòng, cách khổ rồi gõ tiếp",
        "", 0,
        words(ImeDelivery.Composing, "khổ").dropLast(1) + listOf(listOf(ImeOp.Finish), listOf(ImeOp.Commit("\n\n"))) +
            words(ImeDelivery.Composing, "thơ").dropLast(1) + listOf(listOf(ImeOp.Finish), listOf(ImeOp.Commit("\n"))),
        "khổ\n\nthơ\n", 9,
    ),
    ImeCase(
        "keyboard-hide-reopen", "Bàn phím đóng giữa từ (chốt “tiê”), mở lại và gắn vùng soạn vào từ cũ",
        "", 0,
        listOf(listOf(ImeOp.Compose("t")), listOf(ImeOp.Compose("ti")), listOf(ImeOp.Compose("tie")), listOf(ImeOp.Compose("tiê")),
            listOf(ImeOp.Finish),
            listOf(ImeOp.Region(0, 3)), listOf(ImeOp.Compose("tiên")), listOf(ImeOp.Compose("tiêng")), listOf(ImeOp.Compose("tiếng")),
            listOf(ImeOp.Finish)),
        "tiếng", 5,
    ),
)

/** What the specimen shows about one field value, so a person can read composition and Unicode form. */
fun describeIme(value: TextFieldValue): String {
    val composition = value.composition
    val composing = if (composition == null) "không soạn" else
        "đang soạn ${composition.start}–${composition.end} «${value.text.substring(composition.start, composition.end)}»"
    val form = if (nfc(value.text) == value.text) "NFC" else "có dấu tổ hợp (chưa NFC)"
    return "Độ dài ${value.text.length} · chọn ${value.selection.start}–${value.selection.end} · $composing · $form"
}

/** Classifies one field change as composition update, commit, plain edit or selection; null if unchanged. */
fun imeEvent(before: TextFieldValue, after: TextFieldValue): String? {
    val composition = after.composition
    return when {
        composition != null -> "soạn «${after.text.substring(composition.start, composition.end)}»"
        before.composition != null -> if (after.text == before.text) "chốt vùng soạn" else "chốt, chữ đổi"
        after.text != before.text -> "sửa chữ, không vùng soạn"
        after.selection != before.selection -> "chọn ${after.selection.start}–${after.selection.end}"
        else -> null
    }
}
