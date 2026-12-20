package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.shared.data.remote.ReaderLinkServer

class ReaderLinkTransportTest {
    @Test
    fun publicLinkEntryPinsTransportAndRevalidatesOnReopen() = runBlocking {
        val work = WorkId("33333333-3333-4333-8333-333333333333")
        ReaderLinkServer().use { server ->
            withTimeout(10_000) {
                val launch = assertIs<ReaderLaunchResult.Native>(
                    ReaderLinkEntry.open("https://vink.forum/tac-pham/${work.value}?next=%2Fme", server.baseUrl, this),
                )
                val runtime = launch.runtime
                try {
                    val first = runtime.state.first { it.inFlight == null }
                    assertIs<ReaderOutcome.Published>(first.content)
                    assertIs<LinkOpenResult.Rejected>(runtime.openLink("https://vınk.forum/w/${work.value}"))
                    assertIs<LinkOpenResult.OpenedReader>(
                        runtime.openLink("https://vink.forum/w/${work.value}/ten-cu#work-endorsement"),
                    )
                    val replaced = runtime.state.first { it.content is ReaderOutcome.Replacement }
                    assertEquals(ReaderOutcome.ReviewWithdrawn(work, "Nhật Ánh"), replaced.content)
                    assertEquals(List(2) { "/api/v1/works/${work.value}/reader" }, server.requests.toList())
                } finally {
                    runtime.dispatch(ReaderIntent.Dispose)
                }
            }
        }
    }

    @Test
    fun switchingConfiguredHostTargetsOnlyTheNewOrigin() = runBlocking {
        val work = WorkId("33333333-3333-4333-8333-333333333333")
        ReaderLinkServer().use { hostA ->
            ReaderLinkServer().use { hostB ->
                withTimeout(10_000) {
                    val launchA = assertIs<ReaderLaunchResult.Native>(
                        ReaderLinkEntry.open("https://vink.forum/w/${work.value}/slug", hostA.baseUrl, this),
                    )
                    try {
                        val first = launchA.runtime.state.first { it.inFlight == null }
                        assertIs<ReaderOutcome.Published>(first.content)
                        assertEquals(listOf("/api/v1/works/${work.value}/reader"), hostA.requests.toList())
                        assertEquals(emptyList(), hostB.requests.toList())
                    } finally {
                        launchA.runtime.dispatch(ReaderIntent.Dispose)
                    }

                    val launchB = assertIs<ReaderLaunchResult.Native>(
                        ReaderLinkEntry.open("https://vink.forum/w/${work.value}/slug", hostB.baseUrl, this),
                    )
                    try {
                        val second = launchB.runtime.state.first { it.inFlight == null }
                        assertIs<ReaderOutcome.Published>(second.content)
                        assertEquals(listOf("/api/v1/works/${work.value}/reader"), hostA.requests.toList())
                        assertEquals(listOf("/api/v1/works/${work.value}/reader"), hostB.requests.toList())
                    } finally {
                        launchB.runtime.dispatch(ReaderIntent.Dispose)
                    }
                }
            }
        }
    }
}
