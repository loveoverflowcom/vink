package vink.mobile.core.reader

import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadIntent
import vink.mobile.core.lifecycle.ReadOwner
import vink.mobile.core.lifecycle.ReadStart
import vink.mobile.core.lifecycle.ReadTicket

sealed interface ReaderIntent {
    data class Open(val work: WorkId) : ReaderIntent
    data object Refresh : ReaderIntent
    data object Retry : ReaderIntent
    data class ShowUpdate(val revision: RevisionId) : ReaderIntent

    /** The App refused a picture of the shown revision: drop its pictures and check the work again. */
    data class RefuseImages(val ticket: ReaderImageTicket) : ReaderIntent
    data object Dispose : ReaderIntent
}

/** The runtime installs [state] first, then cancels the superseded job and starts any new load. */
data class ReaderTransition internal constructor(
    val state: ReaderState,
    val cancel: ReadTicket<WorkId>? = null,
    val load: ReadTicket<WorkId>? = null,
)

/** In memory for one mount. A pending revision is never the text currently being read. */
class ReaderState private constructor(
    private val owner: ReadOwner<WorkId>,
    val content: ReaderOutcome? = null,
    val failure: ReadFailure? = null,
    private val pending: ReaderOutcome.Published? = null,
    /** Pictures of the shown revision were refused. Lasts until other content replaces it. */
    private val imagesRefused: Boolean = false,
) {
    val work: WorkId get() = owner.scope
    val generation: Long get() = owner.generation
    val inFlight: ReadIntent? get() = owner.flight?.intent
    val update: RevisionId? get() = pending?.publication?.revisionId

    /**
     * Whether pictures of the shown revision may still be on screen. A refused picture or a newer
     * pointer ends that at once, even while the reader keeps the earlier text open.
     */
    val showsImages: Boolean get() = !owner.isDisposed && !imagesRefused && pending == null && content is ReaderOutcome.Published

    /** A ticket for [image], or `null` when the revision being read does not list it (any more). */
    fun imageTicket(image: ReaderImage): ReaderImageTicket? {
        val shown = (content as? ReaderOutcome.Published)?.publication ?: return null
        if (!showsImages || image !in shown.images) return null
        return ReaderImageTicket(shown.workId, shown.revisionId, image, owner.generation, owner.id)
    }

    fun accepts(ticket: ReaderImageTicket): Boolean = imageTicket(ticket.image) == ticket

    companion object {
        fun mount(work: WorkId): ReaderTransition =
            ReaderState(ReadOwner.mount(work)).begin(ReadIntent.Initial)
    }

    fun accept(intent: ReaderIntent): ReaderTransition {
        if (owner.isDisposed) return ReaderTransition(this)
        return when (intent) {
            is ReaderIntent.Open -> if (intent.work == work) {
                begin(ReadIntent.Refresh)
            } else {
                ReaderState(owner.changeScope(intent.work)).begin(ReadIntent.Initial).copy(cancel = owner.flight)
            }
            ReaderIntent.Refresh, ReaderIntent.Retry -> begin(ReadIntent.Refresh)
            is ReaderIntent.ShowUpdate -> if (intent.revision == update) {
                ReaderTransition(ReaderState(owner, pending, failure))
            } else {
                ReaderTransition(this)
            }
            is ReaderIntent.RefuseImages -> if (accepts(intent.ticket)) {
                ReaderState(owner, content, failure, pending, imagesRefused = true).begin(ReadIntent.Refresh)
            } else {
                ReaderTransition(this)
            }
            ReaderIntent.Dispose -> ReaderTransition(ReaderState(owner.dispose()), cancel = owner.flight)
        }
    }

    private fun begin(intent: ReadIntent): ReaderTransition = when (val start = owner.begin(intent)) {
        is ReadStart.Started -> ReaderTransition(
            ReaderState(start.owner, content, failure, pending, imagesRefused),
            load = start.ticket,
        )
        is ReadStart.Joined, ReadStart.Refused -> ReaderTransition(this)
    }

    /** Only the current flight can change visibility, even for a 404 or a malformed answer. */
    fun complete(ticket: ReadTicket<WorkId>, result: ReaderResult): ReaderState {
        val finished = owner.finish(ticket) ?: return this
        val answer = if (result is ReaderOutcome && !ticket.isAnsweredBy(result)) ReadFailure.Unreadable else result
        // A different outcome or a terminal failure ends the previous content's lifetime.
        // Preserve that boundary even if observers only see the same revision republished later.
        val next = when {
            content == null || answer == ReadFailure.Unavailable -> finished
            content::class == answer::class -> finished
            else -> finished.invalidate()
        }
        return when (answer) {
            is ReadFailure.Unavailable -> ReaderState(next, content, answer, pending, imagesRefused)
            is ReadFailure -> ReaderState(next, failure = answer)
            is ReaderOutcome.Replacement -> ReaderState(next, answer)
            is ReaderOutcome.Published -> {
                val shown = (content as? ReaderOutcome.Published)?.publication
                if (shown != null && shown.revisionId != answer.publication.revisionId) {
                    ReaderState(next, content, pending = answer, imagesRefused = imagesRefused)
                } else {
                    ReaderState(next, answer, imagesRefused = shown != null && imagesRefused)
                }
            }
        }
    }
}
