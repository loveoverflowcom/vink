package vink.mobile.shared.data

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AccountKind
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.AvatarRef
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.reader.ReaderOutcome
import vink.product.common.v1.AuthorLabel
import vink.product.common.v1.AuthorProjection as WireAuthor
import vink.product.common.v1.AvatarRef as WireAvatar
import vink.product.common.v1.PublicAuthorRef as WireRef
import vink.product.common.v1.PublicTag as WireTag
import vink.product.publication.v1.Publication as WirePublication
import vink.product.publication.v1.ReaderResponse
import vink.product.writing.v1.Document as WireDocument
import vink.product.writing.v1.DraftImage as WireImage
import vink.product.writing.v1.StoredImage

class ReaderDecoderTest {
    private val work = WorkId("33333333-3333-4333-8333-333333333333")
    private val hidden = WorkId("0192f400-0000-7000-8000-000000000010")

    private fun fixture(name: String) =
        File(checkNotNull(System.getProperty("vink.readerFixtures")), "reader.$name.pb").readBytes()

    @Test
    fun readsAllFourProviderAnswers() {
        val expected = Publication(
            work, RevisionId("44444444-4444-4444-8444-444444444444"), "Mưa trên phố cũ", "Nhật Ánh",
            AuthorProjection.Linked(PublicAuthorRef("Nhật Ánh", "ngay-nang", "/@ngay-nang", null, null)),
            "2026-10-30T08:00:00Z",
            Document(DocumentFormat.Markdown, "# Mưa trên phố cũ\n\nPhố cũ mưa giăng sợi mỏng,\nmái ngói rêu xanh.\n\nThơ.\n"),
            listOf(PublicTag("a0000000-0000-4000-8000-000000000001", "form", "Thơ", "thơ")),
            emptyList(),
        )
        assertEquals(ReaderOutcome.Published(expected), decodeReader(work, fixture("published")))
        assertEquals(ReaderOutcome.Hidden(hidden), decodeReader(hidden, fixture("hidden")))
        assertEquals(ReaderOutcome.AuthorDeleted(work), decodeReader(work, fixture("author_deleted")))
        assertEquals(
            ReaderOutcome.ReviewWithdrawn(work, "Nhật Ánh"),
            decodeReader(work, fixture("review_withdrawn")),
        )
        for (name in listOf("published", "hidden", "author_deleted", "review_withdrawn")) {
            assertEquals(ReadFailure.Unreadable, decodeReader(WorkId("other"), fixture(name)))
        }
    }

    /** The provider's own bytes (#1222), read in place. */
    @Test
    fun readsTheListedPicturesOfTheProviderFixture() {
        val published = assertIs<ReaderOutcome.Published>(decodeReader(work, fixture("images"))).publication
        assertEquals(listOf(ReaderImage(asset(1), 1240, 1754)), published.images)
        assertEquals("# Mưa\n\n![Phố cũ](vink-media:019b8000-0000-7000-8000-000000000001)\n\nMưa giăng.", published.document.source)
        assertEquals(emptyList(), assertIs<ReaderOutcome.Published>(decodeReader(work, fixture("published"))).publication.images)
    }

    private fun asset(last: Int) = checkNotNull(AssetId.parse("019b8000-0000-7000-8000-00000000000$last"))

    @Test
    fun aPictureThisBuildCannotShowLeavesTheWorkReadable() {
        val id = asset(1).value
        val file = StoredImage(mime = "image/webp", width = 1240, height = 1754, bytes = 100_452)
        fun images(vararg wire: WireImage, revision: String = "44444444-4444-4444-8444-444444444444") =
            assertIs<ReaderOutcome.Published>(decode(article.copy(revision_id = revision, images = wire.toList()))).publication.images
        val ready = WireImage(id, "ready", file)
        assertEquals(listOf(ReaderImage(asset(1), 1240, 1754)), images(ready, ready))
        // Unsigned 32-bit sizes arrive negative.
        for (odd in listOf(
            ready.copy(state = "processing"), ready.copy(state = "tương lai"), ready.copy(image = null),
            ready.copy(asset_id = id.uppercase()), ready.copy(asset_id = ""),
            ready.copy(image = file.copy(mime = "image/avif")), ready.copy(image = file.copy(width = 0)),
            ready.copy(image = file.copy(height = -1)), ready.copy(image = file.copy(width = 8192, height = 8192)),
        )) {
            assertEquals(emptyList(), images(odd), "$odd")
            assertEquals(listOf(asset(1)), images(odd, ready).map { it.asset }, "beside $odd")
        }
        // Such an address could not name one revision of one work.
        assertEquals(emptyList(), images(ready, revision = "r"))
    }

    private val body = WireDocument("markdown", "# Vie\u0323\u0302t\r\n\r\n\tThơ")
    private val article = WirePublication(
        work_id = work.value, revision_id = "r", document = body,
        child_tags = listOf(WireTag("t", "theme", "Mưa", "mua")),
    )

    private fun decode(value: WirePublication) =
        decodeReader(work, ReaderResponse.ADAPTER.encode(ReaderResponse(published = value)))

    @Test
    fun rejectsIncompleteOrCorruptMessagesButAllowsAdditiveFields() {
        val future = byteArrayOf(0x2a, 0) // length-delimited field 5
        val valid = fixture("published")
        for (bytes in listOf(byteArrayOf(), future, valid.copyOf(valid.size - 1), byteArrayOf(0x0a, 0x7f))) {
            assertEquals(ReadFailure.Unreadable, decodeReader(work, bytes))
        }
        assertEquals(decodeReader(work, valid), decodeReader(work, valid + future))
        for (value in listOf(
            article.copy(work_id = ""), article.copy(revision_id = " "), article.copy(document = null),
            article.copy(document = body.copy(format = "asciidoc")),
        )) {
            assertEquals(ReadFailure.Unreadable, decode(value))
        }
    }

    @Test
    fun historicalLiteralKeepsItsOwnTitleAndNeverBecomesMarkup() {
        val literal = "# Mưa\n**chữ**\n\n[x](javascript:alert)"
        val legacy = article.copy(title = "Tên riêng", document = WireDocument("default", literal))
        val published = assertIs<ReaderOutcome.Published>(decode(legacy)).publication
        assertEquals("Tên riêng", published.title)
        assertEquals(Document(DocumentFormat.LegacyLiteral, literal), published.document)
    }

    private fun publication(author: WireAuthor?) =
        assertIs<ReaderOutcome.Published>(decode(article.copy(author = author))).publication

    @Test
    fun preservesSourceChildTagsAndProjectionPresence() {
        val result = publication(null)
        assertEquals(Document(DocumentFormat.Markdown, body.source), result.document)
        assertEquals(listOf(PublicTag("t", "theme", "Mưa", "mua")), result.childTags)
        assertEquals(null, result.author)
        assertEquals(AuthorProjection.Unsupported, publication(WireAuthor()).author)
        val label = AuthorLabel("Ẩn")
        assertEquals(AuthorProjection.Deleted("Ẩn"), publication(WireAuthor(deleted = label)).author)
        assertEquals(AuthorProjection.Unavailable("Ẩn"), publication(WireAuthor(unavailable = label)).author)
    }

    @Test
    fun moderatorPresenceFromIndependentBytesSurvivesMapping() {
        // PublicAuthorRef field 5, varint. A missing field differs from an explicit zero.
        for ((bytes, expected) in listOf(
            byteArrayOf() to null, byteArrayOf(0x28, 0) to false, byteArrayOf(0x28, 1) to true,
        )) {
            val ref = WireRef.ADAPTER.decode(bytes).copy(avatar = WireAvatar("a", "128", "256"))
            val linked = assertIs<AuthorProjection.Linked>(publication(WireAuthor(linked = ref)).author)
            assertEquals(expected, linked.author.isModerator)
            assertEquals(AvatarRef("a", "128", "256"), linked.author.avatar)
        }
    }

    @Test
    fun accountKindDistinguishesAbsentBotMemberAndUnknownValues() {
        val cases = listOf(
            null to null,
            "bot" to AccountKind.Bot,
            "member" to AccountKind.Member,
            "future_agent" to AccountKind.Unknown,
            "" to AccountKind.Unknown,
        )
        for ((raw, expected) in cases) {
            val ref = WireRef("Gợi Chuyện", "goi-chuyen-bot1", "/@goi-chuyen-bot1", account_kind = raw)
            val linked = assertIs<AuthorProjection.Linked>(publication(WireAuthor(linked = ref)).author)
            assertEquals(expected, linked.author.accountKind, "linked $raw")

            val label = AuthorLabel("Gợi Chuyện", account_kind = raw)
            val unavailable = assertIs<AuthorProjection.Unavailable>(publication(WireAuthor(unavailable = label)).author)
            assertEquals(expected, unavailable.accountKind, "unavailable $raw")

            val withdrawn = ReaderResponse(
                review_withdrawn = vink.product.publication.v1.ReaderReviewWithdrawn(
                    work_id = work.value,
                    author_name = "Gợi Chuyện",
                    account_kind = raw,
                ),
            ).encode()
            val decoded = assertIs<ReaderOutcome.ReviewWithdrawn>(decodeReader(work, withdrawn))
            assertEquals(expected, decoded.accountKind, "review_withdrawn $raw")
        }
        // Existing member fixtures keep accountKind absent (null), never Member.
        val existing = assertIs<AuthorProjection.Linked>(
            assertIs<ReaderOutcome.Published>(decodeReader(work, fixture("published"))).publication.author,
        )
        assertEquals(null, existing.author.accountKind)
        val existingWithdrawn = assertIs<ReaderOutcome.ReviewWithdrawn>(
            decodeReader(work, fixture("review_withdrawn")),
        )
        assertEquals(null, existingWithdrawn.accountKind)
    }
}
