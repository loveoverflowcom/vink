package vink.mobile.shared.data.remote

import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import vink.product.publication.v1.Publication as WirePublication
import vink.product.publication.v1.ReaderResponse
import vink.product.publication.v1.ReaderWork
import vink.product.writing.v1.Document as WireDocument

internal enum class ReaderSmokeLoopbackMode {
    PublishedThenHidden,
    PublishedThenPendingUpdateThenHidden,
    AlreadyHidden,
    WrongRevision,
    WrongTitle,
    WrongMime,
    HiddenMissingNoStore,
}

/**
 * Deterministic loopback stand-in for non-opt-in contract & guard tests of the Reader smoke
 * harness. Uses genuine Wire-encoded [ReaderResponse] bytes matching `dev_seed.rs` without
 * touching any external service or database.
 */
internal class ReaderSmokeLoopbackServer(
    private val mode: ReaderSmokeLoopbackMode = ReaderSmokeLoopbackMode.PublishedThenHidden,
    private val readDelayMillis: Long = 0L,
) : AutoCloseable {
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    val origin: String = "http://127.0.0.1:${server.address.port}"

    private val hidden = AtomicBoolean(mode == ReaderSmokeLoopbackMode.AlreadyHidden)
    private val pendingUpdateReady = AtomicBoolean(false)
    private val getCounter = AtomicInteger(0)
    private val setPrivateCounter = AtomicInteger(0)

    val getReaderCalls: Int get() = getCounter.get()
    val setPrivateCalls: Int get() = setPrivateCounter.get()

    fun publishSecondRevisionForPendingUpdate() {
        pendingUpdateReady.set(true)
    }

    init {
        val workId = ReaderAppProbe.EXPECTED_SAMPLE_WORK.value
        val readerPath = "/api/v1/works/$workId/reader"
        val setPrivatePath = "/api/v1/works/$workId/publication/set-private"

        val rev1Bytes = ReaderResponse.ADAPTER.encode(
            ReaderResponse(
                published = WirePublication(
                    work_id = workId,
                    revision_id = if (mode == ReaderSmokeLoopbackMode.WrongRevision) {
                        "55555555-5555-4555-8555-555555555555"
                    } else {
                        ReaderAppProbe.EXPECTED_SAMPLE_REVISION.value
                    },
                    title = if (mode == ReaderSmokeLoopbackMode.WrongTitle) {
                        "[Mẫu] Tiêu đề khác"
                    } else {
                        ReaderAppProbe.EXPECTED_SAMPLE_TITLE
                    },
                    author_display_name = ReaderAppProbe.EXPECTED_SAMPLE_AUTHOR,
                    published_at_rfc3339 = "2026-12-20T00:00:00Z",
                    document = WireDocument(
                        format = "markdown",
                        source = SAMPLE_MARKDOWN_SOURCE,
                    ),
                ),
            ),
        )
        val rev2Bytes = ReaderResponse.ADAPTER.encode(
            ReaderResponse(
                published = WirePublication(
                    work_id = workId,
                    revision_id = SECOND_REVISION_ID,
                    title = SECOND_REVISION_TITLE,
                    author_display_name = ReaderAppProbe.EXPECTED_SAMPLE_AUTHOR,
                    published_at_rfc3339 = "2026-12-20T00:05:00Z",
                    document = WireDocument(
                        format = "markdown",
                        source = "# $SECOND_REVISION_TITLE\n\n$SECOND_REVISION_LINE",
                    ),
                ),
            ),
        )
        val hiddenBytes = ReaderResponse.ADAPTER.encode(
            ReaderResponse(hidden = ReaderWork(work_id = workId)),
        )

        server.createContext("/") { exchange ->
            exchange.use { ex ->
                when {
                    ex.requestMethod == "GET" && ex.requestURI.path == readerPath -> {
                        if (readDelayMillis > 0L) Thread.sleep(readDelayMillis)
                        getCounter.incrementAndGet()
                        val isHidden = hidden.get()
                        val body = when {
                            isHidden -> hiddenBytes
                            mode == ReaderSmokeLoopbackMode.PublishedThenPendingUpdateThenHidden &&
                                pendingUpdateReady.get() -> rev2Bytes
                            else -> rev1Bytes
                        }
                        val contentType = if (mode == ReaderSmokeLoopbackMode.WrongMime) {
                            "application/json"
                        } else {
                            "application/protobuf"
                        }
                        ex.responseHeaders.add("Content-Type", contentType)
                        if (isHidden) {
                            if (mode != ReaderSmokeLoopbackMode.HiddenMissingNoStore) {
                                ex.responseHeaders.add("Cache-Control", "no-store")
                            }
                        } else {
                            ex.responseHeaders.add("Cache-Control", "private, no-cache")
                        }
                        ex.sendResponseHeaders(200, body.size.toLong())
                        ex.responseBody.write(body)
                    }

                    ex.requestMethod == "POST" && ex.requestURI.path == setPrivatePath -> {
                        setPrivateCounter.incrementAndGet()
                        hidden.set(true)
                        val ack = """{"status":"ok"}""".encodeToByteArray()
                        ex.responseHeaders.add("Content-Type", "application/json")
                        ex.responseHeaders.add("Cache-Control", "no-store")
                        ex.sendResponseHeaders(200, ack.size.toLong())
                        ex.responseBody.write(ack)
                    }

                    else -> {
                        ex.sendResponseHeaders(404, -1)
                    }
                }
            }
        }
        server.start()
    }

    override fun close() = server.stop(0)

    companion object {
        const val SECOND_REVISION_ID: String = "55555555-5555-4555-8555-555555555555"
        const val SECOND_REVISION_TITLE: String = "[Mẫu] Mưa trên phố cũ (bản cập nhật chờ)"
        const val SECOND_REVISION_LINE: String = "Khổ mới chưa bấm xem trước khi tác giả ẩn bài."

        private val SAMPLE_MARKDOWN_SOURCE: String = buildString {
            append("# ")
            append(ReaderAppProbe.EXPECTED_SAMPLE_TITLE)
            append("\n\n")
            append("Phố cũ mưa giăng sợi mỏng,\n")
            append("mái ngói rêu xanh lặng thầm.\n")
            append("Ai để quên chiếc ô vàng\n")
            append("bên hiên quán nước ven sông.\n\n")
            append("Mực loang trên trang giấy trắng,\n")
            append("chữ nghiêng như gió qua cầu.\n")
            append("Câu thơ chưa kịp đặt tên\n")
            append("&#32;&#32;&#32;&#32;đã theo mưa về rất lâu.")
        }
    }
}
