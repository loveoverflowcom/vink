package vink.mobile.shared.data.remote

import io.ktor.client.HttpClient
import io.ktor.client.HttpClientConfig
import io.ktor.client.plugins.HttpTimeout
import io.ktor.client.plugins.timeout
import io.ktor.client.request.accept
import io.ktor.client.request.header
import io.ktor.client.request.prepareGet
import io.ktor.client.statement.HttpResponse
import io.ktor.client.statement.bodyAsBytes
import io.ktor.client.statement.bodyAsChannel
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.URLParserException
import io.ktor.http.URLProtocol
import io.ktor.http.Url
import io.ktor.http.appendPathSegments
import io.ktor.http.contentLength
import io.ktor.http.takeFrom
import io.ktor.utils.io.readBuffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.io.IOException
import kotlinx.io.readByteArray
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderImageAnswer
import vink.mobile.core.reader.ReaderImageTicket
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.data.READER_IMAGE_MAX_BYTES
import vink.mobile.shared.data.READER_IMAGE_MIME
import vink.mobile.shared.data.decodeReader
import vink.mobile.shared.data.isListedPicture

internal expect fun readerClient(timeoutMillis: Long = 15_000): HttpClient

internal fun HttpClientConfig<*>.publicReads(timeoutMillis: Long) {
    followRedirects = false
    expectSuccess = false
    install(HttpTimeout) { requestTimeoutMillis = timeoutMillis }
}

private val protobuf = ContentType("application", "protobuf")
private val webp = ContentType.parse(READER_IMAGE_MIME)

/** A picture may take longer than the text on a slow link, but a silent one stops at the usual limit. */
private const val IMAGE_TIMEOUT_MILLIS = 60_000L
private const val IMAGE_SILENCE_MILLIS = 15_000L

private fun HttpResponse.isOf(type: ContentType): Boolean =
    headers[HttpHeaders.ContentType]?.substringBefore(';')?.trim().equals(type.toString(), ignoreCase = true)

private fun readerBaseUrl(value: String): Url {
    val base = try {
        Url(value)
    } catch (_: URLParserException) {
        // Do not include the configured value (possibly containing credentials) in the error.
        throw IllegalArgumentException("Invalid Reader base URL")
    }
    // Ktor accepts relative references and may supply a default origin.
    require(base.protocol == URLProtocol.HTTP || base.protocol == URLProtocol.HTTPS)
    require(base.host.isNotEmpty() && base.user == null && base.password == null)
    require(value.startsWith("${base.protocol.name}://${base.host}", ignoreCase = true))
    require(value.none { it.isWhitespace() || it in "?#\\" })
    return base
}

/** Inject a dedicated anonymous client. Ownership transfers to this mount. */
internal class ReaderRemote(baseUrl: String, client: HttpClient? = null) {
    private val base = readerBaseUrl(baseUrl)
    private val transport = client ?: readerClient()
    fun close() = transport.close()

    suspend fun read(work: WorkId): ReaderResult {
        if (work.value == "." || work.value == "..") return ReadFailure.Unreadable
        return try {
            transport.prepareGet {
                url {
                    takeFrom(base)
                    appendPathSegments("api", "v1", "works", work.value, "reader", encodeSlash = true)
                }
                accept(protobuf)
                header(HttpHeaders.CacheControl, "no-cache, no-store")
            }.execute { response ->
                when (response.status.value) {
                    200 -> if (response.isOf(protobuf)) {
                        decodeReader(work, response.bodyAsBytes())
                    } else ReadFailure.Unreadable
                    404 -> ReadFailure.NotFound
                    in 500..599 -> ReadFailure.Unavailable
                    // No validators or stored representation. A raw 304 cannot authorize a replay.
                    else -> ReadFailure.Unreadable
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: IOException) {
            currentCoroutineContext().ensureActive()
            ReadFailure.Unavailable
        }
    }

    /**
     * One picture of one published revision. The address comes from the ticket alone, never from
     * the manuscript, and nothing is cached: the App checks the right again on every request.
     */
    suspend fun image(ticket: ReaderImageTicket): ReaderImageAnswer = try {
        transport.prepareGet {
            url {
                takeFrom(base)
                appendPathSegments(
                    "api", "v1", "works", ticket.work.value, "reader", ticket.revision.value,
                    "images", ticket.image.asset.value, "content",
                    encodeSlash = true,
                )
            }
            accept(webp)
            header(HttpHeaders.CacheControl, "no-cache, no-store")
            timeout {
                requestTimeoutMillis = IMAGE_TIMEOUT_MILLIS
                socketTimeoutMillis = IMAGE_SILENCE_MILLIS
            }
        }.execute { response ->
            when (response.status.value) {
                200 -> response.pictureOf(ticket)
                401, 403, 404, 410 -> ReaderImageAnswer.Refused
                else -> ReaderImageAnswer.Failed
            }
        }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: IOException) {
        currentCoroutineContext().ensureActive()
        ReaderImageAnswer.Failed
    }

    private suspend fun HttpResponse.pictureOf(ticket: ReaderImageTicket): ReaderImageAnswer {
        if (!isOf(webp) || (contentLength() ?: 0) > READER_IMAGE_MAX_BYTES) return ReaderImageAnswer.Failed
        // One byte past the limit is enough to refuse a body without a declared length.
        val bytes = bodyAsChannel().readBuffer(READER_IMAGE_MAX_BYTES + 1L).readByteArray()
        return if (isListedPicture(bytes, ticket.image)) ReaderImageAnswer.Loaded(bytes) else ReaderImageAnswer.Failed
    }
}
