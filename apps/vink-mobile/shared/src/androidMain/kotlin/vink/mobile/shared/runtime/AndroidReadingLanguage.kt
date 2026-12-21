package vink.mobile.shared.runtime

import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import android.os.LocaleList
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageStoreOp

/** Dedicated preferences file for one install's reading-language choice (`#1164`). */
const val READING_LANGUAGE_PREFS_NAME: String = "vink.reading_language"

/** Canonical key matching Web's `vink.ui.reading-language` contract. */
const val READING_LANGUAGE_PREF_KEY: String = "vink.ui.reading-language"

internal interface ReadingLanguagePrefs {
    fun readRaw(): ReadingLanguageReadResult
    fun writeRaw(operation: ReadingLanguageStoreOp): Boolean
}

internal fun orderedLocaleTags(locales: List<Locale>): List<String> =
    locales.mapNotNull { locale -> locale.toLanguageTag().takeIf { it.isNotBlank() } }

internal fun androidLocaleTags(localeList: LocaleList): List<String> {
    val locales = ArrayList<Locale>(localeList.size())
    for (index in 0 until localeList.size()) {
        localeList.get(index)?.let { locales += it }
    }
    return orderedLocaleTags(locales)
}

/** Reads Android's OS-ordered BCP 47 locale list from [configuration]. */
fun androidDeviceLanguages(configuration: Configuration): List<String> =
    androidLocaleTags(configuration.locales)

/** Reads Android's OS-ordered BCP 47 locale list from [context]'s current resources. */
fun androidDeviceLanguages(context: Context): List<String> =
    androidDeviceLanguages(context.resources.configuration)

private class SharedPreferencesReadingLanguagePrefs(
    private val context: Context,
    private val prefsName: String,
    private val key: String,
) : ReadingLanguagePrefs {
    private fun prefs(): SharedPreferences =
        (context.applicationContext ?: context).getSharedPreferences(prefsName, Context.MODE_PRIVATE)

    override fun readRaw(): ReadingLanguageReadResult = try {
        ReadingLanguageReadResult.Ok(prefs().getString(key, null))
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: RuntimeException) {
        ReadingLanguageReadResult.Failed
    }

    override fun writeRaw(operation: ReadingLanguageStoreOp): Boolean = try {
        val editor = prefs().edit()
        when (operation) {
            is ReadingLanguageStoreOp.Set -> editor.putString(key, operation.language.code)
            ReadingLanguageStoreOp.Remove -> editor.remove(key)
        }
        editor.commit()
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: RuntimeException) {
        false
    }
}

/**
 * Install-local [ReadingLanguageStore] backed by a dedicated private `SharedPreferences` file.
 * Uses synchronous `commit()` on [ioDispatcher] so write/delete errors return `false` instead of
 * failing silently. Only explicit `"vi"`/`"en"` values are written; [ReadingLanguageStoreOp.Remove]
 * clears the key for Automatic. The resolved device language is never stored.
 */
class AndroidReadingLanguageStore internal constructor(
    private val prefs: ReadingLanguagePrefs,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ReadingLanguageStore {
    constructor(
        context: Context,
        prefsName: String = READING_LANGUAGE_PREFS_NAME,
        key: String = READING_LANGUAGE_PREF_KEY,
        ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    ) : this(
        prefs = SharedPreferencesReadingLanguagePrefs(context, prefsName, key),
        ioDispatcher = ioDispatcher,
    )

    override suspend fun read(): ReadingLanguageReadResult = withContext(ioDispatcher) {
        prefs.readRaw()
    }

    override suspend fun write(operation: ReadingLanguageStoreOp): Boolean = withContext(ioDispatcher) {
        prefs.writeRaw(operation)
    }
}

/**
 * Connects Android's ordered locale list and install-local preference store into
 * [ReadingLanguageController]. Product host `#1062` should call
 * [ReadingLanguageController.updateDeviceLanguages] with [androidDeviceLanguages] on foreground
 * resume and configuration changes, and [ReadingLanguageController.dispose] when leaving scope.
 */
fun createAndroidReadingLanguageController(
    context: Context,
    scope: CoroutineScope,
    enabled: Boolean,
    catalogComplete: Boolean = true,
    readTimeoutMillis: Long? = DEFAULT_READING_LANGUAGE_READ_TIMEOUT_MILLIS,
    ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
): ReadingLanguageController = ReadingLanguageController(
    enabled = enabled,
    initialDeviceLanguages = androidDeviceLanguages(context),
    store = AndroidReadingLanguageStore(context, ioDispatcher = ioDispatcher),
    scope = scope,
    catalogComplete = catalogComplete,
    readTimeoutMillis = readTimeoutMillis,
)
