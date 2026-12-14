package vink.mobile.core.lifecycle

import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.isAnsweredBy
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.test.fail

class ReadOwnerTest {
    private val a = WorkId("a")
    private val b = WorkId("b")

    private fun <S> ReadOwner<S>.start(intent: ReadIntent = ReadIntent.Initial): ReadStart.Started<S> {
        val start = begin(intent)
        if (start !is ReadStart.Started) fail("expected a new flight, got $start")
        return start
    }

    /** The smallest reducer a screen holds: its owner and the answer it shows. */
    private data class Screen(val owner: ReadOwner<WorkId>, val shown: String? = null) {
        fun receive(ticket: ReadTicket<WorkId>, body: String): Screen =
            owner.finish(ticket)?.let { Screen(it, body) } ?: this
    }

    @Test
    fun abaWithReversedAnswersCommitsOnlyTheNewOpeningOfA() {
        val first = ReadOwner.mount(a).start()
        val toB = first.owner.changeScope(b).start()
        val back = toB.owner.changeScope(a).start()
        assertEquals(a, first.ticket.scope)
        assertEquals(a, back.ticket.scope)
        assertNotEquals(first.ticket, back.ticket)

        // Newest answer first, then the stale ones.
        val newestFirst = Screen(back.owner)
            .receive(back.ticket, "A mới")
            .receive(toB.ticket, "B")
            .receive(first.ticket, "A cũ")
        assertEquals("A mới", newestFirst.shown)

        // Oldest first: neither the first A nor B ever shows, even before the new A arrives.
        val stale = Screen(back.owner).receive(first.ticket, "A cũ").receive(toB.ticket, "B")
        assertEquals(Screen(back.owner), stale)
        val oldestFirst = stale.receive(back.ticket, "A mới")
        assertEquals(newestFirst, oldestFirst)
    }

    @Test
    fun aDuplicateCompletionCommitsOnce() {
        val read = ReadOwner.mount(a).start()
        val once = Screen(read.owner).receive(read.ticket, "một")
        val twice = once.receive(read.ticket, "hai")
        assertEquals("một", twice.shown)
        assertEquals(once, twice)
        assertNull(once.owner.flight)
        assertNull(once.owner.finish(read.ticket))
    }

    @Test
    fun invalidateFencesTheRunningRead() {
        val read = ReadOwner.mount(a).start(ReadIntent.Refresh)
        val invalidated = read.owner.invalidate()
        assertFalse(invalidated.accepts(read.ticket))
        assertNull(invalidated.finish(read.ticket))
        assertEquals(1L, invalidated.generation)
        assertNull(invalidated.flight)

        val again = invalidated.start(ReadIntent.Refresh)
        assertNotEquals(read.ticket, again.ticket)
        assertEquals("mới", Screen(again.owner).receive(read.ticket, "cũ").receive(again.ticket, "mới").shown)
    }

    @Test
    fun disposeRefusesLateAnswersAndNewReads() {
        val read = ReadOwner.mount(a).start()
        val disposed = read.owner.dispose()
        assertTrue(disposed.isDisposed)
        assertFalse(disposed.accepts(read.ticket))
        assertNull(disposed.finish(read.ticket))
        assertEquals(ReadStart.Refused, disposed.begin(ReadIntent.Initial))
        assertEquals(ReadStart.Refused, disposed.changeScope(b).begin(ReadIntent.Refresh))
    }

    @Test
    fun aRemountOfTheSameWorkRefusesTheEarlierMountsTicket() {
        val before = ReadOwner.mount(a).start()
        val gone = before.owner.dispose()
        val remount = ReadOwner.mount(a).start()

        // Same work, generation, intent and serial: only the mount tells the two requests apart.
        assertEquals(before.ticket.scope, remount.ticket.scope)
        assertEquals(before.ticket.generation, remount.ticket.generation)
        assertEquals(before.ticket.intent, remount.ticket.intent)
        assertEquals(before.ticket.request.serial, remount.ticket.request.serial)
        assertNotEquals(before.ticket, remount.ticket)

        assertFalse(remount.owner.accepts(before.ticket))
        assertNull(gone.finish(before.ticket))
        val screen = Screen(remount.owner).receive(before.ticket, "A cũ")
        assertNull(screen.shown)
        assertEquals("A mới", screen.receive(remount.ticket, "A mới").shown)
    }

    @Test
    fun twoLiveOwnersWithTheSameSerialNeverAcceptEachOthersTickets() {
        val first = ReadOwner.mount(a).start()
        val second = ReadOwner.mount(a).start()
        assertEquals(1L, first.ticket.request.serial)
        assertEquals(1L, second.ticket.request.serial)
        assertNotEquals(first.owner, second.owner)
        assertFalse(first.owner.accepts(second.ticket))
        assertFalse(second.owner.accepts(first.ticket))
        assertNotNull(first.owner.finish(first.ticket))
        assertNotNull(second.owner.finish(second.ticket))
    }

    @Test
    fun aReadInFlightIsJoinedNotDuplicated() {
        val read = ReadOwner.mount(a).start()
        assertEquals(ReadStart.Joined(read.ticket), read.owner.begin(ReadIntent.Refresh))
        assertEquals(ReadStart.Joined(read.ticket), read.owner.begin(ReadIntent.Initial))

        val done = assertNotNull(read.owner.finish(read.ticket))
        val refresh = done.start(ReadIntent.Refresh)
        assertEquals(2L, refresh.ticket.request.serial)
        assertEquals(ReadIntent.Refresh, refresh.ticket.intent)
        assertEquals(0L, refresh.ticket.generation, "finishing a read moves no fence")
    }

    @Test
    fun ownersAndTicketsCompareByValue() {
        val mounted = ReadOwner.mount(a)
        assertEquals(ReadOwner(a, 0, null, false, mounted.id, 0), mounted)

        val read = mounted.changeScope(b).changeScope(a).start()
        val expected = ReadTicket(a, 2, ReadIntent.Initial, RequestId(mounted.id, 1))
        assertEquals(expected, read.ticket)
        assertEquals(expected.hashCode(), read.ticket.hashCode())
        assertEquals(ReadOwner(a, 2, expected, false, mounted.id, 1), read.owner)
        assertEquals(read.owner.hashCode(), ReadOwner(a, 2, expected, false, mounted.id, 1).hashCode())

        // Every field takes part: a ticket that differs in one of them is another request.
        val others = listOf(
            ReadTicket(b, 2, ReadIntent.Initial, RequestId(mounted.id, 1)),
            ReadTicket(a, 1, ReadIntent.Initial, RequestId(mounted.id, 1)),
            ReadTicket(a, 2, ReadIntent.Refresh, RequestId(mounted.id, 1)),
            ReadTicket(a, 2, ReadIntent.Initial, RequestId(mounted.id, 2)),
            ReadTicket(a, 2, ReadIntent.Initial, RequestId(OwnerId(), 1)),
        )
        for (other in others) {
            assertNotEquals(expected, other)
            assertFalse(read.owner.accepts(other), "$other")
            assertNull(read.owner.finish(other), "$other")
        }

        // Accepted: an equal ticket, not only the instance the owner issued.
        assertTrue(read.owner.accepts(expected))
        assertEquals(ReadOwner(a, 2, null, false, mounted.id, 1), read.owner.finish(expected))
    }

    @Test
    fun aReaderAnswerAboutAnotherWorkIsRefusedAtTheBoundary() {
        val ticket = ReadOwner.mount(a).start().ticket
        assertTrue(ticket.isAnsweredBy(ReaderOutcome.Hidden(a)))
        assertFalse(ticket.isAnsweredBy(ReaderOutcome.Hidden(b)))
        assertFalse(ticket.isAnsweredBy(ReaderOutcome.ReviewWithdrawn(b, authorName = "Nhật Ánh")))
    }

    @Test
    fun finishingTheFlightAndMatchingTheWorkAreIndependentChecks() {
        val opening = ReadOwner.mount(a).start()
        // Even a malformed answer ends the current request, so retry can start.
        val idle = assertNotNull(opening.owner.finish(opening.ticket))
        assertFalse(opening.ticket.isAnsweredBy(ReaderOutcome.Hidden(b)))
        val retry = idle.start(ReadIntent.Refresh)

        // Matching the work alone cannot let a late control remove the new reading.
        val control = ReaderOutcome.Hidden(a)
        assertTrue(opening.ticket.isAnsweredBy(control))
        assertNull(retry.owner.finish(opening.ticket))
        val done = assertNotNull(retry.owner.finish(retry.ticket))
        assertTrue(retry.ticket.isAnsweredBy(control))
        assertNull(done.finish(retry.ticket))
    }
}
