package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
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
    fun lateWriteCannotConfirmNewChoiceAndRetryIsSingleFlight() = runTest {
        val first = CompletableDeferred<Boolean>()
        val retry = CompletableDeferred<Boolean>()
        var count = 0
        val store = FakeStore(
            readHandler = { error("read") },
            writeHandler = {
                when (++count) {
                    1 -> first.await()
                    2 -> error("remove")
                    else -> retry.await()
                }
            },
        )
        val controller = ReadingLanguageController(true, listOf("vi"), store, this)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguagePersistence.Unknown, controller.state.value.persistence)
        controller.select(ReadingLanguage.En)
        testScheduler.runCurrent()
        controller.select(null)
        controller.updateDeviceLanguages(listOf("en"))
        testScheduler.runCurrent()
        assertEquals("auto/en/device", controller.state.value.vectorSummary())
        assertEquals(1, store.writes.size)
        first.complete(true)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguagePersistence.Unsaved, controller.state.value.persistence)
        repeat(2) { controller.retry() }
        testScheduler.runCurrent()
        assertEquals(listOf(ReadingLanguageStoreOp.Set(ReadingLanguage.En),
            ReadingLanguageStoreOp.Remove, ReadingLanguageStoreOp.Remove), store.writes)
        retry.complete(true)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguagePersistence.Saved, controller.state.value.persistence)
        controller.dispose()
    }

    @Test
    fun disposeCancelsPendingReadAndQueuedWrites() = runTest {
        val gate = CompletableDeferred<ReadingLanguageReadResult>()
        val store = FakeStore(readHandler = { gate.await() })
        val controller = ReadingLanguageController(true, listOf("en"), store, this)
        testScheduler.runCurrent()
        controller.select(null)
        testScheduler.runCurrent()
        val snapshot = controller.state.value
        controller.dispose()
        controller.select(ReadingLanguage.Vi)
        gate.complete(ReadingLanguageReadResult.Ok("vi"))
        testScheduler.runCurrent()
        assertEquals(snapshot, controller.state.value)
        assertTrue(store.writes.isEmpty())
    }

    @Test
    fun slowInitialReadDoesNotClobberSelectionQueuedMeanwhile() = runTest {
        val gate = CompletableDeferred<ReadingLanguageReadResult>()
        val store = FakeStore(readHandler = { gate.await() })
        val controller = ReadingLanguageController(enabled = true, listOf("en-US"), store, this)

        testScheduler.runCurrent()
        assertEquals(1, store.reads)
        controller.select(ReadingLanguage.Vi)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguage.Vi, controller.state.value.manual)
        assertTrue(store.writes.isEmpty())
        gate.complete(ReadingLanguageReadResult.Ok("en"))
        testScheduler.runCurrent()

        assertEquals(ReadingLanguage.Vi, controller.state.value.manual)
        assertEquals(ReadingLanguage.Vi, controller.state.value.effective)
        assertEquals(listOf<ReadingLanguageStoreOp>(ReadingLanguageStoreOp.Set(ReadingLanguage.Vi)), store.writes)
        controller.dispose()
        testScheduler.runCurrent()
    }

    @Test
    fun slowReadTimesOutToUnknownFallbackWithoutClobberingLaterSelection() = runTest {
        val gate = CompletableDeferred<ReadingLanguageReadResult>()
        val store = FakeStore(readHandler = { gate.await() })
        val controller = ReadingLanguageController(enabled = true, listOf("fr-FR", "en-GB"), store, this)

        testScheduler.runCurrent()
        assertTrue(controller.state.value.awaitingInitialRead)

        advanceTimeBy(DEFAULT_READING_LANGUAGE_READ_TIMEOUT_MILLIS)
        testScheduler.runCurrent()
        assertFalse(controller.state.value.awaitingInitialRead)
        assertEquals(ReadingLanguagePersistence.Unknown, controller.state.value.persistence)
        assertEquals("unknown/en/device", controller.state.value.vectorSummary())
        assertTrue(store.writes.isEmpty())

        controller.select(ReadingLanguage.Vi)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguage.Vi, controller.state.value.manual)
        assertTrue(store.writes.isEmpty())

        gate.complete(ReadingLanguageReadResult.Ok("en"))
        testScheduler.runCurrent()
        assertEquals(ReadingLanguage.Vi, controller.state.value.manual)
        assertEquals(ReadingLanguage.Vi, controller.state.value.effective)
        assertEquals(ReadingLanguagePersistence.Saved, controller.state.value.persistence)
        assertEquals(listOf<ReadingLanguageStoreOp>(ReadingLanguageStoreOp.Set(ReadingLanguage.Vi)), store.writes)
        controller.dispose()
        testScheduler.runCurrent()
    }

    @Test
    fun fastReadCancelsTimeoutAndTimeoutWithoutSelectionStillAcceptsLateRead() = runTest {
        val fastStore = FakeStore(readHandler = { ReadingLanguageReadResult.Ok("vi") })
        val fast = ReadingLanguageController(enabled = true, listOf("en-US"), fastStore, this)
        testScheduler.runCurrent()
        assertFalse(fast.state.value.awaitingInitialRead)
        assertEquals("vi/vi/manual", fast.state.value.vectorSummary())
        advanceTimeBy(DEFAULT_READING_LANGUAGE_READ_TIMEOUT_MILLIS * 2)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguagePersistence.Loaded, fast.state.value.persistence)
        assertEquals("vi/vi/manual", fast.state.value.vectorSummary())
        fast.dispose()

        val slowGate = CompletableDeferred<ReadingLanguageReadResult>()
        val slowStore = FakeStore(readHandler = { slowGate.await() })
        val slow = ReadingLanguageController(enabled = true, listOf("en-US"), slowStore, this)
        testScheduler.runCurrent()
        advanceTimeBy(DEFAULT_READING_LANGUAGE_READ_TIMEOUT_MILLIS)
        testScheduler.runCurrent()
        assertEquals("unknown/en/device", slow.state.value.vectorSummary())
        slowGate.complete(ReadingLanguageReadResult.Ok("vi"))
        testScheduler.runCurrent()
        assertEquals(ReadingLanguagePersistence.Loaded, slow.state.value.persistence)
        assertEquals("vi/vi/manual", slow.state.value.vectorSummary())
        assertTrue(slowStore.writes.isEmpty())
        slow.dispose()

        val failedGate = CompletableDeferred<ReadingLanguageReadResult>()
        val failedStore = FakeStore(readHandler = { failedGate.await() })
        val failed = ReadingLanguageController(enabled = true, listOf("en-US"), failedStore, this)
        testScheduler.runCurrent()
        advanceTimeBy(DEFAULT_READING_LANGUAGE_READ_TIMEOUT_MILLIS)
        testScheduler.runCurrent()
        failedGate.complete(ReadingLanguageReadResult.Failed)
        testScheduler.runCurrent()
        assertEquals(ReadingLanguagePersistence.Unknown, failed.state.value.persistence)
        assertEquals("unknown/en/device", failed.state.value.vectorSummary())
        assertTrue(failedStore.writes.isEmpty())
        failed.dispose()
        testScheduler.runCurrent()
    }
}
