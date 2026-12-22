package vink.mobile.shared.data.remote

import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import java.util.concurrent.TimeUnit
import okhttp3.ConnectionPool
import okhttp3.CookieJar

internal actual fun readerClient(timeoutMillis: Long): HttpClient = HttpClient(OkHttp) {
    publicReads(timeoutMillis)
    engine {
        config {
            cache(null)
            cookieJar(CookieJar.NO_COOKIES)
            // The server may close an idle connection first, and OkHttp does not check it before a GET.
            // Keep none: a transparent retry could resend a request the server already received.
            connectionPool(ConnectionPool(0, 1, TimeUnit.SECONDS))
            retryOnConnectionFailure(false)
        }
    }
}
