package vink.ui.preview

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.text.input.*
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import vink.ui.*

/** Only the opening ATX block of the sample, never a derived list label or a later heading. */
internal data class OpeningTitle(val start: Int, val textStart: Int, val end: Int, val name: String)

private val openingMarker = Regex("""\A(?:[ \t]*(?:\r\n|\n|\r))* {0,3}(#)(?:[ \t]+|(?=\r|\n|$))""")
private val closingMarker = Regex("""(?:^|[ \t]+)#+[ \t]*$""")

internal fun openingTitle(source: String): OpeningTitle? {
    val match = openingMarker.find(source) ?: return null
    val start = match.groups[1]!!.range.first
    val textStart = match.range.last + 1
    val end = source.indexOfAny(charArrayOf('\n', '\r'), textStart).takeIf { it >= 0 } ?: source.length
    return OpeningTitle(start, textStart, end, source.substring(textStart, end).replace(closingMarker, "").trim())
}

/** A resting marker keeps its two characters but takes no room: invisible, and too small for a pixel. */
private val RestingMarker = SpanStyle(color = Color.Transparent, fontSize = 0.01.sp, letterSpacing = 0.sp)

/**
 * Draws the opening heading at title size and hides its marker while the caret is elsewhere. The
 * characters stay in the text, so drawn and stored offsets are the same: Compose on iOS places a
 * tapped caret by the drawn text and would land inside a word if the marker were taken out.
 */
internal class PaperPresentation(
    private val focused: Boolean,
    private val caret: Int,
    private val composition: TextRange?,
    private val style: TextStyle,
) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val title = openingTitle(text.text) ?: return TransformedText(text, OffsetMapping.Identity)
        val inTitle = focused && caret in title.start..title.end
        val composing = composition != null && composition.max >= title.start && composition.min <= title.end
        val resting = !inTitle && !composing
        val display = buildAnnotatedString {
            append(text)
            if (title.textStart < title.end) {
                addStyle(style.toSpanStyle(), title.textStart, title.end)
                // The paragraph ends before the line break. Compose then draws the caret after the title's last
                // word on the line below, but a tap there still lands in the title; with the break inside,
                // iOS would put it at the start of the body.
                addStyle(style.toParagraphStyle(), title.start, title.end)
            }
            if (resting) addStyle(RestingMarker, title.start, title.textStart)
        }
        return TransformedText(display, OffsetMapping.Identity)
    }
}

internal fun TextFieldValue.insertMarkup(before: String, after: String = ""): TextFieldValue {
    if (composition != null) return this
    val start = selection.min
    val end = selection.max
    val marked = before + text.substring(start, end) + after
    return TextFieldValue(text.replaceRange(start, end, marked), TextRange(start + before.length, end + before.length))
}

@Composable
internal fun EditorPaper(value: TextFieldValue, focus: FocusRequester, modifier: Modifier, change: (TextFieldValue) -> Unit) {
    var focused by remember { mutableStateOf(false) }
    val vink = LocalVink.current
    val titleStyle = vink.text(VinkTextRoles.Headline)
    val presentation = remember(focused, value.selection.end, value.composition, titleStyle) {
        PaperPresentation(focused, value.selection.end, value.composition, titleStyle)
    }
    BasicTextField(
        value, change,
        modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { focused = it.isFocused }
            .semantics { contentDescription = "Nội dung bài viết" },
        textStyle = vink.text(VinkTextRoles.Reading).copy(color = vink.colors[ColorRole.OnSurface]),
        visualTransformation = presentation,
        // The words stay as the author typed them, as on Web. iOS would otherwise swap in a pending
        // suggestion when a button is pressed: its Telex edits plain text and never sets a composition.
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
        cursorBrush = SolidColor(vink.colors[ColorRole.Primary]),
        decorationBox = { field ->
            Box {
                if (value.text.isEmpty()) VinkText("# Tiêu đề bài viết", role = TypeRole.Reading, tone = TextTone.Muted)
                field()
            }
        },
    )
}

@Composable
internal fun FormatBar(value: TextFieldValue, apply: (TextFieldValue) -> Unit) {
    VinkDivider(decorative = true)
    val enabled = value.composition == null
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
        fun wrap(prefix: String, suffix: String = "") = apply(value.insertMarkup(prefix, suffix))
        @Composable fun mark(label: String, glyph: String, onClick: () -> Unit) {
            TextButton(onClick, Modifier.width(48.dp).heightIn(min = 48.dp)
                .semantics { contentDescription = label }, enabled = enabled,
                contentPadding = PaddingValues(4.dp)) {
                Text(glyph, style = LocalVink.current.text(VinkTextRoles.Section),
                    fontStyle = if (glyph == "I") FontStyle.Italic else FontStyle.Normal,
                    fontWeight = if (glyph == "B") FontWeight.Bold else FontWeight.Normal)
            }
        }
        mark("Tiêu đề mục", "H") { wrap("## ") }
        mark("Đậm", "B") { wrap("**", "**") }
        mark("Nghiêng", "I") { wrap("*", "*") }
        mark("Trích dẫn", "”") { wrap("> ") }
        val state = if (enabled) ActionState.Enabled else ActionState.Disabled(null)
        VinkIconButton(IconName.OpenInNew, "Liên kết", { wrap("[", "]()") }, state = state)
        VinkIconButton(IconName.Image, "Ảnh", { wrap("![", "]()") }, state = state)
    }
}
