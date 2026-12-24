package vink.mobile.shared.ui.reader

import org.intellij.markdown.IElementType
import org.intellij.markdown.MarkdownElementTypes
import org.intellij.markdown.MarkdownTokenTypes
import org.intellij.markdown.ast.ASTNode
import org.intellij.markdown.flavours.commonmark.CommonMarkFlavourDescriptor
import org.intellij.markdown.html.entities.EntityConverter
import org.intellij.markdown.parser.CancellationToken
import org.intellij.markdown.parser.LinkMap
import org.intellij.markdown.parser.MarkdownParser
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.ReaderImage

private const val MAX_NESTING = 24
private const val EXCERPT_TARGET = 120
private const val EXCERPT_MAX_CHARS = 160

enum class ReaderHeadingLevel { H1, H2, H3, H4, H5, H6 }

sealed interface ReaderInline {
    data class Text(val text: String) : ReaderInline
    data class Code(val code: String) : ReaderInline
    data class Emphasis(val children: List<ReaderInline>) : ReaderInline
    data class Strong(val children: List<ReaderInline>) : ReaderInline
    data class Link(val href: String, val children: List<ReaderInline>) : ReaderInline

    /** The description of an image. [asset] names a stored picture; it grants nothing by itself. */
    data class ImageAlt(val alt: String, val asset: AssetId? = null) : ReaderInline
    data object LineBreak : ReaderInline
}

data class ReaderListItem(val blocks: List<ReaderBlock>)

sealed interface ReaderBlock {
    data class LiteralParagraph(val text: String) : ReaderBlock
    data class Title(val anchorId: String) : ReaderBlock
    data class Heading(
        val level: ReaderHeadingLevel,
        val anchorId: String,
        val inlines: List<ReaderInline>,
    ) : ReaderBlock
    data class Paragraph(val inlines: List<ReaderInline>) : ReaderBlock
    data class Quote(val blocks: List<ReaderBlock>) : ReaderBlock
    data class CodeBlock(val code: String) : ReaderBlock
    data class LiteralBlock(val text: String) : ReaderBlock
    data class BulletList(val items: List<ReaderListItem>) : ReaderBlock
    data class OrderedList(val start: Long, val items: List<ReaderListItem>) : ReaderBlock
    data object Rule : ReaderBlock

    /** A picture the App listed for this revision, where its reference stands. See [withPictures]. */
    data class Picture(val image: ReaderImage, val alt: String, /** From 1, in reading order. */ val number: Int) : ReaderBlock
}

/**
 * Ephemeral reading projection of a [Document]. Never normalizes or rewrites the underlying
 * [Document.source] (NFD, indentation, emoji and line endings stay intact).
 */
data class ReaderDocument(
    val format: DocumentFormat,
    val blocks: List<ReaderBlock>,
    val hasH1: Boolean,
    val leadingH1: Boolean,
) {
    /** True when the effective H1 lives inside the body rather than at the top of the article. */
    val titleInBody: Boolean get() = hasH1 && !leadingH1

    companion object {
        fun project(document: Document): ReaderDocument = when (document.format) {
            DocumentFormat.LegacyLiteral -> projectLegacyLiteral(document.source)
            DocumentFormat.Markdown -> projectMarkdown(document.source)
        }
    }
}

/**
 * Give every reference to a listed picture its own block, in source order. Any other image keeps
 * its description in the text and requests nothing. The rest of the document is unchanged.
 */
internal fun List<ReaderBlock>.withPictures(images: List<ReaderImage>): List<ReaderBlock> =
    if (images.isEmpty()) this else PicturePlacer(images.associateBy { it.asset }).blocks(this)

private class PicturePlacer(private val images: Map<AssetId, ReaderImage>) {
    private var placed = 0

    fun blocks(source: List<ReaderBlock>): List<ReaderBlock> = source.flatMap { block ->
        when (block) {
            is ReaderBlock.Paragraph -> split(block, block.inlines) { ReaderBlock.Paragraph(it) }
            is ReaderBlock.Heading -> split(block, block.inlines) { block.copy(inlines = it) }
            is ReaderBlock.Quote -> listOf(ReaderBlock.Quote(blocks(block.blocks)))
            is ReaderBlock.BulletList -> listOf(ReaderBlock.BulletList(items(block.items)))
            is ReaderBlock.OrderedList -> listOf(block.copy(items = items(block.items)))
            else -> listOf(block)
        }
    }

    private fun items(source: List<ReaderListItem>) = source.map { ReaderListItem(blocks(it.blocks)) }

    private fun split(
        whole: ReaderBlock,
        inlines: List<ReaderInline>,
        text: (List<ReaderInline>) -> ReaderBlock,
    ): List<ReaderBlock> {
        val pieces = pieces(inlines)
        if (pieces.none { it is Piece.Picture }) return listOf(whole)
        val out = mutableListOf<ReaderBlock>()
        val run = mutableListOf<ReaderInline>()
        fun flush(beforePicture: Boolean) {
            // A line break or space next to a picture would draw an empty line in a poem.
            val trimmed = run.trimEdges(start = out.isNotEmpty(), end = beforePicture)
            run.clear()
            if (trimmed.isNotEmpty()) out += text(trimmed)
        }
        for (piece in pieces) {
            when (piece) {
                is Piece.Inline -> run += piece.value
                is Piece.Picture -> {
                    flush(beforePicture = true)
                    out += ReaderBlock.Picture(piece.image, piece.alt, ++placed)
                }
            }
        }
        flush(beforePicture = false)
        return out
    }

    private sealed interface Piece {
        class Inline(val value: ReaderInline) : Piece
        class Picture(val image: ReaderImage, val alt: String) : Piece
    }

    private fun pieces(inlines: List<ReaderInline>): List<Piece> = inlines.flatMap { inline ->
        when (inline) {
            is ReaderInline.ImageAlt -> {
                val image = inline.asset?.let(images::get)
                listOf(if (image == null) Piece.Inline(inline) else Piece.Picture(image, inline.alt))
            }
            is ReaderInline.Emphasis -> wrap(inline, inline.children, ReaderInline::Emphasis)
            is ReaderInline.Strong -> wrap(inline, inline.children, ReaderInline::Strong)
            is ReaderInline.Link -> {
                // As on Web, a link around a picture stops being one: a retry never sits in a link.
                val inner = pieces(inline.children)
                if (inner.any { it is Piece.Picture }) inner else listOf(Piece.Inline(inline))
            }
            else -> listOf(Piece.Inline(inline))
        }
    }

    private fun wrap(
        whole: ReaderInline,
        children: List<ReaderInline>,
        container: (List<ReaderInline>) -> ReaderInline,
    ): List<Piece> {
        val inner = pieces(children)
        if (inner.none { it is Piece.Picture }) return listOf(Piece.Inline(whole))
        val out = mutableListOf<Piece>()
        val run = mutableListOf<ReaderInline>()
        fun flush() {
            if (run.isNotEmpty()) out += Piece.Inline(container(run.toList()))
            run.clear()
        }
        for (piece in inner) {
            when (piece) {
                is Piece.Inline -> run += piece.value
                is Piece.Picture -> {
                    flush()
                    out += piece
                }
            }
        }
        flush()
        return out
    }
}

/** Drop breaks and spaces at the chosen edges; a run with no visible text becomes empty. */
private fun List<ReaderInline>.trimEdges(start: Boolean, end: Boolean): List<ReaderInline> {
    if (buildString { plainText(this@trimEdges, this) }.isBlank()) return emptyList()
    val out = toMutableList()
    fun trim(at: () -> Int, cut: (String) -> String) {
        while (out.isNotEmpty()) {
            val index = at()
            when (val edge = out[index]) {
                ReaderInline.LineBreak -> out.removeAt(index)
                is ReaderInline.Text -> {
                    val text = cut(edge.text)
                    if (text.isNotEmpty()) {
                        out[index] = ReaderInline.Text(text)
                        return
                    }
                    out.removeAt(index)
                }
                else -> return
            }
        }
    }
    if (start) trim({ 0 }) { it.trimStart() }
    if (end) trim({ out.lastIndex }) { it.trimEnd() }
    return out
}

internal fun splitLegacyParagraphs(source: String): List<List<String>> {
    val blocks = mutableListOf<List<String>>()
    val current = mutableListOf<String>()
    for (rawLine in source.split('\n')) {
        val noCrLf = if (rawLine.endsWith('\r')) rawLine.dropLast(1) else rawLine
        for (line in noCrLf.split('\r')) {
            if (line.trim().isEmpty()) {
                if (current.isNotEmpty()) {
                    blocks += current.toList()
                    current.clear()
                }
            } else {
                current += line
            }
        }
    }
    if (current.isNotEmpty()) {
        blocks += current.toList()
    }
    return blocks
}

private fun projectLegacyLiteral(source: String): ReaderDocument {
    val blocks = splitLegacyParagraphs(source).map { lines ->
        ReaderBlock.LiteralParagraph(lines.joinToString("\n"))
    }
    return ReaderDocument(
        format = DocumentFormat.LegacyLiteral,
        blocks = blocks,
        hasH1 = false,
        leadingH1 = false,
    )
}

internal fun firstH1Projection(source: String): String {
    val tree = parseCommonMark(source)
    val h1 = findFirstH1(tree, source) ?: return ""
    return h1.titleText
}

internal fun leadingH1Projection(source: String): String {
    val tree = parseCommonMark(source)
    val ctx = MarkdownWalkContext(source, LinkMap.buildLinkMap(tree, source))
    val firstBlock = ctx.firstTopLevelBlock(tree.children) ?: return ""
    if (firstBlock !is ReaderBlock.Title) return ""
    return findFirstH1(tree, source)?.titleText ?: ""
}

internal fun documentDescription(document: Document): String {
    val snippet = Snippet()
    when (document.format) {
        DocumentFormat.LegacyLiteral -> snippet.append(document.source)
        DocumentFormat.Markdown -> snippet.visit(projectMarkdown(document.source, forDescription = true).blocks)
    }
    return snippet.text.toString()
}

private fun parseCommonMark(source: String): ASTNode =
    MarkdownParser(CommonMarkFlavourDescriptor(), assertionsEnabled = false, cancellationToken = CancellationToken.NonCancellable)
        .buildMarkdownTreeFromString(source as CharSequence)

private fun projectMarkdown(source: String, forDescription: Boolean = false): ReaderDocument {
    val root = parseCommonMark(source)
    val linkMap = LinkMap.buildLinkMap(root, source)
    val ctx = MarkdownWalkContext(source, linkMap, forDescription)
    val blocks = ctx.walkBlocks(root.children, depth = 0, insideBlockQuote = false)
    if (blocks == null) {
        return literalFallback(source, root)
    }
    val leadingH1 = blocks.firstOrNull() is ReaderBlock.Title
    return ReaderDocument(
        format = DocumentFormat.Markdown,
        blocks = blocks,
        hasH1 = ctx.hasH1,
        leadingH1 = leadingH1,
    )
}

private fun literalFallback(source: String, root: ASTNode): ReaderDocument {
    val firstH1 = findFirstH1(root, source)
    if (firstH1 == null) {
        val blocks = if (source.isEmpty()) emptyList() else listOf(ReaderBlock.LiteralBlock(source))
        return ReaderDocument(
            format = DocumentFormat.Markdown,
            blocks = blocks,
            hasH1 = false,
            leadingH1 = false,
        )
    }
    val blocks = buildList {
        if (firstH1.startOffset > 0) {
            add(ReaderBlock.LiteralBlock(source.substring(0, firstH1.startOffset)))
        }
        add(ReaderBlock.Title("muc-${firstH1.ordinal}"))
        if (firstH1.endOffset < source.length) {
            add(ReaderBlock.LiteralBlock(source.substring(firstH1.endOffset)))
        }
    }
    return ReaderDocument(
        format = DocumentFormat.Markdown,
        blocks = blocks,
        hasH1 = true,
        leadingH1 = false,
    )
}

// The Kotlin parser can tokenize hyphenated HTML elements as separate text
// tokens. Match just the original tag at a literal '<', before entity decoding.
private val customTag = Regex(
    """</[A-Za-z][A-Za-z0-9]*-[A-Za-z0-9-]*\s*>|""" +
        """<[A-Za-z][A-Za-z0-9]*-[A-Za-z0-9-]*(?:\s+[A-Za-z_:][A-Za-z0-9_.:-]*(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>\x60]+))?)*\s*/?>""",
)

private class MarkdownWalkContext(
    private val source: String,
    private val linkMap: LinkMap,
    private val forDescription: Boolean = false,
) {
    var headingCount = 0
        private set
    var hasH1 = false
        private set

    fun firstTopLevelBlock(nodes: List<ASTNode>): ReaderBlock? =
        walkBlocks(nodes, depth = 0, insideBlockQuote = false)?.firstOrNull()

    fun walkBlocks(nodes: List<ASTNode>, depth: Int, insideBlockQuote: Boolean): List<ReaderBlock>? {
        val out = mutableListOf<ReaderBlock>()
        val contentNodes = nodes.filter(::isContentBlock)
        var i = 0
        while (i < contentNodes.size) {
            val node = contentNodes[i]
            if (node.type == MarkdownElementTypes.PARAGRAPH) {
                if (depth >= MAX_NESTING) return null
                val segments = splitParagraphForSetext(node, source, insideBlockQuote).toMutableList()
                val next = contentNodes.getOrNull(i + 1)
                if (next != null && isDashSetextPair(node, next, source, insideBlockQuote)) {
                    val last = segments.lastOrNull()
                    if (last is ParagraphSegment.Body) {
                        segments[segments.lastIndex] = ParagraphSegment.SetextHeading(
                            level = ReaderHeadingLevel.H2,
                            inlineNodes = last.inlineNodes,
                            startOffset = last.startOffset,
                            endOffset = next.endOffset,
                        )
                        i++
                    }
                }
                for (segment in segments) {
                    out += when (segment) {
                        is ParagraphSegment.SetextHeading -> buildSetextSegmentBlock(segment, depth) ?: return null
                        is ParagraphSegment.Body -> {
                            val inlines = walkInlines(segment.inlineNodes, depth + 1) ?: return null
                            ReaderBlock.Paragraph(inlines)
                        }
                    }
                }
            } else {
                val block = walkSingleBlock(node, depth) ?: return null
                out += block
            }
            i++
        }
        return out
    }

    private fun buildSetextSegmentBlock(segment: ParagraphSegment.SetextHeading, depth: Int): ReaderBlock? {
        headingCount++
        val id = "muc-$headingCount"
        val trimmed = trimHeadingNodes(segment.inlineNodes)
        return if (segment.level == ReaderHeadingLevel.H1 && !hasH1) {
            hasH1 = true
            walkInlines(trimmed, depth + 1) ?: return null
            ReaderBlock.Title(id)
        } else {
            val inlines = walkInlines(trimmed, depth + 1) ?: return null
            ReaderBlock.Heading(segment.level, id, inlines)
        }
    }

    private fun walkSingleBlock(node: ASTNode, depth: Int): ReaderBlock? {
        if (depth >= MAX_NESTING) return null
        return when (node.type) {
            MarkdownElementTypes.ATX_1, MarkdownElementTypes.SETEXT_1 -> {
                headingCount++
                val id = "muc-$headingCount"
                if (!hasH1) {
                    hasH1 = true
                    // Consume children depth check for parity with nested headings inside quotes.
                    val contentNodes = headingContentChildren(node)
                    walkInlines(contentNodes, depth + 1) ?: return null
                    ReaderBlock.Title(id)
                } else {
                    val inlines = walkInlines(headingContentChildren(node), depth + 1) ?: return null
                    ReaderBlock.Heading(ReaderHeadingLevel.H1, id, inlines)
                }
            }
            MarkdownElementTypes.ATX_2, MarkdownElementTypes.SETEXT_2 ->
                heading(ReaderHeadingLevel.H2, node, depth)
            MarkdownElementTypes.ATX_3 -> heading(ReaderHeadingLevel.H3, node, depth)
            MarkdownElementTypes.ATX_4 -> heading(ReaderHeadingLevel.H4, node, depth)
            MarkdownElementTypes.ATX_5 -> heading(ReaderHeadingLevel.H5, node, depth)
            MarkdownElementTypes.ATX_6 -> heading(ReaderHeadingLevel.H6, node, depth)
            MarkdownElementTypes.BLOCK_QUOTE -> {
                val inner = walkBlocks(node.children, depth + 1, insideBlockQuote = true) ?: return null
                ReaderBlock.Quote(inner)
            }
            MarkdownElementTypes.CODE_FENCE -> ReaderBlock.CodeBlock(extractCodeFence(node))
            MarkdownElementTypes.CODE_BLOCK -> ReaderBlock.CodeBlock(extractIndentedCode(node))
            MarkdownElementTypes.HTML_BLOCK -> ReaderBlock.LiteralBlock(extractHtmlBlock(node))
            MarkdownElementTypes.UNORDERED_LIST -> {
                val items = walkListItems(node.children, depth + 1) ?: return null
                ReaderBlock.BulletList(items)
            }
            MarkdownElementTypes.ORDERED_LIST -> {
                val start = extractOrderedStart(node)
                val items = walkListItems(node.children, depth + 1) ?: return null
                ReaderBlock.OrderedList(start, items)
            }
            else -> if (node.type == MarkdownTokenTypes.HORIZONTAL_RULE) {
                ReaderBlock.Rule
            } else {
                // Unknown block node: fail closed to literal fallback.
                null
            }
        }
    }

    private fun heading(level: ReaderHeadingLevel, node: ASTNode, depth: Int): ReaderBlock? {
        headingCount++
        val inlines = walkInlines(headingContentChildren(node), depth + 1) ?: return null
        return ReaderBlock.Heading(level, "muc-$headingCount", inlines)
    }

    private fun walkListItems(children: List<ASTNode>, depth: Int): List<ReaderListItem>? {
        val items = mutableListOf<ReaderListItem>()
        for (child in children) {
            if (child.type != MarkdownElementTypes.LIST_ITEM) continue
            if (depth >= MAX_NESTING) return null
            val blocks = walkBlocks(child.children, depth + 1, insideBlockQuote = false) ?: return null
            items += ReaderListItem(blocks)
        }
        return items
    }

    private fun walkInlines(nodes: List<ASTNode>, depth: Int): List<ReaderInline>? {
        val out = mutableListOf<ReaderInline>()
        val rawBuffer = StringBuilder()
        var stripLeadingSpaceAfterBreak = false

        fun flushRaw() {
            if (rawBuffer.isEmpty()) return
            val decoded = decodeEntitiesAndEscapes(rawBuffer.toString())
            rawBuffer.clear()
            if (decoded.isNotEmpty()) out += ReaderInline.Text(decoded)
        }

        var index = 0
        while (index < nodes.size) {
            val node = nodes[index]
            if (forDescription && node.endOffset == node.startOffset + 1 && source[node.startOffset] == '<') {
                val tag = customTag.matchAt(source, node.startOffset)
                if (tag != null) {
                    while (index < nodes.size && nodes[index].endOffset <= tag.range.last + 1) index++
                    continue
                }
            }
            when (node.type) {
                MarkdownTokenTypes.BLOCK_QUOTE,
                MarkdownTokenTypes.ATX_HEADER,
                -> {
                    // Structural markers inside quotes/headings are never rendered as body text.
                }
                MarkdownTokenTypes.WHITE_SPACE -> {
                    if (!stripLeadingSpaceAfterBreak) {
                        rawBuffer.append(slice(node))
                    }
                }
                MarkdownTokenTypes.EOL -> {
                    flushRaw()
                    if (index > 0 && index < nodes.lastIndex && out.lastOrNull() != ReaderInline.LineBreak) {
                        out += ReaderInline.LineBreak
                    }
                    stripLeadingSpaceAfterBreak = true
                }
                MarkdownTokenTypes.HARD_LINE_BREAK -> {
                    flushRaw()
                    if (out.lastOrNull() != ReaderInline.LineBreak) {
                        out += ReaderInline.LineBreak
                    }
                    stripLeadingSpaceAfterBreak = true
                }
                MarkdownTokenTypes.HTML_TAG -> {
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    // Keep literal tags in the reader, omit them from the plain-text snippet.
                    if (!forDescription) out += ReaderInline.Text(slice(node))
                }
                MarkdownElementTypes.CODE_SPAN -> {
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    out += ReaderInline.Code(extractCodeSpan(node))
                }
                MarkdownElementTypes.EMPH -> {
                    if (depth >= MAX_NESTING) return null
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    val inner = trimMarkerChildren(node.children, MarkdownTokenTypes.EMPH)
                    val children = walkInlines(inner, depth + 1) ?: return null
                    out += ReaderInline.Emphasis(children)
                }
                MarkdownElementTypes.STRONG -> {
                    if (depth >= MAX_NESTING) return null
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    val inner = trimMarkerChildren(node.children, MarkdownTokenTypes.EMPH)
                    val children = walkInlines(inner, depth + 1) ?: return null
                    out += ReaderInline.Strong(children)
                }
                MarkdownElementTypes.INLINE_LINK,
                MarkdownElementTypes.FULL_REFERENCE_LINK,
                MarkdownElementTypes.SHORT_REFERENCE_LINK,
                -> {
                    if (depth >= MAX_NESTING) return null
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    val inlines = buildLinkInlines(node, depth) ?: return null
                    out += inlines
                }
                MarkdownElementTypes.AUTOLINK -> {
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    out += buildAutolinkInline(node)
                }
                MarkdownElementTypes.IMAGE -> {
                    if (depth >= MAX_NESTING) return null
                    stripLeadingSpaceAfterBreak = false
                    flushRaw()
                    out += buildImageAltInline(node, depth) ?: return null
                }
                else -> {
                    stripLeadingSpaceAfterBreak = false
                    if (node.children.isEmpty()) {
                        rawBuffer.append(slice(node))
                    } else {
                        flushRaw()
                        val nested = walkInlines(node.children, depth) ?: return null
                        out += nested
                    }
                }
            }
            index++
        }
        flushRaw()
        return coalesceText(out)
    }

    // JetBrains parses reference candidates even without a matching definition.
    // Only a resolved reference is a link/image in CommonMark.
    private fun unresolvedReference(node: ASTNode): Boolean =
        (node.type == MarkdownElementTypes.FULL_REFERENCE_LINK ||
            node.type == MarkdownElementTypes.SHORT_REFERENCE_LINK) && resolveLinkDestination(node) == null

    private fun buildLinkInlines(node: ASTNode, depth: Int): List<ReaderInline>? {
        if (unresolvedReference(node)) return listOf(ReaderInline.Text(slice(node)))
        val labelNode = node.children.firstOrNull { it.type == MarkdownElementTypes.LINK_TEXT }
            ?: node.children.firstOrNull { it.type == MarkdownElementTypes.LINK_LABEL }
        val innerNodes = labelNode?.let(::trimLinkBrackets) ?: emptyList()
        val children = walkInlines(innerNodes, depth + 1) ?: return null
        val href = resolveLinkDestination(node)
        val labelText = buildString { plainText(children, this) }
        val safe = if (labelText.isBlank()) null else href?.let(::safeMarkdownHref)
        return if (safe != null) listOf(ReaderInline.Link(safe, children)) else children
    }

    private fun buildAutolinkInline(node: ASTNode): ReaderInline {
        val urlNode = node.children.firstOrNull {
            it.type == MarkdownTokenTypes.AUTOLINK || it.type == MarkdownTokenTypes.EMAIL_AUTOLINK
        }
        val raw = urlNode?.let(::slice)?.trim() ?: slice(node).removeSurrounding("<", ">")
        val decoded = decodeEntitiesOnly(raw)
        val safe = if (urlNode?.type == MarkdownTokenTypes.EMAIL_AUTOLINK) null else safeMarkdownHref(decoded)
        val label = ReaderInline.Text(decoded)
        return if (safe != null) ReaderInline.Link(safe, listOf(label)) else label
    }

    private fun buildImageAltInline(node: ASTNode, depth: Int): ReaderInline? {
        val linkNode = node.children.firstOrNull {
            it.type == MarkdownElementTypes.INLINE_LINK ||
                it.type == MarkdownElementTypes.FULL_REFERENCE_LINK ||
                it.type == MarkdownElementTypes.SHORT_REFERENCE_LINK
        }
        if (linkNode != null && unresolvedReference(linkNode)) return ReaderInline.Text(slice(node))
        val labelNode = (linkNode ?: node).children.firstOrNull {
            it.type == MarkdownElementTypes.LINK_TEXT || it.type == MarkdownElementTypes.LINK_LABEL
        }
        val inlines = walkInlines(labelNode?.let(::trimLinkBrackets) ?: emptyList(), depth + 1) ?: return null
        val alt = buildString { plainText(inlines, this) }
        val asset = linkNode?.let(::resolveLinkDestination)?.let(AssetId::fromDestination)
        return ReaderInline.ImageAlt(if (!forDescription && alt.isBlank()) "Ảnh" else alt, asset)
    }

    private fun resolveLinkDestination(node: ASTNode): String? = when (node.type) {
        MarkdownElementTypes.INLINE_LINK -> {
            val destNode = node.children.firstOrNull { it.type == MarkdownElementTypes.LINK_DESTINATION }
            destNode?.let { raw ->
                val text = slice(raw).let { s ->
                    if (s.startsWith('<') && s.endsWith('>') && s.length >= 2) s.substring(1, s.length - 1) else s
                }
                decodeEntitiesAndEscapes(text)
            }
        }
        MarkdownElementTypes.FULL_REFERENCE_LINK, MarkdownElementTypes.SHORT_REFERENCE_LINK -> {
            val labelNode = node.children.lastOrNull { it.type == MarkdownElementTypes.LINK_LABEL }
            labelNode?.let { label ->
                linkMap.getLinkInfo(slice(label))?.destination?.let { dest ->
                    decodeEntitiesAndEscapes(dest.toString())
                }
            }
        }
        else -> null
    }

    private fun headingContentChildren(node: ASTNode): List<ASTNode> {
        val content = node.children.firstOrNull {
            it.type == MarkdownTokenTypes.ATX_CONTENT || it.type == MarkdownTokenTypes.SETEXT_CONTENT
        } ?: return emptyList()
        return trimHeadingNodes(content.children)
    }

    private fun extractCodeFence(node: ASTNode): String {
        val lines = mutableListOf<String>()
        var seenStart = false
        for (child in node.children) {
            when (child.type) {
                MarkdownTokenTypes.CODE_FENCE_START -> seenStart = true
                MarkdownTokenTypes.CODE_FENCE_END -> break
                MarkdownTokenTypes.CODE_FENCE_CONTENT -> lines += slice(child)
                MarkdownTokenTypes.EOL -> if (seenStart && lines.isNotEmpty()) lines += "\n"
            }
        }
        // Drop the trailing newline immediately before closing fence if present.
        val joined = buildString {
            for (part in lines) append(part)
        }
        return joined.removeSuffix("\n")
    }

    private fun extractIndentedCode(node: ASTNode): String {
        val lines = node.children.filter { it.type == MarkdownTokenTypes.CODE_LINE }.map { child ->
            stripFourIndent(slice(child))
        }
        return lines.joinToString("\n")
    }

    private fun extractHtmlBlock(node: ASTNode): String =
        node.children
            .filter { it.type != MarkdownTokenTypes.BLOCK_QUOTE }
            .joinToString("") { slice(it) }
            .trimEnd('\r', '\n')

    private fun extractCodeSpan(node: ASTNode): String {
        val inner = node.children.filter { it.type != MarkdownTokenTypes.BACKTICK }
        val raw = inner.joinToString("") { child ->
            if (child.type == MarkdownTokenTypes.EOL) " " else slice(child)
        }.replace('\n', ' ').replace('\r', ' ')
        return if (raw.length >= 2 && raw.startsWith(' ') && raw.endsWith(' ') && raw.any { it != ' ' }) {
            raw.substring(1, raw.length - 1)
        } else {
            raw
        }
    }

    private fun extractOrderedStart(node: ASTNode): Long {
        val firstItem = node.children.firstOrNull { it.type == MarkdownElementTypes.LIST_ITEM } ?: return 1L
        val marker = firstItem.children.firstOrNull { it.type == MarkdownTokenTypes.LIST_NUMBER } ?: return 1L
        val digits = slice(marker).takeWhile { it in '0'..'9' }
        return digits.toLongOrNull() ?: 1L
    }

    private fun slice(node: ASTNode): String = source.substring(node.startOffset, node.endOffset)
}

private fun coalesceText(inlines: List<ReaderInline>): List<ReaderInline> {
    val flat = mutableListOf<ReaderInline>()
    for (item in inlines) {
        if (item is ReaderInline.Text) {
            if (item.text.isEmpty()) continue
            val prev = flat.lastOrNull()
            if (prev is ReaderInline.Text) {
                flat[flat.lastIndex] = ReaderInline.Text(prev.text + item.text)
            } else {
                flat += item
            }
        } else {
            flat += item
        }
    }
    return flat
}

private fun trimMarkerChildren(children: List<ASTNode>, markerType: IElementType): List<ASTNode> {
    var start = 0
    var end = children.size
    while (start < end && children[start].type == markerType) start++
    while (end > start && children[end - 1].type == markerType) end--
    return children.subList(start, end)
}

private fun trimLinkBrackets(labelNode: ASTNode): List<ASTNode> {
    val children = labelNode.children
    var start = 0
    var end = children.size
    if (start < end && children[start].type == MarkdownTokenTypes.LBRACKET) start++
    if (end > start && children[end - 1].type == MarkdownTokenTypes.RBRACKET) end--
    return children.subList(start, end)
}

private val ENTITY_OR_ESCAPE_REGEX =
    Regex("""&(?:[a-zA-Z0-9]+|#[0-9]{1,8}|#[xX][a-fA-F0-9]{1,8});|\\([!"#$%&'()*+,\-./:;<=>?@\[\\\]^_`{|}~])""")

private val ENTITY_ONLY_REGEX =
    Regex("""&(?:[a-zA-Z0-9]+|#[0-9]{1,8}|#[xX][a-fA-F0-9]{1,8});""")

private fun decodeSingleEntity(entityToken: String): String {
    if (entityToken.startsWith("&#")) {
        val body = entityToken.substring(2, entityToken.length - 1)
        val rawCodePoint = if (body.startsWith('x') || body.startsWith('X')) {
            body.substring(1).toIntOrNull(16)
        } else {
            body.toIntOrNull(10)
        }
        val cp = if (rawCodePoint == null || rawCodePoint == 0 || rawCodePoint > 0x10FFFF || rawCodePoint in 0xD800..0xDFFF) {
            0xFFFD
        } else {
            rawCodePoint
        }
        return if (cp <= 0xFFFF) {
            cp.toChar().toString()
        } else {
            val u = cp - 0x10000
            charArrayOf(((u ushr 10) + 0xD800).toChar(), ((u and 0x3FF) + 0xDC00).toChar()).concatToString()
        }
    }
    val converted = EntityConverter.replaceEntities(entityToken, processEntities = true, processEscapes = false)
    return when (converted) {
        "&lt;" -> "<"
        "&gt;" -> ">"
        "&amp;" -> "&"
        "&quot;" -> "\""
        else -> converted
    }
}

private fun decodeEntitiesOnly(text: String): String =
    ENTITY_ONLY_REGEX.replace(text) { match -> decodeSingleEntity(match.value) }

private fun decodeEntitiesAndEscapes(text: String): String =
    ENTITY_OR_ESCAPE_REGEX.replace(text) { match ->
        val escaped = match.groupValues[1]
        if (escaped.isNotEmpty()) escaped else decodeSingleEntity(match.value)
    }

private fun stripFourIndent(line: String): String {
    var col = 0
    var idx = 0
    while (idx < line.length && col < 4) {
        when (line[idx]) {
            ' ' -> {
                col++
                idx++
            }
            '\t' -> {
                val advance = 4 - (col % 4)
                col += advance
                idx++
            }
            else -> break
        }
    }
    return line.substring(idx)
}

private fun isContentBlock(node: ASTNode): Boolean = when (node.type) {
    MarkdownTokenTypes.EOL,
    MarkdownTokenTypes.WHITE_SPACE,
    MarkdownTokenTypes.BLOCK_QUOTE,
    MarkdownTokenTypes.LIST_BULLET,
    MarkdownTokenTypes.LIST_NUMBER,
    MarkdownElementTypes.LINK_DEFINITION,
    -> false
    else -> true
}

private fun isTrimmedHeadingToken(node: ASTNode): Boolean =
    node.type == MarkdownTokenTypes.WHITE_SPACE || node.type == MarkdownTokenTypes.EOL

private fun trimHeadingNodes(raw: List<ASTNode>): List<ASTNode> {
    var start = 0
    var end = raw.size
    while (start < end && isTrimmedHeadingToken(raw[start])) start++
    while (end > start && isTrimmedHeadingToken(raw[end - 1])) end--
    return raw.subList(start, end)
}

private val SETEXT_UNDERLINE_REGEX = Regex("""^ {0,3}(=+|-+) *$""")
private val DASH_UNDERLINE_REGEX = Regex("""^ {0,3}-+ *$""")
private val BLOCK_QUOTE_PREFIX_REGEX = Regex("""^ {0,3}(?:> ?)*$""")

private sealed interface ParagraphSegment {
    data class SetextHeading(
        val level: ReaderHeadingLevel,
        val inlineNodes: List<ASTNode>,
        val startOffset: Int,
        val endOffset: Int,
    ) : ParagraphSegment

    data class Body(val inlineNodes: List<ASTNode>, val startOffset: Int) : ParagraphSegment
}

private data class ParagraphLine(
    val nodes: List<ASTNode>,
    val eolBefore: ASTNode?,
    val startOffset: Int,
    val endOffset: Int,
)

/**
 * CommonMark §4.3 multiline Setext heading promotion for `org.jetbrains:markdown`, whose
 * streaming `SetextHeaderProvider` only peeks one line ahead. Operates strictly on parsed AST
 * children inside `PARAGRAPH` nodes rather than raw text regexes.
 */
private fun splitParagraphForSetext(
    paragraph: ASTNode,
    source: String,
    insideBlockQuote: Boolean,
): List<ParagraphSegment> {
    val lines = mutableListOf<ParagraphLine>()
    var currentNodes = mutableListOf<ASTNode>()
    var eolBefore: ASTNode? = null

    fun finishLine() {
        val start = currentNodes.firstOrNull()?.startOffset ?: eolBefore?.endOffset ?: paragraph.startOffset
        val end = currentNodes.lastOrNull()?.endOffset ?: start
        lines += ParagraphLine(currentNodes, eolBefore, start, end)
        currentNodes = mutableListOf()
    }

    for (child in paragraph.children) {
        if (child.type == MarkdownTokenTypes.EOL) {
            finishLine()
            eolBefore = child
        } else {
            currentNodes += child
        }
    }
    if (currentNodes.isNotEmpty() || lines.isEmpty()) {
        finishLine()
    }
    if (lines.size < 2) {
        return listOf(ParagraphSegment.Body(paragraph.children, paragraph.startOffset))
    }

    val segments = mutableListOf<ParagraphSegment>()
    var sliceStart = 0
    var i = 1
    while (i < lines.size) {
        val level = if (i > sliceStart) {
            matchSetextUnderline(lines[i], source, insideBlockQuote)
        } else {
            null
        }
        if (level != null) {
            val inlineNodes = collectSliceNodes(lines, sliceStart, i)
            val startOffset = lines[sliceStart].startOffset
            val endOffset = lines[i].endOffset
            segments += ParagraphSegment.SetextHeading(level, inlineNodes, startOffset, endOffset)
            sliceStart = i + 1
            i = sliceStart + 1
        } else {
            i++
        }
    }
    if (sliceStart < lines.size) {
        val remaining = collectSliceNodes(lines, sliceStart, lines.size)
        if (remaining.isNotEmpty()) {
            segments += ParagraphSegment.Body(remaining, lines[sliceStart].startOffset)
        }
    }
    return segments
}

private fun matchSetextUnderline(
    line: ParagraphLine,
    source: String,
    insideBlockQuote: Boolean,
): ReaderHeadingLevel? {
    var idx = 0
    while (idx < line.nodes.size && line.nodes[idx].type == MarkdownTokenTypes.BLOCK_QUOTE) {
        idx++
    }
    if (insideBlockQuote && idx == 0) return null
    val contentNodes = line.nodes.subList(idx, line.nodes.size)
    if (contentNodes.isEmpty() || contentNodes.any { it.children.isNotEmpty() }) return null
    val raw = source.substring(contentNodes.first().startOffset, contentNodes.last().endOffset)
    val match = SETEXT_UNDERLINE_REGEX.matchEntire(raw) ?: return null
    return if (match.groupValues[1].startsWith('=')) ReaderHeadingLevel.H1 else ReaderHeadingLevel.H2
}

private fun collectSliceNodes(lines: List<ParagraphLine>, from: Int, toExclusive: Int): List<ASTNode> {
    val out = mutableListOf<ASTNode>()
    for (idx in from until toExclusive) {
        if (idx > from) {
            lines[idx].eolBefore?.let { out += it }
        }
        out += lines[idx].nodes
    }
    return out
}

private fun isDashSetextPair(
    paragraph: ASTNode,
    next: ASTNode,
    source: String,
    insideBlockQuote: Boolean,
): Boolean {
    if (next.type != MarkdownTokenTypes.HORIZONTAL_RULE) return false
    val ruleText = source.substring(next.startOffset, next.endOffset)
    if (!DASH_UNDERLINE_REGEX.matches(ruleText)) return false
    val between = source.substring(paragraph.endOffset, next.startOffset)
    val betweenLines = between.replace("\r\n", "\n").replace('\r', '\n').split('\n')
    if (betweenLines.size > 2) return false
    if (betweenLines.any { !BLOCK_QUOTE_PREFIX_REGEX.matches(it) }) return false
    if (insideBlockQuote && betweenLines.size == 2 && '>' !in betweenLines[1]) return false
    return true
}

private data class FirstH1Match(
    val ordinal: Int,
    val startOffset: Int,
    val endOffset: Int,
    val titleText: String,
)

private data class WalkNodeFrame(val nodes: List<ASTNode>, val insideBlockQuote: Boolean)

private fun findFirstH1(root: ASTNode, source: String): FirstH1Match? {
    // Explicit stack (iterative DFS) so deeply nested blockquotes (>24 levels) never overflow the stack.
    val stack = ArrayDeque<WalkNodeFrame>()
    stack.addLast(WalkNodeFrame(root.children, insideBlockQuote = false))
    var headings = 0
    while (stack.isNotEmpty()) {
        val item = stack.removeLast()
        val contentNodes = item.nodes.filter(::isContentBlock)
        var i = 0
        while (i < contentNodes.size) {
            val node = contentNodes[i]
            when (node.type) {
                MarkdownElementTypes.PARAGRAPH -> {
                    val segments = splitParagraphForSetext(node, source, item.insideBlockQuote).toMutableList()
                    val next = contentNodes.getOrNull(i + 1)
                    if (next != null && isDashSetextPair(node, next, source, item.insideBlockQuote)) {
                        val last = segments.lastOrNull()
                        if (last is ParagraphSegment.Body) {
                            segments[segments.lastIndex] = ParagraphSegment.SetextHeading(
                                level = ReaderHeadingLevel.H2,
                                inlineNodes = last.inlineNodes,
                                startOffset = last.startOffset,
                                endOffset = next.endOffset,
                            )
                            i++
                        }
                    }
                    for (segment in segments) {
                        if (segment is ParagraphSegment.SetextHeading) {
                            headings++
                            if (segment.level == ReaderHeadingLevel.H1) {
                                return FirstH1Match(
                                    ordinal = headings,
                                    startOffset = segment.startOffset,
                                    endOffset = segment.endOffset,
                                    titleText = flattenInlineNodesForTitle(trimHeadingNodes(segment.inlineNodes), source),
                                )
                            }
                        }
                    }
                }
                MarkdownElementTypes.ATX_1, MarkdownElementTypes.SETEXT_1 -> {
                    headings++
                    return FirstH1Match(
                        ordinal = headings,
                        startOffset = node.startOffset,
                        endOffset = node.endOffset,
                        titleText = flattenHeadingForTitle(node, source),
                    )
                }
                MarkdownElementTypes.ATX_2,
                MarkdownElementTypes.ATX_3,
                MarkdownElementTypes.ATX_4,
                MarkdownElementTypes.ATX_5,
                MarkdownElementTypes.ATX_6,
                MarkdownElementTypes.SETEXT_2,
                -> headings++
                MarkdownElementTypes.BLOCK_QUOTE,
                MarkdownElementTypes.UNORDERED_LIST,
                MarkdownElementTypes.ORDERED_LIST,
                MarkdownElementTypes.LIST_ITEM,
                -> {
                    // Push remaining siblings then descend into container first (reverse stack order).
                    if (i + 1 < contentNodes.size) {
                        stack.addLast(WalkNodeFrame(contentNodes.subList(i + 1, contentNodes.size), item.insideBlockQuote))
                    }
                    stack.addLast(WalkNodeFrame(node.children, insideBlockQuote = node.type == MarkdownElementTypes.BLOCK_QUOTE))
                    break
                }
            }
            i++
        }
    }
    return null
}

private fun flattenHeadingForTitle(heading: ASTNode, source: String): String {
    val content = heading.children.firstOrNull {
        it.type == MarkdownTokenTypes.ATX_CONTENT || it.type == MarkdownTokenTypes.SETEXT_CONTENT
    } ?: return ""
    return flattenInlineNodesForTitle(content.children, source)
}

private fun flattenInlineNodesForTitle(nodes: List<ASTNode>, source: String): String {
    val out = StringBuilder()
    val rawBuffer = StringBuilder()
    var stripLeadingSpaceAfterBreak = false
    fun flushRaw() {
        if (rawBuffer.isEmpty()) return
        val decoded = decodeEntitiesAndEscapes(rawBuffer.toString())
        rawBuffer.clear()
        for (ch in decoded) {
            out.append(if (ch == '\t') ' ' else ch)
        }
    }
    val stack = ArrayDeque<ASTNode>()
    for (i in nodes.indices.reversed()) {
        stack.addLast(nodes[i])
    }
    while (stack.isNotEmpty()) {
        val node = stack.removeLast()
        when (node.type) {
            MarkdownTokenTypes.BLOCK_QUOTE,
            MarkdownTokenTypes.HTML_TAG,
            MarkdownTokenTypes.LBRACKET,
            MarkdownTokenTypes.RBRACKET,
            MarkdownTokenTypes.EXCLAMATION_MARK,
            MarkdownElementTypes.LINK_DESTINATION,
            MarkdownElementTypes.LINK_TITLE,
            MarkdownTokenTypes.LPAREN,
            MarkdownTokenTypes.RPAREN,
            MarkdownTokenTypes.EMPH,
            -> Unit
            MarkdownTokenTypes.WHITE_SPACE -> {
                if (!stripLeadingSpaceAfterBreak) {
                    rawBuffer.append(source.substring(node.startOffset, node.endOffset))
                }
            }
            MarkdownTokenTypes.EOL, MarkdownTokenTypes.HARD_LINE_BREAK -> {
                flushRaw()
                out.append(' ')
                stripLeadingSpaceAfterBreak = true
            }
            MarkdownElementTypes.INLINE_LINK,
            MarkdownElementTypes.FULL_REFERENCE_LINK,
            MarkdownElementTypes.SHORT_REFERENCE_LINK,
            -> {
                stripLeadingSpaceAfterBreak = false
                val label = node.children.firstOrNull {
                    it.type == MarkdownElementTypes.LINK_TEXT || it.type == MarkdownElementTypes.LINK_LABEL
                }
                if (label != null) {
                    val children = trimLinkBrackets(label)
                    for (i in children.indices.reversed()) stack.addLast(children[i])
                }
            }
            MarkdownElementTypes.IMAGE -> {
                stripLeadingSpaceAfterBreak = false
                val innerLink = node.children.firstOrNull {
                    it.type == MarkdownElementTypes.INLINE_LINK ||
                        it.type == MarkdownElementTypes.FULL_REFERENCE_LINK ||
                        it.type == MarkdownElementTypes.SHORT_REFERENCE_LINK
                }
                val label = (innerLink ?: node).children.firstOrNull {
                    it.type == MarkdownElementTypes.LINK_TEXT || it.type == MarkdownElementTypes.LINK_LABEL
                }
                if (label != null) {
                    val children = trimLinkBrackets(label)
                    for (i in children.indices.reversed()) stack.addLast(children[i])
                }
            }
            MarkdownElementTypes.CODE_SPAN -> {
                stripLeadingSpaceAfterBreak = false
                flushRaw()
                val inner = node.children.filter { it.type != MarkdownTokenTypes.BACKTICK }
                val raw = inner.joinToString("") { child ->
                    if (child.type == MarkdownTokenTypes.EOL) " " else source.substring(child.startOffset, child.endOffset)
                }.replace('\n', ' ').replace('\r', ' ').replace('\t', ' ')
                val trimmed = if (raw.length >= 2 && raw.startsWith(' ') && raw.endsWith(' ') && raw.any { it != ' ' }) {
                    raw.substring(1, raw.length - 1)
                } else {
                    raw
                }
                out.append(trimmed)
            }
            else -> {
                stripLeadingSpaceAfterBreak = false
                if (node.children.isEmpty()) {
                    rawBuffer.append(source.substring(node.startOffset, node.endOffset))
                } else {
                    for (i in node.children.indices.reversed()) {
                        stack.addLast(node.children[i])
                    }
                }
            }
        }
    }
    flushRaw()
    return out.toString().trim()
}

private fun plainText(inlines: List<ReaderInline>, output: StringBuilder) {
    for (inline in inlines) {
        when (inline) {
            is ReaderInline.Text -> output.append(inline.text)
            is ReaderInline.Code -> output.append(inline.code)
            is ReaderInline.ImageAlt -> output.append(inline.alt)
            ReaderInline.LineBreak -> output.append('\n')
            is ReaderInline.Emphasis -> plainText(inline.children, output)
            is ReaderInline.Strong -> plainText(inline.children, output)
            is ReaderInline.Link -> plainText(inline.children, output)
        }
    }
}

// Match the Web description boundary in apps/vink-web/src/document.rs.
// Preserve stanza breaks, stop at a heading after a preface and never split a word.
private class Snippet {
    val text = StringBuilder()
    private var length = 0

    fun visit(blocks: List<ReaderBlock>): Boolean = blocks.all { block ->
        when (block) {
            is ReaderBlock.Paragraph -> append(buildString { plainText(block.inlines, this) })
            is ReaderBlock.Quote -> visit(block.blocks)
            is ReaderBlock.BulletList -> block.items.all { visit(it.blocks) }
            is ReaderBlock.OrderedList -> block.items.all { visit(it.blocks) }
            is ReaderBlock.Title, is ReaderBlock.Heading, ReaderBlock.Rule -> text.isEmpty()
            else -> true
        }
    }

    fun append(source: String): Boolean {
        var newBlock = true
        for (line in source.lineSequence()) {
            if (line.isBlank()) {
                newBlock = true
                continue
            }
            if (length >= EXCERPT_TARGET &&
                (newBlock || length + 3 + scalarCount(line.trim()) > EXCERPT_MAX_CHARS)
            ) return false
            var separator = when {
                text.isEmpty() -> ""
                newBlock -> " "
                else -> " / "
            }
            newBlock = false
            var index = 0
            while (index < line.length) {
                while (index < line.length && line[index].isWhitespace()) index++
                if (index == line.length) break
                val start = index
                while (index < line.length && !line[index].isWhitespace()) index++
                val word = line.substring(start, index)
                val needed = separator.length + scalarCount(word)
                if (length + needed > EXCERPT_MAX_CHARS) return false
                text.append(separator).append(word)
                length += needed
                separator = " "
            }
        }
        return length < EXCERPT_TARGET
    }
}

private fun scalarCount(text: String): Int {
    var count = 0
    var i = 0
    while (i < text.length) {
        val ch = text[i]
        i += if (ch.isHighSurrogate() && i + 1 < text.length && text[i + 1].isLowSurrogate()) 2 else 1
        count++
    }
    return count
}
