package vink.mobile.shared.ui.reader

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.time.TimeSource
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.ui.ActionState
import vink.ui.AvatarSize
import vink.ui.ColorRole
import vink.ui.HeadingLevel
import vink.ui.IconName
import vink.ui.IconSize
import vink.ui.LoadingPolicy
import vink.ui.LocalVink
import vink.ui.Measure
import vink.ui.Radius
import vink.ui.RecoveryAction
import vink.ui.RecoveryIntent
import vink.ui.RegionCopy
import vink.ui.SkeletonShape
import vink.ui.Space
import vink.ui.SurfaceTone
import vink.ui.TextTone
import vink.ui.Tone
import vink.ui.TypeRole
import vink.ui.VinkAuthorByline
import vink.ui.VinkContainer
import vink.ui.VinkContentRegion
import vink.ui.VinkDimens
import vink.ui.VinkDivider
import vink.ui.VinkHeading
import vink.ui.VinkIcon
import vink.ui.VinkIconButton
import vink.ui.VinkInlineNotice
import vink.ui.VinkSurface
import vink.ui.VinkText
import vink.ui.VinkTextRoles
import vink.ui.rememberLoadingGate

/**
 * Shared public Reader screen (`#1061`). Renders an immutable [ReaderState] snapshot with
 * [vink.ui.VinkTheme], keeping reading text, scroll state and tickets strictly in memory.
 */
@Composable
fun ReaderScreen(
    state: ReaderState,
    onIntent: (ReaderIntent) -> Unit,
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    onOpenHref: ((String) -> Unit)? = null,
    onOpenAuthor: ((PublicAuthorRef) -> Unit)? = null,
    onOpenTag: ((PublicTag) -> Unit)? = null,
    clockMillis: (() -> Long)? = null,
    loadingPolicy: LoadingPolicy = LoadingPolicy(),
    scrollState: ScrollState? = null,
) {
    val vink = LocalVink.current
    val origin = remember { TimeSource.Monotonic.markNow() }
    val resolvedClock: () -> Long = clockMillis ?: remember(origin) {
        { origin.elapsedNow().inWholeMilliseconds }
    }
    val initialLoading = state.content == null && state.inFlight != null
    val gate = rememberLoadingGate(initialLoading, resolvedClock, loadingPolicy)
    val articleFocus = remember { FocusRequester() }
    val scopeKey = state.work to state.generation
    val activeScroll = scrollState ?: remember(scopeKey) { ScrollState(0) }
    val contentKind = contentKindFor(state.content)

    // Keep this owner across the loading gap when navigating to another work; including the owner
    // generation also resets scroll and focus when A → B → A coalesces within one Compose frame.
    // Switching between Published and Replacement (or replacement kinds) on the same work also
    // starts at the top and focuses the new heading, while in-place Refresh of Published keeps scroll.
    var shownScope by remember { mutableStateOf(scopeKey) }
    var shownContentKind by remember { mutableStateOf(contentKind) }
    LaunchedEffect(scopeKey, contentKind) {
        if (contentKind != ReaderContentKind.None) {
            val scopeChanged = shownScope != scopeKey
            val outcomeChanged = shownContentKind != ReaderContentKind.None && shownContentKind != contentKind
            shownScope = scopeKey
            shownContentKind = contentKind
            if (scopeChanged || outcomeChanged) {
                activeScroll.scrollTo(0)
                runCatching { articleFocus.requestFocus() }
            }
        } else if (state.inFlight == null && state.failure != null && activeScroll.value != 0) {
            activeScroll.scrollTo(0)
        }
    }

    val problem = state.failure?.let { failureProblem(it, canReturn = onBack != null) }
    val regionState = regionStateFor(state, slow = initialLoading && gate.slow)
    val pendingRecovery = pendingRecoveryFor(state)

    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .background(vink.colors[ColorRole.Surface]),
    ) {
        val narrow = maxWidth < 600.dp
        val horizontalPadding = if (narrow) VinkDimens.Space4 else VinkDimens.Space6

        Column(Modifier.fillMaxSize()) {
            if (onBack != null || state.content != null) {
                ReaderTopBar(
                    refreshing = state.inFlight != null,
                    showRefresh = state.content != null,
                    onBack = onBack,
                    onRefresh = { onIntent(ReaderIntent.Refresh) },
                    horizontalPadding = horizontalPadding,
                )
            }

            VinkContentRegion(
                state = regionState,
                label = "tác phẩm",
                onRecover = { intent ->
                    when (intent) {
                        RecoveryIntent.Retry -> onIntent(ReaderIntent.Retry)
                        RecoveryIntent.Return -> onBack?.invoke()
                        RecoveryIntent.Reconcile -> state.update?.let { onIntent(ReaderIntent.ShowUpdate(it)) }
                        else -> Unit
                    }
                },
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .then(
                        if (state.content == null) {
                            Modifier.padding(horizontal = horizontalPadding, vertical = VinkDimens.Space4)
                        } else {
                            Modifier
                        },
                    ),
                problem = problem,
                copy = RegionCopy(loading = "Đang mở tác phẩm…"),
                skeleton = SkeletonShape.Card,
                indicatorVisible = gate.visible,
                pending = pendingRecovery,
                resultFocus = articleFocus,
            ) {
                ReaderBodyViewport(
                    state = state,
                    narrow = narrow,
                    horizontalPadding = horizontalPadding,
                    scrollState = activeScroll,
                    articleFocus = articleFocus,
                    onIntent = onIntent,
                    onOpenHref = onOpenHref,
                    onOpenAuthor = onOpenAuthor,
                    onOpenTag = onOpenTag,
                )
            }
        }
    }
}

@Composable
private fun ReaderTopBar(
    refreshing: Boolean,
    showRefresh: Boolean,
    onBack: (() -> Unit)?,
    onRefresh: () -> Unit,
    horizontalPadding: Dp,
) {
    val barHorizontal = (horizontalPadding - VinkDimens.Space3).coerceAtLeast(VinkDimens.Space1)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(horizontal = barHorizontal, vertical = VinkDimens.Space1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (onBack != null) {
            VinkIconButton(
                icon = IconName.ArrowBack,
                label = "Quay lại",
                onPress = onBack,
            )
        }
        Spacer(Modifier.weight(1f))
        if (showRefresh) {
            VinkIconButton(
                icon = IconName.Refresh,
                label = "Làm mới",
                onPress = onRefresh,
                modifier = Modifier.semantics {
                    if (refreshing) {
                        stateDescription = "Đang làm mới…"
                    }
                },
                state = if (refreshing) ActionState.Disabled(null) else ActionState.Enabled,
            )
        }
    }
}

@Composable
private fun ReaderBodyViewport(
    state: ReaderState,
    narrow: Boolean,
    horizontalPadding: Dp,
    scrollState: ScrollState,
    articleFocus: FocusRequester,
    onIntent: (ReaderIntent) -> Unit,
    onOpenHref: ((String) -> Unit)?,
    onOpenAuthor: ((PublicAuthorRef) -> Unit)?,
    onOpenTag: ((PublicTag) -> Unit)?,
) {
    val content = state.content ?: return
    val pendingUpdate = state.update
    when (content) {
        is ReaderOutcome.Published -> Column(Modifier.fillMaxSize()) {
            if (pendingUpdate != null || (state.failure == ReadFailure.Unavailable && state.inFlight == null)) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .padding(
                            start = horizontalPadding,
                            end = horizontalPadding,
                            top = VinkDimens.Space2,
                            bottom = VinkDimens.Space1,
                        ),
                ) {
                    VinkContainer(measure = Measure.Reading) {
                        if (pendingUpdate != null) {
                            VinkInlineNotice(
                                tone = Tone.Info,
                                message = "Tác phẩm vừa có bản cập nhật.",
                                action = RecoveryAction(RecoveryIntent.Reconcile, "Xem bản mới"),
                                onRecover = { onIntent(ReaderIntent.ShowUpdate(pendingUpdate)) },
                                modifier = Modifier.testTag("reader-update"),
                            )
                        } else {
                            VinkInlineNotice(
                                tone = Tone.Warning,
                                message = "Chưa kiểm tra được bản mới. Bạn vẫn đang đọc bản đã tải trước đó.",
                                action = RecoveryAction(RecoveryIntent.Retry, "Thử lại"),
                                onRecover = { onIntent(ReaderIntent.Retry) },
                                modifier = Modifier.testTag("reader-refresh-failed"),
                            )
                        }
                    }
                }
            }
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .verticalScroll(scrollState)
                    .padding(horizontal = horizontalPadding, vertical = VinkDimens.Space4),
            ) {
                VinkContainer(measure = Measure.Reading) {
                    PublishedArticle(
                        publication = content.publication,
                        narrow = narrow,
                        scrollState = scrollState,
                        articleFocus = articleFocus,
                        onIntent = onIntent,
                        onOpenHref = onOpenHref,
                        onOpenAuthor = onOpenAuthor,
                        onOpenTag = onOpenTag,
                    )
                }
                Spacer(Modifier.height(VinkDimens.Space12))
            }
        }
        is ReaderOutcome.Replacement -> Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(scrollState)
                .padding(horizontal = horizontalPadding, vertical = VinkDimens.Space4),
        ) {
            VinkContainer(measure = Measure.Reading) {
                ReplacementView(
                    outcome = content,
                    articleFocus = articleFocus,
                )
            }
            Spacer(Modifier.height(VinkDimens.Space12))
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PublishedArticle(
    publication: Publication,
    narrow: Boolean,
    scrollState: ScrollState,
    articleFocus: FocusRequester,
    onIntent: (ReaderIntent) -> Unit,
    onOpenHref: ((String) -> Unit)?,
    onOpenAuthor: ((PublicAuthorRef) -> Unit)?,
    onOpenTag: ((PublicTag) -> Unit)?,
) {
    var shownRevision by remember(publication.workId) { mutableStateOf(publication.revisionId) }
    LaunchedEffect(publication.workId, publication.revisionId) {
        if (shownRevision != publication.revisionId) {
            shownRevision = publication.revisionId
            scrollState.scrollTo(0)
            runCatching { articleFocus.requestFocus() }
        }
    }

    val document = remember(publication.document) { ReaderDocument.project(publication.document) }
    val effectiveTitle = remember(publication.title) { displayTitle(publication.title) }
    val authorUi = remember(publication) { resolveAuthorUi(publication) }
    val allTags = remember(publication.tags, publication.childTags) {
        publication.tags + publication.childTags
    }

    Column(
        modifier = Modifier.fillMaxWidth().testTag("reader-paper"),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4),
    ) {

        Column(
            modifier = Modifier.fillMaxWidth().testTag("reader-header"),
            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
        ) {
            if (!document.titleInBody) {
                VinkHeading(
                    text = effectiveTitle,
                    level = HeadingLevel.H1,
                    modifier = Modifier.focusRequester(articleFocus).focusable().testTag("reader-title"),
                    role = if (narrow) TypeRole.Headline else TypeRole.Display,
                )
            }
            FlowRow(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                VinkAuthorByline(
                    name = authorUi.name,
                    identityKey = authorUi.identityKey,
                    meta = listOf("${formatUtcDate(publication.publishedAtRfc3339)} (UTC)"),
                    size = AvatarSize.Reader,
                    narrow = narrow,
                    onOpenProfile = if (authorUi.linked != null && onOpenAuthor != null) {
                        { onOpenAuthor(authorUi.linked) }
                    } else {
                        null
                    },
                )
                if (authorUi.isModerator) {
                    ModeratorPill()
                }
            }
        }

        Spacer(Modifier.height(VinkDimens.Space2))

        ReaderDocumentContent(
            document = document,
            effectiveTitle = effectiveTitle,
            narrow = narrow,
            articleFocus = articleFocus,
            scrollState = scrollState,
            onOpenWork = { targetId -> onIntent(ReaderIntent.Open(targetId)) },
            onOpenHref = onOpenHref,
        )

        if (allTags.isNotEmpty()) {
            Spacer(Modifier.height(VinkDimens.Space4))
            VinkDivider(decorative = true)
            FlowRow(
                modifier = Modifier.fillMaxWidth().testTag("reader-tags"),
                horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            ) {
                allTags.forEach { tag ->
                    key(tag.tagId) {
                        ReaderTagPill(tag = tag, onOpenTag = onOpenTag)
                    }
                }
            }
        }
    }
}

@Composable
private fun ModeratorPill() {
    val vink = LocalVink.current
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(VinkDimens.RadiusFull))
            .background(vink.colors[ColorRole.SurfaceContainerHigh])
            .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space1),
    ) {
        Text(
            text = "Điều phối viên",
            style = vink.text(VinkTextRoles.ModeratorBadge),
            color = vink.colors[ColorRole.OnSurfaceVariant],
        )
    }
}

@Composable
private fun ReaderTagPill(
    tag: PublicTag,
    onOpenTag: ((PublicTag) -> Unit)?,
) {
    val vink = LocalVink.current
    val shape = RoundedCornerShape(VinkDimens.RadiusFull)
    val base = Modifier
        .clip(shape)
        .background(vink.colors[ColorRole.BgContent])
    val interactive = if (onOpenTag != null) {
        base
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button, onClickLabel = "Xem chủ đề ${tag.label}") { onOpenTag(tag) }
            .padding(horizontal = VinkDimens.Space4, vertical = VinkDimens.Space3)
    } else {
        base.padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space2)
    }
    Box(modifier = interactive, contentAlignment = Alignment.Center) {
        Text(
            text = tag.label,
            style = vink.text(VinkTextRoles.Label),
            color = vink.colors[ColorRole.OnSurfaceVariant],
        )
    }
}

@Composable
private fun ReplacementView(
    outcome: ReaderOutcome.Replacement,
    articleFocus: FocusRequester,
) {
    val vink = LocalVink.current
    val copy = remember(outcome) { replacementCopy(outcome) }
    VinkSurface(
        modifier = Modifier
            .fillMaxWidth()
            .semantics { liveRegion = LiveRegionMode.Polite }
            .testTag(copy.tag),
        tone = SurfaceTone.Low,
        radius = Radius.Xl,
        padding = Space.S6,
    ) {
        Column(
            modifier = Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
        ) {
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(VinkDimens.RadiusFull))
                    .background(vink.colors[ColorRole.SurfaceContainerHigh])
                    .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space1),
                horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                VinkIcon(
                    name = IconName.VisibilityOff,
                    size = IconSize.Small,
                    tint = vink.colors[ColorRole.OnSurfaceVariant],
                )
                Text(
                    text = copy.badge,
                    style = vink.text(VinkTextRoles.Caption),
                    color = vink.colors[ColorRole.OnSurfaceVariant],
                )
            }
            copy.authorName?.let { name ->
                VinkText(name, role = TypeRole.Caption, tone = TextTone.Muted)
            }
            VinkHeading(
                text = copy.heading,
                level = HeadingLevel.H1,
                modifier = Modifier.focusRequester(articleFocus).focusable().testTag("reader-replacement-title"),
                role = TypeRole.Title,
            )
            VinkText(copy.detail, tone = TextTone.Muted)
        }
    }
}

private enum class ReaderContentKind {
    None,
    Published,
    Hidden,
    AuthorDeleted,
    ReviewWithdrawn,
}

private fun contentKindFor(content: ReaderOutcome?): ReaderContentKind = when (content) {
    null -> ReaderContentKind.None
    is ReaderOutcome.Published -> ReaderContentKind.Published
    is ReaderOutcome.Hidden -> ReaderContentKind.Hidden
    is ReaderOutcome.AuthorDeleted -> ReaderContentKind.AuthorDeleted
    is ReaderOutcome.ReviewWithdrawn -> ReaderContentKind.ReviewWithdrawn
}
