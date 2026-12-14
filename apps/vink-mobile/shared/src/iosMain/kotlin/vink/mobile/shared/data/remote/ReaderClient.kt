package vink.mobile.shared.data.remote

import io.ktor.client.HttpClient
import io.ktor.client.engine.darwin.Darwin
import platform.Foundation.NSURLRequestReloadIgnoringLocalCacheData

internal actual fun readerClient(timeoutMillis: Long): HttpClient = HttpClient(Darwin) {
    publicReads(timeoutMillis)
    engine {
        configureSession {
            URLCache = null
            URLCredentialStorage = null
            HTTPCookieStorage = null
            HTTPShouldSetCookies = false
            requestCachePolicy = NSURLRequestReloadIgnoringLocalCacheData
        }
    }
}
