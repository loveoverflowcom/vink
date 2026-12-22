package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguagePersistence
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageStoreOp

/** Makes reads or writes of a real or fake slot fail without touching its durable value. */
internal class FaultyPrefs(private val slot: ReadingLanguagePrefs) : ReadingLanguagePrefs {
    var failRead = false
    var failWrite = false

    override fun readRaw(): ReadingLanguageReadResult =
        if (failRead) ReadingLanguageReadResult.Failed else slot.readRaw()

    override fun writeRaw(operation: ReadingLanguageStoreOp): Boolean =
        !failWrite && slot.writeRaw(operation)
}

/**
 * One reopen/failure script for every platform store (`#1164`, `#1165`), so Android and iOS are
 * compared on the same answers. Reopening here builds new objects over the same slot; only a host
 * can show what survives a killed process.
 */
@OptIn(ExperimentalCoroutinesApi::class)
abstract class ReadingLanguageStoreScenarios {
    /** Opens the platform's slot again. Every call within one test must reach the same value. */
    internal abstract fun openPrefs(): ReadingLanguagePrefs
    internal abstract fun openStore(prefs: ReadingLanguagePrefs, io: CoroutineDispatcher): ReadingLanguageStore

    private fun TestScope.open(
        vararg languages: String,
        prefs: ReadingLanguagePrefs = openPrefs(),
    ): ReadingLanguageController {
        val store = openStore(prefs, StandardTestDispatcher(testScheduler))
        return ReadingLanguageController(enabled = true, languages.toList(), store, this)
            .also { testScheduler.advanceUntilIdle() }
    }

    private fun TestScope.close(controller: ReadingLanguageController) {
        controller.dispose()
        testScheduler.advanceUntilIdle()
    }

    private fun assertStored(expected: String?) =
        assertEquals<ReadingLanguageReadResult>(ReadingLanguageReadResult.Ok(expected), openPrefs().readRaw())

    @Test
    fun manualChoiceSurvivesReopenAndAutomaticIsNeverStored() = runTest {
        // Fresh install: the first supported device language wins and nothing is written.
        val fresh = open("fr-FR", "en-GB")
        assertEquals("auto/en/device", fresh.state.value.vectorSummary())
        assertStored(null)

        fresh.select(ReadingLanguage.Vi)
        testScheduler.advanceUntilIdle()
        assertEquals(ReadingLanguagePersistence.Saved, fresh.state.value.persistence)
        close(fresh)
        assertStored("vi")

        // The device moves to English: the manual choice still wins until Automatic removes it.
        val reopened = open("en-US")
        assertEquals("vi/vi/manual", reopened.state.value.vectorSummary())
        reopened.select(null)
        testScheduler.advanceUntilIdle()
        assertEquals("auto/en/device", reopened.state.value.vectorSummary())
        close(reopened)
        assertStored(null)

        val automatic = open("vi-VN")
        assertEquals("auto/vi/device", automatic.state.value.vectorSummary())
        close(automatic)
        assertStored(null)
    }

    @Test
    fun consecutiveChoicesKeepOnlyTheLastIntent() = runTest {
        val controller = open("vi-VN")
        controller.select(ReadingLanguage.En)
        controller.select(null)
        controller.select(ReadingLanguage.Vi)
        controller.select(ReadingLanguage.En)
        testScheduler.advanceUntilIdle()
        assertEquals("en/en/manual", controller.state.value.vectorSummary())
        assertEquals(ReadingLanguagePersistence.Saved, controller.state.value.persistence)
        close(controller)
        assertStored("en")
    }

    @Test
    fun failedReadAndDeleteKeepTheStoredChoiceUntilRetry() = runTest {
        assertTrue(openPrefs().writeRaw(ReadingLanguageStoreOp.Set(ReadingLanguage.En)))
        val prefs = FaultyPrefs(openPrefs()).apply { failRead = true }

        val controller = open("vi-VN", prefs = prefs)
        assertEquals("unknown/vi/device", controller.state.value.vectorSummary())
        assertStored("en")

        // A failed delete applies in this session only; the next start would still read English.
        prefs.failWrite = true
        controller.select(null)
        testScheduler.advanceUntilIdle()
        assertEquals(ReadingLanguagePersistence.Unsaved, controller.state.value.persistence)
        assertEquals("auto/vi/device", controller.state.value.vectorSummary())
        assertStored("en")

        prefs.failWrite = false
        controller.retry()
        testScheduler.advanceUntilIdle()
        assertEquals(ReadingLanguagePersistence.Saved, controller.state.value.persistence)
        close(controller)
        assertStored(null)
    }
}
