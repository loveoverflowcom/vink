package vink.patterns

import kotlin.test.Test
import kotlin.test.assertEquals

class WorkRowTest {
    /** The vectors of `format_vi_compact` (packages/vink-intl), so Web and CMP show the same number. */
    @Test
    fun publicTotalsRoundDownToTheVietnameseShortForm() {
        for ((count, shown) in listOf(
            310L to "310", 999L to "999", 1_000L to "1 N", 1_099L to "1 N", 1_234L to "1,2 N", 9_999L to "9,9 N",
            12_500L to "12 N", 999_999L to "999 N", 1_000_000L to "1 Tr", 1_234_567L to "1,2 Tr", 1_250_000L to "1,2 Tr",
            12_000_000L to "12 Tr", 1_234_000_000L to "1.234 Tr",
        )) assertEquals(shown, compactCount(count))
    }

    @Test
    fun screenReadersHearTheFullNumberAndANamedZero() {
        assertEquals("1.234.567 lượt xem", countName(1_234_567, "lượt xem"))
        assertEquals("Chưa có nhận xét", countName(0, "nhận xét"))
    }
}
