package vink.mobile.shared.runtime

import java.util.Locale
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguagePersistence
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageStoreOp

@OptIn(ExperimentalCoroutinesApi::class)
class AndroidReadingLanguageTest {
    private class FakePrefs(
        private var stored: String? = null,
        var failRead: Boolean = false,
        var failWrite: Boolean = false,
    ) : ReadingLanguagePrefs {
        var reads = 0
        val ops = mutableListOf<ReadingLanguageStoreOp>()

        val rawValue: String?
            get() = stored

        override fun readRaw(): ReadingLanguageReadResult {
            reads++
            if (failRead) return ReadingLanguageReadResult.Failed
            return ReadingLanguageReadResult.Ok(stored)
        }

        override fun writeRaw(operation: ReadingLanguageStoreOp): Boolean {
            ops += operation
            if (failWrite) return false
            stored = when (operation) {
                is ReadingLanguageStoreOp.Set -> operation.language.code
                ReadingLanguageStoreOp.Remove -> null
            }
            return true
        }
    }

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

    @Test
    fun storePersistsManualChoiceAcrossReopenAndRemovesOnAuto() = runTest {
        val dispatcher = StandardTestDispatcher(testScheduler)
        val prefs = FakePrefs()
        val store = AndroidReadingLanguageStore(prefs, ioDispatcher = dispatcher)

        // Fresh install: absent key resolves to device language without writing.
        val first = ReadingLanguageController(enabled = true, listOf("fr-FR", "en-GB"), store, this)
        testScheduler.advanceUntilIdle()
        assertEquals("auto/en/device", first.state.value.vectorSummary())
        assertTrue(prefs.ops.isEmpty())

        // Choose Tiếng Việt manually, dispose (simulated process death), change OS language, reopen.
        first.select(ReadingLanguage.Vi)
        testScheduler.advanceUntilIdle()
        assertEquals("vi", prefs.rawValue)
        assertEquals(ReadingLanguagePersistence.Saved, first.state.value.persistence)
        first.dispose()

        val reopened = ReadingLanguageController(enabled = true, listOf("en-US"), store, this)
        testScheduler.advanceUntilIdle()
        assertEquals("vi/vi/manual", reopened.state.value.vectorSummary())

        // Switch back to Automatic: key is removed, never stores the resolved device language.
        reopened.select(null)
        testScheduler.advanceUntilIdle()
        assertNull(prefs.rawValue)
        assertEquals("auto/en/device", reopened.state.value.vectorSummary())
        reopened.dispose()

        val reopenedAuto = ReadingLanguageController(enabled = true, listOf("vi-VN"), store, this)
        testScheduler.advanceUntilIdle()
        assertEquals("auto/vi/device", reopenedAuto.state.value.vectorSummary())
        reopenedAuto.dispose()
        testScheduler.advanceUntilIdle()
    }

    @Test
    fun storeReportsReadAndWriteErrorsWithoutOverwriting() = runTest {
        val dispatcher = StandardTestDispatcher(testScheduler)
        val prefs = FakePrefs(stored = "en", failRead = true)
        val store = AndroidReadingLanguageStore(prefs, ioDispatcher = dispatcher)

        val controller = ReadingLanguageController(enabled = true, listOf("vi-VN"), store, this)
        testScheduler.advanceUntilIdle()
        assertEquals(ReadingLanguagePersistence.Unknown, controller.state.value.persistence)
        assertEquals("unknown/vi/device", controller.state.value.vectorSummary())
        assertEquals("en", prefs.rawValue)
        assertTrue(prefs.ops.isEmpty())

        // Failed delete surfaces Unsaved, keeps in-session Auto, and preserves durable value until retry succeeds.
        prefs.failRead = false
        prefs.failWrite = true
        assertFalse(store.write(ReadingLanguageStoreOp.Remove))
        assertEquals("en", prefs.rawValue)

        controller.select(null)
        testScheduler.advanceUntilIdle()
        assertEquals(ReadingLanguagePersistence.Unsaved, controller.state.value.persistence)
        assertEquals("auto/vi/device", controller.state.value.vectorSummary())
        assertEquals("en", prefs.rawValue)

        prefs.failWrite = false
        controller.retry()
        testScheduler.advanceUntilIdle()
        assertEquals(ReadingLanguagePersistence.Saved, controller.state.value.persistence)
        assertNull(prefs.rawValue)
        controller.dispose()
        testScheduler.advanceUntilIdle()
    }
}
