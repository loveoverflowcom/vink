package vink.mobile.shared.data

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.ReaderImage
import vink.mobile.shared.testing.SamplePictures

class ReaderImageFileTest {
    private fun listed(width: Int, height: Int) =
        ReaderImage(assertNotNull(AssetId.parse("019b8000-0000-7000-8000-000000000001")), width, height)

    @Test
    fun everyLayoutTheAppStoresIsReadAtItsListedSizeOnly() {
        for ((bytes, width, height) in listOf(
            Triple(SamplePictures.portrait, 48, 96),
            Triple(SamplePictures.losslessAlpha, 40, 30),
            Triple(SamplePictures.lossyAlpha, 40, 30),
        )) {
            assertTrue(isListedPicture(bytes, listed(width, height)), "$width × $height")
            assertFalse(isListedPicture(bytes, listed(height, width)), "turned $width × $height")
            for (cut in listOf(0, 12, 29, bytes.size / 2, bytes.size - 1)) {
                assertFalse(isListedPicture(bytes.copyOf(cut), listed(width, height)), "cut at $cut of $width × $height")
            }
            assertFalse(isListedPicture(bytes + 0, listed(width, height)), "bytes after the file")
        }
    }

    @Test
    fun anotherFileNeverReachesACodec() {
        assertFalse(isListedPicture(SamplePictures.animated, listed(16, 16)))
        val portrait = SamplePictures.portrait
        for ((at, value) in listOf(0 to 'X', 8 to 'P', 15 to 'Q', 23 to '!')) {
            assertFalse(isListedPicture(portrait.copyOf().also { it[at] = value.code.toByte() }, listed(48, 96)), "byte $at")
        }
        // A chunk that claims more than the file holds, up to the largest 32-bit length.
        val lying = portrait.copyOf().also { for (at in 16..19) it[at] = 0xff.toByte() }
        assertFalse(isListedPicture(lying, listed(48, 96)))
        assertFalse(isListedPicture("PNG".padEnd(64, 'x').encodeToByteArray(), listed(48, 96)))
    }

    @Test
    fun sizesOutsideTheDeviceBudgetAreRefusedWithoutOverflow() {
        assertTrue(admitsImageSize(1_920, 1_920))
        assertTrue(admitsImageSize(8_192, 450))
        for ((width, height) in listOf(0 to 10, 10 to -1, 8_193 to 1, 4_096 to 4_096, Int.MAX_VALUE to Int.MAX_VALUE)) {
            assertFalse(admitsImageSize(width, height), "$width × $height")
        }
    }
}
