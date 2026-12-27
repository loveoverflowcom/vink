package vink.mobile.core.reader

import vink.mobile.core.Document
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId

/** A completed read, including failures without an answer about visibility. */
sealed interface ReaderResult

/**
 * The four answers of `GET /api/v1/works/{work_id}/reader` (`ReaderResponse.status`). The
 * backend owns visibility: this model records which answer came back and never decides it.
 * A request that produced no answer is a [ReadFailure], not one of these.
 */
sealed interface ReaderOutcome : ReaderResult {
    val workId: WorkId

    /** The public revision, with its document and author projection as the contract sends them. */
    data class Published(val publication: Publication) : ReaderOutcome {
        override val workId: WorkId get() = publication.workId
    }

    /**
     * A page that replaces the work at its old address. It carries only the facts the contract
     * makes public for that state; no title, body, tags, author link or date can be put in one.
     */
    sealed interface Replacement : ReaderOutcome

    /** The author made the work private (PUB-07). */
    data class Hidden(override val workId: WorkId) : Replacement

    /** The author deleted the work while it was public or hidden (PUB-04). */
    data class AuthorDeleted(override val workId: WorkId) : Replacement

    /** Moderation withdrew the public revision; the work still belongs to its author (O-17@r2). */
    data class ReviewWithdrawn(
        override val workId: WorkId,
        val authorName: String,
        /** `null` when absent/undeclared; distinct from [AccountKind.Member]. */
        val accountKind: AccountKind? = null,
    ) : Replacement
}

/**
 * Why a Reader request produced no [ReaderOutcome]. A failure says nothing about the work's
 * visibility, so it never stands in for [ReaderOutcome.Hidden] or another replacement page.
 */
sealed interface ReadFailure : ReaderResult {
    /** `404`: no public work lives at this id (never public, removed, or deleted while private). */
    data object NotFound : ReadFailure

    /** No answer: offline, timeout or `5xx`/`503`. Transient; a retry may succeed. */
    data object Unavailable : ReadFailure

    /**
     * An answer this build cannot read: an unknown status, a missing or unknown-format document,
     * an undecodable body or another `4xx`. Retrying the same request does not help.
     */
    data object Unreadable : ReadFailure
}

/** A published revision as the public sees it (`Publication` in the contract). */
class Publication(
    val workId: WorkId,
    val revisionId: RevisionId,
    val title: String,
    val authorDisplayName: String,
    /** `null` when the provider sent no projection; distinct from [AuthorProjection.Unsupported]. */
    val author: AuthorProjection?,
    val publishedAtRfc3339: String,
    val document: Document,
    tags: List<PublicTag>,
    childTags: List<PublicTag>,
    images: List<ReaderImage> = emptyList(),
) {
    /** Form first, then themes; a copy, so the caller's list cannot change it later. */
    val tags: List<PublicTag> = tags.toList()

    /** The served revision's child themes; a copy, as [tags]. */
    val childTags: List<PublicTag> = childTags.toList()

    /** Pictures the App linked to this exact revision; a copy, as [tags]. The source names no right. */
    val images: List<ReaderImage> = images.toList()

    override fun equals(other: Any?): Boolean = other is Publication &&
        workId == other.workId &&
        revisionId == other.revisionId &&
        title == other.title &&
        authorDisplayName == other.authorDisplayName &&
        author == other.author &&
        publishedAtRfc3339 == other.publishedAtRfc3339 &&
        document == other.document &&
        tags == other.tags &&
        childTags == other.childTags &&
        images == other.images

    override fun hashCode(): Int = listOf(
        workId, revisionId, title, authorDisplayName, author, publishedAtRfc3339, document, tags, childTags, images,
    ).hashCode()

    override fun toString(): String = "Publication(workId=$workId, revisionId=$revisionId, format=${document.format})"
}

/** Author attribution (`AuthorProjection.kind`). */
sealed interface AuthorProjection {
    data class Linked(val author: PublicAuthorRef) : AuthorProjection

    /** The account was deleted; [label] is the attribution to show, without a link. */
    data class Deleted(val label: String) : AuthorProjection

    /** The account cannot be shown now; [label] is the attribution to show, without a link. */
    data class Unavailable(
        val label: String,
        /** `null` when absent/undeclared; distinct from [AccountKind.Member]. */
        val accountKind: AccountKind? = null,
    ) : AuthorProjection

    /** A kind this build does not know: show neither a link nor a guessed label. */
    data object Unsupported : AuthorProjection
}

/** Account kind declared by the provider (`principals.kind`). `null` means absent/undeclared. */
enum class AccountKind {
    Member,
    Bot,
    /** A value this build does not know; never interpreted as [Member]. */
    Unknown,
    ;

    companion object {
        fun fromWire(raw: String?): AccountKind? = when (raw) {
            null -> null
            "member" -> Member
            "bot" -> Bot
            else -> Unknown
        }
    }
}

/** Public author reference. Absent optional facts stay `null`, never a default. */
data class PublicAuthorRef(
    val penName: String,
    val handle: String,
    val href: String,
    val avatar: AvatarRef?,
    /** `null` when the provider did not say; distinct from `false`. */
    val isModerator: Boolean?,
    /** `null` when the provider did not say; distinct from [AccountKind.Member]. */
    val accountKind: AccountKind? = null,
)

/** A preset avatar resolved by the provider. */
data class AvatarRef(val id: String, val url128: String, val url256: String)

/** An active public tag of a published work. */
data class PublicTag(val tagId: String, val facet: String, val label: String, val slug: String)
