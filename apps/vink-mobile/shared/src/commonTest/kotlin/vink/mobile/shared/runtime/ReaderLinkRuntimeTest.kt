package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.LinkRejection
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult

class ReaderLinkRuntimeTest {
    private val workA = WorkId("33333333-3333-4333-8333-333333333333")
    private val workB = WorkId("44444444-4444-4444-8444-444444444444")
    private val rev1 = RevisionId("55555555-5555-4555-8555-555555555555")
    private val rev2 = RevisionId("66666666-6666-4666-8666-666666666666")

    private fun publication(work: WorkId, rev: RevisionId, title: String) = ReaderOutcome.Published(
        Publication(
            workId = work,
            revisionId = rev,
            title = title,
            authorDisplayName = "An Nhiên",
            author = null,
            publishedAtRfc3339 = "2026-12-16T00:00:00Z",
            document = Document(DocumentFormat.Markdown, "Nội dung $title"),
            tags = emptyList(),
            childTags = emptyList(),
        ),
    )

    @Test
    fun coldAndWarmLinksSwitchWorksFenceLateAnswersAndIsolateRefusedUrls() = runTest {
        val reads = mutableListOf<WorkId>()
        val openedWeb = mutableListOf<String>()
        val lateA = CompletableDeferred<Unit>()
        var cancelledB = false
        var closed = false

        val launch = assertIs<ReaderLaunchResult.Native>(
            ReaderLinkEntry.open(
                rawUrl = "https://vink.forum/tac-pham/${workA.value}",
                scope = this,
                read = { id ->
                    reads += id
                    when (reads.size) {
                        1 -> {
                            withContext(NonCancellable) { lateA.await() }
                            ReadFailure.NotFound
                        }
                        2 -> try {
                            awaitCancellation()
                        } finally {
                            cancelledB = true
                        }
                        else -> publication(id, rev1, "Bài A")
                    }
                },
                close = { closed = true },
                openWeb = { openedWeb += it },
            ),
        )
        assertEquals(workA, launch.workId)
        val runtime = launch.runtime
        testScheduler.runCurrent()
        assertEquals(listOf(workA), reads)

        // Warm switch to B cancels B when a stale-slug link for A arrives next.
        val openB = assertIs<LinkOpenResult.OpenedReader>(
            runtime.openLink("https://vink.forum/w/${workB.value}/ten-cu-da-doi") { openedWeb += it },
        )
        assertEquals(workB, openB.workId)
        testScheduler.runCurrent()

        val reopenA = assertIs<LinkOpenResult.OpenedReader>(
            runtime.openLink("https://vink.forum/w/${workA.value}/Đe\u0302m-o\u031b\u0309-Hue\u0302\u0301") { openedWeb += it },
        )
        assertEquals(workA, reopenA.workId)
        testScheduler.runCurrent()
        assertEquals(listOf(workA, workB, workA), reads)

        // Late 404 from initial A mount is ignored; A shows published rev1.
        lateA.complete(Unit)
        testScheduler.runCurrent()
        assertEquals(publication(workA, rev1, "Bài A"), runtime.state.value.content)
        assertNull(runtime.state.value.failure)

        // Refused links and non-Reader Web fallbacks do not trigger Reader reads.
        val refused = assertIs<LinkOpenResult.Rejected>(
            runtime.openLink("https://vink.forum/w/${workA.value}%2f..") { openedWeb += it },
        )
        assertEquals(LinkRejection.UnsafeEncoding, refused.reason)
        val web = assertIs<LinkOpenResult.OpenedWeb>(
            runtime.openLink("https://vink.forum/@an-nhien/followers") { openedWeb += it },
        )
        assertEquals("https://vink.forum/@an-nhien/followers", web.safeWebUrl)
        assertEquals(listOf("https://vink.forum/@an-nhien/followers"), openedWeb)
        assertEquals(3, reads.size)

        runtime.dispatch(ReaderIntent.Dispose)
        testScheduler.runCurrent()
        assertEquals(true, closed)
        assertEquals(true, cancelledB)
    }

    @Test
    fun wrongWorkIdOfflineAndLifecycleStatesFollowContract() = runTest {
        var answer: ReaderResult = publication(workB, rev1, "Sai bài")
        val launch = assertIs<ReaderLaunchResult.Native>(
            ReaderLinkEntry.open(
                rawUrl = "https://vink.forum/w/${workA.value}/slug",
                scope = this,
                read = { answer },
            ),
        )
        val runtime = launch.runtime
        testScheduler.runCurrent()
        assertNull(runtime.state.value.content)
        assertEquals(ReadFailure.Unreadable, runtime.state.value.failure)

        // Valid published answer, followed by offline unavailability keeping current content.
        answer = publication(workA, rev1, "Mưa trên phố cũ")
        runtime.dispatch(ReaderIntent.Retry)
        testScheduler.runCurrent()
        assertEquals(publication(workA, rev1, "Mưa trên phố cũ"), runtime.state.value.content)

        answer = ReadFailure.Unavailable
        runtime.dispatch(ReaderIntent.Refresh)
        testScheduler.runCurrent()
        assertEquals(publication(workA, rev1, "Mưa trên phố cũ"), runtime.state.value.content)
        assertEquals(ReadFailure.Unavailable, runtime.state.value.failure)

        // AC-05 sequence: rename on server -> stale slug & new slug see update -> hide -> replacement state.
        answer = publication(workA, rev2, "Mưa trên phố mới")
        runtime.openLink("https://vink.forum/w/${workA.value}/mua-tren-pho-cu")
        testScheduler.runCurrent()
        assertEquals(rev2, runtime.state.value.update)
        runtime.dispatch(ReaderIntent.ShowUpdate(rev2))
        testScheduler.runCurrent()
        assertEquals(publication(workA, rev2, "Mưa trên phố mới"), runtime.state.value.content)

        for (replacement in listOf(
            ReaderOutcome.Hidden(workA),
            ReaderOutcome.AuthorDeleted(workA),
            ReaderOutcome.ReviewWithdrawn(workA, "Nhật Ánh"),
        )) {
            answer = replacement
            runtime.openLink("https://vink.forum/tac-pham/${workA.value}")
            testScheduler.runCurrent()
            assertEquals(replacement, runtime.state.value.content)
            assertNull(runtime.state.value.update)
            assertNull(runtime.state.value.failure)
        }

        answer = ReadFailure.NotFound
        runtime.dispatch(ReaderIntent.Refresh)
        testScheduler.runCurrent()
        assertNull(runtime.state.value.content)
        assertEquals(ReadFailure.NotFound, runtime.state.value.failure)

        runtime.dispatch(ReaderIntent.Dispose)
        testScheduler.runCurrent()
    }

    @Test
    fun coldStartRefusesInvalidOrPrivateUrlsWithoutCallingReader() = runTest {
        var reads = 0
        val webUrls = mutableListOf<String>()
        for (bad in listOf(
            "http://vink.forum/w/${workA.value}",
            "https://vınk.forum/w/${workA.value}",
            "https://vink.forum/%77/${workA.value}",
            "https://evil.vink.forum/w/${workA.value}",
            "https://vink.forum/me",
            "https://vink.forum/settings/privacy/",
            "https://vink.forum/toi/quyen-rieng-tu",
            "https://vink.forum/members",
            "https://vink.forum/tac-pham/${workA.value}/tham/${workB.value}",
            "https://vink.forum/w/not-a-uuid",
        )) {
            val result = ReaderLinkEntry.open(
                rawUrl = bad,
                scope = this,
                read = { reads++; ReadFailure.NotFound },
                openWeb = { webUrls += it },
            )
            assertIs<ReaderLaunchResult.Rejected>(result, bad)
        }
        val fallback = assertIs<ReaderLaunchResult.Web>(
            ReaderLinkEntry.open(
                rawUrl = "https://vink.forum/collections/${workA.value}/tuyen-tap",
                scope = this,
                read = { reads++; ReadFailure.NotFound },
                openWeb = { webUrls += it },
            ),
        )
        assertEquals("https://vink.forum/collections/${workA.value}/tuyen-tap", fallback.safeWebUrl)
        assertEquals(listOf("https://vink.forum/collections/${workA.value}/tuyen-tap"), webUrls)
        assertEquals(0, reads)
    }

    @Test
    fun legalPagesOpenOnlyTheCanonicalWebPageOnceWithoutReaderOrQueryContext() = runTest {
        for (page in listOf("privacy", "terms")) {
            val canonical = "https://vink.forum/$page"
            val webUrls = mutableListOf<String>()
            val result = ReaderLinkEntry.open(
                rawUrl = "$canonical/?next=%2Fdesk&cursor=secret#section",
                scope = this,
                read = { error("A legal page must not start a Reader request") },
                openWeb = { webUrls += it },
            )
            assertEquals(canonical, assertIs<ReaderLaunchResult.Web>(result).safeWebUrl)
            assertEquals(listOf(canonical), webUrls)
        }
    }
}
