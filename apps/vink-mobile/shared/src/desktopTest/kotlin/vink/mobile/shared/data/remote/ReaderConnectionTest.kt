package vink.mobile.shared.data.remote

import java.io.File
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderOutcome

class ReaderConnectionTest {
    private val work = WorkId("33333333-3333-4333-8333-333333333333")

    @Test
    fun readAfterTheServerClosesAnIdleConnectionReachesTheServer() = runBlocking {
        KeepAliveServer().use { server ->
            val remote = ReaderRemote(server.baseUrl, readerClient(3000))
            try {
                assertIs<ReaderOutcome.Published>(remote.read(work))
                server.awaitClosedConnection()
                assertIs<ReaderOutcome.Published>(remote.read(work))
                assertEquals(2, server.requests.size)
            } finally {
                remote.close()
            }
        }
    }

    @Test
    fun requestReceivedThenDroppedIsNotSentAgain() = runBlocking {
        KeepAliveServer().use { server ->
            val remote = ReaderRemote(server.baseUrl, readerClient(3000))
            try {
                assertIs<ReaderOutcome.Published>(remote.read(work))
                // A connection that already answered once is the case a client may retry silently.
                server.dropRequests = true
                assertEquals(ReadFailure.Unavailable, remote.read(work))
                assertEquals(2, server.requests.size)
            } finally {
                remote.close()
            }
        }
    }
}

/** HTTP/1.1 loopback that closes a connection after one idle second, without `Connection: close`. */
private class KeepAliveServer : AutoCloseable {
    private val body = File(System.getProperty("vink.readerFixtures"), "reader.published.pb").readBytes()
    private val listener = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    private val closed = Semaphore(0)
    val baseUrl = "http://127.0.0.1:${listener.localPort}"
    val requests = LinkedBlockingQueue<String>()

    @Volatile
    var dropRequests = false

    init {
        thread(isDaemon = true) {
            while (true) {
                val socket = try {
                    listener.accept()
                } catch (_: IOException) {
                    break
                }
                thread(isDaemon = true) {
                    try {
                        socket.use(::serve)
                    } finally {
                        closed.release()
                    }
                }
            }
        }
    }

    private fun serve(socket: Socket) {
        socket.soTimeout = 1_000
        val input = socket.getInputStream().bufferedReader(Charsets.US_ASCII)
        while (true) {
            val request = try {
                input.readLine()
            } catch (_: SocketTimeoutException) {
                null
            } ?: return
            while (!input.readLine().isNullOrEmpty()) { /* headers */ }
            requests.add(request)
            if (dropRequests) return
            val head = "HTTP/1.1 200 OK\r\nContent-Type: application/protobuf\r\nContent-Length: ${body.size}\r\n\r\n"
            socket.getOutputStream().apply {
                write(head.toByteArray(Charsets.US_ASCII) + body)
                flush()
            }
        }
    }

    fun awaitClosedConnection() = assertTrue(closed.tryAcquire(5, TimeUnit.SECONDS))

    override fun close() = listener.close()
}
