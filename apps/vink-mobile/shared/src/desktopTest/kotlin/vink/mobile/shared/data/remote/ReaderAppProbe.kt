package vink.mobile.shared.data.remote

import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.product.publication.v1.ReaderResponse

internal object ReaderAppSmokeOrigin {
    const val ENV_NAME: String = "VINK_READER_SMOKE_ORIGIN"
    private val LOOPBACK_HTTP = Regex("^http://127[.]0[.]0[.]1:([1-9][0-9]{0,4})$")

    /**
     * Validates that [raw] is a strict IPv4 loopback origin (`http://127.0.0.1:<port>`) without
     * path, query, fragment or credentials before any HTTP request or mutation runs.
     */
    fun requireLoopbackOrigin(raw: String): String {
        val match = LOOPBACK_HTTP.matchEntire(raw)
            ?: throw IllegalArgumentException(
                "Refusing non-loopback or malformed $ENV_NAME='$raw'; expected http://127.0.0.1:<1..65535>",
            )
        val port = match.groupValues[1].toIntOrNull()
        require(port != null && port in 1..65535) {
            "Refusing out-of-range port in $ENV_NAME='$raw'; expected 1..65535"
        }
        return raw
    }

    /** Returns `null` only when [ENV_NAME] is unset; rejects empty or non-loopback values loudly. */
    fun resolveFromEnv(raw: String? = System.getenv(ENV_NAME)): String? {
        if (raw == null) return null
        return requireLoopbackOrigin(raw)
    }
}

internal data class ProbedPublishedSeed(
    val workId: WorkId,
    val revisionId: RevisionId,
    val title: String,
    val authorDisplayName: String,
    val format: DocumentFormat,
    val source: String,
    val expectedVisibleLines: List<String>,
    val forbiddenDraftLine: String,
    val contentType: String,
)

internal data class ProbedHiddenResult(
    val workId: WorkId,
    val contentType: String,
    val cacheControl: String,
)

/**
 * Independent HTTP/Protobuf probe for the live Vink App Reader smoke test (`#1060`, `#1184`).
 * Lives in `vink.mobile.shared.data.remote` so generated Wire messages and `java.net.http` stay
 * behind the `:shared` data boundary.
 */
internal class ReaderAppProbe(origin: String, private val work: WorkId) {
    val validatedOrigin: String = ReaderAppSmokeOrigin.requireLoopbackOrigin(origin)
    private val url = "$validatedOrigin/api/v1/works/${work.value}"
    private val http: HttpClient = HttpClient.newBuilder()
        .connectTimeout(Duration.ofSeconds(5))
        .followRedirects(HttpClient.Redirect.NEVER)
        .build()

    var getReaderCalls: Int = 0
        private set
    var setPrivateCalls: Int = 0
        private set
    var seedVerified: Boolean = false
        private set

    private fun request(path: String): HttpRequest.Builder =
        HttpRequest.newBuilder(URI.create("$url/$path"))
            .timeout(Duration.ofSeconds(5))

    private fun getReader(expectHidden: Boolean): Pair<ReaderResponse, HttpResponse<ByteArray>> {
        val get = request("reader")
            .header("Accept", "application/protobuf")
            .header("Cache-Control", "no-cache, no-store")
            .GET()
            .build()
        val response = http.send(get, HttpResponse.BodyHandlers.ofByteArray())
        getReaderCalls++
        assertEquals(
            200,
            response.statusCode(),
            "Independent probe GET $url/reader expected HTTP 200, got ${response.statusCode()}",
        )
        val rawContentType = response.headers().firstValue("Content-Type").orElse("")
        val mime = rawContentType.substringBefore(';').trim()
        assertTrue(
            mime.equals("application/protobuf", ignoreCase = true),
            "Independent probe GET $url/reader expected Content-Type application/protobuf, got '$rawContentType'",
        )
        if (expectHidden) {
            val cacheHeaders = response.headers().allValues("Cache-Control")
            val directives = cacheHeaders
                .flatMap { it.split(',') }
                .map { it.trim().lowercase() }
            assertTrue(
                "no-store" in directives,
                "Independent probe GET $url/reader (Hidden) expected Cache-Control containing no-store, got $cacheHeaders",
            )
        }
        return ReaderResponse.ADAPTER.decode(response.body()) to response
    }

    /**
     * Verifies the fresh `dev-seed` published sample work via independent HTTP GET before any
     * mutating call is permitted.
     */
    fun verifyPublishedSeed(): ProbedPublishedSeed {
        val (reply, response) = getReader(expectHidden = false)
        val published = assertNotNull(
            reply.published,
            "Seed mismatch before write: GET $url/reader is not Published " +
                "(hidden=${reply.hidden != null}, author_deleted=${reply.author_deleted != null}, " +
                "review_withdrawn=${reply.review_withdrawn != null}). " +
                "Start from a fresh disposable PostgreSQL database with migrate + dev-seed.",
        )
        assertEquals(
            work.value,
            published.work_id,
            "Seed mismatch before write: unexpected published.work_id '${published.work_id}'",
        )
        assertEquals(
            EXPECTED_SAMPLE_REVISION.value,
            published.revision_id,
            "Seed mismatch before write: unexpected published.revision_id '${published.revision_id}'",
        )
        assertEquals(
            EXPECTED_SAMPLE_TITLE,
            published.title,
            "Seed mismatch before write: unexpected published.title '${published.title}'",
        )
        assertEquals(
            EXPECTED_SAMPLE_AUTHOR,
            published.author_display_name,
            "Seed mismatch before write: unexpected published.author_display_name '${published.author_display_name}'",
        )
        val document = assertNotNull(
            published.document,
            "Seed mismatch before write: published.document is missing",
        )
        assertEquals(
            "markdown",
            document.format,
            "Seed mismatch before write: expected markdown document format, got '${document.format}'",
        )
        val source = document.source
        for (line in EXPECTED_VISIBLE_LINES) {
            assertTrue(
                source.contains(line),
                "Seed mismatch before write: published source misses expected line '$line'",
            )
        }
        assertFalse(
            source.contains(EXPECTED_DRAFT_ONLY_LINE),
            "Seed mismatch before write: published source unexpectedly contains private draft line",
        )
        seedVerified = true
        return ProbedPublishedSeed(
            workId = work,
            revisionId = EXPECTED_SAMPLE_REVISION,
            title = published.title,
            authorDisplayName = published.author_display_name,
            format = DocumentFormat.Markdown,
            source = source,
            expectedVisibleLines = EXPECTED_VISIBLE_LINES,
            forbiddenDraftLine = EXPECTED_DRAFT_ONLY_LINE,
            contentType = response.headers().firstValue("Content-Type").orElse(""),
        )
    }

    /**
     * Calls `POST …/publication/set-private` exactly once after [verifyPublishedSeed], then
     * verifies via independent HTTP GET that Reader returns HTTP 200 Hidden + `no-store`.
     */
    fun hideAndVerifyHidden(): ProbedHiddenResult {
        check(seedVerified) {
            "Refusing set-private before verifyPublishedSeed() succeeds on $validatedOrigin"
        }
        check(setPrivateCalls == 0) {
            "Refusing duplicate set-private call on $validatedOrigin (already called $setPrivateCalls time)"
        }
        val command = """{"command_key":"0192f3a1-0000-4000-8000-00000000a003","expected_generation":2}"""
        val post = request("publication/set-private")
            .header("Origin", validatedOrigin)
            .header("Content-Type", "application/json")
            .POST(HttpRequest.BodyPublishers.ofString(command))
            .build()
        val reply = http.send(post, HttpResponse.BodyHandlers.ofString())
        setPrivateCalls++
        assertEquals(
            200,
            reply.statusCode(),
            "POST $url/publication/set-private expected HTTP 200, got ${reply.statusCode()}: ${reply.body()}",
        )
        return verifyHidden()
    }

    /** Read-only independent HTTP check confirming HTTP 200 Hidden + Protobuf + `no-store`. */
    fun verifyHidden(): ProbedHiddenResult {
        val (reply, response) = getReader(expectHidden = true)
        assertNull(reply.published, "Expected Hidden response to omit published arm")
        val hidden = assertNotNull(reply.hidden, "Expected Hidden arm in ReaderResponse after set-private")
        assertEquals(work.value, hidden.work_id, "Hidden work_id mismatch")
        return ProbedHiddenResult(
            workId = work,
            contentType = response.headers().firstValue("Content-Type").orElse(""),
            cacheControl = response.headers().allValues("Cache-Control").joinToString(", "),
        )
    }

    companion object {
        val EXPECTED_SAMPLE_WORK: WorkId = WorkId("33333333-3333-4333-8333-333333333333")
        val EXPECTED_SAMPLE_REVISION: RevisionId = RevisionId("44444444-4444-4444-8444-444444444444")
        const val EXPECTED_SAMPLE_TITLE: String = "[Mẫu] Mưa trên phố cũ"
        const val EXPECTED_SAMPLE_AUTHOR: String = "Tác giả mẫu (dữ liệu phát triển)"
        const val EXPECTED_DRAFT_ONLY_LINE: String = "Khổ đang viết dở — chưa công khai."
        val EXPECTED_VISIBLE_LINES: List<String> = listOf(
            "Phố cũ mưa giăng sợi mỏng,",
            "mái ngói rêu xanh lặng thầm.",
            "Mực loang trên trang giấy trắng,",
            "đã theo mưa về rất lâu.",
        )
    }
}
