package vink.mobile.core.reader

import vink.mobile.core.WorkId

/**
 * Allowlisted Reader anchor/context parsed from a canonical or legacy Vink work URL.
 * Unknown or redirect-like parameters (`next`, `returnTo`, etc.) are never retained here.
 */
data class ReaderLinkContext(
    val commentId: String? = null,
    val endorsementRevisionId: String? = null,
    val collectionId: String? = null,
    val collectionCursor: String? = null,
    val fragment: String? = null,
)

/** Why a URL was refused instead of opening the native Reader or Web fallback. */
enum class LinkRejection {
    InvalidSyntax,
    UnsupportedScheme,
    UnsupportedHost,
    UnsupportedPort,
    CredentialsForbidden,
    UnsafeEncoding,
    ForbiddenPath,
    InvalidWorkId,
    UnsupportedPath,
}

/** Classification of an external or deep-link URL against Vink's canonical URL contract. */
sealed interface VinkLink {
    data class Reader(
        val workId: WorkId,
        val context: ReaderLinkContext = ReaderLinkContext(),
    ) : VinkLink

    data class WebFallback(val safeWebUrl: String) : VinkLink

    data class Rejected(val reason: LinkRejection) : VinkLink
}

/**
 * Pure-Kotlin strict URL parser for Vink deep links (`VDR-CANONICAL-URLS@r1` §C/§D/§F).
 * Accepts raw link strings so Android, iOS and JVM share identical decoding and safety checks
 * without depending on platform URI normalization or HTTP 301 redirects.
 */
object VinkLinks {
    const val CANONICAL_HOST = "vink.forum"

    private val HANDLE_RE = Regex("^[a-z0-9]+(?:-[a-z0-9]+)*$")
    private val RESERVED_HANDLES = setOf(
        "admin",
        "api",
        "vink",
        "support",
        "moderator",
        "toi",
        "ban-viet",
        "kiem-duyet",
    )
    private val FORBIDDEN_FIRST_SEGMENTS = setOf(
        "me",
        "toi",
        "settings",
        "desk",
        "ban-viet",
        "notifications",
        "thong-bao",
        "members",
        "thanh-vien",
        "moderation",
        "kiem-duyet",
        "feedback",
        "phan-hoi",
        "system",
        "he-thong",
        "admin",
        "api",
        "health",
        "pkg",
        "_v",
        "_h",
        "_z",
        ".well-known",
        "robots.txt",
        "vink-service-worker.js",
        "taxonomy-playground",
    )
    private val FOLLOW_SUFFIXES = setOf(
        "followers",
        "following",
        "nguoi-theo-doi",
        "dang-theo-doi",
    )
    private val DISCOVERY_QUERY_KEYS = setOf("q", "tag", "cursor", "search", "mode", "from_tag")

    fun parse(raw: String): VinkLink {
        if (raw.isEmpty()) return VinkLink.Rejected(LinkRejection.InvalidSyntax)
        for (ch in raw) {
            val code = ch.code
            if (code <= 0x1F || code == 0x7F || ch == ' ' || ch == '\\') {
                return VinkLink.Rejected(LinkRejection.InvalidSyntax)
            }
        }

        val schemeSep = raw.indexOf("://")
        if (schemeSep <= 0) return VinkLink.Rejected(LinkRejection.UnsupportedScheme)
        val scheme = raw.substring(0, schemeSep)
        if (scheme.any { it.code > 127 } || !scheme.equals("https", ignoreCase = true)) {
            return VinkLink.Rejected(LinkRejection.UnsupportedScheme)
        }

        val afterScheme = raw.substring(schemeSep + 3)
        val authorityEnd = afterScheme.indexOfAny(charArrayOf('/', '?', '#')).let {
            if (it == -1) afterScheme.length else it
        }
        val authority = afterScheme.substring(0, authorityEnd)
        if (authority.isEmpty()) return VinkLink.Rejected(LinkRejection.InvalidSyntax)
        if ('@' in authority) return VinkLink.Rejected(LinkRejection.CredentialsForbidden)
        if ('%' in authority) return VinkLink.Rejected(LinkRejection.UnsupportedHost)

        val colonIndex = authority.indexOf(':')
        val host = if (colonIndex >= 0) {
            if (authority.indexOf(':', colonIndex + 1) >= 0) {
                return VinkLink.Rejected(LinkRejection.InvalidSyntax)
            }
            val port = authority.substring(colonIndex + 1)
            if (port != "443") return VinkLink.Rejected(LinkRejection.UnsupportedPort)
            authority.substring(0, colonIndex)
        } else {
            authority
        }
        // Unicode case folding also equates non-ASCII lookalikes with ASCII letters.
        if (host.any { it.code > 127 } || !host.equals(CANONICAL_HOST, ignoreCase = true)) {
            return VinkLink.Rejected(LinkRejection.UnsupportedHost)
        }

        val tail = afterScheme.substring(authorityEnd)
        val hashIndex = tail.indexOf('#')
        val beforeHash = if (hashIndex >= 0) tail.substring(0, hashIndex) else tail
        val rawFragment = if (hashIndex >= 0) tail.substring(hashIndex + 1) else null

        val queryIndex = beforeHash.indexOf('?')
        val rawPathPart = if (queryIndex >= 0) beforeHash.substring(0, queryIndex) else beforeHash
        val rawQuery = if (queryIndex >= 0) beforeHash.substring(queryIndex + 1) else null

        val rawPath = if (rawPathPart.isEmpty()) "/" else rawPathPart
        if (!rawPath.startsWith('/')) return VinkLink.Rejected(LinkRejection.InvalidSyntax)
        if ("//" in rawPath) return VinkLink.Rejected(LinkRejection.UnsafeEncoding)

        val rawSegments = if (rawPath == "/") {
            emptyList()
        } else {
            val trimmed = if (rawPath.endsWith('/')) rawPath.dropLast(1) else rawPath
            if (trimmed.isEmpty()) emptyList() else trimmed.drop(1).split('/')
        }

        val decodedSegments = ArrayList<String>(rawSegments.size)
        for (rawSeg in rawSegments) {
            if (rawSeg.isEmpty() || rawSeg == "." || rawSeg == "..") {
                return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
            }
            val decoded = decodePathSegment(rawSeg)
                ?: return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
            if (decoded.isEmpty() || decoded == "." || decoded == "..") {
                return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
            }
            decodedSegments += decoded
        }

        val queryParams = if (rawQuery != null) {
            parseQuery(rawQuery) ?: return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
        } else {
            emptyList()
        }

        val decodedFragment = if (rawFragment != null) {
            decodeText(rawFragment, plusAsSpace = false)
                ?: return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
        } else {
            null
        }

        if (isForbidden(decodedSegments, queryParams)) {
            return VinkLink.Rejected(LinkRejection.ForbiddenPath)
        }

        // Static route prefixes must match the Web router before percent decoding.
        if (rawSegments.firstOrNull() != decodedSegments.firstOrNull()) {
            return VinkLink.Rejected(LinkRejection.UnsupportedPath)
        }
        return when {
            decodedSegments.isEmpty() -> {
                val safeQuery = encodeWebQuery(queryParams, DISCOVERY_QUERY_KEYS)
                val suffix = if (safeQuery.isEmpty()) "" else "?$safeQuery"
                VinkLink.WebFallback("https://$CANONICAL_HOST/$suffix")
            }

            decodedSegments[0] == "w" -> parseCanonicalWork(rawSegments, decodedSegments, queryParams, decodedFragment)

            decodedSegments[0] == "tac-pham" -> parseLegacyWork(rawSegments, decodedSegments, queryParams, decodedFragment)

            else -> parsePublicFallback(rawSegments, decodedSegments, queryParams)
        }
    }

    private fun isForbidden(segments: List<String>, queryParams: List<QueryParam>): Boolean {
        if (segments.isEmpty()) {
            return queryParams.any { it.key == "mode" && it.value == "following" }
        }
        val firstLower = segments[0].lowercase()
        if (firstLower in FORBIDDEN_FIRST_SEGMENTS || firstLower.startsWith("sitemap")) {
            return true
        }
        if (segments.size >= 3 && segments[0].equals("tac-pham", ignoreCase = true) && segments[2].equals("tham", ignoreCase = true)) {
            return true
        }
        if (segments.size >= 2 && segments[0].startsWith("@") && segments[1].equals("da-luu", ignoreCase = true)) {
            return true
        }
        return false
    }

    private fun parseCanonicalWork(
        rawSegments: List<String>,
        segments: List<String>,
        queryParams: List<QueryParam>,
        fragment: String?,
    ): VinkLink {
        if (segments.size !in 2..3) return VinkLink.Rejected(LinkRejection.UnsupportedPath)
        if ('%' in rawSegments[1]) return VinkLink.Rejected(LinkRejection.InvalidWorkId)
        val uuid = canonicalUuid(segments[1]) ?: return VinkLink.Rejected(LinkRejection.InvalidWorkId)
        if (hasUnsafeReaderContextParam(queryParams)) {
            return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
        }
        return VinkLink.Reader(WorkId(uuid), extractReaderContext(queryParams, fragment))
    }

    private fun parseLegacyWork(
        rawSegments: List<String>,
        segments: List<String>,
        queryParams: List<QueryParam>,
        fragment: String?,
    ): VinkLink {
        if (segments.size != 2) return VinkLink.Rejected(LinkRejection.UnsupportedPath)
        if ('%' in rawSegments[1]) return VinkLink.Rejected(LinkRejection.InvalidWorkId)
        val uuid = canonicalUuid(segments[1]) ?: return VinkLink.Rejected(LinkRejection.InvalidWorkId)
        if (hasUnsafeReaderContextParam(queryParams)) {
            return VinkLink.Rejected(LinkRejection.UnsafeEncoding)
        }
        return VinkLink.Reader(WorkId(uuid), extractReaderContext(queryParams, fragment))
    }

    private fun parsePublicFallback(
        rawSegments: List<String>,
        segments: List<String>,
        queryParams: List<QueryParam>,
    ): VinkLink {
        val first = segments[0]
        // Legal documents have no navigation context. Keep only their exact canonical path.
        if (segments.size == 1 && (first == "privacy" || first == "terms")) {
            return VinkLink.WebFallback("https://$CANONICAL_HOST/$first")
        }
        val allowed = when (first) {
            "tags", "the" -> DISCOVERY_QUERY_KEYS
            else -> setOf("cursor", "collection-cursor")
        }
        val query = encodeWebQuery(queryParams, allowed)
        val suffix = if (query.isEmpty()) "" else "?$query"
        fun fallback(path: String) = VinkLink.WebFallback("https://$CANONICAL_HOST$path$suffix")
        if (first.startsWith("@")) {
            if ('%' in rawSegments[0]) return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            val handle = first.drop(1)
            if (!isValidHandle(handle)) return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            return when (segments.size) {
                1 -> fallback("/@$handle")
                2 -> if (segments[1] in FOLLOW_SUFFIXES) {
                    fallback("/@$handle/${segments[1]}")
                } else {
                    VinkLink.Rejected(LinkRejection.UnsupportedPath)
                }
                else -> VinkLink.Rejected(LinkRejection.UnsupportedPath)
            }
        }

        if (first == "collections" || first == "tags") {
            if (segments.size !in 2..3 || '%' in rawSegments[1]) {
                return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            }
            val uuid = canonicalUuid(segments[1]) ?: return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            val encodedPath = if (segments.size == 2) {
                "/$first/$uuid"
            } else {
                "/$first/$uuid/${encodeSegment(segments[2])}"
            }
            return fallback(encodedPath)
        }

        if (first == "bo-suu-tap") {
            if (segments.size != 2 || '%' in rawSegments[1]) {
                return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            }
            val uuid = canonicalUuid(segments[1]) ?: return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            return fallback("/bo-suu-tap/$uuid")
        }

        if (first == "the") {
            if (segments.size != 2 || segments[1].isEmpty()) {
                return VinkLink.Rejected(LinkRejection.UnsupportedPath)
            }
            return fallback("/the/${encodeSegment(segments[1])}")
        }

        return VinkLink.Rejected(LinkRejection.UnsupportedPath)
    }

    private fun isValidHandle(handle: String): Boolean =
        handle.length in 1..40 && handle !in RESERVED_HANDLES && HANDLE_RE.matches(handle)

    private fun hasUnsafeReaderContextParam(params: List<QueryParam>): Boolean {
        val readerKeys = setOf(
            "comment",
            "nhan-xet",
            "endorsement-revision",
            "ban-tham",
            "collection",
            "bo-suu-tap",
            "collection-cursor",
            "trang-bo-suu-tap",
        )
        return params.any { p ->
            p.key in readerKeys && (
                "%25" in p.rawValue.lowercase() ||
                    '/' in p.value ||
                    '\\' in p.value ||
                    hasControl(p.value)
                )
        }
    }

    private fun extractReaderContext(params: List<QueryParam>, fragment: String?): ReaderLinkContext {
        val commentId = singleUuidParam(params, "comment", "nhan-xet")
        val endorsementRevisionId = singleUuidParam(params, "endorsement-revision", "ban-tham")
        val collectionId = singleUuidParam(params, "collection", "bo-suu-tap")
        val collectionCursor = singleTokenParam(params, "collection-cursor", "trang-bo-suu-tap")
        val safeFragment = sanitizeReaderFragment(fragment)
        return ReaderLinkContext(
            commentId = commentId,
            endorsementRevisionId = endorsementRevisionId,
            collectionId = collectionId,
            collectionCursor = collectionCursor,
            fragment = safeFragment,
        )
    }

    private fun singleUuidParam(params: List<QueryParam>, primary: String, legacy: String): String? {
        val matches = params.filter { it.key == primary || it.key == legacy }
        if (matches.size != 1) return null
        return canonicalUuid(matches[0].value)
    }

    private fun singleTokenParam(params: List<QueryParam>, primary: String, legacy: String): String? {
        val matches = params.filter { it.key == primary || it.key == legacy }
        if (matches.size != 1) return null
        val value = matches[0].value
        return if (value.isNotEmpty() && value.length <= 256 && !hasControl(value)) value else null
    }

    private fun sanitizeReaderFragment(fragment: String?): String? {
        if (fragment.isNullOrEmpty()) return null
        if (fragment == "work-endorsement") return fragment
        if (fragment.startsWith("comment-")) {
            val uuid = canonicalUuid(fragment.removePrefix("comment-")) ?: return null
            return "comment-$uuid"
        }
        return null
    }

    private fun encodeWebQuery(params: List<QueryParam>, allowed: Set<String>): String {
        val parts = ArrayList<String>()
        val seen = mutableSetOf<String>()
        var tags = 0
        for (p in params) {
            val key = if (p.key == "trang-bo-suu-tap") "collection-cursor" else p.key
            if (key !in allowed || p.value.isEmpty() || hasControl(p.value)) continue
            // Match App documents::navigation and discovery::MAX_FILTER_REFS.
            if (key == "tag") {
                if (++tags > 8) continue
            } else if (!seen.add(key)) continue
            parts += "$key=${encodeSegment(p.value)}"
        }
        return parts.joinToString("&")
    }

    private fun canonicalUuid(value: String): String? {
        if (value.length != 36) return null
        for (i in value.indices) {
            val ch = value[i]
            val hyphenPos = i == 8 || i == 13 || i == 18 || i == 23
            if (hyphenPos) {
                if (ch != '-') return null
            } else {
                val hex = ch in '0'..'9' || ch in 'a'..'f' || ch in 'A'..'F'
                if (!hex) return null
            }
        }
        return value.lowercase()
    }

    private fun decodePathSegment(raw: String): String? {
        var i = 0
        while (i < raw.length) {
            val ch = raw[i]
            if (ch == '%') {
                if (i + 2 >= raw.length) return null
                val hi = hexDigit(raw[i + 1]) ?: return null
                val lo = hexDigit(raw[i + 2]) ?: return null
                val b = (hi shl 4) or lo
                if (b <= 0x1F || b == 0x7F || b == 0x2F || b == 0x5C || b == 0x3F || b == 0x23 || b == 0x25 || b == 0x2E) {
                    return null
                }
                i += 3
            } else {
                i++
            }
        }
        val decoded = decodeText(raw, plusAsSpace = false) ?: return null
        for (ch in decoded) {
            val code = ch.code
            if (code <= 0x1F || code == 0x7F || ch == '/' || ch == '\\' || ch == '?' || ch == '#') {
                return null
            }
        }
        return decoded
    }

    private data class QueryParam(val key: String, val value: String, val rawValue: String)

    private fun parseQuery(rawQuery: String): List<QueryParam>? {
        if (rawQuery.isEmpty()) return emptyList()
        val pairs = rawQuery.split('&')
        val out = ArrayList<QueryParam>(pairs.size)
        for (pair in pairs) {
            if (pair.isEmpty()) continue
            val eq = pair.indexOf('=')
            val rawKey = if (eq >= 0) pair.substring(0, eq) else pair
            val rawValue = if (eq >= 0) pair.substring(eq + 1) else ""
            val key = decodeText(rawKey, plusAsSpace = true) ?: return null
            val value = decodeText(rawValue, plusAsSpace = true) ?: return null
            if (hasControl(key) || hasControl(value)) return null
            out += QueryParam(key, value, rawValue)
        }
        return out
    }

    private fun decodeText(raw: String, plusAsSpace: Boolean): String? {
        val bytes = ArrayList<Byte>(raw.length)
        var i = 0
        while (i < raw.length) {
            when (raw[i]) {
                '%' -> {
                    if (i + 2 >= raw.length) return null
                    val hi = hexDigit(raw[i + 1]) ?: return null
                    val lo = hexDigit(raw[i + 2]) ?: return null
                    val b = (hi shl 4) or lo
                    if (b <= 0x1F || b == 0x7F) return null
                    bytes += b.toByte()
                    i += 3
                }
                '+' -> {
                    if (plusAsSpace) {
                        bytes += ' '.code.toByte()
                    } else {
                        bytes += '+'.code.toByte()
                    }
                    i++
                }
                else -> {
                    // Encode a complete UTF-16 run so surrogate pairs stay together.
                    val start = i
                    while (i < raw.length && raw[i] != '%' && raw[i] != '+') i++
                    val encoded = try {
                        raw.encodeToByteArray(start, i, throwOnInvalidSequence = true)
                    } catch (_: Exception) {
                        return null
                    }
                    for (b in encoded) bytes += b
                }
            }
        }
        return try {
            bytes.toByteArray().decodeToString(throwOnInvalidSequence = true)
        } catch (_: Exception) {
            null
        }
    }

    private fun hasControl(value: String): Boolean = value.any { it.code <= 0x1F || it.code == 0x7F }

    private fun hexDigit(ch: Char): Int? = when (ch) {
        in '0'..'9' -> ch - '0'
        in 'a'..'f' -> ch - 'a' + 10
        in 'A'..'F' -> ch - 'A' + 10
        else -> null
    }

    private fun encodeSegment(value: String): String {
        val out = StringBuilder(value.length)
        for (byte in value.encodeToByteArray()) {
            val unsigned = byte.toInt() and 0xFF
            val ch = unsigned.toChar()
            val unreserved = (ch in 'A'..'Z') || (ch in 'a'..'z') || (ch in '0'..'9') || ch == '-' || ch == '_' || ch == '.' || ch == '~'
            if (unreserved) {
                out.append(ch)
            } else {
                out.append('%')
                out.append("0123456789ABCDEF"[unsigned ushr 4])
                out.append("0123456789ABCDEF"[unsigned and 0x0F])
            }
        }
        return out.toString()
    }
}
