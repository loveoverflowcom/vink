package vink.mobile.shared.data.remote

import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import okhttp3.CookieJar

internal actual fun readerClient(timeoutMillis: Long): HttpClient = HttpClient(OkHttp) {
    publicReads(timeoutMillis)
    engine {
        config {
            cache(null)
            cookieJar(CookieJar.NO_COOKIES)
            retryOnConnectionFailure(false)
        }
    }
}
