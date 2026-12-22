package vink.mobile.shared.runtime

import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineDispatcher
import platform.Foundation.NSUserDefaults
import vink.mobile.core.reader.ReadingLanguageReadResult

private const val SUITE = "vink.reading_language.test"

/** Runs the shared script on real `NSUserDefaults` of the simulator. */
class IosReadingLanguageTest : ReadingLanguageStoreScenarios() {
    private fun defaults() = NSUserDefaults(suiteName = SUITE)

    @BeforeTest
    @AfterTest
    fun clear() = defaults().removePersistentDomainForName(SUITE)

    override fun openPrefs(): ReadingLanguagePrefs = UserDefaultsReadingLanguagePrefs(defaults())

    override fun openStore(prefs: ReadingLanguagePrefs, io: CoroutineDispatcher): ReadingLanguageStore =
        IosReadingLanguageStore(prefs, io)

    @Test
    fun valueOfAnotherTypeIsAFailedReadNotAnAbsentChoice() {
        defaults().setInteger(1, forKey = READING_LANGUAGE_PREF_KEY)
        assertEquals<ReadingLanguageReadResult>(ReadingLanguageReadResult.Failed, openPrefs().readRaw())
    }

    @Test
    fun deviceLanguagesComeFromTheSystemList() {
        val languages = iosDeviceLanguages()
        assertTrue(languages.isNotEmpty())
        assertFalse(languages.any { it.isBlank() })
    }
}
