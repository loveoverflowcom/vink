package vink.mobile.shared.ui.reader

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.unit.IntSize
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.test.runTest
import vink.mobile.core.reader.AssetId
import vink.mobile.core.reader.ReaderImage
import vink.mobile.shared.testing.SamplePictures

/** Runs on Desktop and on the iOS simulator, which share this decoder. */
class ReaderPictureDecodeTest {
    private fun listed(width: Int, height: Int) =
        ReaderImage(assertNotNull(AssetId.parse("019b8000-0000-7000-8000-000000000001")), width, height)

    private fun ImageBitmap.corners(): List<Color> {
        val pixels = toPixelMap()
        val (x, y) = width / 4 to height / 4
        return listOf(pixels[x, y], pixels[width - 1 - x, y], pixels[x, height - 1 - y], pixels[width - 1 - x, height - 1 - y])
    }

    private fun assertNear(expected: Color, actual: Color, what: String) = assertTrue(
        listOf(expected.red - actual.red, expected.green - actual.green, expected.blue - actual.blue).all { abs(it) < 0.12f },
        "$what expected=$expected actual=$actual",
    )

    private val red = Color(200, 40, 40)
    private val green = Color(40, 160, 60)
    private val blue = Color(40, 60, 200)

    @Test
    fun anUprightPictureKeepsItsCornersAtFullAndReducedSize() = runTest {
        for (output in listOf(IntSize(48, 96), IntSize(24, 48))) {
            val bitmap = assertNotNull(decodeReaderPicture(SamplePictures.portrait, listed(48, 96), output))
            assertEquals(output, IntSize(bitmap.width, bitmap.height))
            val corners = bitmap.corners()
            listOf(red, green, blue, Color(230, 200, 60)).zip(corners).forEachIndexed { i, (want, got) -> assertNear(want, got, "$output corner $i") }
        }
    }

    @Test
    fun transparencySurvivesBothAlphaLayouts() = runTest {
        for (bytes in listOf(SamplePictures.losslessAlpha, SamplePictures.lossyAlpha)) {
            val corners = assertNotNull(decodeReaderPicture(bytes, listed(40, 30), IntSize(40, 30))).corners()
            assertNear(red, corners[0], "opaque corner")
            assertEquals(1f, corners[0].alpha)
            assertEquals(0f, corners[3].alpha)
        }
    }

    @Test
    fun aDamagedOrMislabelledFileIsNoPicture() = runTest {
        val portrait = SamplePictures.portrait
        assertNull(decodeReaderPicture(portrait.copyOf(portrait.size / 2), listed(48, 96), IntSize(48, 96)))
        assertNull(decodeReaderPicture(portrait, listed(96, 48), IntSize(96, 48)))
        assertNull(decodeReaderPicture(ByteArray(64), listed(48, 96), IntSize(48, 96)))
    }
}
