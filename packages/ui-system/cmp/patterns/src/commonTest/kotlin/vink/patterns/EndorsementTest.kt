package vink.patterns

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import vink.ui.IconName
import vink.ui.toggleGlyph

/** The same copy oracle as the Leptos `endorsement_copy_names_its_target_and_keeps_counts_apart`. */
class EndorsementTest {
    @Test
    fun copyNamesItsTargetAndTheSelectedNameContainsTheLabel() {
        assertEquals("Thấm", EndorsementKind.Work.copy.label)
        assertEquals("Bỏ Thấm", EndorsementKind.Work.copy.selectedName)
        assertEquals("lượt Thấm", EndorsementKind.Work.copy.countUnit)
        assertEquals("Đang gửi Thấm…", EndorsementKind.Work.copy.pendingOn)
        assertEquals("Đang bỏ Thấm…", EndorsementKind.Work.copy.pendingOff)
        assertEquals("Không thể Thấm lúc này.", EndorsementKind.Work.copy.failed)
        assertEquals("Chưa rõ bạn đã Thấm chưa.", EndorsementKind.Work.copy.unknown)
        assertEquals("Bạn không thể tự Thấm tác phẩm của mình.", EndorsementKind.Work.reason(EndorsementBlock.OwnContent))
        assertEquals("Ưng", EndorsementKind.Comment.copy.label)
        assertEquals("Bỏ Ưng", EndorsementKind.Comment.copy.selectedName)
        assertEquals("lượt Ưng", EndorsementKind.Comment.copy.countUnit)
        assertEquals("Đang gửi Ưng…", EndorsementKind.Comment.copy.pendingOn)
        assertEquals("Chưa rõ bạn đã Ưng chưa.", EndorsementKind.Comment.copy.unknown)
        assertEquals("Bạn không thể tự Ưng nhận xét của mình.", EndorsementKind.Comment.reason(EndorsementBlock.OwnContent))
        assertEquals("Cần đăng nhập để Ưng.", EndorsementKind.Comment.reason(EndorsementBlock.SignedOut))
        assertEquals("Tạm chưa thể Ưng.", EndorsementKind.Comment.reason(EndorsementBlock.Unavailable))
        for (kind in EndorsementKind.entries) {
            assertTrue(kind.copy.selectedName.lowercase().contains(kind.copy.label.lowercase()), kind.id)
            for (block in EndorsementBlock.entries) assertTrue(kind.reason(block).isNotBlank(), "$kind $block")
        }
        assertEquals("Cần đăng nhập để Thấm.", EndorsementKind.Work.reason(EndorsementBlock.SignedOut))
    }

    @Test
    fun endorsementsKeepTheirOutlinedGlyphAcrossConfirmedAndUnknownValues() {
        for ((kind, expected) in listOf(
            EndorsementKind.Work to IconName.PenFlight,
            EndorsementKind.Comment to IconName.HeartOutline,
        )) {
            for (pressed in listOf(true, false, null)) {
                assertEquals(expected, toggleGlyph(kind.icon, null, pressed), kind.id)
            }
        }
    }
}
