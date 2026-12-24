package vink.mobile.shared.data

import vink.mobile.core.reader.ReaderImage

internal const val READER_IMAGE_MIME = "image/webp"

/** Largest file taken into memory: the App stores at most 1920 × 1920 pixels, lossless with alpha at worst. */
internal const val READER_IMAGE_MAX_BYTES = 16 * 1024 * 1024

// Device ceilings, above what `services/vink-media` stores today (12 MiB in, 1920 × 1920 out, 8192 per edge).
private const val MAX_EDGE = 8_192
private const val MAX_PIXELS = 4L * 1024 * 1024

internal fun admitsImageSize(width: Int, height: Int): Boolean =
    width in 1..MAX_EDGE && height in 1..MAX_EDGE && width.toLong() * height <= MAX_PIXELS

/**
 * Whether [bytes] are one complete still WebP of exactly the size the App listed. Reads the
 * container only, before any pixel memory exists: a cut, animated or other file never reaches a
 * codec. The three layouts are the ones `vink-media` writes: `VP8 `, `VP8L` and `VP8X` with alpha.
 */
internal fun isListedPicture(bytes: ByteArray, image: ReaderImage): Boolean {
    if (bytes.size !in 30..READER_IMAGE_MAX_BYTES) return false

    fun byte(at: Int) = bytes[at].toInt() and 0xff
    fun littleEndian(at: Int, count: Int) = (0 until count).fold(0L) { value, i -> value or (byte(at + i).toLong() shl (8 * i)) }
    fun matches(at: Int, tag: String) = tag.indices.all { byte(at + it) == tag[it].code }

    if (!matches(0, "RIFF") || !matches(8, "WEBP") || littleEndian(4, 4) != bytes.size - 8L) return false
    // Every chunk must fit, so a truncated payload is refused by its own length.
    var at = 12
    var frames = 0
    while (at < bytes.size) {
        if (bytes.size - at < 8) return false
        val length = littleEndian(at + 4, 4)
        if (length > bytes.size - at - 8L) return false
        if (matches(at, "VP8 ") || matches(at, "VP8L")) frames++
        if (matches(at, "ANIM") || matches(at, "ANMF")) return false
        at += 8 + (length + length % 2).toInt()
    }
    if (at != bytes.size || frames != 1) return false

    val width: Long
    val height: Long
    when {
        matches(12, "VP8X") -> {
            width = littleEndian(24, 3) + 1
            height = littleEndian(27, 3) + 1
        }
        matches(12, "VP8L") -> {
            if (byte(20) != 0x2f) return false
            val size = littleEndian(21, 4)
            width = (size and 0x3fff) + 1
            height = (size shr 14 and 0x3fff) + 1
        }
        matches(12, "VP8 ") -> {
            if (byte(23) != 0x9d || byte(24) != 0x01 || byte(25) != 0x2a) return false
            width = littleEndian(26, 2) and 0x3fff
            height = littleEndian(28, 2) and 0x3fff
        }
        else -> return false
    }
    return width == image.width.toLong() && height == image.height.toLong()
}
