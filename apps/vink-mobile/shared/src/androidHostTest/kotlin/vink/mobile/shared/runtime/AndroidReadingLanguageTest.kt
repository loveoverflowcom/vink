package vink.mobile.shared.runtime

import java.util.Locale
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineDispatcher
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageStoreOp

/** JVM run of the shared script; `SharedPreferences` itself needs an Android host (`#1062`). */
class AndroidReadingLanguageTest : ReadingLanguageStoreScenarios() {
    private val slot = object : ReadingLanguagePrefs {
        private var stored: String? = null

        override fun readRaw(): ReadingLanguageReadResult = ReadingLanguageReadResult.Ok(stored)

        override fun writeRaw(operation: ReadingLanguageStoreOp): Boolean {
            stored = (operation as? ReadingLanguageStoreOp.Set)?.language?.code
            return true
        }
    }

    override fun openPrefs(): ReadingLanguagePrefs = slot

    override fun openStore(prefs: ReadingLanguagePrefs, io: CoroutineDispatcher): ReadingLanguageStore =
        AndroidReadingLanguageStore(prefs, io)

    @Test
    fun orderedLocaleTagsPreservePriorityAndResolvePilotLanguages() {
        val frThenEn = orderedLocaleTags(
            listOf(Locale.FRANCE, Locale.UK, Locale.forLanguageTag("vi")),
        )
        assertEquals(listOf("fr-FR", "en-GB", "vi"), frThenEn)
        assertEquals(ReadingLanguage.En, ReadingLanguage.resolveDevice(frThenEn))

        val viWithRegion = orderedLocaleTags(
            listOf(Locale.forLanguageTag("VI-vn"), Locale.US),
        )
        assertEquals(ReadingLanguage.Vi, ReadingLanguage.resolveDevice(viWithRegion))

        val unicodeExt = orderedLocaleTags(
            listOf(Locale.forLanguageTag("en-US-u-ca-gregory"), Locale.forLanguageTag("vi")),
        )
        assertEquals(ReadingLanguage.En, ReadingLanguage.resolveDevice(unicodeExt))
        assertNull(ReadingLanguage.resolveDevice(orderedLocaleTags(emptyList())))
    }
}
