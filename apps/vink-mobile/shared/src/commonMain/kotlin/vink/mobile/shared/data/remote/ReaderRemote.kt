package vink.mobile.shared.data.remote

import io.ktor.client.HttpClient
import io.ktor.client.HttpClientConfig
import io.ktor.client.plugins.HttpTimeout
import io.ktor.client.request.accept
import io.ktor.client.request.header
import io.ktor.client.request.prepareGet
import io.ktor.client.statement.bodyAsBytes
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.URLProtocol
import io.ktor.http.Url
import io.ktor.http.appendPathSegments
import io.ktor.http.takeFrom
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.io.IOException
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.data.decodeReader

internal expect fun readerClient(timeoutMillis: Long = 15_000): HttpClient

internal fun HttpClientConfig<*>.publicReads(timeoutMillis: Long) {
    followRedirects = false
    expectSuccess = false
    install(HttpTimeout) { requestTimeoutMillis = timeoutMillis }
}

private val protobuf = ContentType("application", "protobuf")

/** Inject a dedicated anonymous client. Ownership transfers to this mount. */
internal class ReaderRemote(baseUrl: String, client: HttpClient? = null) {
    private val base = Url(baseUrl).also {
        require(it.protocol == URLProtocol.HTTP || it.protocol == URLProtocol.HTTPS)
        require(it.host.isNotEmpty() && it.user == null && it.password == null)
        require(it.parameters.isEmpty() && it.fragment.isEmpty())
    }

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
                    200 -> {
                        val mime = response.headers[HttpHeaders.ContentType]?.substringBefore(';')?.trim()
                        if (mime.equals(protobuf.toString(), ignoreCase = true)) {
                            decodeReader(work, response.bodyAsBytes())
                        } else ReadFailure.Unreadable
                    }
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
}
