package vink.mobile.shared.data

import kotlin.test.Test
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import okio.ByteString.Companion.encodeUtf8
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReadFailure
import vink.mobile.shared.testing.ReaderDiagnosticSanitizer
import vink.mobile.shared.testing.ReaderDiagnosticSanitizerTest
import vink.product.common.v1.AuthorProjection as WireAuthor
import vink.product.common.v1.AvatarRef as WireAvatar
import vink.product.common.v1.PublicAuthorRef as WireRef
import vink.product.common.v1.PublicTag as WireTag
import vink.product.publication.v1.Publication as WirePublication
import vink.product.publication.v1.ReaderResponse
import vink.product.writing.v1.Document as WireDocument

class ReaderWireDiagnosticsTest {
    private val work = WorkId("33333333-3333-4333-8333-333333333333")

    @Test
    fun wireSummaryAndDecoderFailureNeverLeakDocumentSourceCookiesTokensOrPrivateUrls() {
        val sensitiveResponse = ReaderResponse(
            published = WirePublication(
                work_id = work.value,
                revision_id = "44444444-4444-4444-8444-444444444444",
                title = "Tiêu đề ${ReaderDiagnosticSanitizerTest.MARKER_BODY}",
                author_display_name = "Tác giả ${ReaderDiagnosticSanitizerTest.MARKER_COOKIE}",
                author = WireAuthor(
                    linked = WireRef(
                        pen_name = "Bút danh ${ReaderDiagnosticSanitizerTest.MARKER_TOKEN}",
                        handle = "handle-${ReaderDiagnosticSanitizerTest.MARKER_COOKIE}",
                        href = ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_PATH,
                        avatar = WireAvatar(
                            id = "av1",
                            url_128 = ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
                            url_256 = ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
                        ),
                        is_moderator = true,
                    ),
                ),
                published_at_rfc3339 = "2026-12-20T08:00:00Z",
                document = WireDocument(
                    format = "markdown",
                    source = "# Mật\n\n${ReaderDiagnosticSanitizerTest.MARKER_BODY}\n" +
                        "Cookie: sid=${ReaderDiagnosticSanitizerTest.MARKER_COOKIE}\n" +
                        "Authorization: Bearer ${ReaderDiagnosticSanitizerTest.MARKER_JWT}\n" +
                        ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
                ),
                tags = listOf(
                    WireTag(
                        tag_id = "t1",
                        facet = "form",
                        label = "Tag ${ReaderDiagnosticSanitizerTest.MARKER_TOKEN}",
                        slug = "slug-${ReaderDiagnosticSanitizerTest.MARKER_COOKIE}",
                    ),
                ),
                unknownFields = "extra-${ReaderDiagnosticSanitizerTest.MARKER_BODY}".encodeUtf8(),
            ),
        )

        // Negative control: raw Wire toString() DOES expose Document.source and sensitive fields.
        val rawWireString = sensitiveResponse.toString()
        assertTrue(rawWireString.contains(ReaderDiagnosticSanitizerTest.MARKER_BODY))
        assertTrue(rawWireString.contains(ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL))

        // Allowlisted Wire summary reports structure without leaking any sensitive markers.
        val summary = ReaderWireDiagnostics.summarizeResponse(sensitiveResponse, expectedWork = work)
        assertTrue(summary.contains("arm=published"), summary)
        assertTrue(summary.contains("workMatchesExpected=true"), summary)
        assertTrue(summary.contains("format=markdown"), summary)
        assertTrue(summary.contains("sourceChars="), summary)
        assertTrue(summary.contains("unknownFieldBytes="), summary)
        assertNoSensitiveMarkers(summary)

        // Decoder failure helper also stays completely sanitized.
        val decoded = decodeReader(work, ReaderResponse.ADAPTER.encode(sensitiveResponse))
        val failure = assertFailsWith<AssertionError> {
            ReaderWireDiagnostics.assertDecodedReader(
                caseName = "wireSanitizationControl",
                expected = ReadFailure.NotFound,
                actual = decoded,
                wireResponse = sensitiveResponse,
                expectedWork = work,
            )
        }
        val msg = failure.message.orEmpty()
        assertTrue(msg.contains("[ReaderDecoder failure] case=wireSanitizationControl"), msg)
        assertTrue(msg.contains("wire: WireReaderResponse(arm=published"), msg)
        assertNoSensitiveMarkers(msg)

        // Fallback sanitizer also strips raw Wire toString() if embedded inside a third-party exception.
        val sanitizedRaw = ReaderDiagnosticSanitizer.sanitizeText("Unexpected message: $rawWireString")
        assertTrue(sanitizedRaw.contains("<redacted-wire-message>"), sanitizedRaw)
        assertNoSensitiveMarkers(sanitizedRaw)
    }

    private fun assertNoSensitiveMarkers(output: String) {
        for (marker in listOf(
            ReaderDiagnosticSanitizerTest.MARKER_BODY,
            ReaderDiagnosticSanitizerTest.MARKER_COOKIE,
            ReaderDiagnosticSanitizerTest.MARKER_TOKEN,
            ReaderDiagnosticSanitizerTest.MARKER_JWT,
            ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_URL,
            ReaderDiagnosticSanitizerTest.MARKER_PRIVATE_PATH,
        )) {
            assertFalse(output.contains(marker), "Sensitive marker leaked into Wire diagnostic output")
        }
    }
}
