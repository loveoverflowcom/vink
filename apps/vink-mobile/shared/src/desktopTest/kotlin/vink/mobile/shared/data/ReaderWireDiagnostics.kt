package vink.mobile.shared.data

import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.testing.DiagnosticAliases
import vink.mobile.shared.testing.ReaderDiagnosticSanitizer
import vink.product.publication.v1.Publication as WirePublication
import vink.product.publication.v1.ReaderResponse

/**
 * Allowlist-only diagnostic formatter for generated Square Wire messages (`#1196`, AC-04).
 *
 * Lives in `vink.mobile.shared.data` so generated protobuf types never cross the data boundary.
 * Never calls Wire `toString()`, which embeds `Document.source`, `title`, author links, and
 * unknown fields.
 */
internal object ReaderWireDiagnostics {
    private val KNOWN_FORMATS = setOf("default", "markdown")

    fun summarizeResponse(
        response: ReaderResponse,
        expectedWork: WorkId? = null,
    ): String {
        val (arm, wireWorkId) = when {
            response.published != null -> "published" to response.published.work_id
            response.hidden != null -> "hidden" to response.hidden.work_id
            response.author_deleted != null -> "author_deleted" to response.author_deleted.work_id
            response.review_withdrawn != null -> "review_withdrawn" to response.review_withdrawn.work_id
            else -> "absent" to ""
        }
        val workMatch = expectedWork?.let { wireWorkId == it.value }
        val details = buildList {
            add("arm=$arm")
            add("hasWorkId=${wireWorkId.isNotBlank()}")
            if (workMatch != null) add("workMatchesExpected=$workMatch")
            response.published?.let { add(summarizePublication(it)) }
            response.review_withdrawn?.let { add("hasAuthorName=${it.author_name.isNotBlank()}") }
            add("unknownFieldBytes=${response.unknownFields.size}")
        }
        return "WireReaderResponse(${details.joinToString(", ")})"
    }

    fun summarizePublication(publication: WirePublication): String {
        val doc = publication.document
        val formatLabel = when {
            doc == null -> "missing"
            doc.format in KNOWN_FORMATS -> doc.format
            else -> "unknown(len=${doc.format.length})"
        }
        val author = publication.author
        val authorKind = when {
            author == null -> "absent"
            author.linked != null -> "linked(hasAvatar=${author.linked.avatar != null},mod=${author.linked.is_moderator})"
            author.deleted != null -> "deleted"
            author.unavailable != null -> "unavailable"
            else -> "unsupported"
        }
        return "pub(hasRevision=${publication.revision_id.isNotBlank()}," +
            "hasTitle=${publication.title.isNotBlank()}," +
            "hasDocument=${doc != null},format=$formatLabel,sourceChars=${doc?.source?.length ?: 0}," +
            "tags=${publication.tags.size},childTags=${publication.child_tags.size}," +
            "author=$authorKind,unknownFieldBytes=${publication.unknownFields.size})"
    }

    fun assertDecodedReader(
        caseName: String,
        expected: ReaderResult,
        actual: ReaderResult,
        wireResponse: ReaderResponse? = null,
        expectedWork: WorkId? = null,
        aliases: DiagnosticAliases = DiagnosticAliases(),
    ) {
        if (actual == expected) return
        val report = buildString {
            appendLine("[ReaderDecoder failure] case=${ReaderDiagnosticSanitizer.sanitizeSingleLine(caseName, 120)}")
            appendLine("expected: ${aliases.summarizeResult(expected)}")
            appendLine("actual: ${aliases.summarizeResult(actual)}")
            if (wireResponse != null) {
                appendLine("wire: ${summarizeResponse(wireResponse, expectedWork)}")
            }
        }.trimEnd()
        throw ReaderDiagnosticSanitizer.assertionError(report)
    }
}
