package vink.mobile.core.reader

import kotlin.jvm.JvmInline
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.OwnerId

/**
 * A stored picture, named by the one spelling a manuscript may use: a lowercase hyphenated UUID
 * (`packages/markdown-text/src/media.rs`). Naming a picture proves nothing about who may see it.
 */
@JvmInline
value class AssetId private constructor(val value: String) {
    override fun toString(): String = "AssetId($value)"

    companion object {
        private const val SCHEME = "vink-media:"

        fun parse(raw: String): AssetId? = if (isCanonicalUuid(raw)) AssetId(raw) else null

        /** The picture an image destination names; `null` for external URLs and malformed references. */
        fun fromDestination(destination: String): AssetId? =
            if (destination.startsWith(SCHEME)) parse(destination.substring(SCHEME.length)) else null
    }
}

/** 8-4-4-4-12 lowercase hexadecimal digits. */
fun isCanonicalUuid(raw: String): Boolean = raw.length == 36 && raw.indices.all { at ->
    when (at) {
        8, 13, 18, 23 -> raw[at] == '-'
        else -> raw[at] in '0'..'9' || raw[at] in 'a'..'f'
    }
}

/** A picture the App linked to one published revision, with the size of its upright pixels. */
data class ReaderImage(val asset: AssetId, val width: Int, val height: Int) {
    init {
        require(width > 0 && height > 0) { "A picture has a positive size" }
    }
}

/**
 * Permission to ask for one picture of the revision being read. Only [ReaderState.imageTicket]
 * issues one, and [ReaderState.accepts] decides before the request and again before the answer is
 * shown. Compared by value, so a refresh that changes nothing keeps the picture on screen; the
 * mount identity and generation keep A → B → A and a recreated host apart.
 */
class ReaderImageTicket internal constructor(
    val work: WorkId,
    val revision: RevisionId,
    val image: ReaderImage,
    internal val generation: Long,
    internal val owner: OwnerId,
) {
    override fun equals(other: Any?): Boolean = other is ReaderImageTicket &&
        work == other.work &&
        revision == other.revision &&
        image == other.image &&
        generation == other.generation &&
        owner == other.owner

    override fun hashCode(): Int = listOf(work, revision, image, generation, owner).hashCode()

    override fun toString(): String = "ReaderImageTicket(work=$work, revision=$revision, asset=${image.asset}, generation=$generation)"
}

/** What one picture request came back with. */
sealed interface ReaderImageAnswer {
    /** The encoded file, held in memory only. The caller may not change [bytes]. */
    class Loaded(val bytes: ByteArray) : ReaderImageAnswer {
        override fun toString(): String = "Loaded(${bytes.size} bytes)"
    }

    /** The App no longer grants this picture: withdrawn, replaced or removed. */
    data object Refused : ReaderImageAnswer

    /** Offline, timeout, `5xx` or a file that is not the listed picture. Says nothing about rights. */
    data object Failed : ReaderImageAnswer
}
