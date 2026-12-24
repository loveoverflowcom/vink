package vink.mobile.shared.ui.reader

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderImage
import vink.ui.ColorRole
import vink.ui.HeadingLevel
import vink.ui.LocalVink
import vink.ui.Radius
import vink.ui.Space
import vink.ui.SurfaceTone
import vink.ui.TypeRole
import vink.ui.VinkDimens
import vink.ui.VinkDivider
import vink.ui.VinkHeading
import vink.ui.VinkScopeState
import vink.ui.VinkSurface
import vink.ui.VinkTextRoles

internal val ReaderBlockGap = VinkDimens.Space4

@Composable
internal fun ReaderDocumentContent(
    document: ReaderDocument,
    effectiveTitle: String,
    narrow: Boolean,
    articleFocus: FocusRequester,
    scrollState: ScrollState,
    onOpenWork: (WorkId) -> Unit,
    onOpenHref: ((String) -> Unit)?,
    modifier: Modifier = Modifier,
    images: List<ReaderImage> = emptyList(),
    pictures: ReaderPictureHost? = null,
) {
    val headerTitle = (document.blocks.firstOrNull() as? ReaderBlock.Title)?.takeIf { document.leadingH1 }
    val placed = if (pictures == null) emptyList() else images
    val bodyBlocks = remember(document, placed) {
        (if (headerTitle != null) document.blocks.drop(1) else document.blocks).withPictures(placed)
    }
    val anchorRequesters = remember(document) { mutableMapOf<String, BringIntoViewRequester>() }
    val scope = rememberCoroutineScope()

    val onLinkClick: (String) -> Unit = { href ->
        when (val action = resolveReaderLink(href)) {
            is ReaderLinkAction.Anchor -> {
                if (action.id == headerTitle?.anchorId) {
                    scope.launch { scrollState.scrollTo(0) }
                } else {
                    anchorRequesters[action.id]?.let { requester ->
                        scope.launch { requester.bringIntoView() }
                    }
                }
            }
            is ReaderLinkAction.OpenWork -> onOpenWork(action.workId)
            is ReaderLinkAction.External -> onOpenHref?.invoke(action.href)
            null -> Unit
        }
    }

    SelectionContainer(modifier = modifier.fillMaxWidth()) {
        ReaderBlockList(
            blocks = bodyBlocks,
            effectiveTitle = effectiveTitle,
            titleInBody = document.titleInBody,
            narrow = narrow,
            articleFocus = articleFocus,
            anchorRequesters = anchorRequesters,
            onLinkClick = onLinkClick,
            pictures = pictures,
        )
    }
}

@Composable
private fun ReaderBlockList(
    blocks: List<ReaderBlock>,
    effectiveTitle: String,
    titleInBody: Boolean,
    narrow: Boolean,
    articleFocus: FocusRequester,
    anchorRequesters: MutableMap<String, BringIntoViewRequester>,
    onLinkClick: (String) -> Unit,
    pictures: ReaderPictureHost?,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(ReaderBlockGap),
    ) {
        blocks.forEachIndexed { index, block ->
            // The text around a picture keeps its own state when the picture goes.
            key(index) {
                if (block is ReaderBlock.Picture) {
                    pictures?.ticket(block.image)?.let { ReaderPicture(block, it, pictures) }
                } else {
                    ReaderBlockView(
                        block = block,
                        effectiveTitle = effectiveTitle,
                        titleInBody = titleInBody,
                        narrow = narrow,
                        articleFocus = articleFocus,
                        anchorRequesters = anchorRequesters,
                        onLinkClick = onLinkClick,
                        pictures = pictures,
                    )
                }
            }
        }
    }
}

@Composable
private fun ReaderBlockView(
    block: ReaderBlock,
    effectiveTitle: String,
    titleInBody: Boolean,
    narrow: Boolean,
    articleFocus: FocusRequester,
    anchorRequesters: MutableMap<String, BringIntoViewRequester>,
    onLinkClick: (String) -> Unit,
    pictures: ReaderPictureHost?,
) {
    val vink = LocalVink.current
    when (block) {
        is ReaderBlock.LiteralParagraph -> {
            Text(
                text = block.text,
                style = vink.text(VinkTextRoles.Reading),
                color = vink.colors[ColorRole.OnSurface],
            )
        }
        is ReaderBlock.Title -> {
            val bring = remember(block.anchorId) { BringIntoViewRequester() }
            anchorRequesters[block.anchorId] = bring
            val titleModifier = Modifier
                .bringIntoViewRequester(bring)
                .padding(top = VinkDimens.Space2)
                .then(
                    if (titleInBody) {
                        Modifier.focusRequester(articleFocus).focusable().testTag("reader-title")
                    } else {
                        Modifier.testTag("reader-title")
                    },
                )
            VinkHeading(
                text = effectiveTitle,
                level = HeadingLevel.H1,
                modifier = titleModifier,
                role = if (narrow) TypeRole.Headline else TypeRole.Display,
            )
        }
        is ReaderBlock.Heading -> {
            val bring = remember(block.anchorId) { BringIntoViewRequester() }
            anchorRequesters[block.anchorId] = bring
            val (level, role) = when (block.level) {
                ReaderHeadingLevel.H1 -> HeadingLevel.H1 to if (narrow) TypeRole.Headline else TypeRole.Display
                ReaderHeadingLevel.H2 -> HeadingLevel.H2 to TypeRole.Title
                ReaderHeadingLevel.H3 -> HeadingLevel.H3 to TypeRole.Section
                ReaderHeadingLevel.H4 -> HeadingLevel.H4 to TypeRole.Label
                ReaderHeadingLevel.H5 -> HeadingLevel.H5 to TypeRole.Label
                ReaderHeadingLevel.H6 -> HeadingLevel.H6 to TypeRole.Label
            }
            val text = remember(block.inlines, vink, onLinkClick) {
                buildReaderAnnotatedString(block.inlines, vink, onLinkClick)
            }
            Text(
                text = text,
                modifier = Modifier
                    .bringIntoViewRequester(bring)
                    .padding(top = VinkDimens.Space2)
                    .semanticsHeading(),
                style = vink.text(role.role),
                color = vink.colors[ColorRole.OnSurface],
            )
        }
        is ReaderBlock.Paragraph -> {
            val text = remember(block.inlines, vink, onLinkClick) {
                buildReaderAnnotatedString(block.inlines, vink, onLinkClick)
            }
            Text(
                text = text,
                style = vink.text(VinkTextRoles.Reading),
                color = vink.colors[ColorRole.OnSurface],
            )
        }
        is ReaderBlock.Quote -> {
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(IntrinsicSize.Min)
                    .padding(vertical = VinkDimens.Space1),
            ) {
                Box(
                    Modifier
                        .width(3.dp)
                        .fillMaxHeight()
                        .background(vink.colors[ColorRole.OutlineVariant]),
                )
                ReaderBlockList(
                    blocks = block.blocks,
                    effectiveTitle = effectiveTitle,
                    titleInBody = titleInBody,
                    narrow = narrow,
                    articleFocus = articleFocus,
                    anchorRequesters = anchorRequesters,
                    onLinkClick = onLinkClick,
                    pictures = pictures,
                    modifier = Modifier.weight(1f).padding(start = VinkDimens.Space4),
                )
            }
        }
        is ReaderBlock.CodeBlock -> {
            VinkSurface(
                modifier = Modifier.fillMaxWidth(),
                tone = SurfaceTone.Low,
                radius = Radius.Md,
                padding = Space.S4,
            ) {
                Box(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
                    Text(
                        text = block.code,
                        style = vink.text(VinkTextRoles.Code),
                        color = vink.colors[ColorRole.OnSurface],
                    )
                }
            }
        }
        is ReaderBlock.LiteralBlock -> {
            Text(
                text = block.text,
                style = vink.text(VinkTextRoles.Reading),
                color = vink.colors[ColorRole.OnSurface],
            )
        }
        is ReaderBlock.BulletList -> {
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            ) {
                block.items.forEach { item ->
                    ReaderListItemRow(
                        marker = "•",
                        item = item,
                        effectiveTitle = effectiveTitle,
                        titleInBody = titleInBody,
                        narrow = narrow,
                        articleFocus = articleFocus,
                        anchorRequesters = anchorRequesters,
                        onLinkClick = onLinkClick,
                        pictures = pictures,
                    )
                }
            }
        }
        is ReaderBlock.OrderedList -> {
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            ) {
                block.items.forEachIndexed { index, item ->
                    ReaderListItemRow(
                        marker = "${block.start + index}.",
                        item = item,
                        effectiveTitle = effectiveTitle,
                        titleInBody = titleInBody,
                        narrow = narrow,
                        articleFocus = articleFocus,
                        anchorRequesters = anchorRequesters,
                        onLinkClick = onLinkClick,
                        pictures = pictures,
                    )
                }
            }
        }
        ReaderBlock.Rule -> {
            VinkDivider(
                modifier = Modifier.padding(vertical = VinkDimens.Space2),
                decorative = true,
            )
        }
        // Drawn by the list, which leaves no gap for a picture that may not be shown.
        is ReaderBlock.Picture -> Unit
    }
}

@Composable
private fun ReaderListItemRow(
    marker: String,
    item: ReaderListItem,
    effectiveTitle: String,
    titleInBody: Boolean,
    narrow: Boolean,
    articleFocus: FocusRequester,
    anchorRequesters: MutableMap<String, BringIntoViewRequester>,
    onLinkClick: (String) -> Unit,
    pictures: ReaderPictureHost?,
) {
    val vink = LocalVink.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
    ) {
        Text(
            text = marker,
            modifier = Modifier.widthIn(min = VinkDimens.Space4),
            style = vink.text(VinkTextRoles.Reading),
            color = vink.colors[ColorRole.OnSurfaceVariant],
        )
        ReaderBlockList(
            blocks = item.blocks,
            effectiveTitle = effectiveTitle,
            titleInBody = titleInBody,
            narrow = narrow,
            articleFocus = articleFocus,
            anchorRequesters = anchorRequesters,
            onLinkClick = onLinkClick,
            pictures = pictures,
            modifier = Modifier.weight(1f),
        )
    }
}

private fun Modifier.semanticsHeading(): Modifier =
    semantics {
        heading()
    }

private fun buildReaderAnnotatedString(
    inlines: List<ReaderInline>,
    vink: VinkScopeState,
    onLinkClick: (String) -> Unit,
): AnnotatedString = buildAnnotatedString {
    val codeStyle = SpanStyle(
        fontFamily = vink.fonts.code,
        fontSize = vink.text(VinkTextRoles.Code).fontSize,
        background = vink.colors[ColorRole.SurfaceContainerHigh],
    )
    val linkStyle = TextLinkStyles(
        style = SpanStyle(
            color = vink.colors[ColorRole.Primary],
            textDecoration = TextDecoration.Underline,
        ),
    )

    fun appendAll(items: List<ReaderInline>) {
        for (inline in items) {
            when (inline) {
                is ReaderInline.Text -> append(inline.text)
                is ReaderInline.Code -> withStyle(codeStyle) { append(inline.code) }
                is ReaderInline.ImageAlt -> withStyle(SpanStyle(color = vink.colors[ColorRole.OnSurfaceVariant])) {
                    append(inline.alt)
                }
                ReaderInline.LineBreak -> append('\n')
                is ReaderInline.Emphasis -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) {
                    appendAll(inline.children)
                }
                is ReaderInline.Strong -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) {
                    appendAll(inline.children)
                }
                is ReaderInline.Link -> {
                    if (resolveReaderLink(inline.href) == null) {
                        appendAll(inline.children)
                    } else {
                        withLink(LinkAnnotation.Clickable(inline.href, linkStyle) { onLinkClick(inline.href) }) {
                            appendAll(inline.children)
                        }
                    }
                }
            }
        }
    }

    appendAll(inlines)
}
