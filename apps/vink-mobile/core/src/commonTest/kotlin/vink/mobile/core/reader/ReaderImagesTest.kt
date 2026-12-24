package vink.mobile.core.reader

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId

class ReaderImagesTest {
    private val a = WorkId("A")
    private val b = WorkId("B")
    private val first = image(1)
    private val second = image(2)

    private fun image(last: Int, width: Int = 1240) =
        ReaderImage(assertNotNull(AssetId.parse("019b8000-0000-7000-8000-00000000000$last")), width, 1754)

    private fun published(revision: String, vararg images: ReaderImage, work: WorkId = a) = ReaderOutcome.Published(
        Publication(
            work, RevisionId(revision), "Mưa", "Nhật Ánh", null, "2026-12-24T08:00:00Z",
            Document(DocumentFormat.Markdown, "Khổ thơ"), emptyList(), emptyList(), images.toList(),
        ),
    )

    private fun ReaderTransition.answer(result: ReaderResult) = state.complete(assertNotNull(load), result)
    private fun ReaderState.refresh(result: ReaderResult) = accept(ReaderIntent.Refresh).answer(result)
    private fun reading(outcome: ReaderOutcome.Published = published("1", first)) =
        ReaderState.mount(outcome.workId).answer(outcome)

    @Test
    fun onlyTheExactInternalSpellingNamesAPicture() {
        val id = "019b8000-0000-7000-8000-00000000000a"
        assertEquals(id, AssetId.fromDestination("vink-media:$id")?.value)
        for (other in listOf(
            "Vink-Media:$id", "vink-media:${id.uppercase()}", "vink-media:${id.replace("-", "")}", "vink-media://$id",
            "vink-media:$id?w=1", "vink-media:$id#a", "vink-media: $id", "vink-media:", "vink-media:cho-tai-len",
            "", id, "/vink-media:$id", "https://vink.test/vink-media:$id", "data:image/png;base64,AAAA",
        )) {
            assertNull(AssetId.fromDestination(other), other)
        }
    }

    @Test
    fun aTicketNeedsAListedPictureOfTheRevisionBeingRead() {
        val opening = ReaderState.mount(a)
        assertNull(opening.state.imageTicket(first))
        val state = opening.answer(published("1", first))
        val ticket = assertNotNull(state.imageTicket(first))
        assertEquals(listOf(a, RevisionId("1"), first), listOf(ticket.work, ticket.revision, ticket.image))
        assertTrue(state.accepts(ticket))
        assertNull(state.imageTicket(second))
        // The same asset with another size is another file than the one listed.
        assertNull(state.imageTicket(image(1, width = 10)))
        for (gone in listOf(ReaderOutcome.Hidden(a), ReaderOutcome.AuthorDeleted(a), ReaderOutcome.ReviewWithdrawn(a, "N"), ReadFailure.NotFound)) {
            val after = state.refresh(gone)
            assertFalse(after.accepts(ticket), "$gone")
            assertNull(after.imageTicket(first), "$gone")
            // The same revision republished later is a new permission.
            val again = after.refresh(published("1", first))
            assertFalse(again.accepts(ticket), "$gone")
            assertNotEquals(ticket, again.imageTicket(first))
        }
    }

    @Test
    fun anUnchangedOrFailedRefreshKeepsThePictureButASmallerListDoesNot() {
        val state = reading(published("1", first, second))
        val ticket = assertNotNull(state.imageTicket(first))
        assertTrue(state.accept(ReaderIntent.Refresh).state.accepts(ticket))
        assertTrue(state.refresh(published("1", first, second)).accepts(ticket))
        assertTrue(state.refresh(ReadFailure.Unavailable).accepts(ticket))
        val fewer = state.refresh(published("1", second))
        assertFalse(fewer.accepts(ticket))
        assertNotNull(fewer.imageTicket(second))
    }

    @Test
    fun aNewPointerDropsPicturesBeforeTheReaderTakesTheNewText() {
        val state = reading()
        val old = assertNotNull(state.imageTicket(first))
        val offered = state.refresh(published("2", second))
        assertSame(state.content, offered.content)
        assertFalse(offered.showsImages)
        assertFalse(offered.accepts(old))
        assertNull(offered.imageTicket(first))
        assertNull(offered.imageTicket(second), "the offered revision is not being read yet")
        val updated = offered.accept(ReaderIntent.ShowUpdate(RevisionId("2"))).state
        assertFalse(updated.accepts(old))
        assertEquals(RevisionId("2"), assertNotNull(updated.imageTicket(second)).revision)
    }

    @Test
    fun aTicketDoesNotSurviveLeavingTheWorkOrTheMount() {
        val state = reading()
        val ticket = assertNotNull(state.imageTicket(first))
        val onB = state.accept(ReaderIntent.Open(b)).answer(published("1", first, work = b))
        assertFalse(onB.accepts(ticket))
        val back = onB.accept(ReaderIntent.Open(a)).answer(published("1", first))
        assertFalse(back.accepts(ticket), "A → B → A")
        assertNotEquals(ticket, back.imageTicket(first))
        // A recreated host starts at the same generation with the same facts.
        val recreated = reading()
        assertEquals(state.generation, recreated.generation)
        assertFalse(recreated.accepts(ticket))
        assertNotEquals(ticket, recreated.imageTicket(first))
        val disposed = state.accept(ReaderIntent.Dispose).state
        assertFalse(disposed.accepts(ticket))
        assertNull(disposed.imageTicket(first))
    }

    @Test
    fun aRefusalDropsEveryPictureChecksOnceAndLastsUntilOtherContent() {
        val state = reading(published("1", first, second))
        val ticket = assertNotNull(state.imageTicket(first))
        val refused = state.accept(ReaderIntent.RefuseImages(ticket))
        assertSame(state.content, refused.state.content, "the text waits for the App's answer")
        assertFalse(refused.state.showsImages)
        assertNull(refused.state.imageTicket(second))
        assertNotNull(refused.load)
        // The other picture's late refusal starts nothing more.
        val late = refused.state.accept(ReaderIntent.RefuseImages(assertNotNull(state.imageTicket(second))))
        assertEquals(ReaderTransition(refused.state), late)
        // An unchanged answer must not ask for the refused files again in a loop.
        val same = refused.answer(published("1", first, second))
        assertFalse(same.showsImages)
        assertFalse(same.refresh(ReadFailure.Unavailable).showsImages)
        assertNull(refused.answer(ReaderOutcome.Hidden(a)).imageTicket(first))
        val next = same.refresh(published("2", second)).accept(ReaderIntent.ShowUpdate(RevisionId("2"))).state
        assertNotNull(next.imageTicket(second))
        assertNotNull(same.refresh(ReadFailure.NotFound).refresh(published("1", first)).imageTicket(first))
    }

    @Test
    fun aRefusalJoinsTheReadInFlightAndAStaleOneChangesNothing() {
        val state = reading()
        val ticket = assertNotNull(state.imageTicket(first))
        val refreshing = state.accept(ReaderIntent.Refresh)
        val joined = refreshing.state.accept(ReaderIntent.RefuseImages(ticket))
        assertNull(joined.load)
        assertFalse(joined.state.showsImages)
        val moved = state.accept(ReaderIntent.Open(b))
        assertEquals(ReaderTransition(moved.state), moved.state.accept(ReaderIntent.RefuseImages(ticket)))
    }
}
