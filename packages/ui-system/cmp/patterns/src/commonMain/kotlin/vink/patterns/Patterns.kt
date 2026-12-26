package vink.patterns

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.TextFieldValue
import vink.ui.*

/** Vink view facts only. Adapters own authority, transport, profiles and request identity. */
data class Author(val name: String, val key: String?, val publishedAt: String)
data class DraftSummary(val title: String, val version: Long, val updatedAt: String, val href: String)
data class Feedback(val id: String, val person: Person, val text: String, val context: String, val href: String)
/** `Unspecified` has no label: the host heading names the form and the field label repeats it. */
enum class FeedbackIntent(val label: String?) {
    Unspecified(null), Sharing("Chỉ chia sẻ"), Impressions("Muốn nghe cảm nhận"), Technique("Xin góp ý kỹ thuật")
}

fun participants(items: List<Feedback>): List<Person> = items.map { it.person }.filter { !it.key.isNullOrEmpty() }.distinctBy { it.key }

private fun date(timestamp: String): String {
    val parts = timestamp.take(10).split('-')
    return if (parts.size == 3) "${parts[2]}/${parts[1]}/${parts[0]}" else timestamp
}

@Composable
fun WorkByline(author: Author, narrow: Boolean, size: AvatarSize = AvatarSize.Feed) {
    VinkAuthorByline(author.name, author.key, size = size, narrow = narrow, meta = listOf("${date(author.publishedAt)} (UTC)"))
}

/** One focus stop for the title and its supporting facts. No invented profile destination. */
@Composable
private fun LiteraryRow(
    title: String,
    href: String,
    action: String,
    onNavigate: (String) -> Unit,
    tone: SurfaceTone = SurfaceTone.Content,
    details: @Composable () -> Unit,
) {
    val target = safeHref(href)
    val shape = RoundedCornerShape(VinkDimens.RadiusXl)
    var focused by remember { mutableStateOf(false) }
    val link = if (target == null) Modifier else Modifier
        .clip(shape)
        .onFocusChanged { focused = it.isFocused }
        .clickable(role = Role.Button, onClickLabel = action) { onNavigate(target) }
        .then(if (focused) Modifier.border(VinkDimens.SizeFocusRing, LocalVink.current.colors[ColorRole.FocusRing], shape) else Modifier)
    VinkSurface(Modifier.fillMaxWidth().then(link), tone, Radius.Xl) {
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
            VinkHeading(title, HeadingLevel.H2, role = TypeRole.Title)
            details()
        }
    }
}

@Composable
fun WorkCard(
    title: String, author: Author, href: String, onNavigate: (String) -> Unit, narrow: Boolean,
    excerpt: String? = null,
) {
    LiteraryRow(title, href, "Đọc tác phẩm", onNavigate) {
        if (!excerpt.isNullOrBlank()) VinkText(excerpt, role = TypeRole.Excerpt)
        Box(Modifier.padding(top = VinkDimens.Space2)) {
            WorkByline(author, narrow, AvatarSize.List)
        }
    }
}

@Composable
fun ReaderHeader(title: String, author: Author, narrow: Boolean) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
        VinkHeading(title, HeadingLevel.H1, role = if (narrow) TypeRole.Headline else TypeRole.Display)
        VinkAuthorByline(
            author.name, author.key, size = AvatarSize.Reader, narrow = narrow,
            meta = listOf("${date(author.publishedAt)} (UTC)"),
        )
    }
}

@Composable
fun DraftResume(draft: DraftSummary, onNavigate: (String) -> Unit) {
    LiteraryRow(draft.title, draft.href, "Viết tiếp", onNavigate, SurfaceTone.Primary) {
        VinkText(
            "Phiên bản ${draft.version} · Cập nhật ${date(draft.updatedAt)} UTC",
            role = TypeRole.Caption,
        )
        // A visible affordance for the same target, never a second, nested button.
        if (safeHref(draft.href) != null) {
            val colors = LocalVink.current.colors
            Row(
                Modifier.padding(top = VinkDimens.Space3)
                    .background(colors[ColorRole.ActionPrimaryContainer], RoundedCornerShape(VinkDimens.RadiusXl))
                    .padding(horizontal = VinkDimens.Space6, vertical = VinkDimens.Space3),
                horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val ink = colors[ColorRole.ActionPrimaryContent]
                VinkIcon(IconName.Edit, tint = ink)
                androidx.compose.material3.Text("Viết tiếp", color = ink, style = LocalVink.current.text(VinkTextRoles.Label))
            }
        }
    }
}

@Composable
fun EditorToolbar(status: String, actions: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
        if (status.isNotBlank()) VinkText(status, role = TypeRole.Caption, tone = TextTone.Muted)
        VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.High, Radius.Xl, Space.S2) {
            FlowRow(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2, Alignment.End),
                verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            ) { actions() }
        }
    }
}

@Composable
fun ParticipantSummary(items: List<Feedback>) {
    val people = participants(items)
    Row(horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2), verticalAlignment = Alignment.CenterVertically) {
        if (people.size > 1) VinkAvatarGroup(people, "Người góp ý")
        VinkText(if (items.isEmpty()) "Mời một lời góp ý đầu tiên" else "${items.size} nhận xét", role = TypeRole.Caption, tone = TextTone.Muted)
    }
}

@Composable
fun FeedbackItem(item: Feedback, onNavigate: (String) -> Unit) {
    VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Content, Radius.Xl) {
        Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
            VinkAuthorByline(item.person.name.orEmpty(), item.person.key, size = AvatarSize.Medium)
            VinkText(item.text)
            VinkLink(item.context, item.href, onNavigate)
        }
    }
}

@Composable
fun FeedbackThread(items: List<Feedback>, onNavigate: (String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4)) {
        ParticipantSummary(items)
        items.forEach { item -> key(item.id) { FeedbackItem(item, onNavigate) } }
    }
}

/** Controlled TextFieldValue retains selection/composition through host updates and errors. */
@Composable
fun FeedbackComposer(
    intent: FeedbackIntent, value: TextFieldValue, onInput: (TextFieldValue) -> Unit,
    state: ActionState, onSubmit: () -> Unit, commentsClosed: Boolean = false,
    onCancel: (() -> Unit)? = null, inputModifier: Modifier = Modifier,
) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
        intent.label?.let { VinkText(it, role = TypeRole.Label) }
        VinkTextArea(
            if (intent == FeedbackIntent.Technique) "Góp ý kỹ thuật có ngữ cảnh" else "Nhận xét của bạn",
            value, onInput, rows = 2, placeholder = "Chia sẻ cảm nhận của bạn…",
            inputModifier = inputModifier.semantics { stateDescription = "Nhận xét hiện công khai sau khi được duyệt." },
        )
        val submitState = when {
            state is ActionState.Pending -> state
            commentsClosed -> ActionState.Disabled("Tác giả đã tắt bình luận.")
            state != ActionState.Enabled -> state
            value.composition != null || value.text.isBlank() -> ActionState.Disabled(null)
            else -> state
        }
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            if (onCancel != null) VinkButton("Hủy", onCancel, variant = ButtonVariant.Text,
                state = if (state is ActionState.Pending || value.composition != null) ActionState.Disabled(null) else ActionState.Enabled)
            VinkButton("Gửi", onSubmit, state = submitState, leading = IconName.Send)
        }
    }
}

/** Authorized display facts; no HTTP, actor lookup or write authority in this library. */
data class DiscussionComment(val id: String, val author: Author, val body: String, val status: String? = null, val context: DiscussionContext? = null, val canReply: Boolean = false, val canRemove: Boolean = false)
sealed interface DiscussionContext {
    data object Root : DiscussionContext
    data class Reply(val name: String, val href: String?) : DiscussionContext
    data object Unavailable : DiscussionContext
}
data class DiscussionThreadFacts(val rootId: String, val root: DiscussionComment?, val replies: List<DiscussionComment>)

/** Context does not add an indentation level. Callers retain draft/request scope. */
@Composable
fun DiscussionThread(facts: DiscussionThreadFacts, onReply: (String) -> Unit, onRemove: (String) -> Unit, onNavigate: (String) -> Unit, actionState: ActionState = ActionState.Enabled) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
        if (facts.root == null) VinkText("Bình luận gốc không còn hiển thị.", tone = TextTone.Muted)
        else key(facts.root.id) { DiscussionCommentContent(facts.root, onReply, onRemove, onNavigate, actionState) }
        Column(Modifier.padding(start = VinkDimens.Space3), verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
            facts.replies.forEach { comment -> key(comment.id) { DiscussionCommentContent(comment, onReply, onRemove, onNavigate, actionState) } }
        }
    }
}

@Composable
@OptIn(ExperimentalLayoutApi::class)
private fun DiscussionCommentContent(comment: DiscussionComment, onReply: (String) -> Unit, onRemove: (String) -> Unit, onNavigate: (String) -> Unit, state: ActionState) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            WorkByline(comment.author, narrow = true, size = AvatarSize.Medium)
            comment.status?.let { VinkText(it, role = TypeRole.Label) }
        }
        when (val context = comment.context) {
            DiscussionContext.Root -> Unit
            DiscussionContext.Unavailable -> VinkText("Bình luận được trả lời không còn hiển thị", role = TypeRole.Caption)
            is DiscussionContext.Reply -> {
                val target = context.href?.let(::safeHref)
                val link = if (target == null) Modifier else Modifier.heightIn(min = 48.dp)
                    .clickable(role = Role.Button) { onNavigate(target) }
                Row(link.semantics(mergeDescendants = true) { contentDescription = "Đang trả lời ${context.name}" },
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    VinkIcon(IconName.Reply, size = IconSize.Small)
                    VinkText(context.name, role = TypeRole.Caption, tone = TextTone.Muted)
                }
            }
            null -> Unit
        }
        VinkText(comment.body, role = TypeRole.Excerpt)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
            if (comment.canReply) VinkButton("Trả lời", { onReply(comment.id) }, variant = ButtonVariant.Text, leading = IconName.Reply)
            if (comment.canRemove) VinkButton("Gỡ nhận xét của tôi", { onRemove(comment.id) }, variant = ButtonVariant.Text, state = state, leading = IconName.DeleteOutline)
        }
        VinkDivider()
    }
}

@Composable
fun RecentFeedback(items: List<Feedback>, onNavigate: (String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4)) {
        VinkHeading("Nhận xét", HeadingLevel.H2, role = TypeRole.LargeTitle)
        FeedbackThread(items, onNavigate)
    }
}

/** What a literary endorsement (LVE #73) is about; copy only, the App's core decides. */
enum class EndorsementKind(val id: String) {
    /** One published revision of a work: “Thấm”. */
    Work("work"),

    /** A root comment or a flat reply, each its own target: “Ưng” (heart; renamed 20/11/2026, #359). */
    Comment("comment"),
    ;

    val copy: ToggleCopy
        get() = when (this) {
            Work -> ToggleCopy(
                "Thấm", "Bỏ Thấm", countUnit = "lượt Thấm",
                pendingOn = "Đang gửi Thấm…", pendingOff = "Đang bỏ Thấm…",
                failed = "Không thể Thấm lúc này.", unknown = "Chưa rõ bạn đã Thấm chưa.",
            )
            Comment -> ToggleCopy(
                "Ưng", "Bỏ Ưng", countUnit = "lượt Ưng",
                pendingOn = "Đang gửi Ưng…", pendingOff = "Đang bỏ Ưng…",
                failed = "Không thể Ưng lúc này.", unknown = "Chưa rõ bạn đã Ưng chưa.",
            )
        }

    /** Decorative glyph for a confirmed selection: Pen Flight for “Thấm”, outline/filled heart for “Ưng”. */
    fun icon(selected: Boolean): IconName = when (this) {
        Work -> IconName.PenFlight
        Comment -> if (selected) IconName.Heart else IconName.HeartOutline
    }

    /** Visible text, never hover-only; no login control is implied (no auth authority yet). */
    fun reason(block: EndorsementBlock): String = when (block) {
        EndorsementBlock.OwnContent -> if (this == Work) "Bạn không thể tự Thấm tác phẩm của mình." else "Bạn không thể tự Ưng nhận xét của mình."
        EndorsementBlock.NotPermitted -> if (this == Work) "Tài khoản này chưa thể Thấm." else "Tài khoản này chưa thể Ưng."
        EndorsementBlock.SignedOut -> if (this == Work) "Cần đăng nhập để Thấm." else "Cần đăng nhập để Ưng."
        EndorsementBlock.Unavailable -> if (this == Work) "Không thể Thấm lúc này." else "Tạm chưa thể Ưng."
    }
}

/** Why the viewer cannot endorse here, as the adapter learned it; advisory, writes decide again. */
enum class EndorsementBlock { OwnContent, NotPermitted, SignedOut, Unavailable }

/** View facts an adapter projects from summary/own-state reads and its own command reducer. */
data class EndorsementFacts(
    val value: ToggleValue = ToggleValue.Unknown,
    val phase: TogglePhase = TogglePhase.Idle,
    /** Public count of this target only; never summed into a root or work. */
    val count: CountFact = CountFact.Hidden,
    val block: EndorsementBlock? = null,
)

/**
 * The endorsement control for one target. A press emits the desired selection; the adapter owns
 * `command_key`, `expected_order`, session fencing and late answers. CHOICE-07 A: Pen Flight R2 for
 * “Thấm”; “Ưng” shows an outline heart until the confirmed value is on.
 */
@Composable
fun EndorsementAction(
    kind: EndorsementKind,
    facts: EndorsementFacts,
    onSet: (Boolean) -> Unit,
    onRecover: (RecoveryIntent) -> Unit,
    modifier: Modifier = Modifier,
    surface: ActionSurface = ActionSurface.Standard,
) {
    VinkToggleAction(
        copy = kind.copy,
        value = facts.value,
        onSet = onSet,
        onRecover = onRecover,
        modifier = modifier,
        phase = facts.phase,
        count = facts.count,
        blocked = facts.block?.let(kind::reason),
        icon = kind.icon(selected = false),
        surface = surface,
        selectedIcon = kind.icon(selected = true),
    )
}
