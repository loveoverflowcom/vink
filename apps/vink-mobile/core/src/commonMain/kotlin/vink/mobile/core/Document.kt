package vink.mobile.core

/** Read discriminator only. LegacyLiteral is for immutable historical publications. */
enum class DocumentFormat(val wire: String) {
    LegacyLiteral("default"),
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
data class Document(val format: DocumentFormat, val source: String) {
    companion object {
        /** Never infer markup from the text, including historical lines starting with #. */
        fun fromPublication(tag: String, source: String): Document? =
            DocumentFormat.fromWire(tag)?.let { Document(it, source) }
    }
}
