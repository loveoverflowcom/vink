package vink.mobile.shared.ui.reader

import java.io.File
import java.text.Normalizer
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.ReaderImage

/**
 * Cross-checks [ReaderDocument], [firstH1Projection], [leadingH1Projection] and
 * [documentDescription] against the shared backend/Web corpora in
 * `services/vink-app/tests/fixtures/title-authority/{render,markdown}.json`.
 */
class ReaderCorpusTest {
    private fun fixtureDir(): File = File(checkNotNull(System.getProperty("vink.titleAuthorityFixtures")))

    @Suppress("UNCHECKED_CAST")
    private fun readObjects(fileName: String): List<Map<String, Any?>> =
        CorpusJson.parse(File(fixtureDir(), fileName).readText()) as List<Map<String, Any?>>

    /** The grammar every consumer shares: which image nodes name a stored picture (WR-08, #1216). */
    @Test
    fun mediaReferenceCorpusNamesTheSamePicturesAsTheApp() {
        @Suppress("UNCHECKED_CAST")
        val cases = CorpusJson.parse(File(checkNotNull(System.getProperty("vink.mediaReferences"))).readText()) as List<Map<String, Any?>>
        assertTrue(cases.any { (it["ids"] as List<*>).isNotEmpty() } && cases.any { (it["malformed"] as List<*>).isNotEmpty() })
        for (case in cases) {
            @Suppress("UNCHECKED_CAST")
            val named = case.getValue("ids") as List<String>
            // The App links these too, but as on Web nothing is drawn inside a description or the title.
            val ids = when (case["name"]) {
                "ảnh lồng trong mô tả của ảnh khác" -> named.take(1)
                "tiêu đề chỉ có ảnh thì chưa đủ chữ" -> emptyList()
                else -> named
            }
            val images = named.map { ReaderImage(checkNotNull(AssetId.parse(it)), 10, 10) }
            val document = ReaderDocument.project(Document(DocumentFormat.Markdown, case.getValue("source") as String))
            assertEquals(ids, assets(document.blocks).map { it.value }.distinct(), "${case["name"]}: references")
            assertEquals(ids, pictures(document.blocks.withPictures(images)).map { it.image.asset.value }.distinct(), "${case["name"]}: placed")
            assertEquals(document.blocks, document.blocks.withPictures(emptyList()), "${case["name"]}: nothing listed")
        }
    }

    private fun children(block: ReaderBlock): List<ReaderBlock> = when (block) {
        is ReaderBlock.Quote -> block.blocks
        is ReaderBlock.BulletList -> block.items.flatMap { it.blocks }
        is ReaderBlock.OrderedList -> block.items.flatMap { it.blocks }
        else -> emptyList()
    }

    private fun pictures(blocks: List<ReaderBlock>): List<ReaderBlock.Picture> =
        blocks.flatMap { listOfNotNull(it as? ReaderBlock.Picture) + pictures(children(it)) }

    private fun assets(blocks: List<ReaderBlock>): List<AssetId> {
        fun of(inlines: List<ReaderInline>): List<AssetId> = inlines.flatMap {
            when (it) {
                is ReaderInline.ImageAlt -> listOfNotNull(it.asset)
                is ReaderInline.Emphasis -> of(it.children)
                is ReaderInline.Strong -> of(it.children)
                is ReaderInline.Link -> of(it.children)
                else -> emptyList()
            }
        }
        return blocks.flatMap { block ->
            when (block) {
                is ReaderBlock.Paragraph -> of(block.inlines)
                is ReaderBlock.Heading -> of(block.inlines)
                else -> assets(children(block))
            }
        }
    }

    @Test
    fun renderCorpusMatchesWebCommonMarkAndDefaultProjection() {
        val cases = readObjects("render.json")
        assertTrue(cases.isNotEmpty())

        for (raw in cases) {
            val id = raw.getValue("id") as String
            val formatWire = raw.getValue("format") as String
            val source = raw.getValue("source") as String
            val expectedTitle = raw.getValue("title") as String
            val expectedFirstH1 = raw.getValue("first_h1") as Boolean
            val expectedDescription = raw.getValue("description") as String
            @Suppress("UNCHECKED_CAST")
            val expectedTags = raw.getValue("html_tags") as List<String>
            @Suppress("UNCHECKED_CAST")
            val expectedLiterals = raw.getValue("literals") as List<String>

            val format = checkNotNull(DocumentFormat.fromWire(formatWire)) { "$id unknown format $formatWire" }
            val doc = Document(format, source)
            val projected = ReaderDocument.project(doc)

            assertEquals(expectedFirstH1, projected.hasH1, "$id first_h1")
            assertEquals(expectedDescription, documentDescription(doc), "$id description")
            if (format == DocumentFormat.Markdown) {
                val nfcTitle = Normalizer.normalize(firstH1Projection(source).trim(), Normalizer.Form.NFC)
                assertEquals(expectedTitle, nfcTitle, "$id title")
            }

            val observedTags = collectTags(projected)
            for (tag in expectedTags) {
                assertTrue(tag in observedTags, "$id missing tag <$tag> in $observedTags")
            }

            val renderedText = collectVisibleText(projected, expectedTitle.ifEmpty { "Chưa đặt tên" })
            for (literal in expectedLiterals) {
                val normalizedExpected = unescapeHtmlForPlainTextAssertion(literal)
                assertTrue(
                    normalizedExpected in renderedText,
                    "$id missing literal `$normalizedExpected` in:\n$renderedText",
                )
            }

            if (id == "network_and_html") {
                val links = collectLinks(projected)
                assertEquals(3, links.size, "$id allowed links: $links")
                assertEquals(
                    listOf("https://preview-network.invalid/link", "/", "#muc-1"),
                    links,
                )
            }
            if (id == "default_poetry") {
                assertEquals(2, projected.blocks.filterIsInstance<ReaderBlock.LiteralParagraph>().size)
                assertFalse(projected.hasH1)
            }
            if (id == "empty_first_h1") {
                assertTrue(projected.hasH1)
                assertTrue(projected.leadingH1)
            }
        }
    }

    @Test
    fun markdownTitleCorpusMatchesAllFirstAndLeadingH1Vectors() {
        val cases = readObjects("markdown.json")
        assertTrue(cases.isNotEmpty())

        for (raw in cases) {
            val id = raw.getValue("id") as String
            val source = raw.getValue("source") as String
            val expectedProjection = raw.getValue("expected_projection") as String
            val expectedTitle = raw.getValue("expected_title") as String

            val first = Normalizer.normalize(firstH1Projection(source).trim(), Normalizer.Form.NFC)
            val leading = Normalizer.normalize(leadingH1Projection(source).trim(), Normalizer.Form.NFC)

            assertEquals(expectedProjection, first, "$id expected_projection")
            assertEquals(expectedTitle, leading, "$id expected_title")
        }
    }

    private fun unescapeHtmlForPlainTextAssertion(htmlSnippet: String): String =
        htmlSnippet
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")

    private fun collectTags(doc: ReaderDocument): Set<String> {
        val tags = linkedSetOf<String>()
        fun walkInline(inlines: List<ReaderInline>) {
            for (inline in inlines) {
                when (inline) {
                    is ReaderInline.Text -> Unit
                    is ReaderInline.Code -> tags += "code"
                    is ReaderInline.ImageAlt -> tags += "span"
                    ReaderInline.LineBreak -> tags += "br"
                    is ReaderInline.Emphasis -> {
                        tags += "em"
                        walkInline(inline.children)
                    }
                    is ReaderInline.Strong -> {
                        tags += "strong"
                        walkInline(inline.children)
                    }
                    is ReaderInline.Link -> {
                        tags += "a"
                        walkInline(inline.children)
                    }
                }
            }
        }

        fun walkBlock(blocks: List<ReaderBlock>) {
            for (block in blocks) {
                when (block) {
                    is ReaderBlock.LiteralParagraph -> tags += "p"
                    is ReaderBlock.Title -> tags += "h1"
                    is ReaderBlock.Heading -> {
                        tags += "h${block.level.ordinal + 1}"
                        walkInline(block.inlines)
                    }
                    is ReaderBlock.Paragraph -> {
                        tags += "p"
                        walkInline(block.inlines)
                    }
                    is ReaderBlock.Quote -> {
                        tags += "blockquote"
                        walkBlock(block.blocks)
                    }
                    is ReaderBlock.CodeBlock -> {
                        tags += "pre"
                        tags += "code"
                    }
                    is ReaderBlock.LiteralBlock -> Unit
                    is ReaderBlock.BulletList -> {
                        tags += "ul"
                        for (item in block.items) {
                            tags += "li"
                            walkBlock(item.blocks)
                        }
                    }
                    is ReaderBlock.OrderedList -> {
                        tags += "ol"
                        for (item in block.items) {
                            tags += "li"
                            walkBlock(item.blocks)
                        }
                    }
                    ReaderBlock.Rule -> tags += "hr"
                    // A projection alone never holds one; `withPictures` places them.
                    is ReaderBlock.Picture -> error("unexpected picture")
                }
            }
        }
        walkBlock(doc.blocks)
        return tags
    }

    private fun collectLinks(doc: ReaderDocument): List<String> {
        val hrefs = mutableListOf<String>()
        fun walkInline(inlines: List<ReaderInline>) {
            for (inline in inlines) {
                when (inline) {
                    is ReaderInline.Link -> {
                        hrefs += inline.href
                        walkInline(inline.children)
                    }
                    is ReaderInline.Emphasis -> walkInline(inline.children)
                    is ReaderInline.Strong -> walkInline(inline.children)
                    else -> Unit
                }
            }
        }
        fun walkBlock(blocks: List<ReaderBlock>) {
            for (block in blocks) {
                when (block) {
                    is ReaderBlock.Heading -> walkInline(block.inlines)
                    is ReaderBlock.Paragraph -> walkInline(block.inlines)
                    is ReaderBlock.Quote -> walkBlock(block.blocks)
                    is ReaderBlock.BulletList -> block.items.forEach { walkBlock(it.blocks) }
                    is ReaderBlock.OrderedList -> block.items.forEach { walkBlock(it.blocks) }
                    else -> Unit
                }
            }
        }
        walkBlock(doc.blocks)
        return hrefs
    }

    private fun collectVisibleText(doc: ReaderDocument, effectiveTitle: String): String = buildString {
        fun walkInline(inlines: List<ReaderInline>) {
            for (inline in inlines) {
                when (inline) {
                    is ReaderInline.Text -> append(inline.text)
                    is ReaderInline.Code -> append(inline.code)
                    is ReaderInline.ImageAlt -> append(inline.alt)
                    ReaderInline.LineBreak -> append('\n')
                    is ReaderInline.Emphasis -> walkInline(inline.children)
                    is ReaderInline.Strong -> walkInline(inline.children)
                    is ReaderInline.Link -> walkInline(inline.children)
                }
            }
        }
        fun walkBlock(blocks: List<ReaderBlock>) {
            for (block in blocks) {
                when (block) {
                    is ReaderBlock.LiteralParagraph -> appendLine(block.text)
                    is ReaderBlock.Title -> appendLine(effectiveTitle)
                    is ReaderBlock.Heading -> {
                        walkInline(block.inlines)
                        appendLine()
                    }
                    is ReaderBlock.Paragraph -> {
                        walkInline(block.inlines)
                        appendLine()
                    }
                    is ReaderBlock.Quote -> walkBlock(block.blocks)
                    is ReaderBlock.CodeBlock -> appendLine(block.code)
                    is ReaderBlock.LiteralBlock -> appendLine(block.text)
                    is ReaderBlock.BulletList -> block.items.forEach { walkBlock(it.blocks) }
                    is ReaderBlock.OrderedList -> block.items.forEach { walkBlock(it.blocks) }
                    ReaderBlock.Rule -> appendLine("---")
                    // A projection alone never holds one; `withPictures` places them.
                    is ReaderBlock.Picture -> error("unexpected picture")
                }
            }
        }
        walkBlock(doc.blocks)
    }

    internal object CorpusJson {
        fun parse(text: String): Any? {
            val parser = Parser(text)
            val value = parser.value()
            parser.skipSpace()
            check(parser.at == text.length) { "trailing input at ${parser.at}" }
            return value
        }

        private class Parser(private val text: String) {
            var at = 0

            fun skipSpace() {
                while (at < text.length && text[at].isWhitespace()) at++
            }

            private fun expect(char: Char) {
                skipSpace()
                check(at < text.length && text[at] == char) { "expected '$char' at $at" }
                at++
            }

            private fun peek(): Char {
                skipSpace()
                check(at < text.length) { "unexpected end of input" }
                return text[at]
            }

            fun value(): Any? = when (val char = peek()) {
                '{' -> obj()
                '[' -> array()
                '"' -> string()
                't' -> literal("true", true)
                'f' -> literal("false", false)
                'n' -> literal("null", null)
                else -> if (char == '-' || char.isDigit()) number() else error("unexpected '$char' at $at")
            }

            private fun obj(): Map<String, Any?> {
                expect('{')
                val result = LinkedHashMap<String, Any?>()
                if (peek() == '}') {
                    at++
                    return result
                }
                while (true) {
                    skipSpace()
                    val key = string()
                    expect(':')
                    result[key] = value()
                    if (peek() == ',') at++ else break
                }
                expect('}')
                return result
            }

            private fun array(): List<Any?> {
                expect('[')
                val result = ArrayList<Any?>()
                if (peek() == ']') {
                    at++
                    return result
                }
                while (true) {
                    result += value()
                    if (peek() == ',') at++ else break
                }
                expect(']')
                return result
            }

            private fun string(): String {
                expect('"')
                val out = StringBuilder()
                while (true) {
                    check(at < text.length) { "unterminated string" }
                    when (val char = text[at++]) {
                        '"' -> return out.toString()
                        '\\' -> {
                            when (val escaped = text[at++]) {
                                '"', '\\', '/' -> out.append(escaped)
                                'b' -> out.append('\b')
                                'f' -> out.append('\u000C')
                                'n' -> out.append('\n')
                                'r' -> out.append('\r')
                                't' -> out.append('\t')
                                'u' -> {
                                    out.append(text.substring(at, at + 4).toInt(16).toChar())
                                    at += 4
                                }
                                else -> error("bad escape '\\$escaped' at $at")
                            }
                        }
                        else -> out.append(char)
                    }
                }
            }

            private fun number(): Long {
                val start = at
                if (text[at] == '-') at++
                while (at < text.length && text[at].isDigit()) at++
                return text.substring(start, at).toLong()
            }

            private fun literal(word: String, value: Any?): Any? {
                check(text.startsWith(word, at)) { "expected $word at $at" }
                at += word.length
                return value
            }
        }
    }
}
