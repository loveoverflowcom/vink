package vink.mobile.shared.testing

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.AvatarRef
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState

class ReaderDiagnosticSanitizerTest {
    companion object {
        const val MARKER_BODY = "SYNTHETIC_BODY_MANUSCRIPT_9F2A"
        const val MARKER_COOKIE = "SYNTHETIC_COOKIE_SID_8B4C"
        const val MARKER_TOKEN = "vink_SYNTHETIC_TOKEN_7D1E"
        const val MARKER_JWT = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJzeW50aGV0aWMifQ.SYNTHETIC_SIG_5A9B"
        const val MARKER_PRIVATE_URL = "https://internal.vink.invalid/me/drafts/42?token=$MARKER_TOKEN"
        const val MARKER_PRIVATE_PATH = "/desk/drafts/private-991?session=$MARKER_COOKIE"
    }

    @Test
    fun allowlistedDomainSummariesNeverEmitBodyTitleAuthorOrUrls() {
        val aliases = DiagnosticAliases()
        val work = WorkId("33333333-3333-4333-8333-333333333333")
        val rev = RevisionId("44444444-4444-4444-8444-444444444444")
        aliases.registerWorkAlias(work, "A")
        aliases.registerRevisionAlias(rev, "R1")

        val pub = Publication(
            workId = work,
            revisionId = rev,
            title = "Tiêu đề chứa $MARKER_BODY",
            authorDisplayName = "Tác giả $MARKER_COOKIE",
            author = AuthorProjection.Linked(
                PublicAuthorRef(
                    penName = "Bút danh $MARKER_TOKEN",
                    handle = "private-handle-$MARKER_COOKIE",
                    href = MARKER_PRIVATE_PATH,
                    avatar = AvatarRef("av1", MARKER_PRIVATE_URL, MARKER_PRIVATE_URL),
                    isModerator = true,
                ),
            ),
            publishedAtRfc3339 = "2026-12-20T00:00:00Z",
            document = Document(
                DocumentFormat.Markdown,
                "# Bí mật\n\n$MARKER_BODY\nCookie: session=$MARKER_COOKIE\n$MARKER_PRIVATE_URL",
            ),
            tags = listOf(PublicTag("t1", "form", "Tag $MARKER_BODY", "slug-$MARKER_TOKEN")),
            childTags = emptyList(),
        )
        val mounted = ReaderState.mount(work)
        val state = mounted.state.complete(mounted.load!!, ReaderOutcome.Published(pub))
        val summary = aliases.summarizeState(state)

        assertTrue(summary.contains("work=work#A"), summary)
        assertTrue(summary.contains("rev=rev#R1"), summary)
        assertTrue(summary.contains("format=Markdown"), summary)
        assertTrue(summary.contains("sourceChars=${pub.document.source.length}"), summary)
        assertNoSensitiveMarkers(summary)

        val withdrawnSummary = aliases.summarizeOutcome(
            ReaderOutcome.ReviewWithdrawn(work, "Tên $MARKER_BODY $MARKER_TOKEN"),
        )
        assertTrue(withdrawnSummary.contains("hasAuthorName=true"), withdrawnSummary)
        assertNoSensitiveMarkers(withdrawnSummary)
    }

    @Test
    fun sanitizeTextAndThrowableRedactBodyCookiesTokensPrivateUrlsAndWireDumps() {
        val rawException = IllegalStateException(
            "Failed GET $MARKER_PRIVATE_URL with Cookie: vink_session=$MARKER_COOKIE; " +
                "Authorization: Bearer $MARKER_JWT and path $MARKER_PRIVATE_PATH",
            RuntimeException(
                "Wire payload ReaderResponse{published=Publication{work_id=1, title=$MARKER_BODY, " +
                    "document=Document{format=markdown, source=$MARKER_BODY $MARKER_PRIVATE_URL}}} " +
                    "and core Document(format=Markdown, source=$MARKER_BODY)",
            ),
        )

        val error = ReaderDiagnosticSanitizer.assertionError(
            message = "check failed on $MARKER_PRIVATE_URL with token=$MARKER_TOKEN\n" +
                "Semantics of the node:\nNode #1 Text = [$MARKER_BODY, $MARKER_COOKIE]",
            cause = rawException,
        )

        val fullReport = buildString {
            appendLine(error.message)
            appendLine(error.cause?.message)
        }
        assertNoSensitiveMarkers(fullReport)
        assertNull(error.cause?.cause, "Sanitized cause must never retain unsanitized nested cause")
        assertTrue(fullReport.contains("<redacted-url>"), fullReport)
        assertTrue(fullReport.contains("<redacted-cookie>"), fullReport)
        assertTrue(fullReport.contains("<redacted-token>"), fullReport)
        assertTrue(fullReport.contains("<redacted-wire-message>"), fullReport)
        assertTrue(fullReport.contains("[compose-raw-tree-omitted]"), fullReport)
    }

    @Test
    fun formatUiTextAllowsStaticReaderChromeAndRedactsUnknownText() {
        assertTrue(ReaderDiagnosticSanitizer.formatUiText("Làm mới") == "\"Làm mới\"")
        assertTrue(ReaderDiagnosticSanitizer.formatUiText("Tạm thời chưa đọc được nội dung.").contains("Tạm thời"))

        val redactedBody = ReaderDiagnosticSanitizer.formatUiText("Đoạn văn chứa $MARKER_BODY và $MARKER_TOKEN")
        assertTrue(redactedBody.startsWith("<redacted-text len="), redactedBody)
        assertNoSensitiveMarkers(redactedBody)
    }

    private fun assertNoSensitiveMarkers(output: String) {
        for (marker in listOf(
            MARKER_BODY,
            MARKER_COOKIE,
            MARKER_TOKEN,
            MARKER_JWT,
            MARKER_PRIVATE_URL,
            MARKER_PRIVATE_PATH,
        )) {
            assertFalse(output.contains(marker), "Sensitive marker leaked into diagnostic output")
        }
    }
}
