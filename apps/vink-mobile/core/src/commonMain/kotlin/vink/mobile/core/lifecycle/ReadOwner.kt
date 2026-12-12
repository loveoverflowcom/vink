package vink.mobile.core.lifecycle

/**
 * Which read answer may still commit (#1057): the Kotlin counterpart of `ReadOwner` in
 * `packages/read-lifecycle` for the head reads of one scope. A scope is whatever the answer
 * depends on; the Reader uses the [vink.mobile.core.WorkId] it opened.
 *
 * The owner is an immutable value: every transition returns a new owner, so a reducer holding it
 * in one state accepts a ticket at most once ([finish] closes the flight). It decides nothing
 * else: validating the answer, keeping or removing what is shown and the error policy belong
 * to the caller. Paging (append from a cursor, restart of a list) is not part of a one-work read.
 */
class ReadOwner<S> internal constructor(
    val scope: S,
    /** Moves on every [changeScope], [invalidate] and [dispose]; earlier tickets stop committing. */
    val generation: Long,
    /** The one read in flight, or `null` when none is. */
    val flight: ReadTicket<S>?,
    val isDisposed: Boolean,
    internal val id: OwnerId,
    /** Serial of the last ticket this mount issued; it starts again at 0 on a new mount. */
    internal val issued: Long,
) {
    /** Any earlier ticket stops committing, even when [scope] equals the current one (A → B → A). */
    fun changeScope(scope: S): ReadOwner<S> = copy(scope = scope, generation = generation + 1, flight = null)

    fun invalidate(): ReadOwner<S> = copy(generation = generation + 1, flight = null)

    /** The screen is gone: no earlier ticket commits and nothing new may start on this mount. */
    fun dispose(): ReadOwner<S> = copy(generation = generation + 1, flight = null, isDisposed = true)

    /**
     * Start a read, or say why none starts. A read already in flight is joined, whatever its
     * intent: both ask for the same head of the same scope.
     */
    fun begin(intent: ReadIntent): ReadStart<S> {
        if (isDisposed) return ReadStart.Refused
        flight?.let { return ReadStart.Joined(it) }
        val ticket = ReadTicket(scope, generation, intent, RequestId(id, issued + 1))
        return ReadStart.Started(copy(flight = ticket, issued = issued + 1), ticket)
    }

    /** Whether [ticket] is this mount's current flight, for this scope and generation. */
    fun accepts(ticket: ReadTicket<S>): Boolean =
        !isDisposed && ticket.scope == scope && ticket.generation == generation && flight == ticket

    /**
     * Close the current flight. `null` means the answer was superseded (or already finished) and
     * must not commit; otherwise the owner to keep, which accepts no answer for [ticket] again.
     */
    fun finish(ticket: ReadTicket<S>): ReadOwner<S>? = if (accepts(ticket)) copy(flight = null) else null

    private fun copy(
        scope: S = this.scope,
        generation: Long = this.generation,
        flight: ReadTicket<S>? = this.flight,
        isDisposed: Boolean = this.isDisposed,
        issued: Long = this.issued,
    ) = ReadOwner(scope, generation, flight, isDisposed, id, issued)

    override fun equals(other: Any?): Boolean = other is ReadOwner<*> &&
        scope == other.scope &&
        generation == other.generation &&
        flight == other.flight &&
        isDisposed == other.isDisposed &&
        id == other.id &&
        issued == other.issued

    override fun hashCode(): Int = listOf(scope, generation, flight, isDisposed, id, issued).hashCode()

    override fun toString(): String =
        "ReadOwner(scope=$scope, generation=$generation, flight=$flight, isDisposed=$isDisposed, issued=$issued of $id)"

    companion object {
        /**
         * A new owner for [scope]. Each mount has its own identity: its tickets never match
         * another mount's, even when both carry the same scope, generation and serial.
         */
        fun <S> mount(scope: S): ReadOwner<S> = ReadOwner(scope, 0, null, false, OwnerId(), 0)
    }
}

/** A head read. Both ask for the same answer; the caller keeps the distinction for its own policy. */
enum class ReadIntent {
    /** The screen opens the scope. */
    Initial,

    /** The reader asks again: a retry or a refresh of what is shown. */
    Refresh,
}

/** What [ReadOwner.begin] did. */
sealed interface ReadStart<out S> {
    /** A new flight: send the request with [ticket] and keep [owner]. */
    data class Started<S>(val owner: ReadOwner<S>, val ticket: ReadTicket<S>) : ReadStart<S>

    /** A read is already in flight for this scope: its answer serves this request too. */
    data class Joined<S>(val flight: ReadTicket<S>) : ReadStart<S>

    /** The owner is disposed: nothing starts. */
    data object Refused : ReadStart<Nothing>
}

/**
 * One request, compared by value: scope, generation, intent and the issuing mount's
 * [RequestId]. Only [ReadOwner.begin] issues one.
 */
class ReadTicket<S> internal constructor(
    val scope: S,
    val generation: Long,
    val intent: ReadIntent,
    val request: RequestId,
) {
    override fun equals(other: Any?): Boolean = other is ReadTicket<*> &&
        scope == other.scope &&
        generation == other.generation &&
        intent == other.intent &&
        request == other.request

    override fun hashCode(): Int = listOf(scope, generation, intent, request).hashCode()

    override fun toString(): String = "ReadTicket(scope=$scope, generation=$generation, intent=$intent, request=$request)"
}

/**
 * Which mount issued a request, and its serial there. The serial restarts on each mount; the
 * mount identity keeps two owners' first requests apart, as Rust's process-wide `RequestId` does.
 */
class RequestId internal constructor(internal val owner: OwnerId, val serial: Long) {
    override fun equals(other: Any?): Boolean = other is RequestId && owner == other.owner && serial == other.serial

    override fun hashCode(): Int = 31 * owner.hashCode() + serial.hashCode()

    override fun toString(): String = "RequestId(#$serial of $owner)"
}

/**
 * One mount of a [ReadOwner]. Equal only to itself: no counter to share between mounts or
 * threads, and nothing a remount could repeat.
 */
internal class OwnerId {
    override fun toString(): String = "OwnerId@" + hashCode().toString(16)
}
