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
import androidx.compose.runtime.SideEffect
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
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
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
import vink.mobile.core.reader.VinkLinks
import vink.ui.ActionState
import vink.ui.AvatarSize
import vink.ui.ButtonVariant
import vink.ui.ColorRole
import vink.ui.HeadingLevel
import vink.ui.IconName
import vink.ui.LoadingPolicy
import vink.ui.LocalVink
import vink.ui.Measure
import vink.ui.RecoveryAction
import vink.ui.RecoveryIntent
import vink.ui.RegionCopy
import vink.ui.SkeletonShape
import vink.ui.TextTone
import vink.ui.Tone
import vink.ui.TypeRole
import vink.ui.VinkAuthorByline
import vink.ui.VinkBotBadge
import vink.ui.VinkButton
import vink.ui.VinkContainer
import vink.ui.VinkContentRegion
import vink.ui.VinkDimens
import vink.ui.VinkDivider
import vink.ui.VinkHeading
import vink.ui.VinkIcon
import vink.ui.VinkIconButton
import vink.ui.VinkInlineNotice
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
    language: ReaderLanguageUi? = null,
    /** Without it, pictures stay the description the author wrote. */
    loadImage: ReaderImageLoad? = null,
) {
    val vink = LocalVink.current
    val showLanguage = language != null && language.state.enabled
    val awaitingLanguage = showLanguage && language.state.awaitingInitialRead
    val copy = if (showLanguage) ReaderCopy.forLanguage(language.state.effective) else ReaderCopy.legacyVi
    val origin = remember { TimeSource.Monotonic.markNow() }
    val resolvedClock: () -> Long = clockMillis ?: remember(origin) {
        { origin.elapsedNow().inWholeMilliseconds }
    }
    val initialLoading = state.content == null && state.inFlight != null
    val gate = rememberLoadingGate(initialLoading, resolvedClock, loadingPolicy)
    val articleFocus = remember { FocusRequester() }
    val languageTriggerFocus = remember { FocusRequester() }
    var languageSheetOpen by remember { mutableStateOf(false) }
    LaunchedEffect(showLanguage) {
        if (!showLanguage) languageSheetOpen = false
    }
    val scopeKey = state.work to state.generation
    // An image revalidation or warm link can refresh the same work silently.
    var manualRefresh by remember(scopeKey) { mutableStateOf(false) }
    LaunchedEffect(state) {
        if (state.inFlight == null && state.failure == null) manualRefresh = false
    }
    val activeScroll = scrollState ?: remember(scopeKey) { ScrollState(0) }

    // The owner generation survives coalesced navigation and removal/republication.
    // Initial content and in-place refresh never take focus away from a host control.
    var shownScope by remember { mutableStateOf(scopeKey) }
    LaunchedEffect(scopeKey, state.content != null, awaitingLanguage) {
        if (awaitingLanguage) return@LaunchedEffect
        if (state.content != null && shownScope != scopeKey) {
            shownScope = scopeKey
            activeScroll.scrollTo(0)
            articleFocus.requestFocus()
        } else if (state.content == null && state.failure != null && activeScroll.value != 0) {
            activeScroll.scrollTo(0)
        }
    }

    val problem = state.failure?.let { failureProblem(it, copy) }
    val regionState = regionStateFor(state, slow = initialLoading && gate.slow)
    val pendingRecovery = pendingRecoveryFor(state, copy)

    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .background(vink.colors[ColorRole.BgPage]),
    ) {
        val narrow = maxWidth < 600.dp
        val horizontalPadding = if (narrow) VinkDimens.Space4 else VinkDimens.Space6
        val screenHeight = maxHeight

        if (awaitingLanguage) {
            // Keep the first frame neutral while storage resolves (bounded by controller timeout)
            // so locale-dependent labels never flash in the wrong language.
            ReaderLanguageWaitPlaceholder(horizontalPadding = horizontalPadding)
            return@BoxWithConstraints
        }

        Column(Modifier.fillMaxSize()) {
            if (onBack != null || state.content != null || showLanguage) {
                ReaderTopBar(
                    copy = copy,
                    refreshing = state.inFlight != null,
                    showRefresh = state.content != null,
                    showLanguage = showLanguage,
                    languageLabel = if (showLanguage) copy.pickerTrigger(language.state.effective) else null,
                    languageTriggerFocus = languageTriggerFocus,
                    onBack = onBack,
                    onOpenLanguage = { languageSheetOpen = true },
                    onRefresh = {
                        manualRefresh = true
                        onIntent(ReaderIntent.Refresh)
                    },
                    horizontalPadding = horizontalPadding,
                )
            }

            // The error panel can exceed the viewport at large text sizes. Keep its scroll
            // separate from the article and stable while a retry is pending.
            val panelModifier = if (state.content == null && state.failure != null) {
                Modifier.verticalScroll(remember(scopeKey, state.failure) { ScrollState(0) })
            } else {
                Modifier
            }

            VinkContentRegion(
                state = regionState,
                label = copy.regionLabel,
                onRecover = { intent ->
                    when (intent) {
                        RecoveryIntent.Retry -> onIntent(ReaderIntent.Retry)
                        RecoveryIntent.Reconcile -> state.update?.let { onIntent(ReaderIntent.ShowUpdate(it)) }
                        else -> Unit
                    }
                },
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .then(
                        if (state.content == null) {
                            panelModifier.padding(horizontal = horizontalPadding, vertical = VinkDimens.Space4)
                        } else {
                            Modifier
                        },
                    ),
                problem = problem,
                copy = if (showLanguage) RegionCopy(
                    loading = copy.loading,
                    slow = copy.slow,
                    loadingState = copy.refreshing,
                    loadingLabel = if (state.content == null) copy.loading else copy.refreshing,
                ) else RegionCopy(loading = copy.loading),
                skeleton = SkeletonShape.Card,
                indicatorVisible = gate.visible,
                pending = pendingRecovery,
                resultFocus = articleFocus,
            ) {
                key(scopeKey) {
                    ReaderBodyViewport(
                        state = state,
                        copy = copy,
                        narrow = narrow,
                        horizontalPadding = horizontalPadding,
                        scrollState = activeScroll,
                        articleFocus = articleFocus,
                        onIntent = onIntent,
                        onOpenHref = onOpenHref,
                        onOpenAuthor = onOpenAuthor,
                        onOpenTag = onOpenTag,
                        loadImage = loadImage,
                        screenHeight = screenHeight,
                        manualRefresh = manualRefresh,
                    )
                }
            }
        }

        if (showLanguage) {
            ReaderLanguageSheet(
                open = languageSheetOpen,
                wide = !narrow,
                state = language.state,
                copy = copy,
                onSelect = language.onSelect,
                onRetrySave = language.onRetrySave,
                onDismiss = { languageSheetOpen = false },
                returnFocus = languageTriggerFocus,
            )
        }
    }
}

@Composable
private fun ReaderLanguageWaitPlaceholder(horizontalPadding: Dp) {
    val barColor = LocalVink.current.colors[ColorRole.SurfaceContainerHigh]
    val barShape = RoundedCornerShape(VinkDimens.RadiusSm)
    Column(
        modifier = Modifier
            .fillMaxSize()
            .testTag("reader-language-loading"),
    ) {
        Spacer(Modifier.height(56.dp))
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = horizontalPadding, vertical = VinkDimens.Space4),
        ) {
            VinkContainer(measure = Measure.Reading) {
                Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
                    Box(Modifier.fillMaxWidth(0.65f).height(28.dp).clip(barShape).background(barColor))
                    Box(Modifier.fillMaxWidth(0.4f).height(16.dp).clip(barShape).background(barColor))
                    Spacer(Modifier.height(VinkDimens.Space2))
                    Box(Modifier.fillMaxWidth().height(16.dp).clip(barShape).background(barColor))
                    Box(Modifier.fillMaxWidth(0.9f).height(16.dp).clip(barShape).background(barColor))
                }
            }
        }
    }
}

@Composable
private fun ReaderTopBar(
    copy: ReaderCopy,
    refreshing: Boolean,
    showRefresh: Boolean,
    showLanguage: Boolean,
    languageLabel: String?,
    languageTriggerFocus: FocusRequester,
    onBack: (() -> Unit)?,
    onOpenLanguage: () -> Unit,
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
                label = copy.back,
                onPress = onBack,
            )
        }
        Spacer(Modifier.weight(1f))
        if (showLanguage && languageLabel != null) {
            VinkIconButton(
                icon = IconName.Language,
                label = languageLabel,
                onPress = onOpenLanguage,
                modifier = Modifier
                    .focusRequester(languageTriggerFocus)
                    .testTag("reader-language"),
            )
        }
        if (showRefresh) {
            VinkIconButton(
                icon = IconName.Refresh,
                label = copy.refresh,
                onPress = onRefresh,
                modifier = Modifier.semantics {
                    if (refreshing) {
                        stateDescription = copy.refreshing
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
    copy: ReaderCopy,
    narrow: Boolean,
    horizontalPadding: Dp,
    scrollState: ScrollState,
    articleFocus: FocusRequester,
    onIntent: (ReaderIntent) -> Unit,
    onOpenHref: ((String) -> Unit)?,
    onOpenAuthor: ((PublicAuthorRef) -> Unit)?,
    onOpenTag: ((PublicTag) -> Unit)?,
    loadImage: ReaderImageLoad?,
    screenHeight: Dp,
    manualRefresh: Boolean,
) {
    val content = state.content ?: return
    val pendingUpdate = state.update
    val pictureViewport = remember { ReaderPictureViewport() }
    val pictures = remember(state, copy, loadImage, screenHeight) {
        loadImage?.let { ReaderPictureHost(state::imageTicket, it, copy, screenHeight, pictureViewport) }
    }
    HoldReadingPosition(state, pictureViewport, scrollState)
    when (content) {
        is ReaderOutcome.Published -> Column(Modifier.fillMaxSize()) {
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .onGloballyPositioned(pictureViewport::place)
                    .verticalScroll(scrollState)
                    .padding(horizontal = horizontalPadding, vertical = VinkDimens.Space4),
            ) {
                VinkContainer(measure = Measure.Reading) {
                    PublishedArticle(
                        publication = content.publication,
                        copy = copy,
                        narrow = narrow,
                        scrollState = scrollState,
                        articleFocus = articleFocus,
                        onIntent = onIntent,
                        onOpenHref = onOpenHref,
                        onOpenAuthor = onOpenAuthor,
                        onOpenTag = onOpenTag,
                        pictures = pictures,
                    )
                }
                Spacer(Modifier.height(VinkDimens.Space12))
            }
            if (pendingUpdate != null) {
                Box(Modifier.align(Alignment.CenterHorizontally)) {
                    VinkButton(
                        copy.updateAvailable,
                        { onIntent(ReaderIntent.ShowUpdate(pendingUpdate)) },
                        Modifier.padding(vertical = VinkDimens.Space2).testTag("reader-update").semantics {
                            contentDescription = copy.showUpdate
                            liveRegion = LiveRegionMode.Polite
                        },
                        leading = IconName.Refresh,
                    )
                }
            }
            // A failed refresh can leave a previously fetched update available.
            if (manualRefresh && state.failure == ReadFailure.Unavailable && state.inFlight == null) {
                Box(Modifier.align(Alignment.CenterHorizontally).padding(horizontalPadding)) {
                    VinkContainer(measure = Measure.Reading) {
                        VinkInlineNotice(
                            tone = Tone.Warning,
                            message = copy.refreshFailed,
                            action = RecoveryAction(RecoveryIntent.Retry, copy.retry),
                            onRecover = { onIntent(ReaderIntent.Retry) },
                            modifier = Modifier.testTag("reader-refresh-failed"),
                        )
                    }
                }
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
                    onExplore = onOpenHref?.let { open -> { open("https://${VinkLinks.CANONICAL_HOST}/") } },
                    copy = copy,
                    articleFocus = articleFocus,
                )
            }
            Spacer(Modifier.height(VinkDimens.Space12))
        }
    }
}

/** Keep the line being read in place when the pictures of the same text lose their right. */
@Composable
private fun HoldReadingPosition(state: ReaderState, viewport: ReaderPictureViewport, scrollState: ScrollState) {
    val gap = with(LocalDensity.current) { ReaderBlockGap.toPx() }
    val revision = (state.content as? ReaderOutcome.Published)?.publication?.revisionId
    val shown = remember(revision) { booleanArrayOf(false) }
    // Runs after the frames leave the composition and before the layout that closes their space.
    SideEffect {
        viewport.settle(scrollState, gap, hold = shown[0] && !state.showsImages)
        shown[0] = state.showsImages
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PublishedArticle(
    publication: Publication,
    copy: ReaderCopy,
    narrow: Boolean,
    scrollState: ScrollState,
    articleFocus: FocusRequester,
    onIntent: (ReaderIntent) -> Unit,
    onOpenHref: ((String) -> Unit)?,
    onOpenAuthor: ((PublicAuthorRef) -> Unit)?,
    onOpenTag: ((PublicTag) -> Unit)?,
    pictures: ReaderPictureHost?,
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
    val effectiveTitle = remember(publication.title, copy) { displayTitle(publication.title, copy) }
    val authorUi = remember(publication, copy) { resolveAuthorUi(publication, copy) }
    if (authorUi.conflictingModeratorRole) {
        // One fixed diagnostic per visible conflict, without author or work identifiers.
        LaunchedEffect(publication.workId, publication.revisionId) {
            println("level=warn event=reader_bot_moderator_conflict")
        }
    }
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
                    isBot = authorUi.isBot,
                    botLabel = copy.botBadge,
                )
                if (authorUi.isModerator) {
                    ModeratorPill(label = copy.moderatorBadge)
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
            images = publication.images,
            pictures = pictures,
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
                        ReaderTagPill(tag = tag, copy = copy, onOpenTag = onOpenTag)
                    }
                }
            }
        }
    }
}

@Composable
private fun ModeratorPill(label: String) {
    val vink = LocalVink.current
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(VinkDimens.RadiusFull))
            .background(vink.colors[ColorRole.SurfaceContainerHigh])
            .padding(horizontal = VinkDimens.Space3, vertical = VinkDimens.Space1),
    ) {
        Text(
            text = label,
            style = vink.text(VinkTextRoles.ModeratorBadge),
            color = vink.colors[ColorRole.OnSurfaceVariant],
        )
    }
}

@Composable
private fun ReaderTagPill(
    tag: PublicTag,
    copy: ReaderCopy,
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
            .clickable(role = Role.Button, onClickLabel = copy.viewTag(tag.label)) { onOpenTag(tag) }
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

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReplacementView(
    outcome: ReaderOutcome.Replacement,
    onExplore: (() -> Unit)?,
    copy: ReaderCopy,
    articleFocus: FocusRequester,
) {
    val viewCopy = remember(outcome, copy) { replacementCopy(outcome, copy) }
    Column(
        Modifier.fillMaxWidth().testTag(viewCopy.tag).semantics { liveRegion = LiveRegionMode.Polite },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space4),
    ) {
        VinkIcon(IconName.VisibilityOff, tint = LocalVink.current.colors[ColorRole.OnSurfaceVariant])
        viewCopy.authorName?.let { authorName ->
            if (viewCopy.isBot) {
                FlowRow(
                    modifier = Modifier.testTag("reader-replacement-author"),
                    horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2, Alignment.CenterHorizontally),
                    verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    VinkText(authorName, role = TypeRole.Caption, tone = TextTone.Muted)
                    VinkBotBadge(label = copy.botBadge)
                }
            } else {
                VinkText(authorName, role = TypeRole.Caption, tone = TextTone.Muted)
            }
        }
        VinkHeading(
            text = viewCopy.heading,
            level = HeadingLevel.H1,
            modifier = Modifier.focusRequester(articleFocus).focusable().testTag("reader-replacement-title"),
            role = TypeRole.Title,
        )
        if (onExplore != null) {
            VinkButton(copy.explore, onExplore, variant = ButtonVariant.Tonal, leading = IconName.ExploreOutline)
        }
    }
}
