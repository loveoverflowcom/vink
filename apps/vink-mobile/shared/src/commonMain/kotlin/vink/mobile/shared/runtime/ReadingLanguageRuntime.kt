package vink.mobile.shared.runtime

import kotlinx.coroutines.CoroutineScope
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
        data object Dispose : Event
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

    fun dispose() {
        events.trySend(Event.Dispose)
    }

    init {
        scope.launch {
            suspend fun performWrite(transition: ReadingLanguageTransition) {
                current.value = transition.state
                val op = transition.operation ?: return
                val token = transition.writeToken ?: return
                val ok = store.write(op)
                current.value = current.value.completeWrite(token, ok)
            }

            if (activePilot) {
                // Initial read is serialized ahead of writes, yet an explicit selection queued
                // before it completes wins via ReadingLanguageState.completeRead.
                val loaded = store.read()
                current.value = current.value.completeRead(loaded, deviceLanguages)
            }
            for (event in events) {
                when (event) {
                    is Event.Select -> performWrite(current.value.select(event.manual))
                    Event.Retry -> performWrite(current.value.retry())
                    is Event.DeviceLanguages -> {
                        deviceLanguages = event.languages
                        current.value = current.value.withDeviceLanguages(deviceLanguages)
                    }
                    Event.Dispose -> break
                }
            }
        }.invokeOnCompletion {
            events.cancel()
        }
    }
}
