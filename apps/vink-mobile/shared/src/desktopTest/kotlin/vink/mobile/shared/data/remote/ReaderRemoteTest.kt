package vink.mobile.shared.data.remote

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.io.File
import java.io.IOException
import java.net.InetSocketAddress
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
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
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.reader.ReaderImageAnswer
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.mobile.shared.data.READER_IMAGE_MAX_BYTES
import vink.mobile.shared.testing.SamplePictures

class ReaderRemoteTest {
    private val work = WorkId("33333333-3333-4333-8333-333333333333")
    private val hidden = WorkId("0192f400-0000-7000-8000-000000000010")
    private fun fixture(name: String) =
        File(System.getProperty("vink.readerFixtures"), "reader.$name.pb").readBytes()

    @Test
    fun configuredHostRequiresAnAbsoluteHttpUrlBeforeOpeningTransport() {
        for (base in listOf("https://vink.forum", "http://[::1]:8080/prefix", "HTTPS://VINK.FORUM/")) {
            ReaderRemote(base).close()
        }
        for (base in listOf(
            "", "localhost", "/reader", "//vink.forum", "http:///reader", "https://", "http://:8080",
            "https://vink.forum?", "https://vink.forum#", "http://not a host", "https://vink.forum:bad",
            "ftp://vink.forum", "https://user@vink.forum", "https://vink.forum?q=1", "https://vink.forum#x",
        )) {
            assertFailsWith<IllegalArgumentException>("Invalid base URL accepted: '$base'") {
                ReaderRemote(base).close()
            }
        }
    }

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
        server.createContext("/") { exchange ->
            if (exchange.requestURI.path.contains(hidden.value)) {
                exchange.use { it.sendResponseHeaders(404, -1) }
            } else {
                started.complete(Unit)
            }
        }
        server.start()
        val base = "http://127.0.0.1:${server.address.port}"
        // Cold client startup must not race the 500 ms timeout before the server
        // signals that the request to cancel is actually in flight.
        val remote = ReaderRemote(base)
        val expiring = ReaderRemote(base, readerClient(500))
        try {
            withTimeout(5000) {
                var returned = false
                val flight = async { remote.read(work).also { returned = true } }
                started.await()
                flight.cancel()
                assertFailsWith<CancellationException> { flight.await() }
                assertTrue(!returned)
                // Cancelling one call must leave the same client usable.
                assertEquals(ReadFailure.NotFound, remote.read(hidden))
                assertEquals(ReadFailure.Unavailable, expiring.read(work))
            }
        } finally {
            expiring.close()
            remote.close()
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

    private val picture = ReaderImage(checkNotNull(AssetId.parse("019b8000-0000-7000-8000-000000000001")), 48, 96)
    private val ticket = run {
        val revision = RevisionId("44444444-4444-4444-8444-444444444444")
        val publication = Publication(
            work, revision, "Mưa", "Nhật Ánh", null, "2026-12-24T08:00:00Z",
            Document(DocumentFormat.Markdown, "Mưa"), emptyList(), emptyList(), listOf(picture),
        )
        val opening = ReaderState.mount(work)
        checkNotNull(opening.state.complete(opening.load!!, ReaderOutcome.Published(publication)).imageTicket(picture))
    }

    @Test
    fun aPictureIsAskedForByItsTicketAndCheckedBeforeItIsKept() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val requests = LinkedBlockingQueue<HttpExchange>()
        val remote = ReaderRemote("http://127.0.0.1:${server.address.port}/", readerClient(3000))
        server.createContext("/") { requests.add(it) }
        server.start()
        val file = SamplePictures.portrait
        try {
            suspend fun answer(code: Int = 200, body: ByteArray = file, mime: String = "image/webp", length: Long = body.size.toLong()) =
                coroutineScope {
                    val response = async(Dispatchers.IO) { remote.image(ticket) }
                    val exchange = checkNotNull(requests.poll(5, TimeUnit.SECONDS))
                    exchange.use {
                        assertEquals("GET", it.requestMethod)
                        assertEquals(
                            "/api/v1/works/${work.value}/reader/44444444-4444-4444-8444-444444444444" +
                                "/images/019b8000-0000-7000-8000-000000000001/content",
                            it.requestURI.toString(),
                        )
                        assertEquals(listOf("image/webp"), it.requestHeaders["Accept"])
                        assertTrue(it.requestHeaders.getFirst("Cache-Control").contains("no-store"))
                        for (name in listOf("Authorization", "Cookie", "If-None-Match", "If-Modified-Since")) {
                            assertTrue(name !in it.requestHeaders, name)
                        }
                        it.responseHeaders.add("Content-Type", mime)
                        it.responseHeaders.add("ETag", "\"old\"")
                        it.responseHeaders.add("Location", "/elsewhere.webp")
                        it.sendResponseHeaders(code, if (code == 304 || body.isEmpty()) -1 else length)
                        // The client may hang up on a file that is too large.
                        runCatching { if (code != 304 && body.isNotEmpty()) it.responseBody.write(body) }
                    }
                    response.await()
                }
            repeat(2) { assertTrue(assertIs<ReaderImageAnswer.Loaded>(answer()).bytes.contentEquals(file)) }
            for (code in listOf(401, 403, 404, 410)) assertEquals(ReaderImageAnswer.Refused, answer(code = code), "$code")
            for (code in listOf(302, 304, 429, 500, 503)) assertEquals(ReaderImageAnswer.Failed, answer(code = code), "$code")
            assertEquals(ReaderImageAnswer.Failed, answer(mime = "text/html"))
            assertEquals(ReaderImageAnswer.Failed, answer(body = file.copyOf(file.size - 1)))
            assertEquals(ReaderImageAnswer.Failed, answer(body = SamplePictures.losslessAlpha), "another picture's file")
            // Declared and undeclared (chunked) lengths past the limit.
            val huge = ByteArray(READER_IMAGE_MAX_BYTES + 1)
            assertEquals(ReaderImageAnswer.Failed, answer(body = huge))
            assertEquals(ReaderImageAnswer.Failed, answer(body = huge, length = 0))
            assertTrue(requests.isEmpty())
        } finally {
            remote.close()
            server.stop(0)
        }
    }

    @Test
    fun aSlowPictureOutlivesTheTextLimitAndCancellationHangsUp() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        server.executor = Executors.newCachedThreadPool()
        val file = SamplePictures.portrait
        val started = CompletableDeferred<Unit>()
        val hungUp = CompletableDeferred<Unit>()
        var stall = false
        server.createContext("/") { exchange ->
            exchange.responseHeaders.add("Content-Type", "image/webp")
            if (stall) {
                exchange.sendResponseHeaders(200, 0)
                started.complete(Unit)
                try {
                    while (true) {
                        exchange.responseBody.write(0)
                        exchange.responseBody.flush()
                        Thread.sleep(20)
                    }
                } catch (_: IOException) {
                    hungUp.complete(Unit)
                }
            } else {
                exchange.use {
                    it.sendResponseHeaders(200, file.size.toLong())
                    for (part in file.toList().chunked(file.size / 4)) {
                        it.responseBody.write(part.toByteArray())
                        it.responseBody.flush()
                        Thread.sleep(200)
                    }
                }
            }
        }
        server.start()
        // The whole-request limit of the text is shorter than this picture takes.
        val remote = ReaderRemote("http://127.0.0.1:${server.address.port}", readerClient(500))
        try {
            withTimeout(10_000) {
                assertIs<ReaderImageAnswer.Loaded>(remote.image(ticket))
                stall = true
                val flight = async { remote.image(ticket) }
                started.await()
                flight.cancel()
                assertFailsWith<CancellationException> { flight.await() }
                hungUp.await()
            }
        } finally {
            remote.close()
            server.stop(0)
            (server.executor as ExecutorService).shutdownNow()
        }
    }
}
