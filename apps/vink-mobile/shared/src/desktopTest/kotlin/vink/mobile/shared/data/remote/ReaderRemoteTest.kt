package vink.mobile.shared.data.remote

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.io.File
import java.net.InetSocketAddress
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertIs
import kotlin.test.assertTrue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.shared.runtime.LinkOpenResult
import vink.mobile.shared.runtime.ReaderLaunchResult
import vink.mobile.shared.runtime.ReaderLinkEntry
import vink.mobile.shared.runtime.openLink

class ReaderRemoteTest {
    private val work = WorkId("33333333-3333-4333-8333-333333333333")
    private val hidden = WorkId("0192f400-0000-7000-8000-000000000010")
    private fun fixture(name: String) =
        File(System.getProperty("vink.readerFixtures"), "reader.$name.pb").readBytes()

    @Test
    fun anonymousUnconditionalReadsAndFailurePolicy() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val requests = LinkedBlockingQueue<HttpExchange>()
        val remote = ReaderRemote("http://127.0.0.1:${server.address.port}/", readerClient(3000))
        server.createContext("/") { requests.add(it) }
        server.start()
        try {
            suspend fun answer(
                id: WorkId = work,
                code: Int = 200,
                body: ByteArray = fixture("published"),
                mime: String = "application/protobuf",
            ) = coroutineScope {
                val response = async(Dispatchers.IO) { remote.read(id) }
                val exchange = checkNotNull(requests.poll(5, TimeUnit.SECONDS))
                exchange.use {
                    assertEquals("GET", it.requestMethod)
                    assertEquals("/api/v1/works/${id.value}/reader", it.requestURI.toString())
                    assertEquals(listOf("application/protobuf"), it.requestHeaders["Accept"])
                    assertTrue(it.requestHeaders.getFirst("Cache-Control").contains("no-store"))
                    for (name in listOf("Authorization", "Cookie", "If-None-Match", "If-Modified-Since")) {
                        assertTrue(name !in it.requestHeaders)
                    }
                    it.responseHeaders.add("Content-Type", mime)
                    it.responseHeaders.add("Set-Cookie", "session=ignored")
                    it.responseHeaders.add("ETag", "\"old\"")
                    it.responseHeaders.add("Cache-Control", "public, max-age=600")
                    it.sendResponseHeaders(code, if (body.isEmpty()) -1 else body.size.toLong())
                    if (body.isNotEmpty()) it.responseBody.write(body)
                }
                response.await()
            }
            assertIs<ReaderOutcome.Published>(answer())
            assertEquals(ReaderOutcome.AuthorDeleted(work), answer(body = fixture("author_deleted")))
            assertEquals(ReaderOutcome.Hidden(hidden), answer(hidden, body = fixture("hidden")))
            assertEquals(ReaderOutcome.ReviewWithdrawn(work, "Nhật Ánh"), answer(body = fixture("review_withdrawn")))
            assertEquals(ReadFailure.NotFound, answer(code = 404))
            assertEquals(ReadFailure.Unavailable, answer(code = 503))
            assertEquals(ReadFailure.Unreadable, answer(mime = "application/json"))
            assertEquals(ReadFailure.Unreadable, answer(body = byteArrayOf(10, 99)))
            assertEquals(ReadFailure.Unreadable, answer(code = 304, body = byteArrayOf()))
            assertEquals(ReadFailure.Unreadable, answer(hidden))
            assertTrue(requests.isEmpty())
        } finally {
            remote.close()
            server.stop(0)
        }
    }

    @Test
    fun requestTimeoutIsTransientButCallerCancellationEscapes() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val started = CompletableDeferred<Unit>()
        server.createContext("/") { started.complete(Unit) }
        server.start()
        val remote = ReaderRemote("http://127.0.0.1:${server.address.port}", readerClient(500))
        try {
            withTimeout(5000) {
                var returned = false
                val flight = async { remote.read(work).also { returned = true } }
                started.await()
                flight.cancel()
                assertFailsWith<CancellationException> { flight.await() }
                assertTrue(!returned)
                assertEquals(ReadFailure.Unavailable, remote.read(work))
            }
        } finally {
            remote.close()
            server.stop(0)
        }
    }

    @Test
    fun publicLinkEntryPinsTransportAndRevalidatesOnReopen() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val requests = LinkedBlockingQueue<String>()
        val published = fixture("published")
        val withdrawn = fixture("review_withdrawn")
        server.createContext("/") { exchange ->
            exchange.use {
                requests.add(it.requestURI.toString())
                val body = if (requests.size == 1) published else withdrawn
                it.responseHeaders.add("Content-Type", "application/protobuf")
                it.sendResponseHeaders(200, body.size.toLong())
                it.responseBody.write(body)
            }
        }
        server.start()
        try {
            withTimeout(10_000) {
                val api = "http://127.0.0.1:${server.address.port}"
                val launch = assertIs<ReaderLaunchResult.Native>(
                    ReaderLinkEntry.open("https://vink.forum/tac-pham/${work.value}?next=%2Fme", api, this),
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
                    assertEquals(List(2) { "/api/v1/works/${work.value}/reader" }, requests.toList())
                } finally {
                    runtime.dispatch(ReaderIntent.Dispose)
                }
            }
        } finally {
            server.stop(0)
        }
    }

    @Test
    fun httpRedirectsAreNeverFollowedAndEndpointStaysPinned() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val requests = LinkedBlockingQueue<String>()
        server.createContext("/") { exchange ->
            requests.add(exchange.requestURI.toString())
            exchange.use {
                val code = if (it.requestURI.toString().contains(work.value)) 301 else 302
                it.responseHeaders.add("Location", "/unexpected-redirect")
                it.sendResponseHeaders(code, -1)
            }
        }
        server.start()
        val remote = ReaderRemote("http://127.0.0.1:${server.address.port}", readerClient(3000))
        try {
            assertEquals(ReadFailure.Unreadable, remote.read(work))
            assertEquals(ReadFailure.Unreadable, remote.read(hidden))
            assertEquals(
                listOf(
                    "/api/v1/works/${work.value}/reader",
                    "/api/v1/works/${hidden.value}/reader",
                ),
                listOfNotNull(requests.poll(), requests.poll()),
            )
            assertTrue(requests.isEmpty())
        } finally {
            remote.close()
            server.stop(0)
        }
    }
}
