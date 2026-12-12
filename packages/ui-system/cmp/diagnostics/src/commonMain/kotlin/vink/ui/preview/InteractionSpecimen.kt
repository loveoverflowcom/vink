package vink.ui.preview

import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import vink.ui.*

/** Native interaction recipe; state is synthetic, never a product form or persistence adapter. */
@Composable
fun InteractionSpecimen(scenario: String) {
    if (scenario == "ime") ImeSpecimen() else FormSpecimen(scenario)
}

/** Two stanzas [Mẫu]; “hương” in the second stanza is decomposed (NFD) on purpose. */
const val IME_SEED: String = "Đường về qua ngõ nhỏ\nMưa thưa trên mái ngói\n\nGió đưa hu\u031Bo\u031Bng ổi chín\nAi gọi tên ai đó"

/**
 * Vietnamese IME recipe (#1056): one controlled poem area and a readout of what the field holds,
 * so a person typing on a real keyboard can tell a composition update from a commit.
 */
@Composable
private fun ImeSpecimen() {
    var value by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(IME_SEED)) }
    var events by remember { mutableStateOf(listOf<String>()) }
    var count by remember { mutableIntStateOf(0) }
    var open by remember { mutableStateOf(false) }
    val area = remember { FocusRequester() }
    val close = remember { FocusRequester() }
    VinkStack {
        VinkText("Mẫu gõ tiếng Việt · không lưu hoặc gửi dữ liệu", tone = TextTone.Muted)
        VinkTextArea("Khổ thơ thử bộ gõ [Mẫu]", value, { next ->
            imeEvent(value, next)?.let {
                count++
                events = (events + "#$count $it").takeLast(4)
            }
            value = next
        }, rows = 6, inputModifier = Modifier.focusRequester(area).testTag("ime-area"))
        VinkText(describeIme(value), role = TypeRole.Caption, modifier = Modifier.testTag("ime-probe"))
        VinkText(events.ifEmpty { listOf("Chưa có thay đổi") }.joinToString("\n"), role = TypeRole.Caption,
            tone = TextTone.Muted, modifier = Modifier.testTag("ime-log"))
        VinkButton("Mở bảng chen ngang [Mẫu]", { open = true }, Modifier.testTag("ime-overlay"), variant = ButtonVariant.Tonal)
        VinkDialog(open, "Bảng chen ngang [Mẫu]", { open = false }, Modifier.testTag("ime-panel"),
            initialFocus = close, returnFocus = area, mainFocus = area) {
            VinkButton("Đóng, quay lại vùng gõ", { open = false }, Modifier.focusRequester(close).testTag("ime-close"))
        }
    }
}

@Composable
private fun FormSpecimen(scenario: String) {
    val log = LocalPreviewLog.current
    val layer = remember { OverlayLayer() }
    var reason by remember { mutableStateOf(CloseReason.Dismiss) }
    var text by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue("Tiếng Việt [Mẫu]")) }
    var query by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue("Thơ")) }
    var selected by remember { mutableStateOf(false) }
    var submissions by remember { mutableIntStateOf(0) }
    val trigger = remember { FocusRequester() }
    val input = remember { FocusRequester() }
    val next = remember { FocusRequester() }
    val safe = remember { FocusRequester() }
    val close: (CloseReason) -> Unit = {
        reason = it
        layer.close("interaction", it)
        log("interaction → ${it.id}")
    }
    VinkStack {
        VinkText("Mẫu tương tác · không lưu hoặc gửi dữ liệu", tone = TextTone.Muted)
        VinkTextField("Tên bản thảo tiếng Việt có dấu", text, { text = it },
            inputModifier = Modifier.focusRequester(input).testTag("interaction-title"),
            imeAction = ImeAction.Next, onImeAction = { next.requestFocus() })
        VinkSearchField("Tìm tác phẩm", query, { query = it },
            inputModifier = Modifier.focusRequester(next).testTag("interaction-search"),
            onSubmit = { submissions++; log("interaction → tìm ($submissions)") })
        VinkText("Đã tìm $submissions lần", modifier = Modifier.testTag("interaction-count"))
        VinkFilterChip("Thơ và những câu chuyện tiếng Việt", selected, { selected = it }, Modifier.testTag("interaction-chip"))
        VinkButton("Mở bảng nhập [Mẫu]", {
            reason = CloseReason.Dismiss
            layer.open("interaction")
        }, Modifier.focusRequester(trigger).testTag("interaction-trigger"))
        VinkDialog(
            layer.isOpen("interaction"), "Bản thảo đang viết [Mẫu]", {
                close(if (it == DismissReason.Outside) CloseReason.Outside else CloseReason.Escape)
            }, Modifier.testTag("interaction-panel"),
            kind = if (scenario == "sheet") DialogKind.Sheet else DialogKind.Dialog,
            dismiss = if (scenario == "explicit") DismissPolicy.Explicit else DismissPolicy.EscapeAndOutside,
            closeReason = reason, initialFocus = safe, returnFocus = trigger, mainFocus = input,
            content = {
                VinkTextArea("Nội dung chưa lưu [Mẫu]", text, { text = it }, rows = 3,
                    imeAction = ImeAction.Done, onImeAction = { close(CloseReason.Dismiss) })
                VinkButton("Chuyển vùng [Mẫu]", { close(CloseReason.Navigate) }, variant = ButtonVariant.Text)
                if (scenario == "sheet") repeat(4) {
                    VinkText("[Mẫu] Nội dung dài để kiểm cuộn: tiếng Việt, đoạn văn và khổ thơ vẫn giữ nguyên.")
                }
            },
        ) {
            VinkButton("Giữ chữ và đóng", { close(CloseReason.Dismiss) },
                Modifier.focusRequester(safe).testTag("interaction-close"))
        }
    }
}
