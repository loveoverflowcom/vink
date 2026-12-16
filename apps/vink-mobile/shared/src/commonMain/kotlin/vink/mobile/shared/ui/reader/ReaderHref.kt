package vink.mobile.shared.ui.reader

import vink.mobile.core.WorkId
import vink.mobile.core.reader.VinkLink
import vink.mobile.core.reader.VinkLinks

/** Allowed destination for a Markdown link rendered inside the mobile Reader. */
sealed interface ReaderLinkAction {
    data class Anchor(val id: String) : ReaderLinkAction
    data class OpenWork(val workId: WorkId) : ReaderLinkAction
    data class External(val href: String) : ReaderLinkAction
}

/**
 * Matches Web's closed Markdown link policy (`apps/vink-web/src/document/markdown.rs`):
 * allows `#fragment`, Vink root-relative `/path` (not `//`), and credential-free `http://` or
 * `https://` URLs with a host; rejects `javascript:`, `data:`, `mailto:`, relative paths and
 * control/whitespace/backslash characters.
 */
fun safeMarkdownHref(href: String): String? {
    if (href.isEmpty()) return null
    for (ch in href) {
        if (ch.isISOControl() || ch.isWhitespace() || ch == '\\') return null
    }
    if ((href.startsWith('#') && href.length > 1) || (href.startsWith('/') && !href.startsWith("//"))) {
        return href
    }
    val sep = href.indexOf("://")
    if (sep <= 0) return null
    val scheme = href.substring(0, sep)
    if (scheme.any { it.code > 127 } || !(scheme.equals("https", ignoreCase = true) || scheme.equals("http", ignoreCase = true))) {
        return null
    }
    val rest = href.substring(sep + 3)
    if (rest.isEmpty() || rest[0] == '/' || rest[0] == '?' || rest[0] == '#') return null
    val authorityEnd = rest.indexOfAny(charArrayOf('/', '?', '#')).let { if (it < 0) rest.length else it }
    val authority = rest.substring(0, authorityEnd)
    if (authority.isEmpty() || '@' in authority || '%' in authority) return null
    if (!hasValidHostPort(authority)) return null
    return href
}

private fun hasValidHostPort(authority: String): Boolean {
    if (authority.startsWith('[')) {
        val close = authority.indexOf(']')
        if (close <= 1) return false
        val after = authority.substring(close + 1)
        return when {
            after.isEmpty() -> true
            after.startsWith(':') -> isValidPort(after.substring(1))
            else -> false
        }
    }
    val colon = authority.indexOf(':')
    val host = if (colon >= 0) {
        if (authority.indexOf(':', colon + 1) >= 0) return false
        val port = authority.substring(colon + 1)
        if (!isValidPort(port)) return false
        authority.substring(0, colon)
    } else {
        authority
    }
    return host.isNotEmpty()
}

private fun isValidPort(port: String): Boolean {
    if (port.isEmpty()) return true
    if (port.length > 5 || port.any { it !in '0'..'9' }) return false
    return port.toIntOrNull()?.let { it in 0..65535 } ?: false
}

/** Routes a raw Markdown link destination to an in-document anchor, another Reader work or external opener. */
fun resolveReaderLink(href: String): ReaderLinkAction? {
    val safe = safeMarkdownHref(href) ?: return null
    if (safe.startsWith('#')) {
        return ReaderLinkAction.Anchor(safe.removePrefix("#"))
    }
    val candidate = if (safe.startsWith('/')) {
        "https://${VinkLinks.CANONICAL_HOST}$safe"
    } else {
        safe
    }
    // External HTTP(S) destinations follow the document policy. Links to Vink
    // must also obey the same public route and query rules as the native host.
    val authority = candidate.substringAfter("://").takeWhile { it !in "/?#" }
    val host = authority.substringBefore(':').trimEnd('.')
    if (!host.equals(VinkLinks.CANONICAL_HOST, ignoreCase = true)) return ReaderLinkAction.External(safe)
    return when (val parsed = VinkLinks.parse(candidate)) {
        is VinkLink.Reader -> ReaderLinkAction.OpenWork(parsed.workId)
        is VinkLink.WebFallback -> ReaderLinkAction.External(parsed.safeWebUrl)
        is VinkLink.Rejected -> null
    }
}
