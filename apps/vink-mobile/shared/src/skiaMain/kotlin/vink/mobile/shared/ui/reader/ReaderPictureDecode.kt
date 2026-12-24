package vink.mobile.shared.ui.reader

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asComposeImageBitmap
import androidx.compose.ui.unit.IntSize
import org.jetbrains.skia.Bitmap
import org.jetbrains.skia.Codec
import org.jetbrains.skia.Data

/** Desktop and iOS: the codec Compose already ships. It scales while decoding, so [output] is the peak. */
internal actual fun decodePicture(bytes: ByteArray, source: IntSize, output: IntSize): ImageBitmap? {
    val data = Data.makeFromBytes(bytes)
    try {
        val codec = Codec.makeFromData(data)
        try {
            if (codec.width != source.width || codec.height != source.height) return null
            val bitmap = Bitmap()
            try {
                check(bitmap.allocPixels(codec.imageInfo.withWidthHeight(output.width, output.height)))
                // Reads every pixel now and throws for an incomplete or damaged file.
                codec.readPixels(bitmap)
                bitmap.setImmutable()
                return bitmap.asComposeImageBitmap()
            } catch (failure: Exception) {
                bitmap.close()
                throw failure
            }
        } finally {
            codec.close()
        }
    } finally {
        data.close()
    }
}
