package vink.mobile.shared.data.remote

import com.sun.net.httpserver.HttpServer
import java.io.File
import java.net.InetSocketAddress
import java.util.concurrent.LinkedBlockingQueue

/** Desktop-only App stand-in. Serve the contract fixtures over a real loopback connection. */
internal class ReaderLinkServer : AutoCloseable {
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    val baseUrl = "http://127.0.0.1:${server.address.port}"
    val requests = LinkedBlockingQueue<String>()

    init {
        fun fixture(name: String) =
            File(System.getProperty("vink.readerFixtures"), "reader.$name.pb").readBytes()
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
    }

    override fun close() = server.stop(0)
}
