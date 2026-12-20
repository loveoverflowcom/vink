package vink.mobile.core.reader

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadIntent

class ReaderStateTest {
    private val a = WorkId("A")
    private val b = WorkId("B")

    private fun published(revision: String, work: WorkId = a) = ReaderOutcome.Published(
        Publication(
            work, RevisionId(revision), "Tên $revision", "Tên tác giả", null, "2026-12-11T08:00:00Z",
            Document(DocumentFormat.Markdown, "Khổ thơ $revision"),
            listOf(PublicTag("t", "form", "Thơ", "tho")), emptyList(),
        ),
    )

    private fun ReaderTransition.answer(result: ReaderResult) = state.complete(assertNotNull(load), result)
    private fun ReaderState.refresh() = accept(ReaderIntent.Refresh)

    @Test
    fun initialFailureAndRefreshKeepTheLastFactsUntilRetrySucceeds() {
        val opening = ReaderState.mount(a)
        assertEquals(ReadIntent.Initial, opening.state.inFlight)
        assertEquals(ReaderTransition(opening.state), opening.state.refresh())
        val failed = opening.answer(ReadFailure.Unavailable)
        assertNull(failed.content)
        assertNull(failed.inFlight)
        assertEquals(ReadFailure.Unavailable, failed.failure)

        val retry = failed.accept(ReaderIntent.Retry)
        assertEquals(ReadIntent.Refresh, retry.state.inFlight)
        assertEquals(ReadFailure.Unavailable, retry.state.failure)
        assertNull(retry.state.content)
        val text = published("1")
        val reading = retry.answer(text)
        assertNull(reading.failure)

        val refresh = reading.refresh()
        assertSame(text, refresh.state.content)
        for (intent in listOf(ReaderIntent.Refresh, ReaderIntent.Retry, ReaderIntent.Open(a))) {
            assertEquals(ReaderTransition(refresh.state), refresh.state.accept(intent))
        }
        val offline = refresh.answer(ReadFailure.Unavailable)
        assertSame(text, offline.content)
        val again = offline.accept(ReaderIntent.Retry)
        assertSame(text, again.state.content)
        assertEquals(ReadFailure.Unavailable, again.state.failure)
        assertNull(again.answer(text).failure)
    }

    @Test
    fun onlyTheOfferedRevisionCanBeAppliedAndAnOldOfferCanDisappear() {
        val first = published("1")
        val reading = ReaderState.mount(a).answer(first)
        val offered = reading.refresh().answer(published("2"))
        assertSame(first, offered.content)
        assertEquals(RevisionId("2"), offered.update)
        val latest = published("3")
        val newer = offered.refresh().answer(latest)
        val lateTap = newer.accept(ReaderIntent.ShowUpdate(RevisionId("2")))
        assertEquals(ReaderTransition(newer), lateTap)
        assertNull(newer.refresh().answer(first).update)
        val offline = newer.refresh().answer(ReadFailure.Unavailable)
        assertEquals(RevisionId("3"), offline.update)
        val accepted = offline.accept(ReaderIntent.ShowUpdate(RevisionId("3")))
        assertNull(accepted.load)
        assertSame(latest, accepted.state.content)
        assertNull(accepted.state.update)
        assertEquals(ReadFailure.Unavailable, accepted.state.failure)
    }

    @Test
    fun currentRemovalDropsBothRevisionsAndOnlyANewFlightCanRepublish() {
        val opening = ReaderState.mount(a)
        val old = published("old")
        val reading = opening.answer(old)
        val offered = reading.refresh().answer(published("next"))
        assertEquals(reading.generation, offered.generation)
        assertEquals(reading.generation, offered.refresh().answer(ReadFailure.Unavailable).generation)
        for (control in listOf(
            ReaderOutcome.Hidden(a), ReaderOutcome.AuthorDeleted(a),
            ReaderOutcome.ReviewWithdrawn(a, "Nhật Ánh"), ReadFailure.NotFound,
        )) {
            val check = offered.refresh()
            val removed = check.answer(control)
            assertNotEquals(offered.generation, removed.generation)
            assertEquals(control as? ReaderOutcome.Replacement, removed.content)
            assertEquals(control as? ReadFailure, removed.failure)
            assertNull(removed.update)
            assertSame(removed, removed.accept(ReaderIntent.ShowUpdate(RevisionId("next"))).state)
            assertSame(removed, removed.complete(assertNotNull(opening.load), old))
            val fresh = published("fresh")
            val back = removed.refresh().answer(fresh)
            assertSame(fresh, back.content)
            assertNotEquals(reading.generation, back.generation)
            assertNull(back.failure)
            assertSame(back, back.complete(assertNotNull(check.load), control))
        }
    }

    @Test
    fun changingWorkCancelsTheOldFlightAndRejectsLateAnswersEvenOnReturn() {
        val initial = ReaderState.mount(a).answer(published("1"))
        val checking = initial.refresh().answer(published("2")).refresh()
        val other = checking.state.accept(ReaderIntent.Open(b))
        assertEquals(checking.load, other.cancel)
        assertEquals(b, assertNotNull(other.load).scope)
        assertNull(other.state.content)
        assertNull(other.state.update)
        val back = other.state.accept(ReaderIntent.Open(a))
        assertEquals(other.load, back.cancel)
        assertEquals(ReadIntent.Initial, back.state.inFlight)
        val old = assertNotNull(checking.load)
        assertSame(back.state, back.state.complete(old, ReadFailure.NotFound))
        val latest = back.answer(published("3"))
        assertSame(latest, latest.complete(old, published("1")))
        assertSame(latest, latest.complete(old, ReaderOutcome.Hidden(a)))
        assertSame(latest, latest.complete(assertNotNull(other.load), ReadFailure.NotFound))
    }

    @Test
    fun disposalIsTerminalAndNewMountHasItsOwnTickets() {
        val first = ReaderState.mount(a)
        val disposed = first.state.accept(ReaderIntent.Dispose)
        assertEquals(first.load, disposed.cancel)
        assertNull(disposed.state.inFlight)
        assertEquals(ReaderTransition(disposed.state), disposed.state.accept(ReaderIntent.Open(b)))
        val ticket = assertNotNull(first.load)
        assertSame(disposed.state, disposed.state.complete(ticket, published("1")))
        val next = ReaderState.mount(a)
        assertNotEquals(first.load, next.load)
        assertSame(next.state, next.state.complete(ticket, published("old")))
        val reading = next.answer(published("1")).refresh().answer(published("2"))
        val gone = reading.accept(ReaderIntent.Dispose).state
        assertNull(gone.content)
        assertNull(gone.update)
    }

    @Test
    fun wrongWorkConsumesTheTicketAsAContractError() {
        val flight = ReaderState.mount(a)
        val rejected = flight.answer(published("1", b))
        assertNull(rejected.content)
        assertEquals(ReadFailure.Unreadable, rejected.failure)
        assertNull(rejected.inFlight)
        assertSame(rejected, rejected.complete(assertNotNull(flight.load), published("1")))
        assertNotNull(rejected.refresh().load)
    }
}
