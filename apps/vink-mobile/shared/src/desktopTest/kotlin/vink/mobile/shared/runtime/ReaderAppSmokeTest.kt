package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assume.assumeTrue
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.shared.data.remote.ReaderAppProbe

/** Opt in only on a fresh, disposable dev-seed database. Makes SAMPLE_WORK private. */
class ReaderAppSmokeTest {
    @Test
    fun publishedThenHidden() {
        val origin = System.getenv("VINK_READER_SMOKE_ORIGIN")
        assumeTrue(origin != null)
        require(Regex("http://127[.]0[.]0[.]1:[0-9]+").matches(origin))
        val work = WorkId("33333333-3333-4333-8333-333333333333")
        val app = ReaderAppProbe(origin, work)
        val source = app.publishedSource()
        runBlocking {
            withTimeout(15_000) {
                val runtime = ReaderRuntime(work, origin, this)
                val first = runtime.state.first { it.inFlight == null }
                val shown = assertIs<ReaderOutcome.Published>(first.content).publication
                assertEquals("44444444-4444-4444-8444-444444444444", shown.revisionId.value)
                assertEquals(source, shown.document.source)

                app.hideAndCheck()
                runtime.dispatch(ReaderIntent.Refresh)
                val next = runtime.state.first { it !== first && it.inFlight == null }
                assertEquals(ReaderOutcome.Hidden(work), next.content)
                assertNull(next.update)
                assertNull(next.failure)
                runtime.dispatch(ReaderIntent.Dispose)
                val reopened = ReaderRuntime(work, origin, this)
                assertEquals(ReaderOutcome.Hidden(work), reopened.state.first { it.inFlight == null }.content)
                reopened.dispatch(ReaderIntent.Dispose)
            }
        }
    }
}
