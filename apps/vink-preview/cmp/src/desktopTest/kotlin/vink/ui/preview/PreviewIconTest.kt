package vink.ui.preview

import kotlin.test.Test
import kotlin.test.assertEquals

class PreviewIconTest {
    @Test
    fun windowIconIsTheApprovedBadge() {
        val badge = PreviewIcon.load()
        assertEquals(512 to 512, badge.width to badge.height)
        // Rounded corner, purple plate and the first quote of quote-badge.svg.
        assertEquals(0, badge.getRGB(0, 0) ushr 24)
        assertEquals(0xFF2B1050.toInt(), badge.getRGB(256, 40))
        assertEquals(0xFFF0E3FF.toInt(), badge.getRGB(172, 320))
    }
}
