package vink.ui.preview

import kotlin.test.Test
import kotlin.test.assertEquals

class MatchRangesTest {
    private fun marked(text: String, query: String) = matchRanges(text, query).map { text.substring(it) }

    @Test
    fun wordsMatchWithoutCaseOrMarksAndKeepTheWrittenLetters() {
        assertEquals(listOf("Đường", "về"), marked("Đường về nhà", "duong ve"))
        assertEquals(listOf("Mưa"), marked("Mưa trên phố cũ", "MƯA"))
        assertEquals(emptyList(), marked("Chiều mưa", "nắng"))
        assertEquals(emptyList(), marked("Chiều mưa", "  "))
        assertEquals(emptyList(), marked("", "mưa"))
    }

    @Test
    fun decomposedTextKeepsItsCombiningMarksInsideTheMark() {
        // The same case as `highlight_spans` in the Web search.
        assertEquals(listOf("Mu\u031ba", "pho\u0302\u0301"), marked("Mu\u031ba pho\u0302\u0301", "mua ua pho"))
    }
}
