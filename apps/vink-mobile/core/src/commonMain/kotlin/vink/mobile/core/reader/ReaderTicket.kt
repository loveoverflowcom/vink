package vink.mobile.core.reader

import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadTicket

/**
 * Whether [outcome] answers this ticket's work. The boundary checks it before any commit: an
 * answer about another work is refused even when it arrives on the current flight.
 */
fun ReadTicket<WorkId>.isAnsweredBy(outcome: ReaderOutcome): Boolean = outcome.workId == scope
