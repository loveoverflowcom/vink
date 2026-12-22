package vink.mobile.shared.runtime

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import platform.Foundation.NSLocale
import platform.Foundation.NSUserDefaults
import platform.Foundation.preferredLanguages
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageStoreOp

/** Reads iOS's OS-ordered BCP 47 language list, including a per-app language set in Settings. */
fun iosDeviceLanguages(): List<String> =
    NSLocale.preferredLanguages.mapNotNull { tag -> (tag as? String)?.takeIf { it.isNotBlank() } }

internal class UserDefaultsReadingLanguagePrefs(
    private val defaults: NSUserDefaults,
    private val key: String = READING_LANGUAGE_PREF_KEY,
) : ReadingLanguagePrefs {
    // `stringForKey` would turn a number into text; a value of another type is a failed read.
    override fun readRaw(): ReadingLanguageReadResult = when (val raw = defaults.objectForKey(key)) {
        null -> ReadingLanguageReadResult.Ok(null)
        is String -> ReadingLanguageReadResult.Ok(raw)
        else -> ReadingLanguageReadResult.Failed
    }

    // `NSUserDefaults` setters report nothing. `synchronize` hands the change over before the
    // process can be killed, and reading back catches a value that was not accepted.
    override fun writeRaw(operation: ReadingLanguageStoreOp): Boolean {
        val expected = when (operation) {
            is ReadingLanguageStoreOp.Set -> operation.language.code.also { defaults.setObject(it, forKey = key) }
            ReadingLanguageStoreOp.Remove -> null.also { defaults.removeObjectForKey(key) }
        }
        return defaults.synchronize() && readRaw() == ReadingLanguageReadResult.Ok(expected)
    }
}

/**
 * Install-local [ReadingLanguageStore] backed by a dedicated `NSUserDefaults` suite (`#1165`).
 * Only explicit `"vi"`/`"en"` values are written; [ReadingLanguageStoreOp.Remove] clears the key
 * for Automatic. The resolved device language is never stored.
 */
class IosReadingLanguageStore internal constructor(
    private val prefs: ReadingLanguagePrefs,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ReadingLanguageStore {
    constructor(
        suiteName: String = READING_LANGUAGE_PREFS_NAME,
        ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    ) : this(UserDefaultsReadingLanguagePrefs(NSUserDefaults(suiteName = suiteName)), ioDispatcher)

    override suspend fun read(): ReadingLanguageReadResult = withContext(ioDispatcher) {
        prefs.readRaw()
    }

    override suspend fun write(operation: ReadingLanguageStoreOp): Boolean = withContext(ioDispatcher) {
        prefs.writeRaw(operation)
    }
}

/**
 * Connects iOS's ordered language list and install-local defaults into [ReadingLanguageController].
 * Product host `#1063` should call [ReadingLanguageController.updateDeviceLanguages] with
 * [iosDeviceLanguages] when the scene becomes active, [ReadingLanguageController.dispose] when
 * leaving scope, and declare `UserDefaults` in its privacy manifest.
 */
fun createIosReadingLanguageController(
    scope: CoroutineScope,
    enabled: Boolean,
    catalogComplete: Boolean = true,
    readTimeoutMillis: Long? = DEFAULT_READING_LANGUAGE_READ_TIMEOUT_MILLIS,
    ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
): ReadingLanguageController = ReadingLanguageController(
    enabled = enabled,
    initialDeviceLanguages = iosDeviceLanguages(),
    store = IosReadingLanguageStore(ioDispatcher = ioDispatcher),
    scope = scope,
    catalogComplete = catalogComplete,
    readTimeoutMillis = readTimeoutMillis,
)
