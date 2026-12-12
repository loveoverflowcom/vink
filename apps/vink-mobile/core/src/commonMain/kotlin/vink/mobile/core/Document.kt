package vink.mobile.core

/**
 * The formats of the canonical document (VDR-DOCUMENT-SOURCE-FORMAT@r2). The set is closed:
 * `asciidoc` is deferred and any other token is unknown, so [fromWire] answers `null` and the
 * caller refuses the document instead of guessing a format from its text.
 */
enum class DocumentFormat(val wire: String) {
    Default("default"),
    Markdown("markdown"),
    ;

    companion object {
        fun fromWire(token: String): DocumentFormat? = entries.firstOrNull { it.wire == token }
    }
}

/**
 * `{format, source}` exactly as the provider stored it. The source is kept byte for byte:
 * Unicode form (NFD stays NFD), emoji, tabs, indentation, blank and whitespace-only lines and
 * line endings. Nothing here normalizes, trims or re-flows it; paragraphs and stanzas are the
 * renderer's reading of this text.
 */
data class Document(val format: DocumentFormat, val source: String)
