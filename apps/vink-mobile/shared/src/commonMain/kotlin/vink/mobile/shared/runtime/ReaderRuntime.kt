package vink.mobile.shared.runtime

import kotlin.concurrent.Volatile
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadTicket
import vink.mobile.core.reader.ReaderImageAnswer
import vink.mobile.core.reader.ReaderImageTicket
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderResult
import vink.mobile.core.reader.ReaderState
import vink.mobile.core.reader.ReaderTransition
import vink.mobile.shared.data.remote.ReaderRemote

/** One mount. The screen sends Dispose or cancels its scope when leaving. */
class ReaderRuntime internal constructor(
    work: WorkId,
    scope: CoroutineScope,
    read: suspend (WorkId) -> ReaderResult,
    close: () -> Unit = {},
    private val image: suspend (ReaderImageTicket) -> ReaderImageAnswer = { ReaderImageAnswer.Failed },
) {
    constructor(work: WorkId, baseUrl: String, scope: CoroutineScope) :
        this(work, scope, ReaderRemote(baseUrl))

    private constructor(work: WorkId, scope: CoroutineScope, remote: ReaderRemote) :
        this(work, scope, remote::read, remote::close, remote::image)

    private sealed interface Event {
        data class Intent(val value: ReaderIntent) : Event
        data class Answer(val ticket: ReadTicket<WorkId>, val result: ReaderResult) : Event
    }

    private val events = Channel<Event>(Channel.UNLIMITED)
    private val initial = ReaderState.mount(work)
    private val current = MutableStateFlow(initial.state)
    val state = current.asStateFlow()

    // Dispose may be queued before the actor or a child gets its first time slice.
    // Only the actor changes the owner, cancels the flight and closes the transport.
    @Volatile
    private var disposeRequested = false

    fun dispatch(intent: ReaderIntent) {
        if (intent == ReaderIntent.Dispose) disposeRequested = true
        events.trySend(Event.Intent(intent))
    }

    /**
     * Fetch one picture for the caller's lifetime. `null` means the answer has nothing to draw: the
     * ticket stopped counting (another work or revision, a refusal, disposal), before or during the
     * request, which is then cancelled. A refusal removes every picture of the revision and checks
     * the work again. The bytes stay with the caller, in memory.
     */
    suspend fun loadImage(ticket: ReaderImageTicket): ReaderImageAnswer? = coroutineScope {
        fun current() = !disposeRequested && state.value.accepts(ticket)
        if (!current()) return@coroutineScope null
        val request = async { image(ticket) }
        val watch = launch {
            state.first { !it.accepts(ticket) }
            request.cancel()
        }
        val answer = try {
            request.await()
        } catch (_: CancellationException) {
            // The caller's own cancellation goes on; ours means the ticket was superseded.
            ensureActive()
            null
        }
        watch.cancel()
        when {
            answer == null || !current() -> null
            answer == ReaderImageAnswer.Refused -> {
                dispatch(ReaderIntent.RefuseImages(ticket))
                null
            }
            else -> answer
        }
    }

    init {
        // This single consumer serializes intents and completions even on a pooled dispatcher.
        scope.launch {
            var flight: Job? = null
            fun applyTransition(next: ReaderTransition) {
                current.value = next.state
                if (next.cancel != null) flight?.cancel()
                next.load?.let { ticket ->
                    flight = launch load@{
                        if (disposeRequested) return@load
                        val result = read(ticket.scope)
                        ensureActive()
                        events.trySend(Event.Answer(ticket, result))
                    }
                }
            }

            applyTransition(initial)
            for (event in events) {
                when (event) {
                    is Event.Intent -> {
                        applyTransition(current.value.accept(event.value))
                        if (event.value == ReaderIntent.Dispose) break
                    }
                    is Event.Answer -> current.value = current.value.complete(event.ticket, event.result)
                }
            }
        }.invokeOnCompletion {
            events.cancel()
            current.value = current.value.accept(ReaderIntent.Dispose).state
            close()
        }
    }
}
