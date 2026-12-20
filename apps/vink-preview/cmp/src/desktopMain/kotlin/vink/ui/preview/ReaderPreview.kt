package vink.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.runtime.PreviewReaderBridge
import vink.mobile.shared.runtime.ReaderRuntime
import vink.mobile.shared.ui.reader.ReaderRoute
import vink.ui.ActionState
import vink.ui.ButtonVariant
import vink.ui.ColorRole
import vink.ui.IconName
import vink.ui.LoadingPolicy
import vink.ui.LocalMotionActive
import vink.ui.LocalVink
import vink.ui.MotionPreference
import vink.ui.Radius
import vink.ui.Space
import vink.ui.SurfaceTone
import vink.ui.TextTone
import vink.ui.ThemePreference
import vink.ui.TypeRole
import vink.ui.VinkButton
import vink.ui.VinkCheckbox
import vink.ui.VinkDimens
import vink.ui.VinkDivider
import vink.ui.VinkSurface
import vink.ui.VinkText
import vink.ui.VinkTextRoles

/** Original WorkIds preserved verbatim from `services/vink-app/contracts/http/v1/fixtures`. */
internal val READER_FIXTURE_PUBLISHED_ID = WorkId("33333333-3333-4333-8333-333333333333")
internal val READER_FIXTURE_HIDDEN_ID = WorkId("0192f400-0000-7000-8000-000000000010")

/** Raw Protobuf fixture bytes synced at build time from the contract directory into Preview only. */
data class ReaderPreviewFixtures(
    val published: ByteArray,
    val hidden: ByteArray,
    val authorDeleted: ByteArray,
    val reviewWithdrawn: ByteArray,
) {
    override fun equals(other: Any?): Boolean =
        this === other || (
            other is ReaderPreviewFixtures &&
                published.contentEquals(other.published) &&
                hidden.contentEquals(other.hidden) &&
                authorDeleted.contentEquals(other.authorDeleted) &&
                reviewWithdrawn.contentEquals(other.reviewWithdrawn)
            )

    override fun hashCode(): Int {
        var result = published.contentHashCode()
        result = 31 * result + hidden.contentHashCode()
        result = 31 * result + authorDeleted.contentHashCode()
        result = 31 * result + reviewWithdrawn.contentHashCode()
        return result
    }

    companion object {
        private const val RESOURCE_DIR = "/vink-reader-fixtures"

        fun load(read: (String) -> ByteArray? = ::resource): ReaderPreviewFixtures = ReaderPreviewFixtures(
            published = requireFixture("reader.published.pb", read),
            hidden = requireFixture("reader.hidden.pb", read),
            authorDeleted = requireFixture("reader.author_deleted.pb", read),
            reviewWithdrawn = requireFixture("reader.review_withdrawn.pb", read),
        )

        private fun resource(file: String): ByteArray? =
            ReaderPreviewFixtures::class.java.getResourceAsStream("$RESOURCE_DIR/$file")?.use { it.readBytes() }

        private fun requireFixture(file: String, read: (String) -> ByteArray?): ByteArray {
            val bytes = try {
                read(file)
            } catch (error: IOException) {
                throw IllegalStateException("Không đọc được fixture $RESOURCE_DIR/$file", error)
            }
            check(bytes != null && bytes.isNotEmpty()) {
                "Thiếu hoặc rỗng fixture $RESOURCE_DIR/$file; kiểm tra task :preview:syncReaderFixtures"
            }
            return bytes
        }
    }
}

internal data class ReaderFixtureAnswer(
    val fixtureLabel: String,
    val bytes: ByteArray?,
    val payloadWorkId: WorkId?,
)

enum class ReaderPreviewScenario(
    val id: String,
    val label: String,
    val expectedWorkId: WorkId,
    val description: String,
) {
    Published(
        id = "published",
        label = "Đã đăng",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "reader.published.pb đúng WorkId gốc.",
    ),
    Hidden(
        id = "hidden",
        label = "Đã ẩn",
        expectedWorkId = READER_FIXTURE_HIDDEN_ID,
        description = "reader.hidden.pb đúng WorkId riêng của bài bị ẩn.",
    ),
    AuthorDeleted(
        id = "author_deleted",
        label = "Tác giả xóa",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "reader.author_deleted.pb đúng WorkId gốc.",
    ),
    ReviewWithdrawn(
        id = "review_withdrawn",
        label = "Thu hồi",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "reader.review_withdrawn.pb đúng WorkId gốc.",
    ),
    MismatchedId(
        id = "mismatched_id",
        label = "Sai ID",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "Trả reader.hidden.pb (${READER_FIXTURE_HIDDEN_ID.value}) cho WorkId bài đã đăng → bắt buộc Unreadable.",
    ),
    RetryRecovery(
        id = "retry_recovery",
        label = "Lỗi → Thử lại",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "Lần 1 trả Unavailable, bấm Thử lại lần 2 trả reader.published.pb.",
    ),
    PublishedToAuthorDeleted(
        id = "published_to_author_deleted",
        label = "Đăng → Xóa",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "Lần 1 trả reader.published.pb, Làm mới lần 2 trả reader.author_deleted.pb cùng WorkId.",
    ),
    PublishedToReviewWithdrawn(
        id = "published_to_review_withdrawn",
        label = "Đăng → Thu hồi",
        expectedWorkId = READER_FIXTURE_PUBLISHED_ID,
        description = "Lần 1 trả reader.published.pb, Làm mới lần 2 trả reader.review_withdrawn.pb cùng WorkId.",
    ),
    ;

    internal fun answerFor(readIndex: Int, fixtures: ReaderPreviewFixtures): ReaderFixtureAnswer = when (this) {
        Published -> ReaderFixtureAnswer("reader.published.pb", fixtures.published, READER_FIXTURE_PUBLISHED_ID)
        Hidden -> ReaderFixtureAnswer("reader.hidden.pb", fixtures.hidden, READER_FIXTURE_HIDDEN_ID)
        AuthorDeleted -> ReaderFixtureAnswer("reader.author_deleted.pb", fixtures.authorDeleted, READER_FIXTURE_PUBLISHED_ID)
        ReviewWithdrawn -> ReaderFixtureAnswer("reader.review_withdrawn.pb", fixtures.reviewWithdrawn, READER_FIXTURE_PUBLISHED_ID)
        MismatchedId -> ReaderFixtureAnswer("reader.hidden.pb (khác WorkId)", fixtures.hidden, READER_FIXTURE_HIDDEN_ID)
        RetryRecovery -> if (readIndex == 1) {
            ReaderFixtureAnswer("(mô phỏng lỗi tạm 503)", null, null)
        } else {
            ReaderFixtureAnswer("reader.published.pb", fixtures.published, READER_FIXTURE_PUBLISHED_ID)
        }
        PublishedToAuthorDeleted -> if (readIndex == 1) {
            ReaderFixtureAnswer("reader.published.pb", fixtures.published, READER_FIXTURE_PUBLISHED_ID)
        } else {
            ReaderFixtureAnswer("reader.author_deleted.pb", fixtures.authorDeleted, READER_FIXTURE_PUBLISHED_ID)
        }
        PublishedToReviewWithdrawn -> if (readIndex == 1) {
            ReaderFixtureAnswer("reader.published.pb", fixtures.published, READER_FIXTURE_PUBLISHED_ID)
        } else {
            ReaderFixtureAnswer("reader.review_withdrawn.pb", fixtures.reviewWithdrawn, READER_FIXTURE_PUBLISHED_ID)
        }
    }
}

private fun describeOutcome(result: ReaderResult): String = when (result) {
    is ReaderOutcome.Published -> "Published (${result.publication.revisionId.value})"
    is ReaderOutcome.Hidden -> "Hidden (${result.workId.value})"
    is ReaderOutcome.AuthorDeleted -> "AuthorDeleted (${result.workId.value})"
    is ReaderOutcome.ReviewWithdrawn -> "ReviewWithdrawn (${result.authorName})"
    ReadFailure.NotFound -> "NotFound"
    ReadFailure.Unavailable -> "Unavailable"
    ReadFailure.Unreadable -> "Unreadable"
}

/**
 * One isolated Preview mount for the product [ReaderRuntime]. Switching scenario or reopening
 * cancels the old session job and disposes the old runtime via [ReaderRoute]'s `key(runtime)`.
 */
private class ReaderPreviewSession(
    val id: Int,
    val scenario: ReaderPreviewScenario,
    parentScope: CoroutineScope,
    fixtures: ReaderPreviewFixtures,
    private val holdMode: () -> Boolean,
    private val log: (String) -> Unit,
) {
    private val sessionJob = SupervisorJob(parentScope.coroutineContext[Job])
    private val sessionScope = CoroutineScope(parentScope.coroutineContext + sessionJob)
    private var pendingGate: CompletableDeferred<Unit>? = null
    private var disposed = false

    var readCount by mutableIntStateOf(0)
        private set
    var pendingReadIndex by mutableStateOf<Int?>(null)
        private set
    var lastFixture by mutableStateOf("Chưa đọc")
        private set
    var lastPayloadWorkId by mutableStateOf<WorkId?>(null)
        private set
    var lastOutcome by mutableStateOf("Đang khởi tạo")
        private set
    var lastNavigation by mutableStateOf<String?>(null)
        private set

    val runtime: ReaderRuntime = PreviewReaderBridge.openRuntime(
        work = scenario.expectedWorkId,
        scope = sessionScope,
        read = { work ->
            val index = readCount + 1
            readCount = index
            val answer = scenario.answerFor(index, fixtures)
            lastFixture = answer.fixtureLabel
            lastPayloadWorkId = answer.payloadWorkId
            log("reader-preview[#$id] đọc #$index · ${scenario.id} · ${work.value} ← ${answer.fixtureLabel}")
            if (holdMode()) {
                val gate = CompletableDeferred<Unit>()
                pendingGate = gate
                pendingReadIndex = index
                lastOutcome = "Đang giữ phản hồi lần #$index"
                try {
                    gate.await()
                } finally {
                    if (pendingGate === gate) {
                        pendingGate = null
                        pendingReadIndex = null
                    }
                }
            }
            val result = answer.bytes?.let { bytes ->
                PreviewReaderBridge.decode(work, bytes)
            } ?: ReadFailure.Unavailable
            lastOutcome = describeOutcome(result)
            log("reader-preview[#$id] trả #$index → $lastOutcome")
            result
        },
        close = {
            disposed = true
            pendingGate = null
            pendingReadIndex = null
            sessionScope.cancel()
        },
    )

    fun releasePending(): Boolean {
        val gate = pendingGate ?: return false
        return gate.complete(Unit)
    }

    fun recordNavigation(note: String) {
        lastNavigation = note
        log("reader-preview[#$id] $note")
    }

    fun dispose() {
        if (disposed) return
        disposed = true
        pendingGate = null
        pendingReadIndex = null
        sessionScope.cancel()
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReaderPreviewScreen(
    model: PreviewModel,
    fixtures: ReaderPreviewFixtures,
    onBackToWorkbench: () -> Unit,
    initialScenario: ReaderPreviewScenario = ReaderPreviewScenario.Published,
    initialHoldMode: Boolean = false,
    clockMillis: (() -> Long)? = null,
    loadingPolicy: LoadingPolicy = LoadingPolicy(),
) {
    val config = model.config
    val parentScope = rememberCoroutineScope()
    var scenario by remember { mutableStateOf(initialScenario) }
    var holdMode by remember { mutableStateOf(initialHoldMode) }
    var sessionNonce by remember { mutableIntStateOf(1) }
    var narrowControlsOpen by remember { mutableStateOf(false) }

    // Mounted above the responsive branch so resizing or toggling 100%/200% never remounts
    // ReaderRoute or triggers another read.
    val session = remember(scenario, sessionNonce) {
        ReaderPreviewSession(
            id = sessionNonce,
            scenario = scenario,
            parentScope = parentScope,
            fixtures = fixtures,
            holdMode = { holdMode },
            log = model::record,
        )
    }
    DisposableEffect(session) {
        onDispose { session.dispose() }
    }

    val selectScenario: (ReaderPreviewScenario) -> Unit = { next ->
        scenario = next
        sessionNonce += 1
        model.record("reader-preview → kịch bản ${next.id}")
    }
    val reopenSession: () -> Unit = {
        sessionNonce += 1
        model.record("reader-preview → mở lại phiên ${scenario.id}")
    }

    val currentOnBack by rememberUpdatedState(onBackToWorkbench)
    val currentClock by rememberUpdatedState(clockMillis)
    val currentLoadingPolicy by rememberUpdatedState(loadingPolicy)
    // Preserve the exact ReaderRoute composition across Row ↔ Column layout switches (e.g.
    // toggling 100% ↔ 200% text scale or resizing the window) so DisposableEffect never disposes
    // the active ReaderRuntime.
    val movableStage = remember {
        movableContentOf { frame: Frame, activeSession: ReaderPreviewSession ->
            ReaderStage(
                frame = frame,
                session = activeSession,
                onBack = currentOnBack,
                clockMillis = currentClock,
                loadingPolicy = currentLoadingPolicy,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(LocalVink.current.colors[ColorRole.BgPage])
            .testTag("reader-preview-root"),
    ) {
        val side = maxWidth >= 760.dp * config.textScale
        val narrowDrawerMaxHeight = (maxHeight * 0.48f).coerceAtLeast(160.dp)
        if (side) {
            Row(Modifier.fillMaxSize()) {
                Column(
                    Modifier
                        .width(300.dp * config.textScale.coerceAtMost(1.25f))
                        .fillMaxHeight()
                        .background(LocalVink.current.colors[ColorRole.SurfaceContainerLow])
                        .verticalScroll(rememberScrollState())
                        .padding(VinkDimens.Space4)
                        .testTag("reader-preview-controls"),
                    verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
                ) {
                    ReaderPreviewHeader(
                        session = session,
                        narrow = false,
                        controlsOpen = true,
                        onToggleControls = {},
                        onBack = onBackToWorkbench,
                    )
                    ReaderPreviewControlsBody(
                        model = model,
                        scenario = scenario,
                        holdMode = holdMode,
                        session = session,
                        onSelectScenario = selectScenario,
                        onHoldModeChange = { holdMode = it },
                        onReopen = reopenSession,
                    )
                }
                Box(Modifier.weight(1f).fillMaxHeight()) {
                    movableStage(config.frame, session)
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .background(LocalVink.current.colors[ColorRole.SurfaceContainerLow])
                        .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space2)
                        .testTag("reader-preview-controls"),
                    verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                ) {
                    ReaderPreviewHeader(
                        session = session,
                        narrow = true,
                        controlsOpen = narrowControlsOpen,
                        onToggleControls = { narrowControlsOpen = !narrowControlsOpen },
                        onBack = onBackToWorkbench,
                    )
                    if (narrowControlsOpen) {
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .heightIn(max = narrowDrawerMaxHeight)
                                .verticalScroll(rememberScrollState())
                                .padding(top = VinkDimens.Space2),
                            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
                        ) {
                            ReaderPreviewControlsBody(
                                model = model,
                                scenario = scenario,
                                holdMode = holdMode,
                                session = session,
                                onSelectScenario = selectScenario,
                                onHoldModeChange = { holdMode = it },
                                onReopen = reopenSession,
                            )
                        }
                    }
                }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    movableStage(config.frame, session)
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReaderPreviewHeader(
    session: ReaderPreviewSession,
    narrow: Boolean,
    controlsOpen: Boolean,
    onToggleControls: () -> Unit,
    onBack: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            VinkSurface(tone = SurfaceTone.Container, radius = Radius.Md, padding = Space.S2) {
                VinkText("[Mẫu] Đọc công khai", role = TypeRole.Caption, tone = TextTone.Default)
            }
            if (narrow) {
                VinkButton(
                    label = if (controlsOpen) "Ẩn điều khiển" else "Điều khiển [Mẫu]",
                    onPress = onToggleControls,
                    modifier = Modifier.testTag("reader-preview-controls-toggle"),
                    variant = ButtonVariant.Tonal,
                    leading = if (controlsOpen) IconName.ExpandMore else IconName.Menu,
                )
                if (!controlsOpen && session.pendingReadIndex != null) {
                    VinkButton(
                        label = "Trả phản hồi",
                        onPress = { session.releasePending() },
                        modifier = Modifier.testTag("reader-preview-release"),
                    )
                }
            }
        }
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
        ) {
            VinkButton(
                label = "Quay lại Workbench",
                onPress = onBack,
                modifier = Modifier.testTag("reader-preview-back"),
                variant = ButtonVariant.Outlined,
                leading = IconName.ArrowBack,
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReaderPreviewControlsBody(
    model: PreviewModel,
    scenario: ReaderPreviewScenario,
    holdMode: Boolean,
    session: ReaderPreviewSession,
    onSelectScenario: (ReaderPreviewScenario) -> Unit,
    onHoldModeChange: (Boolean) -> Unit,
    onReopen: () -> Unit,
) {
    val vink = LocalVink.current
    val config = model.config
    val motionActive = LocalMotionActive.current

    VinkText(
        "Chạy ReaderRoute sản phẩm từ fixture Protobuf gốc. Không gọi mạng hay HTTP server.",
        role = TypeRole.Caption,
        tone = TextTone.Muted,
    )

    VinkDivider(decorative = true)

    VinkText("[Mẫu] Kịch bản", role = TypeRole.Label)
    FlowRow(
        Modifier.fillMaxWidth().selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
    ) {
        ReaderPreviewScenario.entries.forEach { item ->
            val selected = item == scenario
            Box(
                Modifier
                    .heightIn(min = VinkDimens.SizeHitTarget)
                    .background(
                        vink.colors[if (selected) ColorRole.PrimaryContainer else ColorRole.Surface],
                        RoundedCornerShape(VinkDimens.RadiusFull),
                    )
                    .border(
                        1.dp,
                        vink.colors[if (selected) ColorRole.Primary else ColorRole.OutlineVariant],
                        RoundedCornerShape(VinkDimens.RadiusFull),
                    )
                    .selectable(selected, role = Role.Tab) { onSelectScenario(item) }
                    .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space2)
                    .testTag("reader-scenario:${item.id}"),
                contentAlignment = Alignment.Center,
            ) {
                VinkText(
                    item.label,
                    role = TypeRole.Label,
                    tone = TextTone.Default,
                )
            }
        }
    }
    VinkText(scenario.description, role = TypeRole.Caption, tone = TextTone.Muted)

    VinkDivider(decorative = true)

    VinkText("[Mẫu] Điều khiển phản hồi", role = TypeRole.Label)
    VinkCheckbox(
        label = "Giữ phản hồi đang tải",
        checked = holdMode,
        onChange = onHoldModeChange,
        modifier = Modifier.testTag("reader-preview-hold"),
        help = "Bật để giữ request ở trạng thái đang tải rồi bấm Trả phản hồi.",
    )
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
    ) {
        VinkButton(
            label = "Mở lại phiên",
            onPress = onReopen,
            modifier = Modifier.testTag("reader-preview-reopen"),
            variant = ButtonVariant.Tonal,
            leading = IconName.Refresh,
        )
        val pending = session.pendingReadIndex
        VinkButton(
            label = if (pending != null) "Trả phản hồi (#$pending)" else "Trả phản hồi",
            onPress = { session.releasePending() },
            modifier = Modifier.testTag("reader-preview-release"),
            state = if (pending != null) ActionState.Enabled else ActionState.Disabled("Chưa có lần đọc đang giữ"),
        )
    }

    VinkDivider(decorative = true)

    VinkText("[Mẫu] Hiển thị (dùng chung Workbench)", role = TypeRole.Label)
    PreviewChoiceGroup(
        legend = "Giao diện",
        tag = "reader-theme",
        options = listOf(
            ThemePreference.Light to "Sáng",
            ThemePreference.Dark to "Tối",
            ThemePreference.System to "Hệ thống",
        ),
        value = config.theme,
    ) { value, label -> model.update("giao diện → $label") { it.copy(theme = value) } }
    PreviewChoiceGroup(
        legend = "Khung mẫu",
        tag = "reader-frame",
        options = Frame.entries.map { it to it.label },
        value = config.frame,
    ) { value, label -> model.update("khung → $label") { it.copy(frame = value) } }
    PreviewChoiceGroup(
        legend = "Cỡ chữ",
        tag = "reader-scale",
        options = listOf(1f to "100%", 2f to "200%"),
        value = config.textScale,
    ) { value, label -> model.update("cỡ chữ → $label") { it.copy(textScale = value) } }
    PreviewChoiceGroup(
        legend = "Chuyển động",
        tag = "reader-motion",
        options = listOf(MotionPreference.System to "Hệ thống", MotionPreference.Reduce to "Giảm"),
        value = config.motion,
    ) { value, label -> model.update("chuyển động → $label") { it.copy(motion = value) } }

    VinkDivider(decorative = true)

    Column(
        Modifier
            .fillMaxWidth()
            .background(vink.colors[ColorRole.SurfaceContainer], RoundedCornerShape(VinkDimens.RadiusMd))
            .padding(VinkDimens.Space3)
            .testTag("reader-preview-meta"),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
    ) {
        VinkText("[Mẫu] Thông tin phiên #${session.id}", role = TypeRole.Label)
        PreviewCodeLine("fixture: ${session.lastFixture}")
        PreviewCodeLine("expected WorkId: ${scenario.expectedWorkId.value}")
        session.lastPayloadWorkId?.let { payloadId ->
            if (payloadId != scenario.expectedWorkId) {
                PreviewCodeLine("payload WorkId: ${payloadId.value}")
            }
        }
        PreviewCodeLine("reads: ${session.readCount}")
        PreviewCodeLine("outcome: ${session.lastOutcome}")
        PreviewCodeLine(
            "hostActive: $motionActive · loopsRun: ${vink.motion.loopsRun && motionActive}",
            modifier = Modifier.semantics {
                stateDescription = if (vink.motion.loopsRun && motionActive) "đang chạy" else "dừng"
            },
        )
        session.lastNavigation?.let { note ->
            PreviewCodeLine("intent: $note")
        }
    }
}

@Composable
private fun PreviewCodeLine(text: String, modifier: Modifier = Modifier) {
    val vink = LocalVink.current
    Text(
        text = text,
        modifier = modifier,
        style = vink.text(VinkTextRoles.Code),
        color = vink.colors[ColorRole.OnSurfaceVariant],
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> PreviewChoiceGroup(
    legend: String,
    tag: String,
    options: List<Pair<T, String>>,
    value: T,
    onPick: (T, String) -> Unit,
) {
    val vink = LocalVink.current
    Column(
        Modifier
            .fillMaxWidth()
            .border(1.dp, vink.colors[ColorRole.OutlineVariant], RoundedCornerShape(VinkDimens.RadiusMd))
            .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space2),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
    ) {
        VinkText(legend, role = TypeRole.Caption, tone = TextTone.Muted)
        FlowRow(
            Modifier.selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
        ) {
            options.forEach { (option, label) ->
                Row(
                    Modifier
                        .heightIn(min = VinkDimens.SizeHitTarget)
                        .selectable(option == value, role = Role.RadioButton) { onPick(option, label) }
                        .padding(end = VinkDimens.Space2)
                        .testTag("$tag:$label"),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
                ) {
                    RadioButton(selected = option == value, onClick = null)
                    VinkText(label, role = TypeRole.Body)
                }
            }
        }
    }
}

@Composable
private fun ReaderStage(
    frame: Frame,
    session: ReaderPreviewSession,
    onBack: () -> Unit,
    clockMillis: (() -> Long)?,
    loadingPolicy: LoadingPolicy,
    modifier: Modifier = Modifier,
) {
    val vink = LocalVink.current
    val frameWidth = frame.width
    Box(
        modifier = modifier
            .background(vink.colors[ColorRole.BgPage])
            .padding(if (frameWidth != null) VinkDimens.Space3 else 0.dp)
            .testTag("reader-preview-stage"),
        contentAlignment = Alignment.TopCenter,
    ) {
        val viewportModifier = if (frameWidth != null) {
            Modifier
                .widthIn(max = frameWidth)
                .fillMaxHeight()
                .border(1.dp, vink.colors[ColorRole.OutlineVariant])
        } else {
            Modifier.fillMaxSize()
        }
        Box(viewportModifier) {
            ReaderRoute(
                runtime = session.runtime,
                modifier = Modifier.fillMaxSize(),
                onBack = onBack,
                onOpenHref = { href -> session.recordNavigation("[Mẫu] liên kết: $href") },
                onOpenAuthor = { author -> session.recordNavigation("[Mẫu] tác giả: ${author.penName} (${author.href})") },
                onOpenTag = { tag -> session.recordNavigation("[Mẫu] thẻ: ${tag.label} (${tag.slug})") },
                clockMillis = clockMillis,
                loadingPolicy = loadingPolicy,
            )
        }
    }
}
