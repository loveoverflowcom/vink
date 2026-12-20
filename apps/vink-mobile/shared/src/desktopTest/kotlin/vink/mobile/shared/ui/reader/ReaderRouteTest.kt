package vink.mobile.shared.ui.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performFirstLinkClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.withContext
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.LinkRejection
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.runtime.LinkOpenResult
import vink.mobile.shared.runtime.ReaderLaunchResult
import vink.mobile.shared.runtime.ReaderLinkEntry
import vink.mobile.shared.runtime.ReaderRuntimeTrace
import vink.mobile.shared.runtime.openLink
import vink.ui.ColorRole
import vink.ui.LocalVink
import vink.ui.MotionPreference
import vink.ui.ThemePreference
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

@OptIn(ExperimentalTestApi::class)
class ReaderRouteTest {
    private val workA = WorkId("33333333-3333-4333-8333-333333333333")
    private val workB = WorkId("44444444-4444-4444-8444-444444444444")

    private fun publication(
        workId: WorkId = workA,
        revision: String = "rev-1",
        title: String = "Mưa trên phố cũ",
        body: String = "Phố cũ mưa giăng sợi mỏng,\n  mái ngói rêu xanh.\n\nKhổ hai Vie\u0323\u0302t.",
        format: DocumentFormat = DocumentFormat.Markdown,
        tags: List<PublicTag> = listOf(PublicTag("t1", "form", "Thơ", "tho")),
        childTags: List<PublicTag> = listOf(PublicTag("t2", "theme", "Mưa", "mua")),
        authorName: String = "Nhật Ánh",
    ): ReaderOutcome.Published = ReaderOutcome.Published(
        Publication(
            workId = workId,
            revisionId = RevisionId(revision),
            title = title,
            authorDisplayName = authorName,
            author = AuthorProjection.Linked(
                PublicAuthorRef(
                    penName = authorName,
                    handle = "nhat-anh",
                    href = "/@nhat-anh",
                    avatar = null,
                    isModerator = true,
                ),
            ),
            publishedAtRfc3339 = "2026-10-30T08:00:00Z",
            document = Document(
                format,
                if (format == DocumentFormat.Markdown) "# $title\n\n$body" else body,
            ),
            tags = tags,
            childTags = childTags,
        ),
    )

    @Test
    fun coldLinkReadsOnceIgnoresAppearanceChangesUsesLatestCallbacksAndIsolatesBadUrls() = runComposeUiTest {
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val reads = mutableListOf<WorkId>()
        val webUrls = mutableListOf<String>()
        val calls = mutableListOf<String>()
        var closes = 0

        try {
            // Cold rejected and Web fallback links never create a runtime or call Reader.
            for (bad in listOf(
                "http://vink.forum/w/${workA.value}",
                "https://vınk.forum/w/${workA.value}",
                "https://evil.vink.forum/w/${workA.value}",
                "https://vink.forum/me",
                "https://vink.forum/w/${workA.value}%2f..",
            )) {
                val rejected = assertIs<ReaderLaunchResult.Rejected>(
                    ReaderLinkEntry.open(
                        rawUrl = bad,
                        scope = scope,
                        read = {
                            reads += it
                            ReadFailure.NotFound
                        },
                        close = { closes++ },
                        openWeb = { webUrls += it },
                    ),
                )
                assertTrue(rejected.reason != LinkRejection.InvalidWorkId || bad.contains("not"))
            }
            val coldWeb = assertIs<ReaderLaunchResult.Web>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/collections/${workA.value}/tuyen-tap",
                    scope = scope,
                    read = {
                        reads += it
                        ReadFailure.NotFound
                    },
                    close = { closes++ },
                    openWeb = { webUrls += it },
                ),
            )
            assertEquals("https://vink.forum/collections/${workA.value}/tuyen-tap", coldWeb.safeWebUrl)
            assertEquals(emptyList(), reads)
            assertEquals(0, closes)
            assertEquals(listOf("https://vink.forum/collections/${workA.value}/tuyen-tap"), webUrls)
            webUrls.clear()

            val launch = assertIs<ReaderLaunchResult.Native>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/tac-pham/${workA.value}",
                    scope = scope,
                    read = { id ->
                        reads += id
                        when (id) {
                            workA -> publication(
                                workId = workA,
                                title = "Bài A",
                                body = "Xem [ngoài](https://example.org/bai) và Vie\u0323\u0302t.",
                            )
                            else -> publication(workId = workB, title = "Bài B", body = "Nội dung B")
                        }
                    },
                    close = { closes++ },
                    openWeb = { webUrls += it },
                ),
            )
            val runtime = launch.runtime

            var dark by mutableStateOf(false)
            var fontScale by mutableStateOf(1f)
            var host by mutableStateOf("old")
            var hasBack by mutableStateOf(true)
            var surfaceArgb = 0L

            setContent {
                val label = host
                CompositionLocalProvider(LocalDensity provides Density(density = 1f, fontScale = fontScale)) {
                    VinkTheme(
                        VinkPreferences(
                            theme = if (dark) ThemePreference.Dark else ThemePreference.Light,
                            motion = if (dark) MotionPreference.Reduce else MotionPreference.System,
                        ),
                        systemDark = dark,
                    ) {
                        surfaceArgb = LocalVink.current.colors.argb(ColorRole.Surface)
                        Box(Modifier.size(360.dp, 640.dp)) {
                            ReaderRoute(
                                runtime = runtime,
                                onBack = if (hasBack) ({ calls += "$label:back" }) else null,
                                onOpenHref = { calls += "$label:href:$it" },
                                onOpenAuthor = { calls += "$label:author:${it.handle}" },
                                onOpenTag = { calls += "$label:tag:${it.slug}" },
                            )
                        }
                    }
                }
            }

            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertEquals(listOf(workA), reads)
            onNodeWithText("Bài A").assertIsDisplayed()
            assertEquals(ColorRole.Surface.light, surfaceArgb)

            // Recompose with Dark, reduced motion, 200% font scale, and new callbacks: still one read.
            dark = true
            fontScale = 2f
            host = "new"
            waitForIdle()
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            assertEquals(listOf(workA), reads)
            assertEquals(ColorRole.Surface.dark, surfaceArgb)
            onNodeWithText("Bài A").assertIsDisplayed()

            onNodeWithContentDescription("Quay lại").performClick()
            onNodeWithText("ngoài", substring = true).performScrollTo().performFirstLinkClick()
            onNodeWithText("Nhật Ánh").performScrollTo().performClick()
            onNodeWithText("Thơ").performScrollTo().performClick()
            waitForIdle()
            assertEquals(
                listOf("new:back", "new:href:https://example.org/bai", "new:author:nhat-anh", "new:tag:tho"),
                calls,
            )

            // Toggling onBack to null removes the Back button without re-reading.
            hasBack = false
            waitForIdle()
            onNodeWithContentDescription("Quay lại").assertDoesNotExist()
            assertEquals(listOf(workA), reads)

            // Warm rejected & Web links do not call Reader; warm Reader link reads once.
            assertIs<LinkOpenResult.Rejected>(
                runtime.openLink("https://vink.forum/w/${workB.value}%2f..") { webUrls += it },
            )
            assertIs<LinkOpenResult.OpenedWeb>(
                runtime.openLink("https://vink.forum/@nhat-anh/followers") { webUrls += it },
            )
            dispatcher.scheduler.runCurrent()
            assertEquals(listOf(workA), reads)
            assertEquals(listOf("https://vink.forum/@nhat-anh/followers"), webUrls)

            assertIs<LinkOpenResult.OpenedReader>(
                runtime.openLink("https://vink.forum/w/${workB.value}/slug-moi") { webUrls += it },
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertEquals(listOf(workA, workB), reads)
            onNodeWithText("Bài B").assertIsDisplayed()
            assertEquals(0, closes)
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
        assertEquals(1, closes)
    }

    @Test
    fun refreshDeduplicatesRetriesAfter503PreservesScrollAndResetsOnUpdateAndWorkSwitch() = runComposeUiTest {
        val caseName = "refreshDeduplicatesRetriesAfter503PreservesScrollAndResetsOnUpdateAndWorkSwitch"
        val trace = ReaderRuntimeTrace(caseName).apply {
            aliases.registerWorkAlias(workA, "A")
            aliases.registerWorkAlias(workB, "B")
        }
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val longParagraphs = (1..60).joinToString("\n\n") { i ->
            "Đoạn văn thứ $i của tác phẩm dài để kiểm vị trí cuộn."
        }
        val reads = mutableListOf<WorkId>()
        val gates = mutableListOf<CompletableDeferred<ReaderResult>>()
        var closes = 0

        fun nextAnswer(): CompletableDeferred<ReaderResult> =
            CompletableDeferred<ReaderResult>().also { gates += it }

        try {
            val launch = assertIs<ReaderLaunchResult.Native>(
                trace.openColdLink(
                    rawUrl = "https://vink.forum/w/${workA.value}/ban-mot",
                    scope = scope,
                    read = { id ->
                        reads += id
                        nextAnswer().await()
                    },
                    close = { closes++ },
                ),
            )
            val runtime = launch.runtime

            setContent {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    Box(Modifier.size(360.dp, 640.dp)) {
                        ReaderRoute(runtime = runtime)
                    }
                }
            }

            // Initial 503 -> focus Retry -> click Retry keeps panel focused while pending -> loads rev-1.
            dispatcher.scheduler.runCurrent()
            trace.assertRequestedWorks(listOf(workA), "initial load requests workA once")
            gates[0].complete(ReadFailure.Unavailable)
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            val retryMatcher = hasText("Thử lại") and hasClickAction()
            val initialRetry = onNode(retryMatcher)
            initialRetry.performSemanticsAction(SemanticsActions.RequestFocus)
            assertReaderNodeFocused(
                caseName = caseName,
                check = "initial 503 Retry button receives focus",
                matcher = retryMatcher,
                expected = "role=Button label=\"Thử lại\" focused=true",
                runtimeTrace = trace,
            )
            initialRetry.performClick()
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            trace.assertRequestCount(2, "Retry starts second request")
            assertReaderNodeFocused(
                caseName = caseName,
                check = "Retry keeps focus while pending",
                matcher = retryMatcher,
                expected = "role=Button label=\"Thử lại\" focused=true",
                runtimeTrace = trace,
            )
            assertReaderNodeExists(
                caseName = caseName,
                check = "pending recovery label shown while retrying",
                matcher = hasText("Đang tải…"),
                expected = "label=\"Đang tải…\"",
                runtimeTrace = trace,
            )

            gates[1].complete(
                publication(
                    workId = workA,
                    revision = "rev-1",
                    title = "Bản một",
                    body = "$longParagraphs\n\nMở [tác phẩm B](/w/${workB.value}/b).",
                ),
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeFocused(
                caseName = caseName,
                check = "title receives focus after rev-1 loads",
                matcher = hasTestTag("reader-title"),
                expected = "tag=reader-title heading=true focused=true",
                runtimeTrace = trace,
            )

            // Scroll deep into the article so the title leaves the viewport; track a mid-viewport
            // paragraph so a pinned inline notice shrinking the viewport height keeps it visible.
            val scrollTarget = onNodeWithText("Đoạn văn thứ 40", substring = true)
            val targetParagraph = onNodeWithText("Đoạn văn thứ 35", substring = true)
            scrollTarget.performScrollTo()
            waitForIdle()
            targetParagraph.assertIsDisplayed()
            onNodeWithText("Bản một").assertIsNotDisplayed()

            // Click Refresh and fire extra Refresh intents: only one read starts, button disabled.
            onNodeWithContentDescription("Làm mới").performClick()
            repeat(4) { trace.dispatch(ReaderIntent.Refresh) }
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            trace.assertRequestCount(3, "extra Refresh intents deduplicate into one flight")
            assertReaderNode(
                caseName = caseName,
                check = "Refresh button disabled with loading stateDescription while refreshing",
                matcher = hasContentDescription("Làm mới"),
                expected = "role=Button contentDesc=[\"Làm mới\"] enabled=false stateDesc=\"Đang làm mới…\"",
                runtimeTrace = trace,
            ) { node ->
                node
                    .assertIsNotEnabled()
                    .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "Đang làm mới…"))
            }
            assertReaderNodeExists(
                caseName = caseName,
                check = "top edge progress shown while refreshing",
                matcher = hasTestTag("region-progress"),
                expected = "tag=region-progress",
                runtimeTrace = trace,
            )
            targetParagraph.assertIsDisplayed()

            // Refresh fails with 503: body and scroll stay, inline warning + Retry appear.
            gates[2].complete(ReadFailure.Unavailable)
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "inline refresh failure notice appears on 503",
                matcher = hasTestTag("reader-refresh-failed"),
                expected = "tag=reader-refresh-failed",
                runtimeTrace = trace,
            )
            targetParagraph.assertIsDisplayed()
            onNodeWithText("Bản một").assertIsNotDisplayed()

            // Retry after 503 delivers rev-2: rev-1 and scroll stay until "Xem bản mới" is tapped.
            onNode(hasText("Thử lại") and hasClickAction()).performClick()
            dispatcher.scheduler.runCurrent()
            trace.assertRequestCount(4, "Retry after refresh 503 starts 4th request")
            gates[3].complete(
                publication(
                    workId = workA,
                    revision = "rev-2",
                    title = "Bản hai",
                    body = "Mở đầu bản hai.\n\n$longParagraphs\n\nMở [tác phẩm B](/w/${workB.value}/b).",
                ),
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            assertReaderNodeExists(
                caseName = caseName,
                check = "pending update notice appears without replacing rev-1",
                matcher = hasTestTag("reader-update"),
                expected = "tag=reader-update",
                runtimeTrace = trace,
            )
            targetParagraph.assertIsDisplayed()
            onNodeWithText("Bản hai").assertDoesNotExist()

            // Only "Xem bản mới" applies rev-2, resets scroll to top, and focuses the heading.
            onNode(hasText("Xem bản mới") and hasClickAction()).performClick()
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            withReaderUiDiagnostics(
                caseName = caseName,
                check = "ShowUpdate renders rev-2 at top and focuses title",
                expected = "rev-2 displayed at top and tag=reader-title focused=true",
                runtimeTrace = trace,
            ) {
                onNodeWithText("Bản hai").assertIsDisplayed()
                onNodeWithText("Mở đầu bản hai.").assertIsDisplayed()
                targetParagraph.assertIsNotDisplayed()
                onNodeWithTag("reader-title").assertIsFocused()
            }

            // Scroll again and open B via internal link: resets scroll and focuses B's title.
            scrollTarget.performScrollTo()
            waitForIdle()
            onNodeWithText("tác phẩm B", substring = true).performScrollTo().performFirstLinkClick()
            dispatcher.scheduler.runCurrent()
            assertEquals(workB, reads[4])
            gates[4].complete(
                publication(workId = workB, revision = "rev-b", title = "Bài B", body = "Thân bài B.\n\n$longParagraphs"),
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            withReaderUiDiagnostics(
                caseName = caseName,
                check = "opening workB displays Bài B and focuses reader-title",
                expected = "Bài B displayed and tag=reader-title focused=true",
                runtimeTrace = trace,
            ) {
                onNodeWithText("Bài B").assertIsDisplayed()
                onNodeWithTag("reader-title").assertIsFocused()
            }

            // Switch B -> A (still pending) -> B (loads): scroll and focus still reset when B returns.
            onNodeWithText("Đoạn văn thứ 40", substring = true).performScrollTo()
            waitForIdle()
            assertIs<LinkOpenResult.OpenedReader>(trace.openLink("https://vink.forum/w/${workA.value}"))
            dispatcher.scheduler.runCurrent()
            assertEquals(workA, reads[5])
            // Return to B before A resolves.
            assertIs<LinkOpenResult.OpenedReader>(trace.openLink("https://vink.forum/w/${workB.value}"))
            dispatcher.scheduler.runCurrent()
            assertEquals(workB, reads[6])
            gates[6].complete(
                publication(workId = workB, revision = "rev-b", title = "Bài B", body = "Thân bài B.\n\n$longParagraphs"),
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            withReaderUiDiagnostics(
                caseName = caseName,
                check = "B -> A -> B return resets scroll and focuses reader-title",
                expected = "Bài B displayed, reader-title focused=true, paragraph 40 off-screen",
                runtimeTrace = trace,
            ) {
                onNodeWithText("Bài B").assertIsDisplayed()
                onNodeWithTag("reader-title").assertIsFocused()
                onNodeWithText("Đoạn văn thứ 40", substring = true).assertIsNotDisplayed()
            }
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
        trace.assertCloseCount(1, "transport closed once on scope cancellation")
        assertEquals(1, closes)
    }

    @Test
    fun abaIgnoresLate404ReplacementsAnd404ClearBodyAndUpdateAnd503StaysScoped() = runComposeUiTest {
        val caseName = "abaIgnoresLate404ReplacementsAnd404ClearBodyAndUpdateAnd503StaysScoped"
        val trace = ReaderRuntimeTrace(caseName).apply {
            aliases.registerWorkAlias(workA, "A")
            aliases.registerWorkAlias(workB, "B")
        }
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val reads = mutableListOf<WorkId>()
        val lateA404 = CompletableDeferred<Unit>()
        val nextReads = mutableListOf<CompletableDeferred<ReaderResult>>()
        var cancelledB = false
        var closes = 0

        try {
            val launch = assertIs<ReaderLaunchResult.Native>(
                trace.openColdLink(
                    rawUrl = "https://vink.forum/w/${workA.value}",
                    scope = scope,
                    read = { id ->
                        reads += id
                        when (reads.size) {
                            1 -> {
                                withContext(NonCancellable) { lateA404.await() }
                                ReadFailure.NotFound
                            }
                            2 -> try {
                                awaitCancellation()
                            } finally {
                                cancelledB = true
                            }
                            else -> CompletableDeferred<ReaderResult>().also { nextReads += it }.await()
                        }
                    },
                    close = { closes++ },
                ),
            )
            val runtime = launch.runtime

            setContent {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    ReaderRoute(runtime = runtime)
                }
            }

            // A (late 404) -> B (cancelled) -> A (published rev-1).
            dispatcher.scheduler.runCurrent()
            assertIs<LinkOpenResult.OpenedReader>(trace.openLink("https://vink.forum/w/${workB.value}"))
            dispatcher.scheduler.runCurrent()
            assertIs<LinkOpenResult.OpenedReader>(trace.openLink("https://vink.forum/w/${workA.value}"))
            dispatcher.scheduler.runCurrent()
            trace.assertCondition(cancelledB, "B flight cancelled during A->B->A", "cancelledB=true", "cancelledB=$cancelledB")
            trace.assertRequestedWorks(listOf(workA, workB, workA), "A -> B -> A request sequence")

            nextReads[0].complete(publication(workId = workA, revision = "rev-1", title = "Bài A", body = "Thân bài A"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "Published rev-1 rendered for workA",
                matcher = hasTestTag("reader-paper"),
                expected = "tag=reader-paper",
                runtimeTrace = trace,
            )
            onNodeWithText("Bài A").assertExists()

            // Late 404 from initial A never alters the current screen.
            lateA404.complete(Unit)
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            withReaderUiDiagnostics(
                caseName = caseName,
                check = "late 404 from initial A never replaces published UI",
                expected = "Bài A exists and 404 message absent",
                runtimeTrace = trace,
            ) {
                onNodeWithText("Bài A").assertExists()
                onNodeWithText("Không tìm thấy trang này.").assertDoesNotExist()
            }
            trace.assertFailure(null, "late 404 must leave failure=null")
            trace.assertCondition(
                trace.lateIgnoredCount == 1 && trace.duplicateLoadCount == 0,
                check = "late 404 recorded as LATE_IGNORED without duplicate load",
                expected = "lateIgnored=1, duplicateLoads=0",
                actual = "lateIgnored=${trace.lateIgnoredCount}, duplicateLoads=${trace.duplicateLoadCount}",
            )

            // Queue pending rev-2, then verify 503 keeps rev-1 + pending update of A.
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[1].complete(publication(workId = workA, revision = "rev-2", title = "Bài A mới", body = "Thân mới"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "pending rev-2 update banner appears",
                matcher = hasTestTag("reader-update"),
                expected = "tag=reader-update",
                runtimeTrace = trace,
            )

            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[2].complete(ReadFailure.Unavailable)
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            onNodeWithText("Bài A").assertExists()
            onNodeWithTag("reader-update").assertExists()

            val removedText = listOf(
                "Bài A", "Thân bài A", "Thân mới", "Thơ", "Mưa", "Xem bản mới", "Tác phẩm vừa có bản cập nhật.",
            )
            val removedArticle = removedText + "Nhật Ánh"
            // Current Hidden removes prior title, body, author, tags and pending update notice.
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[3].complete(ReaderOutcome.Hidden(workA))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "Hidden replacement clears published article and pending update",
                matcher = hasTestTag("reader-hidden"),
                expected = "tag=reader-hidden",
                runtimeTrace = trace,
            )
            assertAbsentFromReaderSemantics(removedArticle)
            onNodeWithTag("reader-paper").assertDoesNotExist()
            onNodeWithTag("reader-update").assertDoesNotExist()

            // Republish + pending update, then ReviewWithdrawn keeps authorName only.
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[4].complete(publication(workId = workA, revision = "rev-1", title = "Bài A", body = "Thân bài A"))
            dispatcher.scheduler.runCurrent()
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[5].complete(publication(workId = workA, revision = "rev-2", title = "Bài A mới", body = "Thân mới"))
            dispatcher.scheduler.runCurrent()
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[6].complete(ReaderOutcome.ReviewWithdrawn(workA, "Nhật Ánh"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "ReviewWithdrawn replacement renders",
                matcher = hasTestTag("reader-review-withdrawn"),
                expected = "tag=reader-review-withdrawn",
                runtimeTrace = trace,
            )
            assertAbsentFromReaderSemantics(removedText)
            onNodeWithText("Nhật Ánh").assertExists()
            onNodeWithTag("reader-update").assertDoesNotExist()

            // Republish + pending update, then AuthorDeleted clears everything.
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[7].complete(publication(workId = workA, revision = "rev-1", title = "Bài A", body = "Thân bài A"))
            dispatcher.scheduler.runCurrent()
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[8].complete(publication(workId = workA, revision = "rev-2", title = "Bài A mới", body = "Thân mới"))
            dispatcher.scheduler.runCurrent()
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[9].complete(ReaderOutcome.AuthorDeleted(workA))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "AuthorDeleted replacement renders",
                matcher = hasTestTag("reader-author-deleted"),
                expected = "tag=reader-author-deleted",
                runtimeTrace = trace,
            )
            assertAbsentFromReaderSemantics(removedArticle)
            onNodeWithTag("reader-update").assertDoesNotExist()

            // Republish + pending update, then 404 clears everything.
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[10].complete(publication(workId = workA, revision = "rev-1", title = "Bài A", body = "Thân bài A"))
            dispatcher.scheduler.runCurrent()
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[11].complete(publication(workId = workA, revision = "rev-2", title = "Bài A mới", body = "Thân mới"))
            dispatcher.scheduler.runCurrent()
            trace.dispatch(ReaderIntent.Refresh)
            dispatcher.scheduler.runCurrent()
            nextReads[12].complete(ReadFailure.NotFound)
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertReaderNodeExists(
                caseName = caseName,
                check = "current 404 replaces published body and pending update",
                matcher = hasText("Không tìm thấy trang này."),
                expected = "label=\"Không tìm thấy trang này.\"",
                runtimeTrace = trace,
            )
            assertAbsentFromReaderSemantics(removedArticle)
            onNodeWithText("Thử lại").assertDoesNotExist()
            onNodeWithTag("reader-update").assertDoesNotExist()

            // Exercise a host retry after 404. There is no Retry action in that panel.
            trace.dispatch(ReaderIntent.Retry)
            dispatcher.scheduler.runCurrent()
            nextReads[13].complete(publication(workId = workA, revision = "rev-1", title = "Bài A", body = "Thân bài A"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            onNodeWithText("Bài A").assertExists()
            assertReaderNodeFocused(
                caseName = caseName,
                check = "title receives focus after host retry from 404",
                matcher = hasTestTag("reader-title"),
                expected = "tag=reader-title heading=true focused=true",
                runtimeTrace = trace,
            )

            // After switching to B, its 503 must not retain A's content.
            assertIs<LinkOpenResult.OpenedReader>(trace.openLink("https://vink.forum/w/${workB.value}"))
            dispatcher.scheduler.runCurrent()
            nextReads[14].complete(ReadFailure.Unavailable)
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            withReaderUiDiagnostics(
                caseName = caseName,
                check = "workB 503 clears workA content",
                expected = "Unavailable message exists and reader-paper absent",
                runtimeTrace = trace,
            ) {
                onNodeWithText("Tạm thời chưa đọc được nội dung.").assertExists()
                onNodeWithTag("reader-paper").assertDoesNotExist()
                onNodeWithText("Bài A").assertDoesNotExist()
            }
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
        trace.assertCloseCount(1, "transport closed once after A->B->A test")
        assertEquals(1, closes)
    }

    @Test
    fun leaveCancelsAndClosesOnceAndReopenOrReplaceSameWorkReadsFreshWithoutFlash() = runComposeUiTest {
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        var readCount = 0
        var r1Cancelled = false
        var r1Closes = 0
        var r2Closes = 0
        var r3Closes = 0
        var r4Cancelled = false
        var r4Closes = 0
        val r2Gate = CompletableDeferred<ReaderResult>()
        val r3Gate = CompletableDeferred<ReaderResult>()

        try {
            // 1. Leave while initial load is in flight: cancels read and closes once with no error.
            val r1 = assertIs<ReaderLaunchResult.Native>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/w/${workA.value}",
                    scope = scope,
                    read = {
                        readCount++
                        try {
                            awaitCancellation()
                        } finally {
                            r1Cancelled = true
                        }
                    },
                    close = { r1Closes++ },
                ),
            ).runtime

            var mounted by mutableStateOf(true)
            var active by mutableStateOf(r1)

            setContent {
                VinkTheme(VinkPreferences(), systemDark = false) {
                    if (mounted) {
                        ReaderRoute(runtime = active)
                    }
                }
            }
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertEquals(1, readCount)

            mounted = false
            waitForIdle()
            dispatcher.scheduler.runCurrent()
            assertTrue(r1Cancelled)
            assertEquals(1, r1Closes)
            assertNull(r1.state.value.inFlight)
            assertNull(r1.state.value.failure)
            assertNull(r1.state.value.content)

            // 2. Reopen same WorkId with r2: loads fresh, shows A cũ, then leave closes r2 once.
            val r2 = assertIs<ReaderLaunchResult.Native>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/w/${workA.value}",
                    scope = scope,
                    read = {
                        readCount++
                        r2Gate.await()
                    },
                    close = { r2Closes++ },
                ),
            ).runtime
            active = r2
            mounted = true
            waitForIdle()
            dispatcher.scheduler.runCurrent()
            assertEquals(2, readCount)
            onNodeWithText("Không tìm thấy trang này.").assertDoesNotExist()
            onNodeWithText("Tạm thời chưa đọc được nội dung.").assertDoesNotExist()

            r2Gate.complete(publication(workId = workA, revision = "rev-1", title = "Bài A cũ", body = "Cũ"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            onNodeWithText("Bài A cũ").assertExists()

            // 3. Replace runtime in-place with r3 for the SAME WorkId:
            // r2 closes once immediately, "Bài A cũ" never flashes while r3 loads, r3 reads fresh.
            val r3 = assertIs<ReaderLaunchResult.Native>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/w/${workA.value}",
                    scope = scope,
                    read = {
                        readCount++
                        r3Gate.await()
                    },
                    close = { r3Closes++ },
                ),
            ).runtime
            active = r3
            waitForIdle()
            dispatcher.scheduler.runCurrent()
            assertEquals(1, r2Closes)
            assertEquals(3, readCount)
            onNodeWithText("Bài A cũ").assertDoesNotExist()
            onNodeWithTag("reader-paper").assertDoesNotExist()
            onNodeWithText("Tạm thời chưa đọc được nội dung.").assertDoesNotExist()

            r3Gate.complete(publication(workId = workA, revision = "rev-2", title = "Bài A mới", body = "Mới"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            onNodeWithText("Bài A mới").assertExists()

            mounted = false
            waitForIdle()
            dispatcher.scheduler.runCurrent()
            assertEquals(1, r3Closes)
            assertEquals(1, r2Closes)
            assertEquals(1, r1Closes)

            // 4. External scope cancellation while mounted: neutral Cancelled state, no error copy, close once.
            val cancelScope = CoroutineScope(SupervisorJob() + dispatcher)
            val r4 = assertIs<ReaderLaunchResult.Native>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/w/${workA.value}",
                    scope = cancelScope,
                    read = {
                        readCount++
                        try {
                            awaitCancellation()
                        } finally {
                            r4Cancelled = true
                        }
                    },
                    close = { r4Closes++ },
                ),
            ).runtime
            active = r4
            mounted = true
            waitForIdle()
            dispatcher.scheduler.runCurrent()
            assertEquals(4, readCount)

            cancelScope.cancel()
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            assertTrue(r4Cancelled)
            assertEquals(1, r4Closes)
            assertNull(r4.state.value.failure)
            onNodeWithText("Đã dừng tải").assertExists()
            onNodeWithText("Tạm thời chưa đọc được nội dung.").assertDoesNotExist()
            onNodeWithText("Không tìm thấy trang này.").assertDoesNotExist()
            onNodeWithText("Chưa thể hiển thị tác phẩm này.").assertDoesNotExist()
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
    }

    @Test
    fun replacementAfterScrolledArticleResetsScrollAndFocusesReplacementHeading() = runComposeUiTest {
        val dispatcher = StandardTestDispatcher()
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val longParagraphs = (1..40).joinToString("\n\n") { i ->
            "Đoạn văn thứ $i để kiểm cuộn khi chuyển sang trang thay thế."
        }
        val gates = mutableListOf<CompletableDeferred<ReaderResult>>()

        try {
            val launch = assertIs<ReaderLaunchResult.Native>(
                ReaderLinkEntry.open(
                    rawUrl = "https://vink.forum/w/${workA.value}/bai-dai",
                    scope = scope,
                    read = { CompletableDeferred<ReaderResult>().also { gates += it }.await() },
                ),
            )
            val runtime = launch.runtime

            setContent {
                CompositionLocalProvider(LocalDensity provides Density(density = 1f, fontScale = 2f)) {
                    VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = false) {
                        Box(Modifier.size(360.dp, 480.dp)) {
                            ReaderRoute(runtime = runtime)
                        }
                    }
                }
            }
            dispatcher.scheduler.runCurrent()
            gates[0].complete(
                publication(workId = workA, revision = "rev-1", title = "Bài dài", body = longParagraphs),
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            onNodeWithText("Đoạn văn thứ 35", substring = true).performScrollTo()
            waitForIdle()
            onNodeWithText("Bài dài").assertIsNotDisplayed()

            onNodeWithContentDescription("Làm mới").performClick()
            dispatcher.scheduler.runCurrent()
            gates[1].complete(ReaderOutcome.ReviewWithdrawn(workA, "Nhật Ánh"))
            dispatcher.scheduler.runCurrent()
            waitForIdle()

            onNodeWithTag("reader-review-withdrawn").assertExists()
            onNodeWithText("Gỡ sau kiểm duyệt").assertIsDisplayed()
            onNodeWithTag("reader-replacement-title").assertIsDisplayed().assertIsFocused()
            onNodeWithText("Bài dài").assertDoesNotExist()
            onAllNodes(hasText("Bài dài", substring = true), useUnmergedTree = true).fetchSemanticsNodes().let {
                assertTrue(it.isEmpty(), "Old title leaked into unmerged semantics tree after ReviewWithdrawn")
            }

            // Returning from Replacement to Published also resets scroll to top and focuses title.
            onNodeWithContentDescription("Làm mới").performClick()
            dispatcher.scheduler.runCurrent()
            gates[2].complete(
                publication(workId = workA, revision = "rev-1", title = "Bài dài", body = longParagraphs),
            )
            dispatcher.scheduler.runCurrent()
            waitForIdle()
            onNodeWithTag("reader-title").assertIsDisplayed().assertIsFocused()
            onNodeWithText("Đoạn văn thứ 35", substring = true).assertIsNotDisplayed()
        } finally {
            scope.cancel()
            dispatcher.scheduler.runCurrent()
        }
    }
}
