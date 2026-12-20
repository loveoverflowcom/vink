package vink.mobile.shared.ui.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.shared.runtime.ReaderLaunchResult
import vink.mobile.shared.runtime.ReaderRuntimeTrace
import vink.mobile.shared.testing.ReaderDiagnosticSanitizerTest
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

@OptIn(ExperimentalTestApi::class)
class ReaderUiDiagnosticsTest {
    private val workA = WorkId("33333333-3333-4333-8333-333333333333")

    private fun sensitivePublication(): ReaderOutcome.Published = ReaderOutcome.Published(
        Publication(
            workId = workA,
            revisionId = RevisionId("rev-sensitive-1"),
            title = "Bài nhạy cảm ${ReaderDiagnosticSanitizerTest.MARKER_BODY}",
            authorDisplayName = "Tác giả ${ReaderDiagnosticSanitizerTest.MARKER_COOKIE}",
            author = AuthorProjection.Linked(
                PublicAuthorRef(
                    penName = "Bút danh ${ReaderDiagnosticSanitizerTest.MARKER_TOKEN}",
                    handle = "handle-secret",
                    href = ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_PATH,
                    avatar = null,
                    isModerator = true,
                ),
            ),
            publishedAtRfc3339 = "2026-12-20T08:00:00Z",
            document = Document(
                DocumentFormat.Markdown,
                "# Bài nhạy cảm ${ReaderDiagnosticSanitizerTest.MARKER_BODY}\n\n" +
                    "Thân bài ${ReaderDiagnosticSanitizerTest.MARKER_BODY} " +
                    "Cookie: sid=${ReaderDiagnosticSanitizerTest.MARKER_COOKIE} " +
                    "Bearer ${ReaderDiagnosticSanitizerTest.MARKER_JWT} " +
                    "[riêng](${ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL})",
            ),
            tags = listOf(PublicTag("t1", "form", "Nhãn ${ReaderDiagnosticSanitizerTest.MARKER_TOKEN}", "slug")),
            childTags = emptyList(),
        ),
    )

    @Test
    fun intentionalUiFailureShowsNodeRoleFocusMergedAndUnmergedTreesWithoutLeakingSensitiveText() = runComposeUiTest {
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val trace = ReaderRuntimeTrace("uiDiagnosticControl").apply {
            aliases.registerWorkAlias(workA, "A")
        }

        try {
            val launch = trace.openColdLink(
                rawUrl = "https://vink.forum/w/${workA.value}/bai-nhay-cam",
                scope = scope,
                read = { sensitivePublication() },
            ) as ReaderLaunchResult.Native

            setContent {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    Box(Modifier.size(360.dp, 640.dp)) {
                        ReaderRoute(runtime = launch.runtime, onBack = {})
                    }
                }
            }
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            // Intentional failure: "Làm mới" button is NOT focused (title/unfocused), check role/focus/label & trees.
            val failure = assertFailsWith<AssertionError> {
                assertReaderNodeFocused(
                    caseName = "uiDiagnosticControl",
                    check = "Refresh button focused check",
                    matcher = hasContentDescription("Làm mới"),
                    expected = "role=Button contentDesc=[\"Làm mới\"] focused=true",
                    runtimeTrace = trace,
                )
            }
            val msg = failure.message.orEmpty()

            // AC-02: expected vs actual node, role, focus, allowlisted label, merged & unmerged trees, runtime trace.
            assertTrue(msg.contains("[ReaderUI failure] case=uiDiagnosticControl"), msg)
            assertTrue(msg.contains("expected: role=Button contentDesc=[\"Làm mới\"] focused=true"), msg)
            assertTrue(msg.contains("actual: Node("), msg)
            assertTrue(msg.contains("role=Button"), msg)
            assertTrue(msg.contains("contentDesc=[\"Làm mới\"]"), msg)
            assertTrue(msg.contains("focusedNode(merged):"), msg)
            assertTrue(msg.contains("semantics (merged):"), msg)
            assertTrue(msg.contains("semantics (unmerged):"), msg)
            assertTrue(msg.contains("tag=reader-paper"), msg)
            assertTrue(msg.contains("tag=reader-title"), msg)
            assertTrue(msg.contains("heading=true"), msg)
            assertTrue(msg.contains("runtime:"), msg)
            assertTrue(msg.contains("requests=1"), msg)
            assertTrue(msg.contains("<redacted-text len="), msg)

            // AC-04: ZERO sensitive markers from rendered title, body, cookie, token, JWT, or private URL!
            assertNoSensitiveMarkers(msg)

            // Even if a failing assertion searches for sensitive text directly, the wrapper strips Compose's raw tree.
            val textFailure = assertFailsWith<AssertionError> {
                withReaderUiDiagnostics(
                    caseName = "uiTextSearchControl",
                    check = "missing node lookup",
                    expected = "sentinel node present",
                    runtimeTrace = trace,
                ) {
                    onNodeWithText("Không tồn tại ${ReaderDiagnosticSanitizerTest.MARKER_BODY}").assertExists()
                }
            }
            assertNoSensitiveMarkers(textFailure.message.orEmpty())
            assertTrue(textFailure.message.orEmpty().contains("semantics (merged):"))
            assertTrue(textFailure.message.orEmpty().contains("semantics (unmerged):"))
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
    }

    @Test
    fun treeCollectionErrorNeverMasksOriginalAssertionFailureAndStaysSanitized() = runComposeUiTest {
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val trace = ReaderRuntimeTrace("treeCollectionFailureControl").apply {
            aliases.registerWorkAlias(workA, "A")
        }

        try {
            val launch = trace.openColdLink(
                rawUrl = "https://vink.forum/w/${workA.value}",
                scope = scope,
                read = { sensitivePublication() },
            ) as ReaderLaunchResult.Native

            setContent {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    ReaderRoute(runtime = launch.runtime)
                }
            }
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            val brokenCollector = SemanticsTreeCollector { _ ->
                throw IllegalStateException(
                    "Tree snapshot unavailable at ${ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL} " +
                        "Cookie: sid=${ReaderDiagnosticSanitizerTest.MARKER_COOKIE} " +
                        "Authorization: Bearer ${ReaderDiagnosticSanitizerTest.MARKER_TOKEN}",
                )
            }

            val failure = assertFailsWith<AssertionError> {
                assertReaderNodeExists(
                    caseName = "treeCollectionFailureControl",
                    check = "expected hidden replacement panel",
                    matcher = hasTestTag("reader-hidden"),
                    expected = "tag=reader-hidden exists",
                    runtimeTrace = trace,
                    collector = brokenCollector,
                )
            }
            val msg = failure.message.orEmpty()

            // Original assertion failure is preserved, NOT replaced by IllegalStateException.
            assertTrue(msg.contains("[ReaderUI failure] case=treeCollectionFailureControl"), msg)
            assertTrue(msg.contains("check: expected hidden replacement panel"), msg)
            assertTrue(msg.contains("expected: tag=reader-hidden exists"), msg)
            assertTrue(msg.contains("causeSummary:"), msg)
            assertTrue(msg.contains("assertExists"), msg)
            assertTrue(msg.contains("<tree-collection-failed: IllegalStateException:"), msg)
            assertNoSensitiveMarkers(msg)
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
    }

    private fun assertNoSensitiveMarkers(output: String) {
        for (marker in listOf(
            ReaderDiagnosticSanitizerTest.MARKER_BODY,
            ReaderDiagnosticSanitizerTest.MARKER_COOKIE,
            ReaderDiagnosticSanitizerTest.MARKER_TOKEN,
            ReaderDiagnosticSanitizerTest.MARKER_JWT,
            ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
            ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_PATH,
        )) {
            assertFalse(output.contains(marker), "Sensitive marker leaked into UI diagnostic output")
        }
    }
}
