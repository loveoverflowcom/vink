package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.shared.testing.ReaderDiagnosticSanitizerTest

class ReaderRuntimeDiagnosticsTest {
    private val workA = WorkId("33333333-3333-4333-8333-333333333333")
    private val workB = WorkId("44444444-4444-4444-8444-444444444444")

    @Test
    fun intentionalRuntimeFailureReportsIntentsAliasedTicketsBeforeAfterAndLateIgnoredVsDuplicateLoad() = runTest {
        val trace = ReaderRuntimeTrace("abaLate404DiagnosticControl").apply {
            aliases.registerWorkAlias(workA, "A")
            aliases.registerWorkAlias(workB, "B")
        }
        val late = CompletableDeferred<Unit>()
        var calls = 0

        trace.attach(
            work = workA,
            scope = this,
            read = { id ->
                calls++
                when (calls) {
                    1 -> {
                        withContext(NonCancellable) { late.await() }
                        ReadFailure.NotFound
                    }
                    2 -> awaitCancellation()
                    else -> ReaderOutcome.Published(
                        Publication(
                            workId = id,
                            revisionId = RevisionId("rev-safe-1"),
                            title = "Title ${ReaderDiagnosticSanitizerTest.MARKER_BODY}",
                            authorDisplayName = "Author ${ReaderDiagnosticSanitizerTest.MARKER_COOKIE}",
                            author = null,
                            publishedAtRfc3339 = "2026-12-20T00:00:00Z",
                            document = Document(
                                DocumentFormat.Markdown,
                                "${ReaderDiagnosticSanitizerTest.MARKER_BODY} ${ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL}",
                            ),
                            tags = emptyList(),
                            childTags = emptyList(),
                        ),
                    )
                }
            },
        )

        repeat(3) { trace.dispatch(ReaderIntent.Refresh) }
        testScheduler.runCurrent()
        trace.dispatch(ReaderIntent.Open(workB))
        testScheduler.runCurrent()
        trace.dispatch(ReaderIntent.Open(workA))
        testScheduler.runCurrent()
        late.complete(Unit)
        testScheduler.runCurrent()

        val failure = assertFailsWith<AssertionError> {
            trace.assertFailure(ReadFailure.NotFound, check = "intentional failure control")
        }
        val msg = failure.message.orEmpty()

        // AC-03: case, intent sequence, aliased gen/ticket, before/after state, outcome kind,
        // request count, and explicit distinction between lateIgnored and duplicateLoads.
        assertTrue(msg.contains("case=abaLate404DiagnosticControl"), msg)
        assertTrue(msg.contains("expected: NotFound"), msg)
        assertTrue(msg.contains("actual: none"), msg)
        assertTrue(msg.contains("requests=3"), msg)
        assertTrue(msg.contains("lateIgnored=1"), msg)
        assertTrue(msg.contains("duplicateLoads=0"), msg)
        assertTrue(msg.contains("joinedIntents=3"), msg)
        assertTrue(msg.contains("ticket#1(work#A,gen#0,Initial)"), msg)
        assertTrue(msg.contains("ticket#3(work#A,gen#2,Initial)"), msg)
        assertTrue(msg.contains("INTENT Refresh disposition=JOINED_INFLIGHT"), msg)
        assertTrue(msg.contains("INTENT Open(work#B)"), msg)
        assertTrue(msg.contains("INTENT Open(work#A)"), msg)
        assertTrue(msg.contains("disposition=LATE_IGNORED"), msg)
        assertTrue(msg.contains("state.before:"), msg)
        assertTrue(msg.contains("state.after:"), msg)
        assertTrue(msg.contains("Published(work=work#A"), msg)
        assertTrue(msg.contains("Failure(NotFound)"), msg)

        // AC-04: no sensitive markers leak from Publication content/title/author/URL.
        for (marker in listOf(
            ReaderDiagnosticSanitizerTest.MARKER_BODY,
            ReaderDiagnosticSanitizerTest.MARKER_COOKIE,
            ReaderDiagnosticSanitizerTest.MARKER_TOKEN,
            ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
            workA.value,
            workB.value,
        )) {
            assertFalse(msg.contains(marker), "Raw marker or unaliased WorkId leaked into runtime failure")
        }

        // Duplicate load is explicitly distinguished from late-ignored responses.
        trace.recordSyntheticDuplicateLoad(workA, generation = 2)
        val duplicateFailure = assertFailsWith<AssertionError> {
            trace.assertRequestCount(3, check = "duplicate load control")
        }
        val dupMsg = duplicateFailure.message.orEmpty()
        assertTrue(dupMsg.contains("duplicateLoads=1"), dupMsg)
        assertTrue(dupMsg.contains("flag=DUPLICATE_LOAD"), dupMsg)
        assertTrue(dupMsg.contains("lateIgnored=1"), dupMsg)

        trace.dispatch(ReaderIntent.Dispose)
        testScheduler.runCurrent()
    }

    @Test
    fun runtimeFailureSanitizesThrownCauseWithCookiesTokensAndPrivateUrls() = runTest {
        val trace = ReaderRuntimeTrace("sanitizedCauseControl").apply {
            aliases.registerWorkAlias(workA, "A")
        }
        trace.attach(workA, this, { ReaderOutcome.Hidden(it) })
        testScheduler.runCurrent()

        val rawCause = IllegalStateException(
            "Transport error on ${ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL} " +
                "Cookie: sid=${ReaderDiagnosticSanitizerTest.MARKER_COOKIE} " +
                "Authorization: Bearer ${ReaderDiagnosticSanitizerTest.MARKER_TOKEN} " +
                "body=${ReaderDiagnosticSanitizerTest.MARKER_BODY}",
        )
        val failure = assertFailsWith<AssertionError> {
            trace.fail(
                check = "cause sanitization",
                expected = "Hidden(work#A)",
                actual = "exception",
                cause = rawCause,
            )
        }
        val combined = "${failure.message}\n${failure.cause?.message}"
        for (marker in listOf(
            ReaderDiagnosticSanitizerTest.MARKER_BODY,
            ReaderDiagnosticSanitizerTest.MARKER_COOKIE,
            ReaderDiagnosticSanitizerTest.MARKER_TOKEN,
            ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
        )) {
            assertFalse(combined.contains(marker), "Sensitive marker leaked through runtime failure cause")
        }
        trace.dispatch(ReaderIntent.Dispose)
        testScheduler.runCurrent()
    }
}
