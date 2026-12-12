package vink.ui.preview

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import kotlin.test.*
import vink.ui.nfc

class ImeReplayTest {
    @Test fun wordsAndCasesAreWellFormedVietnameseSamples() {
        VietnameseImeWords.forEach { word ->
            assertEquals(nfc(word.word), word.word, "${word.word} is NFC")
            // A frame only grows by one letter or swaps the last letters for marked ones.
            word.frames.zipWithNext().forEach { (a, b) -> assertTrue(b.length in a.length..a.length + 1, "$a → $b") }
        }
        assertEquals(VietnameseImeCases.size, VietnameseImeCases.map { it.id }.toSet().size)
        VietnameseImeCases.forEach { case -> assertTrue(case.batches.isNotEmpty(), case.id) }
        // A hand-written caret past the text would be clamped silently by TextFieldValue.
        assertFails { ImeCase("past-end", "", "khổ", 3, listOf(listOf(ImeOp.Finish)), "khổ", 4) }
    }

    @Test fun nfdSamplesAreTheDecomposedFormOfTheirNfcText() {
        assertEquals("Gió đưa hương ổi", nfc(NFD_LINE))
        assertNotEquals(nfc(NFD_LINE), NFD_LINE)
        assertEquals(22, NFD_LINE.length)
        assertNotEquals(nfc(IME_SEED), IME_SEED, "the seed keeps one decomposed word")
        assertTrue("\n\n" in IME_SEED, "the seed has a stanza break")
    }

    @Test fun keysFollowTheDeliveryShape() {
        val tho = VietnameseImeWords.first { it.word == "thơ" }
        assertEquals(
            listOf(listOf(ImeOp.Compose("t")), listOf(ImeOp.Compose("th")), listOf(ImeOp.Compose("tho")), listOf(ImeOp.Compose("thơ")), listOf(ImeOp.Commit("thơ "))),
            tho.keys(ImeDelivery.Composing),
        )
        assertEquals(
            listOf(listOf(ImeOp.Commit("t")), listOf(ImeOp.DeleteBefore(1), ImeOp.Commit("th")), listOf(ImeOp.DeleteBefore(2), ImeOp.Commit("tho")),
                listOf(ImeOp.DeleteBefore(3), ImeOp.Commit("thơ")), listOf(ImeOp.Commit(" "))),
            tho.keys(ImeDelivery.Replace),
        )
        assertFails { ImeWord("thơ", "thow", "tho", listOf("t", "th", "tho", "thơ")) }
        assertFails { ImeWord("thơ", "thow", "tho7", listOf("t", "th", "tho", "thờ")) }
    }

    @Test fun readoutSeparatesCompositionFromCommitAndShowsUnicodeForm() {
        val composing = TextFieldValue("khổ tiê", TextRange(7), TextRange(4, 7))
        assertEquals("Độ dài 7 · chọn 7–7 · đang soạn 4–7 «tiê» · NFC", describeIme(composing))
        assertEquals("Độ dài 8 · chọn 8–8 · không soạn · có dấu tổ hợp (chưa NFC)", describeIme(TextFieldValue("tie\u0302\u0301ng ", TextRange(8))))
        val committed = TextFieldValue("khổ tiên ", TextRange(9))
        assertEquals("soạn «tiê»", imeEvent(TextFieldValue("khổ ", TextRange(4)), composing))
        assertEquals("chốt, chữ đổi", imeEvent(composing, committed))
        assertEquals("chốt vùng soạn", imeEvent(composing, composing.copy(composition = null)))
        assertEquals("sửa chữ, không vùng soạn", imeEvent(committed, TextFieldValue("khổ tiên", TextRange(8))))
        assertEquals("chọn 0–3", imeEvent(committed, committed.copy(selection = TextRange(0, 3))))
        assertNull(imeEvent(committed, committed))
    }
}
