package vink.mobile.core.reader

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ReadingLanguageTest {
    @Test
    fun malformedDuplicateSubtagsDoNotWin() {
        assertEquals(ReadingLanguage.Vi, ReadingLanguage.resolveDevice(
            listOf("en-abcde-ABCDE", "en-u-ca-U-nu", "vi-VN"),
        ))
    }

    @Test
    fun slowInitialReadDoesNotOverwriteExplicitUserChoice() {
        val loading = ReadingLanguageState.loading(listOf("en-US"))
        assertTrue(loading.readPending)
        assertEquals(ReadingLanguage.En, loading.effective)

        val picked = loading.select(ReadingLanguage.Vi)
        assertEquals(ReadingLanguageStoreOp.Set(ReadingLanguage.Vi), picked.operation)
        val afterSlowRead = picked.state.completeRead(
            ReadingLanguageReadResult.Ok("en"),
            listOf("en-US"),
        )
        assertEquals(ReadingLanguage.Vi, afterSlowRead.manual)
        assertEquals(ReadingLanguage.Vi, afterSlowRead.effective)
        assertFalse(afterSlowRead.readPending)
    }

    @Test
    fun staleWriteAckIsIgnoredAndRetryPersistsLatestIntent() {
        val initial = ReadingLanguageState.load(ReadingLanguageReadResult.Ok("vi"), listOf("en"))
        val first = initial.select(ReadingLanguage.En)
        val second = first.state.select(null)

        // Late completion for the superseded first write must not flip persistence or clear pending.
        val afterStale = second.state.completeWrite(first.writeToken!!, succeeded = true)
        assertEquals(second.state, afterStale)
        assertTrue(afterStale.isSaving)

        // Failure on the latest write surfaces Unsaved and preserves in-session Auto choice.
        val afterFail = afterStale.completeWrite(second.writeToken!!, succeeded = false)
        assertEquals(ReadingLanguagePersistence.Unsaved, afterFail.persistence)
        assertNull(afterFail.manual)
        assertEquals(ReadingLanguage.En, afterFail.effective)
        assertFalse(afterFail.isSaving)

        val retried = afterFail.retry()
        assertEquals(ReadingLanguageStoreOp.Remove, retried.operation)
        val saved = retried.state.completeWrite(retried.writeToken!!, succeeded = true)
        assertEquals(ReadingLanguagePersistence.Saved, saved.persistence)
        assertNull(saved.manual)
    }

    @Test
    fun disabledStateNeverWritesOrReadsOverrides() {
        val off = ReadingLanguageState.disabled()
        val transition = off.select(ReadingLanguage.En)
        assertNull(transition.operation)
        assertNull(transition.writeToken)
        assertEquals("off/vi/default", transition.state.vectorSummary())
    }
}
