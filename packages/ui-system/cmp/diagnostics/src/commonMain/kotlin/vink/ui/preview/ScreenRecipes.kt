package vink.ui.preview

import androidx.compose.runtime.saveable.rememberSaveable

import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.TextFieldValue
import vink.ui.*
import vink.patterns.*

/** Sample consumer. Fixtures never enter app adapters or the patterns library. */
@Composable
fun ScreenRecipe(id: String, scenario: String, accountChoice: MutableState<ThemePreference>? = null) {
    var body by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(VinkFixture.READING)) }
    var title by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(if (scenario == "long") VinkFixture.LONG_TITLE else VinkFixture.TITLE.removePrefix("[Mẫu] "))) }
    var query by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue("")) }
    var message by remember { mutableStateOf("") }
    val log = LocalPreviewLog.current
    val navigate: (String) -> Unit = { message = "Mẫu · Đích $it"; log("screen → $it (sample)") }
    val state = when (scenario) {
        "pending" -> ActionState.Pending("Mẫu · Đang chờ phản hồi")
        "auth-required" -> ActionState.Disabled("Cần đăng nhập; mẫu không có dịch vụ xác thực.")
        "uncertain" -> ActionState.Disabled("Chưa rõ kết quả; cần đối chiếu trước khi gửi thêm.")
        else -> ActionState.Enabled
    }
    val author = Author(if (scenario == "long") VinkFixture.COMBINING else "Nguyễn Thị Ánh Tuyết", "screen-author", "2026-11-02T02:00:00Z")
    val draft = DraftSummary(title.text, 7, "2026-11-02T02:00:00Z", "#screen.editor/dirty")
    val comments = listOf(Feedback("feedback-01", Person("screen-commenter", "Lê Mai"), VinkFixture.BODY, title.text, "#screen.reader/feedback"))
    val submit = { message = "Mẫu · Intent gửi nhận xét, chưa gửi hoặc lưu."; log("feedback → submit intent (sample)") }
    val measure = if (id == "screen.reader" || id == "composition.feedback") VinkDimens.Measure else VinkDimens.SizePageColumn
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier.widthIn(max = measure).fillMaxWidth().testTag("screen:$id:$scenario"),
            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4),
        ) {
            val artworkScreen = id in listOf("screen.explore", "screen.desk")
            if (artworkScreen) {
                VinkHeading(if (id == "screen.explore") "Khám phá" else "Bàn viết", HeadingLevel.H1, role = TypeRole.LargeTitle)
                // One input call site across region and theme changes; no IME remount for artwork.
                VinkSearchField(
                    if (id == "screen.explore") "Tìm tác phẩm" else "Tìm bản thảo", query, { query = it },
                    onSubmit = { message = "Mẫu · Không truy vấn dịch vụ." },
                )
            }
            if (artworkScreen && scenario in listOf("empty", "no-results")) {
                val noResults = scenario == "no-results"
                val desk = id == "screen.desk"
                val artwork = if (noResults) EmptyArtwork.NoResults else if (desk) EmptyArtwork.FirstDraft else EmptyArtwork.NoPublicWorks
                val text = if (noResults) {
                    if (desk) "Chưa có tác phẩm trong kết quả này." else "Chưa có tác phẩm phù hợp."
                } else if (desk) "Một trang dành riêng cho những điều bạn muốn viết." else "Chưa có tác phẩm công khai."
                val label = if (noResults) "Xóa tìm kiếm" else if (desk) "Viết bản thảo đầu tiên" else "Bắt đầu viết"
                ArtworkEmptyState(artwork, text, label) {
                    if (noResults) {
                        query = TextFieldValue("")
                        message = "Mẫu · Đã xóa tìm kiếm; không gọi dịch vụ."
                        log("screen → clear search (sample)")
                    } else navigate("#screen.editor/dirty")
                }
            } else if (id == "screen.reader" && scenario in listOf("loading", "error")) {
                ReaderRegion(scenario, title.text, author, navigate)
            } else if (scenario == "loading") {
                VinkText("Đang tải…")
                VinkSkeleton(shape = SkeletonShape.Card)
            } else if (scenario in listOf("empty", "no-results", "not-found", "auth-required", "forbidden") && id !in listOf("composition.feedback", "screen.me")) {
                val panel = when (scenario) {
                    "empty" -> (PanelContent.empty(EmptyKind.FirstUse, "Mẫu · empty", "Chưa có dữ liệu.") as PanelContent.Result.Ok).content
                    "no-results" -> (PanelContent.empty(EmptyKind.NoResults, "Mẫu · no-results", "Thử tìm trong danh sách đã tải.") as PanelContent.Result.Ok).content
                    else -> PanelContent.fromProblem(Problem.fallback(when (scenario) {
                        "auth-required" -> ProblemKind.AuthRequired
                        "forbidden" -> ProblemKind.Forbidden
                        else -> ProblemKind.NotFound
                    }))
                }
                VinkStatePanel(panel, {})
            } else {
                when (scenario) {
                    "error" -> VinkInlineNotice(Tone.Error, "Chưa tải/lưu được. Chữ đang viết được giữ nguyên; hãy thử lại.")
                    "conflict" -> VinkInlineNotice(Tone.Warning, "Phiên bản đã đổi. Giữ chữ trên trang để đối chiếu, chưa xác nhận lưu.")
                    "uncertain" -> VinkInlineNotice(Tone.Warning, "Chưa rõ kết quả. Đối chiếu trước khi gửi thêm; không tự gửi lại.")
                    "refresh" -> VinkInlineNotice(Tone.Info, "Đang tải lại. Nội dung đã tải vẫn còn trên trang.")
                }
                BoxWithConstraints {
                    val narrow = WindowClass.fromDp(maxWidth.value.toDouble()) == WindowClass.Compact
                    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4)) {
                        when (id) {
                            "screen.explore" -> {
                                WorkCard(
                                    title.text, author, "#screen.reader/default", navigate, narrow,
                                    excerpt = VinkFixture.READING.substringBefore("\n\n"),
                                )
                                VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Tertiary, Radius.Xl) {
                                    FlowRow(
                                        Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
                                    ) {
                                        VinkText("Một nơi bạn nhớ", Modifier.align(Alignment.CenterVertically), TypeRole.Section)
                                        VinkButton("Bắt đầu viết", { navigate("#screen.editor/dirty") }, leading = IconName.Edit)
                                    }
                                }
                                VinkListEnd()
                            }
                            "screen.reader" -> {
                                ReaderBack(navigate)
                                ReaderHeader(title.text, author, narrow)
                                ReadingBody(narrow)
                                if (scenario == "feedback") {
                                    DiscussionSurface(narrow) {
                                        VinkHeading("Nhận xét", HeadingLevel.H2, role = TypeRole.Section)
                                        FeedbackThread(comments, navigate)
                                        FeedbackComposer(FeedbackIntent.Impressions, body, { body = it }, state, submit)
                                    }
                                }
                            }
                            "screen.desk" -> {
                                VinkHeading("Bản nháp gần đây", HeadingLevel.H2, role = TypeRole.Section)
                                DraftResume(draft, navigate)
                            }
                            "screen.editor" -> {
                                VinkHeading("Bản nháp", HeadingLevel.H1, role = TypeRole.LargeTitle)
                                EditorToolbar(if (scenario == "dirty") "Có thay đổi chưa lưu" else "") {
                                    VinkButton("Xem trước", {
                                        message = "Mẫu · Đã yêu cầu xem trước."
                                        log("editor → preview (sample)")
                                    }, variant = ButtonVariant.Text, leading = IconName.VisibilityOutline)
                                    VinkButton("Lưu nháp", {
                                        message = "Mẫu · Chỉ ghi intent, chưa lưu lên máy chủ."
                                        log("editor → save intent (sample)")
                                    }, state = state)
                                }
                                VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Base, Radius.Xl, if (narrow) Space.S2 else Space.S6) {
                                    VinkContainer {
                                        Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
                                            VinkTextField("Tiêu đề", title, { next ->
                                                if (next.text.length <= 200) {
                                                    // Keep IME composition intact. A line break pasted into the
                                                    // single-line title occupies the same UTF-16 selection slot.
                                                    title = if (next.composition != null) next else next.copy(
                                                        text = next.text.replace('\n', ' ').replace('\r', ' '),
                                                    )
                                                }
                                            }, variant = FieldVariant.Writing)
                                            VinkTextArea("Nội dung", body, { body = it }, variant = FieldVariant.Writing)
                                        }
                                    }
                                }
                            }
                            "screen.me" -> AccountSample(scenario, accountChoice)
                            else -> DiscussionSurface(narrow) {
                                RecentFeedback(comments, navigate)
                                if (scenario.startsWith("discussion-")) {
                                    val sampleAuthor = Author("[Mẫu] Lan Anh", null, "2026-11-03T08:00:00Z")
                                    val root = DiscussionComment("sample-root", sampleAuthor, VinkFixture.READING, canReply = true)
                                    val replies = listOf(
                                        DiscussionComment("sample-reply", sampleAuthor, VinkFixture.READING, context = DiscussionContext.Root, canReply = true),
                                        DiscussionComment("sample-context", sampleAuthor, VinkFixture.READING, context = DiscussionContext.Reply("[Mẫu] Lan Anh", "#comment-sample-reply"), canReply = true),
                                        DiscussionComment("sample-unavailable", sampleAuthor, VinkFixture.READING, context = DiscussionContext.Unavailable, canReply = true),
                                    )
                                    DiscussionThread(DiscussionThreadFacts(root.id, if (scenario == "discussion-anchor") null else root, replies), { log("feedback → reply intent (sample)") }, { log("feedback → remove intent (sample)") }, navigate)
                                }
                                FeedbackComposer(if (scenario.startsWith("sharing")) FeedbackIntent.Sharing else if (scenario == "technique") FeedbackIntent.Technique else FeedbackIntent.Impressions, body, { body = it }, state, submit, commentsClosed = scenario == "sharing-closed")
                            }
                        }
                    }
                }
                if (scenario == "error") VinkButton("Thử lại", { message = "Mẫu · Đã yêu cầu tải lại; không gọi dịch vụ."; log("screen → retry (sample)") })
            }
            val result = remember { BringIntoViewRequester() }
            VinkText(
                message,
                Modifier.testTag("sample-result").bringIntoViewRequester(result)
                    .semantics { liveRegion = LiveRegionMode.Polite },
                role = TypeRole.Caption,
            )
            LaunchedEffect(message) {
                // An action at the bottom of the visible area may place its result below the fold.
                if (message.isNotBlank()) result.bringIntoView()
            }
        }
    }
}

/**
 * Reader first load through the real [VinkContentRegion] (#1055): loading shows the skeleton;
 * a failed read keeps one card whose Retry turns Pending in place (same node, same focus). The
 * sample has no service, so "Mẫu · Trả bài" stands in for the response and hands focus to the
 * title only if it was still on the card.
 */
@Composable
private fun ReaderRegion(scenario: String, title: String, author: Author, navigate: (String) -> Unit) {
    val log = LocalPreviewLog.current
    val problem = remember {
        Problem(ProblemKind.Unavailable, "Chưa tải được bài đọc", "Kết nối đang gián đoạn. Bài sẽ hiện khi tải lại được.")
            .withAction(RecoveryIntent.Retry, "Thử lại")!!
    }
    var state by remember(scenario) {
        mutableStateOf(RegionState(Content.Absent, if (scenario == "loading") Phase.Loading() else Phase.Failed(ProblemKind.Unavailable)))
    }
    var pending by remember(scenario) { mutableStateOf<PendingRecovery?>(null) }
    val heading = remember { FocusRequester() }
    ReaderBack(navigate)
    BoxWithConstraints {
        val narrow = WindowClass.fromDp(maxWidth.value.toDouble()) == WindowClass.Compact
        VinkContentRegion(
            state, "Bài đọc",
            onRecover = { intent ->
                if (intent == RecoveryIntent.Retry) {
                    pending = PendingRecovery(intent, "Mẫu · Đang thử lại…")
                    state = RegionState(Content.Absent, Phase.Loading())
                    log("reader → retry intent (sample)")
                }
            },
            problem = problem,
            pending = pending,
            resultFocus = heading,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4)) {
                // A programmatic target for the hand-off; the sample accepts its extra tab stop.
                Box(Modifier.focusRequester(heading).focusable().testTag("reader-heading")) { ReaderHeader(title, author, narrow) }
                ReadingBody(narrow)
            }
        }
    }
    if (pending != null) {
        VinkButton("Mẫu · Trả bài", {
            pending = null
            state = RegionState(Content.Present(), Phase.Idle)
            log("reader → sample response")
        }, Modifier.testTag("reader-sample-response"), variant = ButtonVariant.Text)
    }
}

@Composable
private fun ReaderBack(navigate: (String) -> Unit) {
    VinkIconButton(
        IconName.ArrowBack, "Quay lại Khám phá", { navigate("#screen.explore/default") },
        surface = ActionSurface.Tonal,
    )
}

@Composable
private fun ReadingBody(narrow: Boolean) {
    VinkText(
        VinkFixture.READING,
        Modifier.padding(top = if (narrow) VinkDimens.Space2 else VinkDimens.Space4),
        role = TypeRole.Reading,
    )
}

@Composable
private fun DiscussionSurface(narrow: Boolean, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(if (narrow) VinkDimens.Space4 else VinkDimens.Space6),
        content = content,
    )
}

@Composable
private fun AccountSample(scenario: String, hostChoice: MutableState<ThemePreference>?) {
    val selection: MutableState<ThemePreference> = hostChoice ?: rememberSaveable { mutableStateOf(ThemePreference.System) }
    var choice by selection
    // System follows the host preview (including an explicit outer theme), with no stored preference.
    val theme = if (choice == ThemePreference.System) LocalVink.current.preference else choice
    VinkScope(theme = theme) {
        Column(
            Modifier.fillMaxWidth().background(LocalVink.current.colors[ColorRole.BgPage]),
            verticalArrangement = Arrangement.spacedBy(VinkDimens.SpaceCardGap),
        ) {
            VinkHeading("Tài khoản", HeadingLevel.H1, role = TypeRole.LargeTitle)
            VinkGrid(min = GridMin.Medium, gap = Space.S3) {
                VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Primary, Radius.Xl, Space.S6) {
                    Row(horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space4), verticalAlignment = Alignment.CenterVertically) {
                        VinkAvatar(null, null, size = AvatarSize.Reader, kind = AvatarKind.Account, decorative = true)
                        Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1)) {
                            VinkText("Khách", role = TypeRole.Section)
                            VinkText(if (scenario == "auth-required") "Cần đăng nhập để xem tài khoản." else "Chưa đăng nhập", role = TypeRole.Caption)
                        }
                    }
                }
                VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Content, Radius.Xl) {
                    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
                        VinkHeading("Giao diện", HeadingLevel.H2, role = TypeRole.Section)
                        VinkThemePicker(choice, { choice = it })
                        VinkText("Chỉ áp dụng trong mẫu này.", role = TypeRole.Caption, tone = TextTone.Muted)
                    }
                }
            }
        }
    }
}
