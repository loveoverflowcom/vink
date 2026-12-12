package vink.mobile.core

import kotlin.jvm.JvmInline

/**
 * A work's identity as the provider issues it. Opaque: never parsed, derived from a title or
 * interchangeable with a [RevisionId], even when both hold the same text.
 */
@JvmInline
value class WorkId(val value: String) {
    init {
        require(value.isNotBlank()) { "WorkId must not be blank" }
    }

    override fun toString(): String = "WorkId($value)"

    companion object {
        /** A blank wire value is an absent identity, never an id: `null` lets the caller refuse it. */
        fun parse(raw: String): WorkId? = if (raw.isBlank()) null else WorkId(raw)
    }
}

/** One immutable revision of a work; a different type from [WorkId] so the two never swap. */
@JvmInline
value class RevisionId(val value: String) {
    init {
        require(value.isNotBlank()) { "RevisionId must not be blank" }
    }

    override fun toString(): String = "RevisionId($value)"

    companion object {
        /** A blank wire value is an absent identity, never an id: `null` lets the caller refuse it. */
        fun parse(raw: String): RevisionId? = if (raw.isBlank()) null else RevisionId(raw)
    }
}
