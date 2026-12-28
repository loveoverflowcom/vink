package vink.ui.preview

import androidx.compose.foundation.focusable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import vink.ui.*
import vink.patterns.*

/** Sample consumer. Fixtures never enter app adapters or the patterns library. */
@Composable
fun ScreenRecipe(id: String, scenario: String, accountChoice: MutableState<ThemePreference>? = null) {
    var message by remember { mutableStateOf("") }
    val log = LocalPreviewLog.current
    val navigate: (String) -> Unit = { message = "Mẫu · Đích $it"; log("screen → $it (sample)") }
    val submit = { message = "Mẫu · Chưa gửi nhận xét."; log("feedback → submit intent (sample)") }
    val measure = if (id != "screen.explore") VinkDimens.Measure else VinkDimens.SizePageColumn
    BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        // The gallery and short windows already scroll. In a bounded host the whole form,
        // including the links, scrolls together as soon as it outgrows the available space.
        val accountViewport = if (id == "screen.me" && constraints.hasBoundedHeight) maxHeight else 0.dp
        Column(
            Modifier.widthIn(max = measure).fillMaxWidth().testTag("screen:$id:$scenario")
                .then(if (accountViewport > 0.dp) Modifier.verticalScroll(rememberScrollState()) else Modifier),
            verticalArrangement = Arrangement.spacedBy(if (id == "screen.desk") VinkDimens.Space1 else VinkDimens.Space4),
        ) {
            when (id) {
                "screen.reader" -> ReaderSample(scenario, navigate, submit)
                "screen.desk" -> DeskSample(scenario, navigate) { message = it }
                "screen.me" -> AccountSample(scenario, accountChoice, navigate, accountViewport) { path ->
                    // The diagnostic host records the intent without launching a browser.
                    log("openWeb → $path (sample)")
                }
                "screen.editor" -> if (scenario == "loading") VinkSkeleton(shape = SkeletonShape.Card)
                    else EditorSample(scenario, navigate)
                "screen.explore" -> ExploreSample(scenario, navigate) { message = it }
                "composition.feedback" -> {
                    VinkHeading("Nhận xét", HeadingLevel.H2, role = TypeRole.Title)
                    if (scenario == "error") {
                        VinkInlineNotice(Tone.Error, "Chưa gửi được", action = RecoveryAction(RecoveryIntent.Retry, "Thử lại"),
                            onRecover = { message = "Mẫu · Đã thử gửi lại."; log("screen → retry (sample)") })
                    }
                    ThreadSample(scenario, true, {}, navigate, submit)
                }
            }
            val result = remember { BringIntoViewRequester() }
            if (id != "screen.me" || message.isNotBlank()) VinkText(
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
internal fun ReaderRegion(scenario: String, title: String, author: Author, navigate: (String) -> Unit) {
    val log = LocalPreviewLog.current
    val problem = remember {
        Problem(ProblemKind.Unavailable, "Chưa tải được bài đọc", "")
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
        }, Modifier.testTag("reader-sample-response"), variant = ButtonVariant.Text, leading = IconName.Check)
    }
}

@Composable
internal fun ReaderBack(navigate: (String) -> Unit) {
    VinkIconButton(
        IconName.ArrowBack, "Quay lại Khám phá", { navigate("#screen.explore/default") },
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
private fun ExploreSample(scenario: String, navigate: (String) -> Unit, report: (String) -> Unit) {
    val log = LocalPreviewLog.current
    var query by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue()) }
    VinkHeading("Khám phá", HeadingLevel.H1, role = TypeRole.LargeTitle)
    VinkSearchField("Tìm tác phẩm", query, { query = it }, onSubmit = { report("Mẫu · Không truy vấn dịch vụ.") })
    if (scenario in listOf("empty", "no-results")) {
        val noResults = scenario == "no-results"
        ArtworkEmptyState(
            if (noResults) EmptyArtwork.NoResults else EmptyArtwork.NoPublicWorks,
            if (noResults) "Chưa có tác phẩm phù hợp." else "Chưa có tác phẩm công khai.",
            if (noResults) "Xóa tìm kiếm" else "Bắt đầu viết",
        ) {
            if (noResults) {
                query = TextFieldValue("")
                report("Mẫu · Đã xóa tìm kiếm; không gọi dịch vụ.")
                log("screen → clear search (sample)")
            } else navigate("#screen.editor/dirty")
        }
        return
    }
    when (scenario) {
        "loading" -> { VinkText("Đang tải…"); VinkSkeleton(shape = SkeletonShape.Card); return }
        "auth-required", "forbidden", "not-found" -> {
            val kind = when (scenario) {
                "auth-required" -> ProblemKind.AuthRequired
                "forbidden" -> ProblemKind.Forbidden
                else -> ProblemKind.NotFound
            }
            VinkStatePanel(PanelContent.fromProblem(Problem.fallback(kind)), {})
            return
        }
        "error" -> VinkInlineNotice(Tone.Error, "Chưa tải được tác phẩm")
        "refresh" -> VinkInlineNotice(Tone.Info, "Đang tải lại. Nội dung đã tải vẫn còn trên trang.")
    }
    BoxWithConstraints {
        WorkCard(
            if (scenario == "long") VinkFixture.LONG_TITLE else VinkFixture.TITLE.removePrefix("[Mẫu] "),
            Author(if (scenario == "long") VinkFixture.COMBINING else "Nguyễn Thị Ánh Tuyết", "screen-author", "2026-11-02T02:00:00Z"),
            "#screen.reader/default", navigate, WindowClass.fromDp(maxWidth.value.toDouble()) == WindowClass.Compact,
            excerpt = VinkFixture.READING.substringBefore("\n\n"),
        )
    }
    VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Tertiary, Radius.Xl) {
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween,
            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
            VinkText("Một nơi bạn nhớ", Modifier.align(Alignment.CenterVertically), TypeRole.Section)
            VinkButton("Bắt đầu viết", { navigate("#screen.editor/dirty") }, leading = IconName.EditOutline)
        }
    }
    if (scenario == "error") VinkButton("Thử lại", {
        report("Mẫu · Đã yêu cầu tải lại; không gọi dịch vụ.")
        log("screen → retry (sample)")
    }, leading = IconName.Refresh)
}
