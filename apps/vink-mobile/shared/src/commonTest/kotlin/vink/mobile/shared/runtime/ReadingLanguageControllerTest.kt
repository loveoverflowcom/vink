package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguagePersistence
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageStoreOp

@OptIn(ExperimentalCoroutinesApi::class)
class ReadingLanguageControllerTest {
    private class FakeStore(
        private val readHandler: suspend () -> ReadingLanguageReadResult = { ReadingLanguageReadResult.Ok(null) },
        private val writeHandler: suspend (ReadingLanguageStoreOp) -> Boolean = { true },
    ) : ReadingLanguageStore {
        var reads = 0
        val writes = mutableListOf<ReadingLanguageStoreOp>()

        override suspend fun read(): ReadingLanguageReadResult {
            reads++
            return readHandler()
        }

        override suspend fun write(operation: ReadingLanguageStoreOp): Boolean {
            writes += operation
            return writeHandler(operation)
        }
    }

    @Test
    fun disabledOrIncompletePilotNeverTouchesStore() = runTest {
        val store = FakeStore()
        val off = ReadingLanguageController(enabled = false, listOf("en-US"), store, this)
        val incomplete = ReadingLanguageController(
            enabled = true,
            listOf("en-US"),
            store,
            this,
            catalogComplete = false,
        )
        off.select(ReadingLanguage.En)
        incomplete.select(ReadingLanguage.En)
        testScheduler.runCurrent()

        assertEquals(0, store.reads)
        assertTrue(store.writes.isEmpty())
        assertFalse(off.state.value.enabled)
        assertEquals("off/vi/default", off.state.value.vectorSummary())
        assertEquals("off/vi/default", incomplete.state.value.vectorSummary())
        off.dispose()
        incomplete.dispose()
        testScheduler.runCurrent()
    }

    @Test
    fun serializedWritesKeepOrderAndRetryUsesLatestChoice() = runTest {
        var failNext = true
        val store = FakeStore(
            readHandler = { ReadingLanguageReadResult.Ok("vi") },
            writeHandler = {
                val ok = !failNext
                ok
            },
        )
        val controller = ReadingLanguageController(enabled = true, listOf("en"), store, this)
        testScheduler.runCurrent()
        assertEquals("vi/vi/manual", controller.state.value.vectorSummary())

        controller.select(ReadingLanguage.En)
        controller.select(null)
        testScheduler.runCurrent()

        assertEquals(
            listOf(ReadingLanguageStoreOp.Set(ReadingLanguage.En), ReadingLanguageStoreOp.Remove),
            store.writes,
        )
        assertEquals(ReadingLanguagePersistence.Unsaved, controller.state.value.persistence)
        assertEquals("auto/en/device", controller.state.value.vectorSummary())

        failNext = false
        controller.retry()
        testScheduler.runCurrent()

        assertEquals(ReadingLanguageStoreOp.Remove, store.writes.last())
        assertEquals(ReadingLanguagePersistence.Saved, controller.state.value.persistence)
        assertNull(controller.state.value.manual)
        controller.dispose()
        testScheduler.runCurrent()
    }

    @Test
    fun slowInitialReadDoesNotClobberSelectionQueuedMeanwhile() = runTest {
        val gate = CompletableDeferred<ReadingLanguageReadResult>()
        val store = FakeStore(readHandler = { gate.await() })
        val controller = ReadingLanguageController(enabled = true, listOf("en-US"), store, this)

        controller.select(ReadingLanguage.Vi)
        gate.complete(ReadingLanguageReadResult.Ok("en"))
        testScheduler.runCurrent()

        assertEquals(ReadingLanguage.Vi, controller.state.value.manual)
        assertEquals(ReadingLanguage.Vi, controller.state.value.effective)
        assertEquals(listOf<ReadingLanguageStoreOp>(ReadingLanguageStoreOp.Set(ReadingLanguage.Vi)), store.writes)
        controller.dispose()
        testScheduler.runCurrent()
    }
}
