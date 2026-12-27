package vink.mobile.shared.data

import okio.IOException
import vink.mobile.core.Document
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AccountKind
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.AvatarRef
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderResult
import vink.mobile.core.reader.isCanonicalUuid
import vink.product.common.v1.AuthorProjection as WireAuthor
import vink.product.common.v1.PublicTag as WireTag
import vink.product.publication.v1.Publication as WirePublication
import vink.product.publication.v1.ReaderResponse
import vink.product.writing.v1.DraftImage as WireImage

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
        reply.review_withdrawn != null -> ReaderOutcome.ReviewWithdrawn(
            expected,
            reply.review_withdrawn.author_name,
            AccountKind.fromWire(reply.review_withdrawn.account_kind),
        )
        else -> ReadFailure.Unreadable
    }
}

private fun WirePublication.toReader(work: WorkId): ReaderResult {
    val revision = RevisionId.parse(revision_id) ?: return ReadFailure.Unreadable
    val body = document ?: return ReadFailure.Unreadable
    val document = Document.fromPublication(body.format, body.source) ?: return ReadFailure.Unreadable
    return ReaderOutcome.Published(
        Publication(
            workId = work,
            revisionId = revision,
            title = title,
            authorDisplayName = author_display_name,
            author = author?.toCore(),
            publishedAtRfc3339 = published_at_rfc3339,
            document = document,
            tags = tags.map { it.toCore() },
            childTags = child_tags.map { it.toCore() },
            images = if (isCanonicalUuid(work.value) && isCanonicalUuid(revision.value)) {
                images.mapNotNull { it.toCore() }.distinctBy { it.asset }
            } else {
                emptyList()
            },
        ),
    )
}

// A state, type or size this build does not know leaves the description in the text. It never
// fails the whole read.
private fun WireImage.toCore(): ReaderImage? {
    val asset = AssetId.parse(asset_id) ?: return null
    val stored = image?.takeIf { state == "ready" && it.mime == READER_IMAGE_MIME } ?: return null
    if (!admitsImageSize(stored.width, stored.height)) return null
    return ReaderImage(asset, stored.width, stored.height)
}

private fun WireTag.toCore() = PublicTag(tag_id, facet, label, slug)

private fun WireAuthor.toCore(): AuthorProjection = when {
    linked != null -> AuthorProjection.Linked(
        PublicAuthorRef(
            linked.pen_name, linked.handle, linked.href,
            linked.avatar?.let { AvatarRef(it.id, it.url_128, it.url_256) },
            linked.is_moderator,
            AccountKind.fromWire(linked.account_kind),
        ),
    )
    deleted != null -> AuthorProjection.Deleted(deleted.label)
    unavailable != null -> AuthorProjection.Unavailable(
        unavailable.label,
        AccountKind.fromWire(unavailable.account_kind),
    )
    else -> AuthorProjection.Unsupported
}
