package vink.mobile.shared.runtime

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageState
import vink.mobile.core.reader.ReadingLanguageStoreOp
import vink.mobile.core.reader.ReadingLanguageTransition

/**
 * Small persistence port supplied by Android/iOS hosts (`#1164`, `#1165`) or fakes in tests.
 * Stores only explicit manual choices (`vi` or `en`); `Remove` clears the key for Automatic.
 */
interface ReadingLanguageStore {
    suspend fun read(): ReadingLanguageReadResult
    suspend fun write(operation: ReadingLanguageStoreOp): Boolean
}

/**
 * Serializes reads, writes and deletes for one install's reading-language preference so an older
 * storage operation can never overwrite a newer user intent (`#1163`).
 *
 * When [enabled] is `false` or [catalogComplete] is `false`, [store] is never read or written.
 */
class ReadingLanguageController(
    enabled: Boolean,
    initialDeviceLanguages: List<String>,
    private val store: ReadingLanguageStore,
    scope: CoroutineScope,
    catalogComplete: Boolean = true,
) {
    private sealed interface Event {
        data class Select(val manual: ReadingLanguage?) : Event
        data object Retry : Event
        data class DeviceLanguages(val languages: List<String>) : Event
        data class Read(val result: ReadingLanguageReadResult) : Event
        data class Written(val token: Long, val ok: Boolean) : Event
    }

    private val activePilot = enabled && catalogComplete
    private val events = Channel<Event>(Channel.UNLIMITED)
    private var deviceLanguages: List<String> = initialDeviceLanguages.toList()
    private val current = MutableStateFlow(
        ReadingLanguageState.loading(
            languages = deviceLanguages,
            enabled = enabled,
            complete = catalogComplete,
        ),
    )
    val state = current.asStateFlow()

    fun select(manual: ReadingLanguage?) {
        events.trySend(Event.Select(manual))
    }

    fun retry() {
        events.trySend(Event.Retry)
    }

    fun updateDeviceLanguages(languages: List<String>) {
        events.trySend(Event.DeviceLanguages(languages.toList()))
    }

    // Only the reducer publishes UI state. Storage completions join the same FIFO as
    // user intents, so a suspended read/write cannot block or overtake a selection.
    private val job = scope.launch {
        if (!activePilot) return@launch
        val writes = Channel<Pair<Long, ReadingLanguageStoreOp>>(Channel.UNLIMITED)
        launch {
            val loaded = try {
                store.read()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                ReadingLanguageReadResult.Failed
            }
            ensureActive()
            events.send(Event.Read(loaded))
            for ((token, operation) in writes) {
                ensureActive()
                val ok = try {
                    store.write(operation)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    false
                }
                ensureActive()
                events.send(Event.Written(token, ok))
            }
        }

        fun applyIntent(transition: ReadingLanguageTransition) {
            current.value = transition.state
            val operation = transition.operation ?: return
            writes.trySend(requireNotNull(transition.writeToken) to operation).getOrThrow()
        }

        for (event in events) {
            ensureActive()
            when (event) {
                is Event.Select -> applyIntent(current.value.select(event.manual))
                Event.Retry -> applyIntent(current.value.retry())
                is Event.DeviceLanguages -> {
                    deviceLanguages = event.languages
                    current.value = current.value.withDeviceLanguages(deviceLanguages)
                }
                is Event.Read -> current.value = current.value.completeRead(event.result, deviceLanguages)
                is Event.Written -> current.value = current.value.completeWrite(event.token, event.ok)
            }
        }
    }.also { it.invokeOnCompletion { events.cancel() } }

    fun dispose() {
        job.cancel()
    }
}
