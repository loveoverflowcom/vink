package vink.mobile.shared.runtime

import kotlin.concurrent.Volatile
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadTicket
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
) {
    constructor(work: WorkId, baseUrl: String, scope: CoroutineScope) :
        this(work, scope, ReaderRemote(baseUrl))

    private constructor(work: WorkId, scope: CoroutineScope, remote: ReaderRemote) :
        this(work, scope, remote::read, remote::close)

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
