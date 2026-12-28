package vink.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.key.*
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import vink.ui.*

private enum class Prompt(val label: String) {
    Submit("Gửi duyệt"), Leave("Lưu trước khi rời đi?"), Conflict("Bài đã được sửa ở nơi khác"),
    Options("Tùy chọn"), Remove("Xóa tác phẩm"),
}

/** The host installs OS Back without bringing Activity into commonMain. */
val LocalEditorBack = staticCompositionLocalOf<@Composable (() -> Unit) -> Unit> { {} }

internal data class SampleSubmission(val source: String, val form: String, val topics: List<String>, val publishIntent: Boolean)

/** The format bar ends the screen it is given; only a page that scrolls gives the paper a height of its own. */
private fun Modifier.paperHeight() = layout { measurable, constraints ->
    val paper = measurable.measure(if (constraints.hasBoundedHeight) constraints else constraints.copy(maxHeight = 760.dp.roundToPx()))
    layout(paper.width, paper.height) { paper.place(0, 0) }
}

@Composable
internal fun EditorSample(scenario: String, navigate: (String) -> Unit) {
    val initial = when (scenario) {
        "default" -> ""
        "long" -> "# ${VinkFixture.LONG_TITLE}\n\n${VinkFixture.READING}"
        else -> "# Chợ Đồng Xuân lúc bốn giờ\n\nĐèn vàng treo thấp. Người khuân hàng đi ngang nhau mà không chạm, như đã tập từ nhiều năm.\n\nTôi đứng cạnh sạp rau thơm, nghe mùi húng quế ướt."
    }
    var paper by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(initial))
    }
    // Only an in-memory sample checkpoint. Never a server receipt.
    var checkpoint by rememberSaveable { mutableStateOf<String?>(if (scenario == "default") "" else null) }
    var failed by rememberSaveable { mutableStateOf(scenario == "error") }
    var conflict by rememberSaveable { mutableStateOf(scenario == "conflict") }
    var missing by rememberSaveable { mutableStateOf(false) }
    var note by rememberSaveable { mutableStateOf("") }
    var prompt by rememberSaveable { mutableStateOf(if (conflict) Prompt.Conflict else null) }
    var form by rememberSaveable { mutableStateOf("Tản văn") }
    var topics by rememberSaveable { mutableStateOf(listOf("Đô thị", "Ký ức")) }
    val field = remember { FocusRequester() }
    val log = LocalPreviewLog.current
    val dirty = paper.text != checkpoint
    val composing = paper.composition != null
    val blocked = scenario == "pending" || scenario == "uncertain"
    val named = !openingTitle(paper.text)?.name.isNullOrBlank()
    fun leave() = navigate("#screen.desk/default")
    fun back() {
        if (dirty || composing) prompt = Prompt.Leave else leave()
    }
    // A touch keyboard composes the last word until a space: an action ends it and keeps the text.
    fun settle() {
        if (composing) paper = paper.copy(composition = null)
    }
    fun save(exit: Boolean = false, overwrite: Boolean = false) {
        if (blocked) return
        settle()
        if (conflict && !overwrite) {
            prompt = Prompt.Conflict
            return
        }
        checkpoint = paper.text
        conflict = false
        failed = false
        prompt = null
        note = "Mẫu · Đã lưu"
        log(if (overwrite) "editor → overwrite (sample)" else "editor → save (sample)")
        if (exit) leave()
    }
    fun change(next: TextFieldValue) {
        if (next.text != paper.text) note = ""
        paper = next
        if (!openingTitle(next.text)?.name.isNullOrBlank()) missing = false
    }
    fun submit(request: SampleSubmission) {
        if (blocked || !request.publishIntent || request.source != paper.text || !named) return
        log("editor → submit public (sample) · ${request.form} · ${request.topics.size} chủ đề")
        prompt = null
        note = "Mẫu · Gửi duyệt"
    }
    // A known conflict still requires a decision on return from the background.
    val activeHost = LocalMotionActive.current
    LaunchedEffect(activeHost) {
        if (activeHost && conflict && prompt == null) prompt = Prompt.Conflict
    }
    if (prompt == null) LocalEditorBack.current { back() }
    Column(Modifier.fillMaxWidth().paperHeight().onPreviewKeyEvent {
        if (it.type == KeyEventType.KeyDown && it.key == Key.Escape && !composing) { back(); true } else false
    }) {
        EditorActions(
            paper.text.isNotBlank(), dirty, blocked, ::back,
            { settle(); if (!named) missing = true else if (conflict) prompt = Prompt.Conflict else prompt = Prompt.Submit },
            { save() }, { prompt = Prompt.Options },
        )
        when {
            missing -> EditorAlert("Cần tiêu đề để gửi", "Thêm", IconName.Add, !blocked) {
                if (!missing || blocked) return@EditorAlert
                val title = openingTitle(paper.text)
                if (title == null) {
                    change(TextFieldValue("# \n" + paper.text, TextRange(2)))
                } else {
                    // Finish the body word even when the empty heading only needs a caret move.
                    val atTitle = paper.copy(selection = TextRange(title.textStart), composition = null)
                    change(if (title.textStart == title.start + 1) atTitle.insertMarkup(" ") else atTitle)
                }
                missing = false
                field.requestFocus()
            }
            failed -> EditorAlert("Chưa lưu được", "Thử lại", IconName.Refresh, !blocked) { save() }
            conflict && prompt == null -> EditorAlert("Bài đã được sửa ở nơi khác", "Xem", IconName.InfoOutline, true) { prompt = Prompt.Conflict }
            scenario == "pending" -> SampleStatus("Đang lưu…")
            scenario == "uncertain" -> SampleStatus("Chưa rõ kết quả, cần đối chiếu trước khi lưu lại.")
            note.isNotBlank() -> SampleStatus(note)
        }
        EditorPaper(paper, field, Modifier.weight(1f).padding(vertical = 8.dp), ::change)
        FormatBar(paper) { change(it); field.requestFocus() }
    }

    val active = prompt
    val enabled = if (blocked) ActionState.Disabled(null) else ActionState.Enabled
    VinkDialog(
        open = active != null, title = active?.label.orEmpty(), onDismiss = { prompt = null },
        kind = if (active == Prompt.Submit || active == Prompt.Options) DialogKind.Sheet else DialogKind.Dialog,
        returnFocus = field,
        modifier = if (active == Prompt.Submit) Modifier.semantics {
            stateDescription = "Chỉ mình bạn thấy cho đến khi bài được duyệt."
        } else Modifier,
        content = {
            when (active) {
                Prompt.Submit -> {
                    VinkHeading("Dạng bài", HeadingLevel.H2, role = TypeRole.Section)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (kind in listOf("Thơ", "Truyện ngắn", "Tản văn", "Nhật ký")) {
                            VinkFilterChip(kind, form == kind, { form = kind })
                        }
                    }
                    VinkHeading("Chủ đề", HeadingLevel.H2, role = TypeRole.Section)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (topic in listOf("Đô thị", "Ký ức", "Gia đình", "Mưa", "Tuổi trẻ", "Quê nhà")) {
                            VinkFilterChip(topic, topic in topics, { add ->
                                topics = if (add) topics + topic else topics - topic
                            }, state = if (topic !in topics && topics.size >= 3) ActionState.Disabled(null) else ActionState.Enabled)
                        }
                    }
                    VinkButton("Gửi duyệt", { submit(SampleSubmission(paper.text, form, topics, publishIntent = true)) },
                        Modifier.fillMaxWidth(), state = enabled, leading = IconName.Send)
                }
                Prompt.Leave -> {
                    VinkButton("Lưu và rời đi", { save(exit = true) }, Modifier.fillMaxWidth(), state = enabled, leading = IconName.Save)
                    VinkButton("Bỏ thay đổi", {
                        change(TextFieldValue(checkpoint ?: initial))
                        prompt = null
                        missing = false
                        leave()
                    }, Modifier.fillMaxWidth(), ButtonVariant.Danger, leading = IconName.DeleteOutline)
                }
                Prompt.Conflict -> {
                    VinkText("Lưu đè sẽ thay bản đó.")
                    VinkButton("Ở lại viết", { prompt = null }, Modifier.fillMaxWidth(), leading = IconName.EditOutline)
                    VinkButton("Lưu đè", { save(overwrite = true) }, Modifier.fillMaxWidth(), ButtonVariant.Danger, enabled, IconName.Save)
                }
                Prompt.Options -> {
                    VinkButton("Lịch sử sáng tác", { prompt = null; navigate("#history") }, variant = ButtonVariant.Text, leading = IconName.History)
                    VinkButton("Xóa tác phẩm", { prompt = Prompt.Remove }, variant = ButtonVariant.DangerText, leading = IconName.DeleteOutline)
                }
                Prompt.Remove -> {
                    VinkText("Không thể hoàn tác")
                    VinkButton("Xóa", { prompt = null; log("editor → remove intent (sample)") }, variant = ButtonVariant.Danger, leading = IconName.DeleteOutline)
                }
                null -> Unit
            }
        },
        actions = {
            if (active != Prompt.Conflict) {
                val stay = active == Prompt.Leave
                VinkButton(if (stay) "Ở lại viết" else "Hủy", { prompt = null }, variant = ButtonVariant.Text, leading = if (stay) IconName.EditOutline else null)
            }
        },
    )
}

@Composable
private fun EditorActions(
    hasText: Boolean, dirty: Boolean, blocked: Boolean,
    back: () -> Unit, submit: () -> Unit, save: () -> Unit, options: () -> Unit,
) {
    val enabled = if (blocked) ActionState.Disabled(null) else ActionState.Enabled
    val saveState = if (dirty) enabled else ActionState.Disabled(null)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val compact = maxWidth < (if (hasText) 260 + 93 * LocalDensity.current.fontScale else 136 + 30 * LocalDensity.current.fontScale).dp
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            VinkIconButton(IconName.ArrowBack, "Về Bàn viết", back)
            Spacer(Modifier.weight(1f))
            if (hasText) {
                if (compact) VinkIconButton(IconName.Send, "Gửi duyệt", submit, state = enabled)
                else VinkButton("Gửi duyệt", submit, variant = ButtonVariant.Text, state = enabled, leading = IconName.Send)
            }
            if (compact) {
                val colors = LocalVink.current.colors
                val fill = if (dirty) ColorRole.ActionPrimaryContainer else ColorRole.ActionTonalContainer
                val ink = if (dirty) ColorRole.ActionPrimaryContent else ColorRole.ActionTonalContent
                Box(Modifier.size(48.dp).clip(CircleShape).background(colors[fill])
                    .clickable(enabled = saveState == ActionState.Enabled, role = Role.Button, onClick = save),
                    contentAlignment = Alignment.Center) {
                    VinkIcon(IconName.Save, label = "Lưu", size = IconSize.Small, tint = colors[ink])
                }
            } else {
                VinkButton("Lưu", save, variant = if (dirty) ButtonVariant.Filled else ButtonVariant.Tonal, state = saveState, leading = IconName.Save)
            }
            if (hasText) VinkIconButton(IconName.MoreVert, "Tùy chọn", options)
        }
    }
}

@Composable
private fun EditorAlert(text: String, action: String, icon: IconName, enabled: Boolean, onPress: () -> Unit) {
    val colors = LocalVink.current.colors
    FlowRow(Modifier.fillMaxWidth().background(colors[ColorRole.ErrorContainer]).padding(horizontal = 8.dp),
        horizontalArrangement = Arrangement.SpaceBetween, itemVerticalAlignment = Alignment.CenterVertically) {
        VinkText(text, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, TypeRole.Label)
        val modifier = if (icon == IconName.Add) Modifier.semantics { contentDescription = "Thêm tiêu đề" } else Modifier
        VinkButton(action, onPress, modifier, ButtonVariant.Text,
            if (enabled) ActionState.Enabled else ActionState.Disabled(null), icon)
    }
}
