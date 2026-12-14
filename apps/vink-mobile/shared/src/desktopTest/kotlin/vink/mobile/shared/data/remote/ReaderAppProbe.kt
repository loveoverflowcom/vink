package vink.mobile.shared.data.remote

import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue
import vink.mobile.core.WorkId
import vink.product.publication.v1.ReaderResponse

internal class ReaderAppProbe(private val origin: String, private val work: WorkId) {
    private val url = "$origin/api/v1/works/${work.value}"
    private val http = HttpClient.newHttpClient()
    private fun request(path: String) = HttpRequest.newBuilder(URI.create("$url/$path"))
        .timeout(Duration.ofSeconds(5))

    private fun probe(hidden: Boolean): ReaderResponse {
        val get = request("reader").header("Accept", "application/protobuf").build()
        val response = http.send(get, HttpResponse.BodyHandlers.ofByteArray())
        assertEquals(200, response.statusCode())
        assertEquals("application/protobuf", response.headers().firstValue("Content-Type").get().substringBefore(';'))
        if (hidden) assertTrue(response.headers().firstValue("Cache-Control").get().contains("no-store"))
        return ReaderResponse.ADAPTER.decode(response.body())
    }

    fun publishedSource(): String {
        val published = assertNotNull(probe(false).published)
        assertEquals("[Mẫu] Mưa trên phố cũ", published.title)
        assertEquals("44444444-4444-4444-8444-444444444444", published.revision_id)
        return assertNotNull(published.document).source
    }

    fun hideAndCheck() {
        val command = """{"command_key":"0192f3a1-0000-4000-8000-00000000a003","expected_generation":2}"""
        val post = request("publication/set-private").header("Origin", origin)
            .header("Content-Type", "application/json")
            .POST(HttpRequest.BodyPublishers.ofString(command)).build()
        val reply = http.send(post, HttpResponse.BodyHandlers.ofString())
        assertEquals(200, reply.statusCode(), reply.body())
        assertEquals(work.value, assertNotNull(probe(true).hidden).work_id)
    }
}
