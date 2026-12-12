package vink.mobile.core.reader

import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ReaderModelTest {
    private val work = WorkId("w-1")

    private fun publication(tags: List<PublicTag> = emptyList()) = Publication(
        workId = work,
        revisionId = RevisionId("r-1"),
        title = "Mùa thu",
        authorDisplayName = "Nhật Ánh",
        author = AuthorProjection.Deleted("Tài khoản đã xóa"),
        publishedAtRfc3339 = "2026-12-11T08:00:00Z",
        document = Document(DocumentFormat.Default, "Dòng một\n\nDòng hai"),
        tags = tags,
        childTags = emptyList(),
    )

    @Test
    fun workAndRevisionIdsNeverEqualEvenWithTheSameText() {
        assertNotEquals<Any>(WorkId("same"), RevisionId("same"))
        assertEquals(WorkId("same"), WorkId("same"))
    }

    @Test
    fun aBlankWireIdIsAbsentNotAnId() {
        assertNull(WorkId.parse(""))
        assertNull(RevisionId.parse("  "))
        assertEquals(WorkId("w"), WorkId.parse("w"))
        assertFailsWith<IllegalArgumentException> { WorkId("") }
        assertFailsWith<IllegalArgumentException> { RevisionId(" ") }
    }

    @Test
    fun documentFormatIsAClosedWireSet() {
        assertEquals(DocumentFormat.Default, DocumentFormat.fromWire("default"))
        assertEquals(DocumentFormat.Markdown, DocumentFormat.fromWire("markdown"))
        assertNull(DocumentFormat.fromWire("asciidoc"), "asciidoc is deferred, never guessed")
        assertNull(DocumentFormat.fromWire("Default"))
        assertNull(DocumentFormat.fromWire(""))
    }

    @Test
    fun documentSourceIsKeptVerbatim() {
        // NFD "ề", CRLF, a tab, an emoji, a whitespace-only line and a stanza break.
        val source = "Buền\r\n\tthơ 🌙\n   \n\nKhổ hai"
        val document = Document(DocumentFormat.Markdown, source)
        assertEquals(source, document.source)
        assertNotEquals(document, Document(DocumentFormat.Markdown, "Buền\r\n\tthơ 🌙\n   \n\nKhổ hai"))
        assertNotEquals(document, Document(DocumentFormat.Markdown, source.replace("\r\n", "\n")))
    }

    @Test
    fun theFourOutcomesAreExhaustiveAndKeepTheirWork() {
        val outcomes = listOf(
            ReaderOutcome.Published(publication()),
            ReaderOutcome.Hidden(work),
            ReaderOutcome.AuthorDeleted(work),
            ReaderOutcome.ReviewWithdrawn(work, authorName = "Nhật Ánh"),
        )
        // No `else`: a fifth status added to the model breaks this `when` at compile time.
        val names = outcomes.map {
            when (it) {
                is ReaderOutcome.Published -> "published"
                is ReaderOutcome.Hidden -> "hidden"
                is ReaderOutcome.AuthorDeleted -> "author_deleted"
                is ReaderOutcome.ReviewWithdrawn -> "review_withdrawn"
            }
        }
        assertEquals(listOf("published", "hidden", "author_deleted", "review_withdrawn"), names)
        assertTrue(outcomes.all { it.workId == work })
        assertEquals(3, outcomes.filterIsInstance<ReaderOutcome.Replacement>().size)
    }

    @Test
    fun readFailuresAreNotReaderOutcomes() {
        val failures: List<Any> = listOf(ReadFailure.NotFound, ReadFailure.Unavailable, ReadFailure.Unreadable)
        assertTrue(failures.filterIsInstance<ReaderOutcome>().isEmpty())
        val names = failures.map {
            when (it as ReadFailure) {
                ReadFailure.NotFound -> "not_found"
                ReadFailure.Unavailable -> "unavailable"
                ReadFailure.Unreadable -> "unreadable"
            }
        }
        assertEquals(listOf("not_found", "unavailable", "unreadable"), names)
    }

    @Test
    fun aPublicationOwnsItsTagLists() {
        val tags = mutableListOf(PublicTag("t-1", "form", "Thơ", "tho"))
        val published = publication(tags)
        tags += PublicTag("t-2", "theme", "Mùa thu", "mua-thu")
        assertEquals(listOf(PublicTag("t-1", "form", "Thơ", "tho")), published.tags)
        assertEquals(publication(listOf(PublicTag("t-1", "form", "Thơ", "tho"))), published)
    }

    @Test
    fun absentAuthorFactsStayDistinctFromDefaults() {
        val unknown = PublicAuthorRef("Bút danh", "but-danh", "/@but-danh", avatar = null, isModerator = null)
        assertNotEquals(unknown, unknown.copy(isModerator = false))
        assertNotEquals<AuthorProjection?>(null, AuthorProjection.Unsupported)
    }
}
