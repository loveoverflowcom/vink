package vink.mobile.core.reader

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue
import vink.mobile.core.lifecycle.FixtureJson

/**
 * Replays `docs/domains/public-reading/reading-language-vectors.json` (L01–L20) in place so
 * Kotlin `:core` matches Rust `apps/vink-web/src/reading_language.rs`.
 */
class ReadingLanguageFixtureTest {
    private val fixtureFile = File(
        System.getProperty("vink.readingLanguageVectors")
            ?: error("vink.readingLanguageVectors is set by the :core jvmTest task"),
    )

    @Suppress("UNCHECKED_CAST")
    private fun Any?.obj() = this as Map<String, Any?>

    @Suppress("UNCHECKED_CAST")
    private fun Any?.list() = this as List<Any?>

    private fun open(
        case: Map<String, Any?>,
        stored: String?,
        languages: List<String>,
        readError: Boolean,
    ): ReadingLanguageState {
        val enabled = case["enabled"] as Boolean? ?: true
        val complete = case["complete"] as Boolean? ?: true
        val result = if (readError) ReadingLanguageReadResult.Failed else ReadingLanguageReadResult.Ok(stored)
        return ReadingLanguageState.load(result, languages, enabled = enabled, complete = complete)
    }

    @Test
    fun replaySharedLanguageVectors() {
        val root = FixtureJson.parse(fixtureFile.readText()).obj()
        assertEquals("vink-reading-language-v1", root["format"])
        val cases = root.getValue("cases").list()
        val seenIds = mutableSetOf<String>()

        for (rawCase in cases) {
            val case = rawCase.obj()
            val id = case.getValue("id") as String
            assertTrue(seenIds.add(id), "duplicate vector id $id")

            var stored = case["stored"] as String?
            val languages = case.getValue("languages").list().map { it as String }
            val readError = case["readError"] as Boolean? ?: false
            var state = open(case, stored, languages, readError)
            assertEquals(case.getValue("expect") as String, state.vectorSummary(), id)

            val steps = case["steps"]?.list().orEmpty()
            for (rawStep in steps) {
                val step = rawStep.obj()
                val reopen = step["reopen"]?.list()?.map { it as String }
                if (reopen != null) {
                    state = open(case, stored, reopen, readError = false)
                } else {
                    val transition = when {
                        step["select"] != null -> {
                            val selected = step["select"] as String
                            val manual = if (selected == "auto") null else ReadingLanguage.parse(selected)!!
                            state.select(manual)
                        }
                        step["retry"] == true -> {
                            assertEquals(ReadingLanguagePersistence.Unsaved, state.persistence, id)
                            state.retry()
                        }
                        else -> error("unexpected step in $id: $step")
                    }
                    val op = assertNotNull(transition.operation, id)
                    val token = assertNotNull(transition.writeToken, id)
                    assertEquals(step.getValue("operation") as String, op.wireId, id)
                    val failed = step["failed"] as Boolean? ?: false
                    if (!failed) {
                        stored = when (op) {
                            is ReadingLanguageStoreOp.Set -> op.language.code
                            ReadingLanguageStoreOp.Remove -> null
                        }
                    }
                    state = transition.state.completeWrite(token, succeeded = !failed)
                    if (failed) {
                        assertEquals(ReadingLanguagePersistence.Unsaved, state.persistence, id)
                    } else {
                        assertFalse(state.persistence == ReadingLanguagePersistence.Unsaved, id)
                    }
                }
                assertEquals(step.getValue("expect") as String, state.vectorSummary(), id)
            }
        }
        assertEquals((1..20).map { "L" + it.toString().padStart(2, '0') }.toSet(), seenIds)
    }
}
