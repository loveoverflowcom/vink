package vink.ui.preview

import androidx.compose.runtime.saveable.rememberSaveable

import androidx.compose.foundation.focusable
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
fun ScreenRecipe(id: String, scenario: String) {
    var body by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(VinkFixture.READING)) }
    var title by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(if (scenario == "long") VinkFixture.LONG_TITLE else VinkFixture.TITLE)) }
    var query by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue("")) }
    var theme by remember { mutableStateOf<String?>("system") }
    var message by remember { mutableStateOf("") }
    val log = LocalPreviewLog.current
    val navigate: (String) -> Unit = { message = "Mẫu · Đích $it"; log("screen → $it (sample)") }
    val state = when (scenario) {
        "pending" -> ActionState.Pending("Mẫu · Đang chờ phản hồi")
        "auth-required" -> ActionState.Disabled("Cần đăng nhập; mẫu không có dịch vụ xác thực.")
        "uncertain" -> ActionState.Disabled("Chưa rõ kết quả; cần đối chiếu trước khi gửi thêm.")
        else -> ActionState.Enabled
    }
    val author = Author(if (scenario == "long") VinkFixture.COMBINING else "[Mẫu] Nguyễn Thị Ánh Tuyết", "screen-author", "2026-11-02T02:00:00Z")
    val draft = DraftSummary(title.text, 7, "2026-11-02T02:00:00Z", "#screen.editor/dirty")
    val comments = listOf(Feedback("feedback-01", Person("screen-commenter", "[Mẫu] Lê Mai"), VinkFixture.BODY, VinkFixture.TITLE, "#screen.reader/feedback"))
    val submit = { message = "Mẫu · Intent gửi nhận xét, chưa gửi hoặc lưu."; log("feedback → submit intent (sample)") }
    Column(Modifier.fillMaxWidth().testTag("screen:$id:$scenario"), verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4)) {
        VinkText("Mẫu · Dữ liệu cố định · Không kết nối dịch vụ", role = TypeRole.Caption, tone = TextTone.Muted)
        val artworkScreen = id in listOf("screen.explore", "screen.desk")
        if (artworkScreen) {
            VinkHeading(if (id == "screen.explore") "Khám phá" else "Bàn viết", HeadingLevel.H1)
            // One input call site across region and theme changes; no IME remount for artwork.
            VinkSearchField("Tìm trong danh sách mẫu", query, { query = it })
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
                val narrow = maxWidth.value < 760
                Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4)) {
                    when (id) {
                        "screen.explore" -> {
                            VinkText("Đọc một câu chuyện, góp một ý hay, rồi viết tiếp.")
                            VinkText("Mẫu · Chỉ tìm title/tác giả trong danh sách đã tải, tối đa 12 ở app.", role = TypeRole.Caption)
                            WorkCard(title.text, author, "#screen.reader/default", navigate, narrow)
                            VinkSurface(tone = SurfaceTone.Primary, radius = Radius.Lg, padding = Space.S6) {
                                Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
                                    VinkHeading("Một nơi bạn nhớ", HeadingLevel.H2, role = TypeRole.Title)
                                    VinkLink("Bắt đầu viết", "#screen.editor/dirty", navigate)
                                }
                            }
                            VinkListEnd()
                        }
                        "screen.reader" -> {
                            VinkLink("← Khám phá", "#screen.explore/default", navigate)
                            ReaderHeader(title.text, author, narrow)
                            VinkText(VinkFixture.READING, role = TypeRole.Reading)
                            if (scenario == "feedback") {
                                FeedbackThread(comments, navigate)
                                FeedbackComposer(FeedbackIntent.Impressions, body, { body = it }, state, submit)
                            }
                        }
                        "screen.desk" -> {
                            DraftResume(draft, navigate)
                            VinkText("Mẫu khối viết tiếp cũ · Không phải bố cục Bàn viết Web hiện tại. Chưa nối tìm kiếm hay phân trang.", role = TypeRole.Caption)
                            VinkLink(draft.title, draft.href, navigate)
                        }
                        "screen.editor" -> {
                            VinkHeading("Bản nháp — mẫu chrome", HeadingLevel.H1, role = TypeRole.Title)
                            EditorToolbar("Mẫu · $scenario · Không kết nối lưu") {
                                VinkButton("Xem trước", { log("editor → preview (sample)") }, variant = ButtonVariant.Text)
                                VinkButton("Lưu nháp", { message = "Mẫu · Chỉ ghi intent, chưa lưu lên máy chủ."; log("editor → save intent (sample)") }, state = state)
                            }
                            VinkTextField("Tiêu đề", title, { if (it.text.length <= 200) title = it })
                            VinkTextArea("Nội dung — controlled specimen", body, { body = it })
                            VinkText("Mẫu không có CodeMirror, backend hay native editor parity. Editor app được kiểm riêng.", role = TypeRole.Caption)
                        }
                        "screen.me" -> {
                            VinkHeading("Tôi", HeadingLevel.H1)
                            VinkAvatar(null, null, kind = AvatarKind.Account)
                            VinkText("Chưa có thông tin tài khoản")
                            VinkText("Vink chưa mở đăng nhập.", tone = TextTone.Muted)
                            VinkRadioGroup("Giao diện", listOf(ChoiceOption("light", "Sáng"), ChoiceOption("dark", "Tối"), ChoiceOption("system", "Hệ thống")), theme, { theme = it })
                        }
                        else -> {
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
        VinkText(message, modifier = Modifier.testTag("sample-result"))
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
    VinkLink("← Khám phá", "#screen.explore/default", navigate)
    BoxWithConstraints {
        val narrow = maxWidth.value < 760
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
                VinkText(VinkFixture.READING, role = TypeRole.Reading)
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
