package vink.mobile.shared.testing

import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.ReadIntent
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.mobile.core.reader.ReaderState

/**
 * Deterministic, allowlist-only alias registry for Reader test diagnostics (`#1196`).
 * Maps opaque IDs and lifecycle generations to short aliases so failure reports remain
 * reproducible without echoing raw payloads or sensitive values.
 */
internal class DiagnosticAliases {
    private val workAliases = LinkedHashMap<String, String>()
    private val revisionAliases = LinkedHashMap<String, String>()
    private val mountAliases = LinkedHashMap<Any, String>()
    private var nextWork = 1
    private var nextRevision = 1
    private var nextMount = 1

    fun registerWorkAlias(work: WorkId, label: String): String {
        val safe = requireSafeAlias(label)
        return workAliases.getOrPut(work.value) { "work#$safe" }
    }

    fun registerRevisionAlias(revision: RevisionId, label: String): String {
        val safe = requireSafeAlias(label)
        return revisionAliases.getOrPut(revision.value) { "rev#$safe" }
    }

    fun work(work: WorkId): String =
        workAliases.getOrPut(work.value) { "work#${nextWork++}" }

    fun revision(revision: RevisionId): String =
        revisionAliases.getOrPut(revision.value) { "rev#${nextRevision++}" }

    fun mount(identity: Any): String =
        mountAliases.getOrPut(identity) { "mount#${nextMount++}" }

    fun generation(generation: Long): String = "gen#$generation"

    fun ticket(serial: Int, work: WorkId, generation: Long, intent: ReadIntent?): String =
        "ticket#$serial(${work(work)},${generation(generation)},${intent?.name ?: "none"})"

    fun summarizeIntent(intent: ReaderIntent): String = when (intent) {
        is ReaderIntent.Open -> "Open(${work(intent.work)})"
        ReaderIntent.Refresh -> "Refresh"
        ReaderIntent.Retry -> "Retry"
        is ReaderIntent.ShowUpdate -> "ShowUpdate(${revision(intent.revision)})"
        is ReaderIntent.RefuseImages -> "RefuseImages(${work(intent.ticket.work)},${revision(intent.ticket.revision)})"
        ReaderIntent.Dispose -> "Dispose"
    }

    fun summarizeOutcome(outcome: ReaderOutcome?): String = when (outcome) {
        null -> "absent"
        is ReaderOutcome.Published -> {
            val pub = outcome.publication
            "Published(work=${work(pub.workId)},rev=${revision(pub.revisionId)}," +
                "format=${pub.document.format.name},sourceChars=${pub.document.source.length}," +
                "tags=${pub.tags.size},childTags=${pub.childTags.size},author=${authorKind(pub.author)})"
        }
        is ReaderOutcome.Hidden -> "Hidden(work=${work(outcome.workId)})"
        is ReaderOutcome.AuthorDeleted -> "AuthorDeleted(work=${work(outcome.workId)})"
        is ReaderOutcome.ReviewWithdrawn ->
            "ReviewWithdrawn(work=${work(outcome.workId)},hasAuthorName=${outcome.authorName.isNotBlank()})"
    }

    fun summarizeFailure(failure: ReadFailure?): String = when (failure) {
        null -> "none"
        ReadFailure.NotFound -> "NotFound"
        ReadFailure.Unavailable -> "Unavailable"
        ReadFailure.Unreadable -> "Unreadable"
    }

    fun summarizeResult(result: ReaderResult?): String = when (result) {
        null -> "absent"
        is ReaderOutcome -> summarizeOutcome(result)
        is ReadFailure -> "Failure(${summarizeFailure(result)})"
    }

    fun summarizeState(state: ReaderState): String =
        "ReaderState(work=${work(state.work)}, gen=${generation(state.generation)}, " +
            "inFlight=${state.inFlight?.name ?: "none"}, content=${summarizeOutcome(state.content)}, " +
            "update=${state.update?.let(::revision) ?: "none"}, failure=${summarizeFailure(state.failure)})"

    private fun authorKind(author: AuthorProjection?): String = when (author) {
        null -> "Absent"
        is AuthorProjection.Linked -> "Linked(hasAvatar=${author.author.avatar != null},mod=${author.author.isModerator})"
        is AuthorProjection.Deleted -> "Deleted"
        is AuthorProjection.Unavailable -> "Unavailable"
        AuthorProjection.Unsupported -> "Unsupported"
    }

    private fun requireSafeAlias(label: String): String {
        require(SAFE_ALIAS_PATTERN.matches(label)) {
            "Alias must be 1..12 ASCII alphanumeric/underscore/hyphen characters"
        }
        return label
    }

    companion object {
        private val SAFE_ALIAS_PATTERN = Regex("^[A-Za-z0-9_-]{1,12}$")
    }
}

/**
 * Sanitized wrapper cause that never retains a reference to an unsanitized raw throwable,
 * preventing Gradle's `showCauses = true` console/XML reporter from echoing leaked payloads.
 */
internal class SanitizedDiagnosticCause(message: String) : RuntimeException(message)

/**
 * Allowlist-first sanitizer for Reader test diagnostics (`#1196`, AC-04).
 *
 * Never dumps raw manuscript text, Wire `toString()` output, Compose semantics text trees,
 * cookies, auth tokens, or private URLs into assertion messages, console logs, XML, or HTML.
 */
internal object ReaderDiagnosticSanitizer {
    /**
     * Static Reader chrome, replacement, status and recovery copy from `ReaderScreen` /
     * `ReaderStates` / `VinkContentRegion`. Any other text in semantics is treated as potentially
     * sensitive content and replaced by a length-only placeholder.
     */
    val ALLOWLISTED_UI_LABELS: Set<String> = setOf(
        "Quay lại",
        "Làm mới",
        "Đang làm mới…",
        "Đang mở tác phẩm…",
        "Đang tải…",
        "Thử lại",
        "Xem bản mới",
        "Đã dừng tải",
        "Điều phối viên",
        "Chưa đặt tên",
        "Tài khoản đã xóa",
        "Chưa xác nhận được tác giả",
        "Tác phẩm vừa có bản cập nhật.",
        "Chưa kiểm tra được bản mới. Bạn vẫn đang đọc bản đã tải trước đó.",
        "Không hiển thị",
        "Nội dung đã được ẩn",
        "Tác phẩm này không còn hiển thị với người đọc.",
        "Đã xóa",
        "Tác phẩm đã bị xóa",
        "Tác giả đã xóa tác phẩm này.",
        "Gỡ sau kiểm duyệt",
        "Bản này đã bị gỡ sau khi kiểm duyệt.",
        "Bản công khai của tác phẩm đã được rút sau khi kiểm duyệt.",
        "Không tìm thấy trang này.",
        "Hãy kiểm tra lại đường dẫn.",
        "Tạm thời chưa đọc được nội dung.",
        "Chưa thể tải nội dung lúc này.",
        "Chưa thể hiển thị tác phẩm này.",
        "Phiên bản ứng dụng hiện tại chưa đọc được dữ liệu trả về.",
        "tác phẩm",
    )

    private val COMPOSE_TREE_MARKER = Regex(
        """(?m)(?:^|\n)\s*(?:Semantics of the node:|Node #\d+|(?:\|-)?Node #\d+|Printing with useUnmergedTree|Text\s*=\s*\[|EditableText\s*=|ContentDescription\s*=\s*\[)[\s\S]*$""",
    )
    private val REDACTED_DUMP_PREFIXES: List<Pair<String, Char>> = listOf(
        "ReaderResponse" to '{',
        "Publication" to '{',
        "Document" to '{',
        "PublicAuthorRef" to '{',
        "AvatarRef" to '{',
        "ReaderReviewWithdrawn" to '{',
        "AuthorProjection" to '{',
        "AuthorLabel" to '{',
        "PublicTag" to '{',
        "Document" to '(',
        "PublicAuthorRef" to '(',
        "AvatarRef" to '(',
        "ReaderResponse" to '(',
    )
    private val PAYLOAD_FIELD_KV = Regex(
        """(?i)\b(source|title|body|document|author_display_name|author_name|pen_name|handle|href|url_128|url_256|unknownFields)\s*=\s*(?:"[^"]*"|'[^']*'|\[[^\]]*]|\{[^}]*}|[^\r\n,)\]}]+)""",
    )
    private val URL_WITH_SCHEME = Regex(
        """(?i)\b(?:https?|ftp|file|wss?)://[^\s"'<>)\]]+""",
    )
    private val PROTOCOL_RELATIVE_URL = Regex(
        """(?<=[\s"'(=]|^)//[A-Za-z0-9._-]+(?::\d+)?(?:/[^\s"'<>)\]]*)?""",
    )
    private val USERINFO_HOST = Regex(
        """\b[^\s/@:]+:[^\s/@]+@[A-Za-z0-9._-]+(?:/[^\s"'<>)\]]*)?""",
    )
    private val PRIVATE_RELATIVE_PATH = Regex(
        """(?i)(?<=[\s"'(=]|^)/(?:api/v\d+/)?(?:me|desk|admin|drafts?|private|internal|account|settings|auth|session|tokens?)(?:/[^\s"'<>)\]]*)?(?:\?[^\s"'<>)\]]*)?(?:#[^\s"'<>)\]]*)?""",
    )
    private val HEADER_COOKIE = Regex(
        """(?i)\b(set-cookie|cookie)\s*:\s*[^\r\n]+""",
    )
    private val KV_COOKIE = Regex(
        """(?i)\b(cookie|session|session_id|sid|vink_session)\s*=\s*[^\s&;,\])"']+""",
    )
    private val HEADER_AUTH = Regex(
        """(?i)\b(authorization|proxy-authorization|x-api-key|x-auth-token)\s*:\s*[^\r\n]+""",
    )
    private val BEARER_OR_BASIC = Regex(
        """(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]{4,}""",
    )
    private val KV_SECRET = Regex(
        """(?i)\b(access_token|refresh_token|id_token|auth_token|api_key|apikey|token|secret|password|passwd|pwd|sig|signature)\s*[:=]\s*[^\s&;,\])"']+""",
    )
    private val JWT_PATTERN = Regex(
        """\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\b""",
    )
    private val PREFIXED_TOKEN = Regex(
        """(?i)\b(?:vink|tok|token|pat|sk|pk|ghp|gho|glpat)_[A-Za-z0-9._-]{4,}\b""",
    )

    fun formatUiText(raw: String): String =
        if (raw in ALLOWLISTED_UI_LABELS) "\"$raw\"" else "<redacted-text len=${raw.length}>"

    fun sanitizeText(raw: String): String {
        if (raw.isEmpty()) return ""
        var text = raw.replace("\r\n", "\n").replace('\r', '\n')
        text = COMPOSE_TREE_MARKER.replace(text, "\n[compose-raw-tree-omitted]")
        text = redactStructuredDumps(text)
        text = PAYLOAD_FIELD_KV.replace(text) { m -> "${m.groupValues[1]}=<redacted-field>" }
        text = HEADER_COOKIE.replace(text) { m -> "${m.groupValues[1]}: <redacted-cookie>" }
        text = HEADER_AUTH.replace(text) { m -> "${m.groupValues[1]}: <redacted-token>" }
        text = BEARER_OR_BASIC.replace(text) { m -> "${m.groupValues[1]} <redacted-token>" }
        text = JWT_PATTERN.replace(text, "<redacted-token>")
        text = PREFIXED_TOKEN.replace(text, "<redacted-token>")
        text = URL_WITH_SCHEME.replace(text, "<redacted-url>")
        text = PROTOCOL_RELATIVE_URL.replace(text, "<redacted-url>")
        text = USERINFO_HOST.replace(text, "<redacted-url>")
        text = PRIVATE_RELATIVE_PATH.replace(text, "<redacted-url>")
        text = KV_COOKIE.replace(text) { m -> "${m.groupValues[1]}=<redacted-cookie>" }
        text = KV_SECRET.replace(text) { m -> "${m.groupValues[1]}=<redacted-token>" }
        return text.trimEnd()
    }

    private fun redactStructuredDumps(input: String): String {
        val out = StringBuilder(input.length)
        var i = 0
        while (i < input.length) {
            val match = REDACTED_DUMP_PREFIXES.firstOrNull { (name, open) ->
                val boundaryOk = i == 0 || !input[i - 1].isLetterOrDigit() && input[i - 1] != '_'
                boundaryOk &&
                    input.regionMatches(i, name, 0, name.length) &&
                    i + name.length < input.length &&
                    input[i + name.length] == open
            }
            if (match == null) {
                out.append(input[i])
                i++
                continue
            }
            val (name, open) = match
            val close = if (open == '{') '}' else ')'
            var depth = 0
            var j = i + name.length
            while (j < input.length) {
                when (input[j]) {
                    open -> depth++
                    close -> {
                        depth--
                        if (depth == 0) {
                            j++
                            break
                        }
                    }
                }
                j++
            }
            out.append(if (open == '{') "<redacted-wire-message>" else "<redacted-model>")
            i = j
        }
        return out.toString()
    }

    fun sanitizeSingleLine(raw: String, maxChars: Int = 240): String {
        val cleaned = sanitizeText(raw).lineSequence().firstOrNull().orEmpty().trim()
        return if (cleaned.length <= maxChars) cleaned else cleaned.take(maxChars) + "…"
    }

    fun sanitizeThrowable(throwable: Throwable, maxDepth: Int = 5): String {
        val parts = mutableListOf<String>()
        var current: Throwable? = throwable
        var depth = 0
        while (current != null && depth < maxDepth) {
            val name = current::class.simpleName ?: "Throwable"
            val msg = current.message?.let { sanitizeSingleLine(it) }.orEmpty()
            parts += if (msg.isNotEmpty()) "$name: $msg" else name
            current = current.cause
            depth++
        }
        return parts.joinToString(" <- ")
    }

    fun assertionError(message: String, cause: Throwable? = null): AssertionError {
        val safeMessage = sanitizeText(message)
        return if (cause == null) {
            AssertionError(safeMessage)
        } else {
            AssertionError(safeMessage, SanitizedDiagnosticCause(sanitizeThrowable(cause)))
        }
    }
}
