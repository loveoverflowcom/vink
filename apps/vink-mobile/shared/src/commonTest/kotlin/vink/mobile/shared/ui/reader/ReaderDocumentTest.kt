package vink.mobile.shared.ui.reader

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.WorkId

class ReaderDocumentTest {
    @Test
    fun legacyLiteralPreservesPoetryLinesIndentationNfdEmojiAndHtmlText() {
        val nfdPoem = "# Dấu thăng vẫn là chữ\r\n  Mái ngói cũ ❤️‍🔥\r\n\r\n\r\n \t \n\tVie\u0323\u0302t <b>literal</b>\n"
        val doc = Document(DocumentFormat.LegacyLiteral, nfdPoem)
        val projected = ReaderDocument.project(doc)

        assertFalse(projected.hasH1)
        assertFalse(projected.leadingH1)
        assertFalse(projected.titleInBody)
        assertEquals(
            listOf(
                ReaderBlock.LiteralParagraph("# Dấu thăng vẫn là chữ\n  Mái ngói cũ ❤️‍🔥"),
                ReaderBlock.LiteralParagraph("\tVie\u0323\u0302t <b>literal</b>"),
            ),
            projected.blocks,
        )
        assertEquals("# Dấu thăng vẫn là chữ / Mái ngói cũ ❤️‍🔥 Vie\u0323\u0302t <b>literal</b>", documentDescription(doc))
        // Source itself stays byte/char-identical (NFD not rewritten to NFC).
        assertTrue(doc.source.contains("Vie\u0323\u0302t"))
    }

    @Test
    fun snippetsKeepShortBlocksAndWholeWordsWithinTheWebScalarLimit() {
        for (format in listOf(DocumentFormat.Markdown, DocumentFormat.LegacyLiteral)) {
            fun snippet(source: String) = documentDescription(Document(format, source))
            assertEquals("Mưa / trên phố. Gió.", snippet("Mưa\ntrên phố.\n\nGió."))
            val full = "🌧".repeat(120)
            assertEquals(full, snippet("$full\n\nKhổ sau"))
            assertEquals(full, snippet("$full\n" + "mưa ".repeat(20)))
            val prefix = "🌧".repeat(155)
            assertEquals("$prefix mưa!", snippet("$prefix mưa! tiếp"))
            assertEquals(prefix, snippet("$prefix Vie\u0323\u0302t"))
        }
        val markdown = "Trước <b>mưa</b> và `<b>` ![](img)\n\n---\n\nSau"
        assertEquals("Trước mưa và <b>", documentDescription(Document(DocumentFormat.Markdown, markdown)))
        val custom = "Mưa <a-note title='x > y'>khẽ</a-note> `<a-note>` &lt;a-note&gt;"
        assertEquals("Mưa khẽ <a-note> <a-note>", documentDescription(Document(DocumentFormat.Markdown, custom)))
    }

    @Test
    fun markdownLeadingH1AndSoftBreaksAndGfmNonExtensions() {
        val md = "# Mưa **trên** phố\nDòng một\n  dòng hai  \ndòng ba\n\n~~gạch~~ | a | b | \$x+y\$ - [ ] việc\n\n- mục 1\n- mục 2\n\n3. thứ ba\n4. thứ tư"
        val doc = Document(DocumentFormat.Markdown, md)
        val projected = ReaderDocument.project(doc)

        assertTrue(projected.hasH1)
        assertTrue(projected.leadingH1)
        assertFalse(projected.titleInBody)
        assertEquals(ReaderBlock.Title("muc-1"), projected.blocks.first())

        val firstPara = assertIs<ReaderBlock.Paragraph>(projected.blocks[1])
        assertTrue(ReaderInline.LineBreak in firstPara.inlines)
        assertEquals("Dòng một\ndòng hai\ndòng ba", flatten(firstPara.inlines))

        val gfmPara = assertIs<ReaderBlock.Paragraph>(projected.blocks[2])
        assertEquals("~~gạch~~ | a | b | \$x+y\$ - [ ] việc", flatten(gfmPara.inlines))

        val bullet = assertIs<ReaderBlock.BulletList>(projected.blocks[3])
        assertEquals(2, bullet.items.size)

        val ordered = assertIs<ReaderBlock.OrderedList>(projected.blocks[4])
        assertEquals(3L, ordered.start)
        assertEquals(2, ordered.items.size)
    }

    @Test
    fun markdownLinksImagesAndRawHtmlFollowClosedPolicy() {
        val md = "Chỉ đọc\n=======\n\n" +
            "[HTTPS](https://preview-network.invalid/link) · [Khám phá](/) · [Mảnh](#muc-1) · " +
            "[Script](javascript:void(0)) · [Data](data:text/plain,abc) · [Mạng](//evil.invalid) · [Rel](guide.html) · " +
            "![Ảnh *bên ngoài*](https://preview-network.invalid/a.png) ![](https://preview-network.invalid/b.png) " +
            "<vink-inline>đứng yên</vink-inline>"
        val doc = Document(DocumentFormat.Markdown, md)
        val projected = ReaderDocument.project(doc)

        assertTrue(projected.hasH1)
        assertTrue(projected.leadingH1)
        val para = assertIs<ReaderBlock.Paragraph>(projected.blocks[1])
        val links = para.inlines.filterIsInstance<ReaderInline.Link>()
        assertEquals(
            listOf(
                "https://preview-network.invalid/link",
                "/",
                "#muc-1",
            ),
            links.map { it.href },
        )
        val flat = flatten(para.inlines)
        assertTrue("Script" in flat && "Data" in flat && "Mạng" in flat && "Rel" in flat)
        assertTrue(para.inlines.contains(ReaderInline.ImageAlt("Ảnh bên ngoài")))
        assertTrue(para.inlines.contains(ReaderInline.ImageAlt("Ảnh")))
        assertTrue("<vink-inline>đứng yên</vink-inline>" in flat)
    }

    @Test
    fun markdownDeepNestingFallsBackToLiteralWhileKeepingFirstH1Position() {
        val source = "> ".repeat(48) + "# Một tên\n\nPhần cuối."
        val doc = Document(DocumentFormat.Markdown, source)
        val projected = ReaderDocument.project(doc)

        assertTrue(projected.hasH1)
        assertFalse(projected.leadingH1)
        assertTrue(projected.titleInBody)
        assertEquals(0, projected.blocks.filterIsInstance<ReaderBlock.Quote>().size)
        assertTrue(projected.blocks.any { it is ReaderBlock.Title && it.anchorId == "muc-1" })
        assertTrue(projected.blocks.filterIsInstance<ReaderBlock.LiteralBlock>().any { "Phần cuối." in it.text })
    }

    @Test
    fun markdownLargeDocumentReachesFinalHeadingWithoutRewritingSource() {
        val start = "# Bản dài\n\n"
        val end = "\n\n## Kết thúc"
        val middle = "ơ".repeat(200_000 - (start.length + end.length))
        val source = "$start$middle$end"
        val doc = Document(DocumentFormat.Markdown, source)
        val projected = ReaderDocument.project(doc)

        assertTrue(projected.hasH1)
        assertTrue(projected.leadingH1)
        val last = assertIs<ReaderBlock.Heading>(projected.blocks.last())
        assertEquals(ReaderHeadingLevel.H2, last.level)
        assertEquals("muc-2", last.anchorId)
        assertEquals("Kết thúc", flatten(last.inlines))
        assertEquals(source, doc.source)
    }

    @Test
    fun markdownMultilineSetextHeadingsAndThematicBreakStayDistinct() {
        val doc = Document(
            DocumentFormat.Markdown,
            "Mưa\ncuối phố\n===\nThân ngay sau.\n\nDòng một\nDòng hai\n---\n\nĐoạn tách\n\n---\n",
        )
        val projected = ReaderDocument.project(doc)
        assertTrue(projected.hasH1)
        assertTrue(projected.leadingH1)
        assertEquals("Mưa cuối phố", firstH1Projection(doc.source))
        assertEquals("Mưa cuối phố", leadingH1Projection(doc.source))
        assertEquals(ReaderBlock.Title("muc-1"), projected.blocks[0])
        assertEquals("Thân ngay sau.", flatten(assertIs<ReaderBlock.Paragraph>(projected.blocks[1]).inlines))
        val h2 = assertIs<ReaderBlock.Heading>(projected.blocks[2])
        assertEquals(ReaderHeadingLevel.H2, h2.level)
        assertEquals("Dòng một\nDòng hai", flatten(h2.inlines))
        assertEquals("Đoạn tách", flatten(assertIs<ReaderBlock.Paragraph>(projected.blocks[3]).inlines))
        assertEquals(ReaderBlock.Rule, projected.blocks[4])

        val quoted = "> Lời mở\n> nhiều dòng\n> ===\n"
        assertEquals("Lời mở nhiều dòng", firstH1Projection(quoted))
        assertEquals("", leadingH1Projection(quoted))
    }

    @Test
    fun unresolvedReferencesRemainLiteralAndKnownReferencesStillWork() {
        val source = "[chưa có] và [tên][thiếu] và ![ảnh][thiếu] và [đọc][đích]\n\n[đích]: https://example.org/"
        val blocks = ReaderDocument.project(Document(DocumentFormat.Markdown, source)).blocks
        val paragraph = assertIs<ReaderBlock.Paragraph>(blocks.single())
        assertEquals("[chưa có] và [tên][thiếu] và ![ảnh][thiếu] và đọc", flatten(paragraph.inlines))
        assertEquals("https://example.org/", paragraph.inlines.filterIsInstance<ReaderInline.Link>().single().href)
    }

    @Test
    fun readerLinkActionsClassifyAnchorsWorksAndExternalUrls() {
        val workUuid = "33333333-3333-4333-8333-333333333333"
        assertEquals(ReaderLinkAction.Anchor("muc-2"), resolveReaderLink("#muc-2"))
        assertEquals(ReaderLinkAction.OpenWork(WorkId(workUuid)), resolveReaderLink("/w/$workUuid/mua-pho"))
        assertEquals(
            ReaderLinkAction.OpenWork(WorkId(workUuid)),
            resolveReaderLink("https://vink.forum/tac-pham/$workUuid"),
        )
        assertEquals(ReaderLinkAction.External("https://vink.forum/"), resolveReaderLink("/"))
        assertEquals(
            ReaderLinkAction.External("https://vink.forum/?q=mua"),
            resolveReaderLink("/?q=mua&next=ignored"),
        )
        assertNull(resolveReaderLink("/api/v1/works"))
        assertNull(resolveReaderLink("https://vink.forum/desk"))
        assertNull(resolveReaderLink("/w/$workUuid/%2F"))
        assertNull(resolveReaderLink("https://vink.forum:8443/"))
        assertNull(resolveReaderLink("https://%76ink.forum/desk"))
        assertEquals(
            ReaderLinkAction.External("https://preview-network.invalid/link"),
            resolveReaderLink("https://preview-network.invalid/link"),
        )
        assertNull(resolveReaderLink("javascript:alert(1)"))
        assertNull(resolveReaderLink("data:text/plain,abc"))
        assertNull(resolveReaderLink("//preview-network.invalid/link"))
        assertNull(resolveReaderLink("guide.html"))
        assertNull(resolveReaderLink("https://user:pass@example.invalid/x"))
    }

    private fun flatten(inlines: List<ReaderInline>): String = buildString {
        fun walk(list: List<ReaderInline>) {
            for (item in list) {
                when (item) {
                    is ReaderInline.Text -> append(item.text)
                    is ReaderInline.Code -> append(item.code)
                    is ReaderInline.ImageAlt -> append(item.alt)
                    ReaderInline.LineBreak -> append('\n')
                    is ReaderInline.Emphasis -> walk(item.children)
                    is ReaderInline.Strong -> walk(item.children)
                    is ReaderInline.Link -> walk(item.children)
                }
            }
        }
        walk(inlines)
    }

    private val rain = ReaderImage(assertNotNull(AssetId.parse("019b8000-0000-7000-8000-000000000001")), 1240, 1754)
    private val river = ReaderImage(assertNotNull(AssetId.parse("019b8000-0000-7000-8000-000000000002")), 900, 600)
    private fun ref(image: ReaderImage, alt: String) = "![$alt](vink-media:${image.asset.value})"
    private fun placed(source: String, vararg images: ReaderImage) =
        ReaderDocument.project(Document(DocumentFormat.Markdown, source)).blocks.withPictures(images.toList())

    private fun text(value: String) = ReaderBlock.Paragraph(listOf(ReaderInline.Text(value)))

    @Test
    fun aPictureStandsWhereItsReferenceIsWithoutExtraLines() {
        assertEquals(
            listOf(text("Khổ một"), ReaderBlock.Picture(rain, "Mưa", 1), text("Khổ hai"), ReaderBlock.Picture(river, "Sông", 2)),
            placed("Khổ một\n\n${ref(rain, "Mưa")}\n\nKhổ hai\n\n${ref(river, "Sông")}", rain, river),
        )
        // Between two lines of one stanza: neither a blank line above nor below.
        assertEquals(
            listOf(text("dòng trên"), ReaderBlock.Picture(rain, "Mưa", 1), text("dòng dưới")),
            placed("dòng trên\n${ref(rain, "Mưa")}\ndòng dưới", rain),
        )
        // One picture used twice keeps each place's own description.
        assertEquals(
            listOf(ReaderBlock.Picture(rain, "Lúc sớm", 1), ReaderBlock.Picture(rain, "Lúc muộn", 2)),
            placed("${ref(rain, "Lúc sớm")} ${ref(rain, "Lúc muộn")}", rain),
        )
    }

    @Test
    fun textAroundAPictureKeepsItsMarksAndALinkAroundOneIsUnwrapped() {
        assertEquals(
            listOf(
                ReaderBlock.Paragraph(listOf(ReaderInline.Emphasis(listOf(ReaderInline.Text("nghiêng "))))),
                ReaderBlock.Picture(rain, "Mưa", 1),
                ReaderBlock.Paragraph(listOf(ReaderInline.Emphasis(listOf(ReaderInline.Text(" vẫn nghiêng"))), ReaderInline.Text(" thẳng"))),
            ),
            placed("*nghiêng ${ref(rain, "Mưa")} vẫn nghiêng* thẳng", rain),
        )
        assertEquals(
            listOf(text("xem"), ReaderBlock.Picture(rain, "Mưa", 1), text("thêm")),
            placed("[xem ${ref(rain, "Mưa")} thêm](https://vink.forum/)", rain),
        )
        val heading = placed("# Tên\n\n## Phần ${ref(rain, "Mưa")}", rain)
        assertEquals(ReaderBlock.Heading(ReaderHeadingLevel.H2, "muc-2", listOf(ReaderInline.Text("Phần"))), heading[1])
        assertEquals(ReaderBlock.Picture(rain, "Mưa", 1), heading[2])
    }

    @Test
    fun aReferenceTheAppDidNotListStaysText() {
        val source = "Trước ${ref(river, "Sông")} ![Ngoài](https://vink.invalid/a.webp) sau"
        val untouched = ReaderDocument.project(Document(DocumentFormat.Markdown, source)).blocks
        assertEquals(untouched, placed(source, rain))
        assertEquals(untouched, placed(source))
        val legacy = ReaderDocument.project(Document(DocumentFormat.LegacyLiteral, ref(rain, "Mưa"))).blocks
        assertEquals(legacy, legacy.withPictures(listOf(rain)))
    }
}
