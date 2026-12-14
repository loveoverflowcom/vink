package vink.mobile.shared.data

import okio.IOException
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.AvatarRef
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.product.common.v1.AuthorProjection as WireAuthor
import vink.product.common.v1.PublicTag as WireTag
import vink.product.publication.v1.Publication as WirePublication
import vink.product.publication.v1.ReaderResponse

/** Decode a successful Reader response. No generated message escapes this boundary. */
internal fun decodeReader(expected: WorkId, bytes: ByteArray): ReaderResult {
    val reply = try {
        ReaderResponse.ADAPTER.decode(bytes)
    } catch (_: IOException) {
        return ReadFailure.Unreadable
    } catch (_: IllegalArgumentException) {
        return ReadFailure.Unreadable
    }
    // A future oneof arm alone gives no answer. Extra fields beside a known arm are fine.
    val work = reply.published?.work_id ?: reply.hidden?.work_id ?: reply.author_deleted?.work_id
        ?: reply.review_withdrawn?.work_id
    if (work != expected.value) return ReadFailure.Unreadable
    return when {
        reply.published != null -> reply.published.toReader(expected)
        reply.hidden != null -> ReaderOutcome.Hidden(expected)
        reply.author_deleted != null -> ReaderOutcome.AuthorDeleted(expected)
        reply.review_withdrawn != null -> ReaderOutcome.ReviewWithdrawn(expected, reply.review_withdrawn.author_name)
        else -> ReadFailure.Unreadable
    }
}

private fun WirePublication.toReader(work: WorkId): ReaderResult {
    val revision = RevisionId.parse(revision_id) ?: return ReadFailure.Unreadable
    val body = document ?: return ReadFailure.Unreadable
    val format = DocumentFormat.fromWire(body.format) ?: return ReadFailure.Unreadable
    return ReaderOutcome.Published(
        Publication(
            workId = work,
            revisionId = revision,
            title = title,
            authorDisplayName = author_display_name,
            author = author?.toCore(),
            publishedAtRfc3339 = published_at_rfc3339,
            document = Document(format, body.source),
            tags = tags.map { it.toCore() },
            childTags = child_tags.map { it.toCore() },
        ),
    )
}

private fun WireTag.toCore() = PublicTag(tag_id, facet, label, slug)

private fun WireAuthor.toCore(): AuthorProjection = when {
    linked != null -> AuthorProjection.Linked(
        PublicAuthorRef(
            linked.pen_name, linked.handle, linked.href,
            linked.avatar?.let { AvatarRef(it.id, it.url_128, it.url_256) },
            linked.is_moderator,
        ),
    )
    deleted != null -> AuthorProjection.Deleted(deleted.label)
    unavailable != null -> AuthorProjection.Unavailable(unavailable.label)
    else -> AuthorProjection.Unsupported
}
