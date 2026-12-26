package vink.ui.preview

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import vink.patterns.*
import vink.ui.*

private const val POEM = """Mưa khẽ chạm vào ô cửa nhỏ
Một dòng còn đợi nét mực khô
Chiều đi chậm qua hàng ngói cũ
Tiếng ai về sáng cả trang thơ

Bà hong tấm áo bên bếp lửa
Khói quấn vào câu chuyện năm xưa
Con mèo ngủ quên trên bậc cửa
Không hay trời đã tạnh cơn mưa"""

private enum class RefreshSample { Initial, NewVersion, Updated, Failed, Hidden }

@Composable
internal fun ReaderSample(scenario: String, navigate: (String) -> Unit, submit: () -> Unit) {
    var member by remember { mutableStateOf(scenario == "feedback") }
    var login by remember { mutableStateOf<String?>(null) }
    var refresh by remember { mutableStateOf(RefreshSample.Initial) }
    var saved by remember { mutableStateOf(false) }
    var endorsed by remember { mutableStateOf(false) }
    val poem = scenario == "feedback"
    val title = when {
        scenario == "long" -> VinkFixture.LONG_TITLE
        poem -> "Ngõ chiều mưa"
        else -> VinkFixture.TITLE.removePrefix("[Mẫu] ")
    }
    val author = Author(if (poem) "Nguyễn Hoài Thương" else "Nguyễn Thị Ánh Tuyết", "screen-author", "2026-12-22")
    if (scenario == "loading" || scenario == "error") {
        ReaderRegion(scenario, title, author, navigate)
        return
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        ReaderBack(navigate)
        if (scenario != "not-found" && refresh != RefreshSample.Hidden) {
            VinkIconButton(IconName.Refresh, "Làm mới", {
                refresh = when (refresh) {
                    RefreshSample.Initial -> RefreshSample.NewVersion
                    RefreshSample.Updated -> RefreshSample.Failed
                    RefreshSample.Failed -> RefreshSample.Hidden
                    else -> refresh
                }
            })
        }
    }
    if (scenario == "not-found" || refresh == RefreshSample.Hidden) {
        Column(Modifier.fillMaxWidth().padding(vertical = 48.dp).semantics { liveRegion = LiveRegionMode.Polite },
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            VinkIcon(if (refresh == RefreshSample.Hidden) IconName.VisibilityOff else IconName.Search)
            VinkHeading(if (refresh == RefreshSample.Hidden) "Nội dung đã được ẩn" else "Không tìm thấy tác phẩm", HeadingLevel.H1, role = TypeRole.Title)
            VinkButton("Khám phá", { navigate("#screen.explore/default") }, variant = ButtonVariant.Tonal, leading = IconName.Explore)
        }
        return
    }
    if (refresh == RefreshSample.NewVersion) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            VinkButton("Có bản mới", { refresh = RefreshSample.Updated }, Modifier.semantics {
                contentDescription = "Xem bản mới của tác phẩm"
                liveRegion = LiveRegionMode.Polite
            }, leading = IconName.Refresh)
        }
    } else if (refresh == RefreshSample.Failed) {
        VinkInlineNotice(Tone.Warning, "Chưa làm mới được", action = RecoveryAction(RecoveryIntent.Retry, "Thử lại"),
            onRecover = { refresh = RefreshSample.Updated })
    }
    BoxWithConstraints { ReaderHeader(title, author, narrow = maxWidth < 600.dp) }
    val body = if (poem) POEM else VinkFixture.READING
    VinkText(if (refresh == RefreshSample.Updated || refresh == RefreshSample.Failed) "$body\n\nĐèn ngõ thắp lên từng chấm nhỏ." else body,
        role = TypeRole.Reading)
    VinkDivider(decorative = true)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (tag in if (poem) listOf("Thơ", "Mùa", "Mưa") else listOf("Tản văn", "Đô thị")) {
            VinkFilterChip(tag, false, { navigate("#tag/${fold(tag)}") })
        }
    }
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        EndorsementAction(EndorsementKind.Work,
            EndorsementFacts(if (endorsed) ToggleValue.On else ToggleValue.Off, count = CountFact.Known(if (endorsed) 25 else 24)),
            { if (member) endorsed = it else login = "Thấm" }, {}, surface = ActionSurface.Tonal)
        VinkToggleAction(ToggleCopy("Lưu", "Bỏ lưu"), if (saved) ToggleValue.On else ToggleValue.Off,
            { if (member) saved = it else login = "lưu bài" }, {}, icon = IconName.BookmarkBorder,
            selectedIcon = IconName.Bookmark, surface = ActionSurface.Tonal)
    }
    VinkHeading("Nhận xét", HeadingLevel.H2, role = TypeRole.Title)
    ThreadSample(scenario, member, { login = "nhận xét" }, navigate, submit)
    VinkDialog(login != null, "Đăng nhập để ${login.orEmpty()}", { login = null },
        kind = DialogKind.Sheet, dismiss = DismissPolicy.EscapeAndOutside, content = {
            // The original action requires a new press after sign-in.
            VinkButton("Dùng mật khẩu", { member = true; login = null }, Modifier.fillMaxWidth(), leading = IconName.Key)
            VinkButton("Dùng mã email", { member = true; login = null }, Modifier.fillMaxWidth(), ButtonVariant.Tonal, leading = IconName.Mail)
            VinkButton("Tạo tài khoản", { navigate("#register"); login = null }, variant = ButtonVariant.Text, leading = IconName.PersonAdd)
        }) { VinkButton("Hủy", { login = null }, variant = ButtonVariant.Text) }
}

@Composable
internal fun ThreadSample(scenario: String, member: Boolean, signIn: () -> Unit, navigate: (String) -> Unit, submit: () -> Unit) {
    var body by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(if (scenario == "feedback" || scenario == "default") "" else VinkFixture.READING))
    }
    val root = DiscussionComment("root", Author("Lê Mai", "mai", "2026-12-23"), "Câu “Con mèo ngủ quên trên bậc cửa” làm mình nhớ nhà ngoại quá.", canReply = true)
    val author = Author("Nguyễn Hoài Thương", "thuong", "2026-12-24")
    val replies = buildList {
        add(DiscussionComment("reply", author, "Cảm ơn bạn. Con mèo có thật, tên là Mướp.",
            context = DiscussionContext.Root, canReply = true))
        add(DiscussionComment("context", root.author, "Vậy mai mình viết cho Mướp một bài.",
            context = DiscussionContext.Reply(author.name, "#comment-reply"), canReply = true))
        if (member && scenario == "feedback") {
            add(DiscussionComment("waiting", Author("Ánh Tuyết", "anhtuyet", "2026-12-24"),
                "Mình cũng nhớ tiếng mưa trên mái bếp.", status = "Chờ duyệt"))
        }
        if (scenario.startsWith("discussion-")) {
            add(DiscussionComment("gone", author, VinkFixture.BODY, context = DiscussionContext.Unavailable))
        }
    }
    var replyTo by rememberSaveable { mutableStateOf<String?>(null) }
    val focus = remember { FocusRequester() }
    val intent = when {
        scenario.startsWith("sharing") -> FeedbackIntent.Sharing
        scenario == "technique" -> FeedbackIntent.Technique
        else -> FeedbackIntent.Unspecified
    }
    val state = when (scenario) {
        "pending" -> ActionState.Pending("Đang gửi…")
        "uncertain" -> ActionState.Disabled("Kiểm tra trước khi gửi lại.")
        "auth-required" -> ActionState.Disabled("Cần đăng nhập")
        else -> ActionState.Enabled
    }
    if (member) {
        replyTo?.let { name ->
            Row(Modifier.semantics(mergeDescendants = true) { contentDescription = "Đang trả lời $name" },
                verticalAlignment = Alignment.CenterVertically) {
                VinkIcon(IconName.Reply, size = IconSize.Small)
                VinkText(name, role = TypeRole.Label)
            }
        }
        FeedbackComposer(intent, body, { body = it }, state, submit, commentsClosed = scenario == "sharing-closed",
            onCancel = { replyTo = null; body = TextFieldValue() }, inputModifier = Modifier.focusRequester(focus))
    } else VinkButton("Viết nhận xét", signIn, variant = ButtonVariant.Tonal, leading = IconName.Edit)
    DiscussionThread(
        DiscussionThreadFacts(root.id, if (scenario == "discussion-anchor") null else root, replies),
        onReply = { id ->
            if (member) {
                replyTo = if (id == root.id) root.author.name else replies.first { it.id == id }.author.name
                focus.requestFocus()
            } else signIn()
        }, onRemove = {}, onNavigate = navigate,
    )
}
