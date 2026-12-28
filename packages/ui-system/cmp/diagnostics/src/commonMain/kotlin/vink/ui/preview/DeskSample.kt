package vink.ui.preview

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.autoSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import vink.ui.*

private enum class Status(val label: String) {
    All("Tất cả"), Private("Chỉ mình tôi"), Waiting("Chờ duyệt"), Rejected("Không được duyệt"), Hidden("Đã ẩn"),
}

internal data class Counts(val endorsements: Int?, val comments: Int?, val views: Int)

// #1421: `made` is the first publication, or the creation of work never made public; `edited`
// is a later save.
private data class DeskWork(
    val id: String, val title: String, val made: String, val excerpt: String,
    val status: Status? = null, val counts: Counts? = null,
    val edited: String? = null, val genre: String? = null,
)

// Tab membership is a fixture fact about publication history, independent of today's visibility.
private val published = listOf(
    DeskWork("street", VinkFixture.TITLE.removePrefix("[Mẫu] "), "Đăng 05/12", VinkFixture.READING, Status.Waiting, Counts(17, 3, 1204), edited = "Sửa 18/12", genre = "Tản văn"),
    DeskWork("morning", "Buổi sáng có tiếng chổi tre", "Đăng 02/12", "Tiếng chổi đi trước ánh sáng một quãng. Ai dậy muộn chỉ còn thấy mặt đường sạch.", counts = Counts(8, 1, 73), genre = "Tản văn"),
    DeskWork("kettle", "Cái ấm sứt vòi", "Đăng 12/11", "Ông bảo ấm sứt vòi thì rót chậm, mà rót chậm thì khách ngồi lâu.", Status.Private, Counts(null, null, 402), edited = "Sửa 20/11", genre = "Truyện ngắn"),
    DeskWork("alley", "Ngõ chiều mưa", "Đăng 18/11", "Mưa khẽ chạm vào ô cửa nhỏ\nMột dòng còn đợi nét mực khô", counts = Counts(0, 0, 2), genre = "Thơ"),
    DeskWork("water", "Người đàn bà đi qua ba mùa nước nổi", "Đăng 28/10", "Nước lên từ đêm. Sáng ra, chiếc xuồng đã nằm ngang bậu cửa.", Status.Hidden, Counts(1234, 12500, 1200000), edited = "Sửa 02/11", genre = "Truyện ngắn"),
)
private val drafts = listOf(
    DeskWork("market", "Chợ Đồng Xuân lúc bốn giờ", "Tạo 16/12", "Đèn vàng treo thấp. Người khuân hàng đi ngang nhau mà không chạm, như đã tập từ nhiều năm.", edited = "Sửa hôm qua"),
    DeskWork("letter", "Thư gửi con đường cũ", "Tạo 10/12", "Đường còn nhớ dấu chân tôi\nhay chỉ nhớ những ngày mưa", Status.Rejected, edited = "Sửa 3 ngày trước"),
    DeskWork("untitled", "Bản nháp mới", "Tạo 12/12", ""),
)

@Composable
internal fun DeskSample(scenario: String, navigate: (String) -> Unit, report: (String) -> Unit) {
    var draft by rememberSaveable { mutableStateOf(false) }
    var sheet by rememberSaveable { mutableStateOf(false) }
    var filter by rememberSaveable { mutableStateOf(Status.All) }
    var alphabetical by rememberSaveable { mutableStateOf(false) }
    var searching by rememberSaveable { mutableStateOf(scenario == "no-results") }
    var query by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue()) }
    var term by rememberSaveable { mutableStateOf("") }
    // Opened by the reader, not by the scenario: only then does the keyboard come up.
    // The saver copies the value, so the focus lost while the screen is removed cannot change what was saved.
    var typing by rememberSaveable(stateSaver = autoSaver()) { mutableStateOf(false) }
    val searchFocus = remember { FocusRequester() }
    val toolsFocus = remember { FocusRequester() }
    val log = LocalPreviewLog.current
    val activeTerm = if (searching) term else ""
    val works = if (draft) drafts else published.filter {
        (filter == Status.All || it.status == filter) && fold(it.title).contains(fold(activeTerm))
    }
    val items = if (!draft && alphabetical) works.sortedBy { fold(it.title) } else works
    val write = { navigate("#screen.editor/default") }
    val clear = {
        term = ""
        query = TextFieldValue()
        filter = Status.All
        report("Mẫu · Đã xóa tìm kiếm; không gọi dịch vụ.")
        log("screen → clear search (sample)")
    }
    if (searching) {
        val focusOnEntry = remember { typing }
        Row(verticalAlignment = Alignment.CenterVertically) {
            VinkIconButton(IconName.ArrowBack, "Về Bàn viết", { searching = false })
            UnderlineField("Tìm theo tên", query, {
                query = it
                if (it.text.isEmpty()) term = ""
            }, Modifier.focusRequester(searchFocus).onFocusChanged { typing = it.isFocused }, search = { term = query.text.trim() })
        }
        LaunchedEffect(Unit) { if (focusOnEntry) searchFocus.requestFocus() }
    } else {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            VinkHeading("Bàn viết", HeadingLevel.H1, Modifier.weight(1f), TypeRole.PageTitle)
            if (!draft && scenario !in listOf("empty", "auth-required", "forbidden")) {
                VinkIconButton(IconName.Search, "Tìm", { typing = true; searching = true })
            }
        }
    }
    when (scenario) {
        "auth-required" -> {
            Column(Modifier.fillMaxWidth().padding(vertical = 48.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                VinkIcon(IconName.LockOutline, tint = LocalVink.current.colors[ColorRole.Primary])
                VinkButton("Đăng nhập để viết", { navigate("#screen.me/auth-required") }, leading = IconName.Login)
            }
            return
        }
        "empty" -> { ArtworkEmptyState(EmptyArtwork.FirstDraft, "Chưa có tác phẩm nào", "Viết", write); return }
        "no-results" -> { ArtworkEmptyState(EmptyArtwork.NoResults, "Không tìm thấy kết quả", "Xóa tìm kiếm", clear); return }
        "loading" -> { VinkSkeleton(shape = SkeletonShape.Card); return }
        "forbidden" -> { VinkStatePanel(PanelContent.fromProblem(Problem.fallback(ProblemKind.Forbidden)), {}); return }
        "error" -> {
            VinkInlineNotice(Tone.Error, "Chưa tải được tác phẩm", action = RecoveryAction(RecoveryIntent.Retry, "Thử lại"),
                onRecover = { log("screen → retry (sample)") })
            return
        }
        "refresh" -> SampleStatus("Đang làm mới…")
        "uncertain" -> SampleStatus("Cần kiểm tra trước khi gửi lại.")
    }
    if (!searching) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            val tabs = listOf("Đã đăng ${published.size}", "Bản nháp ${drafts.size}")
            for ((index, label) in tabs.withIndex()) {
                val selected = draft == (index == 1)
                Column(Modifier.weight(1f).selectable(selected, role = Role.Tab) { draft = index == 1 }) {
                    Box(Modifier.heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) {
                        VinkText(label, role = TypeRole.Label, tone = if (selected) TextTone.Primary else TextTone.Muted)
                    }
                    if (selected) Spacer(Modifier.height(3.dp).fillMaxWidth(.8f).background(LocalVink.current.colors[ColorRole.Primary]))
                }
            }
            if (!draft) VinkIconButton(IconName.FilterList, "Lọc và sắp xếp",
                { sheet = true }, Modifier.focusRequester(toolsFocus))
        }
        VinkDivider(decorative = true)
        if (!draft && filter != Status.All) VinkFilterChip(filter.label, true, { filter = Status.All })
    }
    if (items.isEmpty()) {
        ArtworkEmptyState(EmptyArtwork.NoResults, "Không tìm thấy kết quả", "Xóa tìm kiếm", clear)
    } else {
        BoxWithConstraints(Modifier.fillMaxWidth().semantics { stateDescription = "Chỉ bạn thấy danh sách này." }) {
            val viewport = minOf(maxHeight, 680.dp)
            key(draft, activeTerm, filter, alphabetical) {
                Column(Modifier.heightIn(max = viewport).verticalScroll(rememberScrollState()).padding(bottom = 96.dp)) {
                    for ((index, item) in items.withIndex()) {
                        if (index > 0) VinkDivider(decorative = true)
                        val row = if (scenario == "long" && index == 0) item.copy(title = VinkFixture.LONG_TITLE) else item
                        DeskRow(row, draft, index == 0, activeTerm, navigate)
                    }
                }
            }
            if (!searching) Box(Modifier.align(Alignment.BottomEnd).padding(bottom = 12.dp)) {
                VinkButton("Viết", write, leading = IconName.EditOutline)
            }
        }
    }
    if (!draft) VinkDialog(sheet, "Trạng thái", { sheet = false },
        kind = DialogKind.Sheet, dismiss = DismissPolicy.EscapeAndOutside, returnFocus = toolsFocus,
        content = {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Status.entries.forEach { s -> VinkFilterChip(s.label, s == filter, { filter = s }) }
            }
            VinkHeading("Sắp xếp", HeadingLevel.H2, role = TypeRole.Section)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                VinkFilterChip("Mới nhất", !alphabetical, { alphabetical = false })
                VinkFilterChip("Tên A–Z", alphabetical, { alphabetical = true })
            }
        },
    ) { VinkButton("Xong", { sheet = false }, leading = IconName.Check) }
}

@Composable
private fun DeskRow(work: DeskWork, draft: Boolean, first: Boolean, term: String, navigate: (String) -> Unit) {
    val theme = LocalVink.current
    val target = if (draft) "#draft/${work.id}" else "#screen.reader/${work.id}"
    Column(Modifier.fillMaxWidth().clickable(onClickLabel = "Mở ${work.title}") { navigate(target) }
        .padding(top = if (first) 8.dp else 20.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (work.status == Status.Private) VinkIcon(IconName.LockOutline, Modifier.padding(end = 4.dp), size = IconSize.Small)
            val main = theme.colors[ColorRole.OnSurface]
            Text(buildAnnotatedString {
                if (work.status == Status.Private || work.status == Status.Hidden) append("${work.status.label} · ")
                work.genre?.let { append("$it · ") }
                withStyle(SpanStyle(color = main)) { append(work.made) }
                work.edited?.let { append(" · $it") }
            }, style = theme.text(TypeRole.Caption.role), color = theme.colors[ColorRole.OnSurfaceVariant])
        }
        // Fixture titles are NFC. Use the same accent-insensitive match as the search.
        val needle = fold(term)
        val start = fold(work.title).indexOf(needle)
        val highlight = theme.colors[ColorRole.PrimaryContainer]
        val ink = theme.colors[ColorRole.OnPrimaryContainer]
        Text(buildAnnotatedString {
            append(work.title)
            if (needle.isNotEmpty() && start >= 0) addStyle(SpanStyle(color = ink, background = highlight), start, start + needle.length)
        }, Modifier.semantics { heading() }, style = theme.text(VinkTextRoles.CardTitle), color = theme.colors[ColorRole.OnSurface])
        if (work.excerpt.isNotEmpty()) Text(work.excerpt, maxLines = 2, overflow = TextOverflow.Ellipsis,
            style = theme.text(VinkTextRoles.CardExcerpt), color = theme.colors[ColorRole.OnSurface])
        ReviewStrip(work, draft, navigate)
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween,
            itemVerticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.heightIn(min = 48.dp).clickable(role = Role.Button) { navigate("#screen.editor/dirty/${work.id}") }
                .semantics { contentDescription = "Sửa ${work.title}" }.padding(end = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                VinkIcon(IconName.EditOutline, size = IconSize.Small, tint = theme.colors[ColorRole.Primary])
                VinkText("Sửa", role = TypeRole.Label, tone = TextTone.Primary)
            }
            work.counts?.let { WorkCounts(it, Modifier.weight(1f)) }
        }
    }
}

@Composable
private fun ReviewStrip(work: DeskWork, draft: Boolean, navigate: (String) -> Unit) {
    val (label, icon, fill) = when (work.status) {
        Status.Waiting -> Triple(if (draft) "Đang chờ duyệt" else "Bản sửa đang chờ duyệt", IconName.Schedule, ColorRole.SecondaryContainer)
        Status.Rejected -> Triple("Không được duyệt", IconName.InfoOutline, ColorRole.TertiaryContainer)
        Status.Hidden -> Triple("Đang ẩn khỏi Khám phá và hồ sơ", IconName.InfoOutline, ColorRole.SurfaceContainerHigh)
        else -> return
    }
    val action = if (work.status == Status.Rejected) "Xem lý do" else "Xem kiểm duyệt"
    val detail = when (work.status) {
        Status.Waiting -> if (draft) null else "Người đọc vẫn thấy bản đang đăng."
        Status.Rejected -> "Sửa rồi gửi lại được."
        Status.Hidden -> "Chỉ bạn thấy."
    }
    val theme = LocalVink.current
    val ink = theme.colors[when (fill) {
        ColorRole.SecondaryContainer -> ColorRole.OnSecondaryContainer
        ColorRole.TertiaryContainer -> ColorRole.OnTertiaryContainer
        else -> ColorRole.OnSurface
    }]
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).background(theme.colors[fill])
        .clickable(role = Role.Button, onClickLabel = "$action ${work.title}") { navigate("#review/${work.id}") }
        .semantics { if (detail != null) stateDescription = detail }
        .padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        VinkIcon(icon, size = IconSize.Small, tint = ink)
        Text(label, Modifier.weight(1f), color = ink, style = theme.text(VinkTextRoles.Label))
        VinkIcon(IconName.ArrowForward, size = IconSize.Small, tint = ink)
    }
}

@Composable
internal fun WorkCounts(counts: Counts, modifier: Modifier = Modifier) {
    val ink = LocalVink.current.colors[ColorRole.OnSurfaceVariant]
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(14.dp, Alignment.End)) {
        @Composable fun stat(value: Int?, unit: String, icon: IconName) {
            if (value == null) return
            Row(Modifier.clearAndSetSemantics { contentDescription = "$value $unit" },
                horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                VinkIcon(icon, size = IconSize.Small, tint = ink)
                Text(CountFact.Known(value.toLong()).text.orEmpty(), color = ink,
                    style = LocalVink.current.text(VinkTextRoles.Label).copy(fontWeight = FontWeight.Normal))
            }
        }
        stat(counts.endorsements, "Thấm", IconName.PenFlight)
        stat(counts.comments, "nhận xét", IconName.ChatBubbleOutline)
        stat(counts.views, "lượt xem", IconName.VisibilityOutline)
    }
}
