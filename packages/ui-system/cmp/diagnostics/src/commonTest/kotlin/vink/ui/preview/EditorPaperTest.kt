package vink.ui.preview

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.*
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import kotlin.test.*

class EditorPaperTest {
    @Test fun onlyAnOpeningLevelOneHeadingNamesTheDraft() {
        for (source in listOf("Tên tự suy\n\n# Tên sau", "## Mục", "#không", "    # mã", "> # Trích")) {
            assertNull(openingTitle(source), source)
        }
        assertEquals("", openingTitle("# \nThân")?.name)
        assertEquals("Mùa #2", openingTitle(" \r\n  # Mùa #2 ###\r\nDòng hai")?.name)
    }

    @Test fun theMarkerRestsWithoutLeavingTheTextOrMovingAnOffset() {
        val source = AnnotatedString("\n# Mu\u0300a 🍂\n\n  Đường về")
        fun render(caret: Int, composing: TextRange? = null, focused: Boolean = true) =
            PaperPresentation(focused, caret, composing, TextStyle.Default).filter(source)
        fun hidden(shown: TransformedText) = shown.text.spanStyles.filter { it.item.color == Color.Transparent }.map { it.start to it.end }
        assertEquals(emptyList(), hidden(render(4)), "caret in the title")
        assertEquals(emptyList(), hidden(render(source.length, TextRange(3, 7))), "a word of the title is being composed")
        for (shown in listOf(render(source.length), render(4, focused = false))) {
            assertEquals(listOf(1 to 3), hidden(shown))
            assertEquals(source.text, shown.text.text)
            for (offset in 0..source.length) {
                assertEquals(offset, shown.offsetMapping.originalToTransformed(offset))
                assertEquals(offset, shown.offsetMapping.transformedToOriginal(offset))
            }
        }
        val unnamed = PaperPresentation(true, 6, null, TextStyle.Default).filter(AnnotatedString("# \nThân"))
        assertEquals(listOf(0 to 2), hidden(unnamed))
    }

    @Test fun formattingPreservesSelectedTextAndEndsAComposition() {
        val source = TextFieldValue("Tiếng\n\n  mưa", TextRange(0, 5))
        assertEquals(TextFieldValue("**Tiếng**\n\n  mưa", TextRange(2, 7)), source.insertMarkup("**", "**"))
        val backwards = source.copy(selection = TextRange(5, 0), composition = TextRange(0, 5))
        assertEquals(TextFieldValue("**Tiếng**\n\n  mưa", TextRange(7, 2)), backwards.insertMarkup("**", "**"))
        val composing = TextFieldValue("Tiếng mưa", TextRange(9), TextRange(6, 9))
        assertEquals(TextFieldValue("Tiếng mưa****", TextRange(11)), composing.insertMarkup("**", "**"))
    }
}
