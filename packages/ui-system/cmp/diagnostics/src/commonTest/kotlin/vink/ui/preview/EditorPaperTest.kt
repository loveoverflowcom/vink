package vink.ui.preview

import androidx.compose.ui.text.*
import androidx.compose.ui.text.input.TextFieldValue
import kotlin.test.*

class EditorPaperTest {
    @Test fun onlyAnOpeningLevelOneHeadingNamesTheDraft() {
        for (source in listOf("Tên tự suy\n\n# Tên sau", "## Mục", "#không", "    # mã", "> # Trích")) {
            assertNull(openingTitle(source), source)
        }
        assertEquals("", openingTitle("# \nThân")?.name)
        assertEquals("Mùa #2", openingTitle(" \r\n  # Mùa #2 ###\r\nDòng hai")?.name)
    }

    @Test fun onlyThePrefixCollapsesAndVisibleUtf16OffsetsRoundTrip() {
        val source = AnnotatedString("\n# Mu\u0300a 🍂\n\n  Đường về")
        fun render(caret: Int, composing: TextRange? = null) =
            PaperPresentation(true, caret, composing, TextStyle.Default).filter(source)
        assertEquals(source.text, render(4).text.text)
        assertEquals(source.text, render(source.length, TextRange(3, 7)).text.text)
        val display = render(source.length)
        assertEquals(source.text.replaceFirst("# ", ""), display.text.text)
        with(display.offsetMapping) {
            for (offset in 0..display.text.length) assertEquals(offset, originalToTransformed(transformedToOriginal(offset)))
            for (offset in 3..source.length) assertEquals(offset, transformedToOriginal(originalToTransformed(offset)))
        }
    }

    @Test fun formattingPreservesSelectedTextAndNeverReplacesAComposition() {
        val source = TextFieldValue("Tiếng\n\n  mưa", TextRange(0, 5))
        assertEquals(TextFieldValue("**Tiếng**\n\n  mưa", TextRange(2, 7)), source.insertMarkup("**", "**"))
        val composing = source.copy(composition = TextRange(0, 5))
        assertSame(composing, composing.insertMarkup("**", "**"))
    }
}
