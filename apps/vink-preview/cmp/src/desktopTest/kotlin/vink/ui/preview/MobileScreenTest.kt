package vink.ui.preview

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.LocalSaveableStateRegistry
import androidx.compose.runtime.saveable.SaveableStateRegistry
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.semantics.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.test.v2.runDesktopComposeUiTest
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.dp
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.*
import vink.ui.*

@OptIn(ExperimentalTestApi::class)
class MobileScreenTest {
    private val events = mutableListOf<String>()
    private val active = mutableStateOf(true)
    private val polite = SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite)

    private fun ComposeUiTest.mount(screen: String, scenario: String = "default") {
        setContent {
            CompositionLocalProvider(LocalMotionActive provides active.value, LocalPreviewLog provides { events.add(it) }) {
                VinkTheme(VinkPreferences(motion = MotionPreference.Reduce)) {
                    Column(Modifier.width(390.dp).verticalScroll(rememberScrollState()).padding(16.dp)) {
                        ScreenRecipe("screen.$screen", scenario)
                    }
                }
            }
        }
    }

    @Test fun guestReturnsWithoutReplayingTheOriginalAction() = runComposeUiTest {
        mount("reader")
        onNodeWithText("Chờ duyệt").assertDoesNotExist()
        onNodeWithText("Mình cũng nhớ tiếng mưa trên mái bếp.").assertDoesNotExist()
        onNodeWithContentDescription("Lưu").performScrollTo().performClick()
        onNodeWithText("Đăng nhập để lưu bài").assertExists()
        onNodeWithText("Dùng mật khẩu").performClick()
        onNodeWithContentDescription("Lưu").assertExists()
        onNodeWithContentDescription("Bỏ lưu").assertDoesNotExist()
        onNodeWithContentDescription("Lưu").performClick()
        onNodeWithContentDescription("Bỏ lưu").assertExists()
        onNodeWithContentDescription("Làm mới").performClick()
        onNodeWithContentDescription("Xem bản mới của tác phẩm").assert(polite).performClick()
        onNodeWithContentDescription("Làm mới").performClick()
        onNodeWithText("Chưa làm mới được").assertExists()
        onNodeWithContentDescription("Làm mới").performClick()
        onNodeWithText("Nội dung đã được ẩn").assertExists()
        onNodeWithContentDescription("Bỏ lưu").assertDoesNotExist()
        onNodeWithText("Khám phá").performClick()
        assertTrue(events.last().contains("#screen.explore"))
    }

    @Test fun replyTargetsTheNamedCommentAndCancelClearsOnlyTheLocalDraft() = runComposeUiTest {
        mount("reader", "feedback")
        onNodeWithContentDescription("Đang trả lời Nguyễn Hoài Thương").assertExists()
        onNodeWithText("Chờ duyệt").assertExists()
        onAllNodesWithText("Trả lời")[0].performScrollTo().performClick()
        onNodeWithContentDescription("Đang trả lời Lê Mai").assertExists()
        onNode(hasSetTextAction()).assertIsFocused().performTextInput("Giữ lại\n\n  Khổ thơ")
        onNodeWithText("Gửi").performClick()
        assertTrue(events.single().contains("submit intent"))
        onNode(hasSetTextAction()).assertTextContains("Giữ lại\n\n  Khổ thơ")
        onNodeWithText("Hủy").performClick()
        onNodeWithContentDescription("Đang trả lời Lê Mai").assertDoesNotExist()
        onNodeWithText("Gửi").assertIsNotEnabled()
    }

    @Test fun publicationHistoryControlsTabsToolsCountsAndReviewTargets() = runComposeUiTest {
        mount("desk")
        onNodeWithText("Đã đăng 5").assertIsSelected()
        onNodeWithContentDescription("Tìm").assertExists()
        onNodeWithContentDescription("Lọc và sắp xếp").assertExists()
        onNodeWithContentDescription("0 Thấm").assertExists()
        onNodeWithContentDescription("0 nhận xét").assertExists()
        onNodeWithText("1.200.000", useUnmergedTree = true).assertExists()
        onNodeWithText("Bản sửa đang chờ duyệt").assertHeightIsAtLeast(48.dp).performClick()
        assertTrue(events.last().contains("#review/street"))
        onNodeWithContentDescription("Lọc và sắp xếp").performClick()
        onNodeWithText("Tên A–Z").performClick()
        onNodeWithText("Xong").performClick()
        onNodeWithText("Bản nháp 3").performClick().assertIsSelected()
        onNodeWithContentDescription("Tìm").assertDoesNotExist()
        onNodeWithContentDescription("Lọc và sắp xếp").assertDoesNotExist()
        onNodeWithContentDescription("Sắp xếp").assertDoesNotExist()
        onNodeWithText("Chưa có bản công khai").assertDoesNotExist()
        val latest = onNodeWithText("Chợ Đồng Xuân lúc bốn giờ").fetchSemanticsNode()
        val oldest = onNodeWithText("Bản nháp mới").fetchSemanticsNode()
        assertTrue(latest.positionInRoot.y < oldest.positionInRoot.y)
        onNodeWithContentDescription("0 Thấm").assertDoesNotExist()
        onNodeWithText("Không được duyệt").performClick()
        assertTrue(events.last().contains("#review/letter"))
        onNodeWithText("Viết").performClick()
        assertTrue(events.last().contains("#screen.editor/default"))
    }

    @Test fun draftTabOpensWithoutToolsInTheMobileHost() {
        val out = File(System.getProperty("vink.captures") ?: "build/captures", "desk").apply { mkdirs() }
        for (theme in MobileMatrix.themes) for (scale in MobileMatrix.scales) {
            runDesktopComposeUiTest(390, 844) {
                val model = PreviewModel(PreviewConfig(entry = "screen.desk", theme = theme,
                    textScale = scale, motion = MotionPreference.Reduce))
                setContent { DiagnosticHost(model) }
                onNodeWithText("Bản nháp 3").performClick().assertIsSelected()
                onNodeWithContentDescription("Sắp xếp").assertDoesNotExist()
                onNodeWithContentDescription("Lọc và sắp xếp").assertDoesNotExist()
                onNodeWithText("Chợ Đồng Xuân lúc bốn giờ").assertIsDisplayed()
                onRoot().performMouseInput { moveTo(Offset(1f, 1f)) }
                waitForIdle()
                val name = "drafts--${theme.value}--390--text${(scale * 100).toInt()}.png"
                ImageIO.write(onRoot().captureToImage().toAwtImage(), "png", File(out, name))
            }
        }
    }

    @Test fun publishedSearchRestoresTheSubmittedQueryOnlyInsideSearch() = runComposeUiTest {
        mount("desk")
        onNodeWithContentDescription("Tìm").performClick()
        onNode(hasSetTextAction()).performTextInput("Ngõ")
        onNode(hasSetTextAction()).performImeAction()
        onNodeWithText("Ngõ chiều mưa").assertExists()
        onNodeWithText("Cái ấm sứt vòi").assertDoesNotExist()
        onNodeWithContentDescription("Về Bàn viết").performClick()
        onNodeWithText("Cái ấm sứt vòi").assertExists()
        onNodeWithContentDescription("Tìm").performClick()
        onNode(hasSetTextAction()).assertTextContains("Ngõ")
        onNodeWithText("Cái ấm sứt vòi").assertDoesNotExist()
        onNodeWithContentDescription("Xóa chữ").performClick()
        onNodeWithText("Cái ấm sứt vòi").assertExists()
    }

    @Test fun deskSearchTakesFocusOnlyWhenTheReaderOpensIt() = runComposeUiTest {
        // A focused field raises the touch keyboard, which covers the only action at large text.
        mount("desk", "no-results")
        val field = onNode(hasSetTextAction())
        field.assertIsNotFocused()
        onNodeWithText("Xóa tìm kiếm").performScrollTo().performClick()
        field.assertIsNotFocused()
        onNodeWithContentDescription("Về Bàn viết").performScrollTo().performClick()
        onNodeWithContentDescription("Tìm").performClick()
        field.assertIsFocused()
        onNodeWithContentDescription("Về Bàn viết").performClick()
        onNodeWithContentDescription("Tìm").performClick()
        field.assertIsFocused()
    }

    @Test fun deskSearchKeepsTheTypingStateWhenTheHostIsRebuilt() = rebuildKeepsTyping("screen.desk")

    @Test fun exploreSearchKeepsTheTypingStateWhenTheHostIsRebuilt() = rebuildKeepsTyping("screen.explore")

    private fun rebuildKeepsTyping(screen: String) = runComposeUiTest {
        val registry = mutableStateOf<SaveableStateRegistry?>(SaveableStateRegistry(null) { true })
        setContent {
            VinkTheme(VinkPreferences(motion = MotionPreference.Reduce)) {
                registry.value?.let {
                    CompositionLocalProvider(LocalSaveableStateRegistry provides it) {
                        Column(Modifier.width(390.dp)) { ScreenRecipe(screen, "no-results") }
                    }
                }
            }
        }
        // A system host saves first and removes the screen after, while the field still has focus.
        fun rebuild() {
            val saved = runOnIdle { registry.value!!.performSave().also { registry.value = null } }
            runOnIdle { registry.value = SaveableStateRegistry(saved) { true } }
            waitForIdle()
        }
        val field = onNode(hasSetTextAction())
        rebuild()
        field.assertIsNotFocused().performClick()
        field.performTextReplacement("Mưa")
        rebuild()
        field.assertTextContains("Mưa").assertIsFocused()
    }

    @Test fun missingTitleOffersAnInsertionWithoutTouchingTheBody() = runComposeUiTest {
        mount("editor")
        onNodeWithText("Gửi duyệt").assertDoesNotExist()
        val field = onNode(hasSetTextAction())
        val text = "Một ngày\n\n  # Không lấy làm tên"
        field.performTextReplacement(text)
        onNodeWithText("Gửi duyệt").performClick()
        onNodeWithText("Cần tiêu đề để gửi").assert(polite)
        onNodeWithContentDescription("Thêm tiêu đề").performClick()
        field.assertTextContains("# \n$text").assertIsFocused()
        assertEquals(TextRange(2), field.fetchSemanticsNode().config[SemanticsProperties.TextSelectionRange])
        field.performTextInput("Mùa hè")
        onNodeWithText("Gửi duyệt").performClick()
        onNode(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "Chỉ mình bạn thấy cho đến khi bài được duyệt.")).assertExists()
        onNode(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Switch)).assertDoesNotExist()
        onNodeWithText("Thơ").performClick()
        onNodeWithText("Mưa").performClick()
        assertTrue(events.none { "submit public" in it })
        onAllNodes(hasText("Gửi duyệt") and hasClickAction()).onLast().performClick()
        assertTrue(events.last().contains("submit public (sample) · Thơ · 3"))
        assertTrue(events.none { "Mùa hè" in it })
    }

    @Test fun failedSaveKeepsTheLatestTextThroughBackStayAndRetry() = runComposeUiTest {
        mount("editor", "error")
        val text = "Bản viết tiếp\n\n  Tiếng mưa"
        val field = onNode(hasSetTextAction())
        field.performTextReplacement(text)
        onNodeWithText("Chưa lưu được").assert(polite)
        onNodeWithContentDescription("Về Bàn viết").performClick()
        onNodeWithText("Lưu trước khi rời đi?").assertExists()
        onNodeWithText("Ở lại viết").performClick()
        field.assertTextContains(text)
        onNodeWithText("Thử lại").performClick()
        field.assertTextContains(text)
        onNodeWithText("Lưu").assertIsNotEnabled()
        assertTrue(events.single().contains("save (sample)"))
    }

    @Test fun stayingAfterConflictNeverGrantsOverwritePermission() = runComposeUiTest {
        mount("editor", "conflict")
        onNodeWithText("Ở lại viết").performClick()
        val text = "Giữ bản của tôi"
        onNode(hasSetTextAction()).performTextReplacement(text)
        runOnIdle { active.value = false }
        runOnIdle { active.value = true }
        onNodeWithText("Ở lại viết").performClick()
        onNode(hasSetTextAction()).assertTextContains(text)
        onNodeWithText("Lưu").performClick()
        onNodeWithText("Lưu đè sẽ thay bản đó.").assertExists()
        assertTrue(events.isEmpty())
        onNodeWithText("Lưu đè").performClick()
        onNode(hasSetTextAction()).assertTextContains(text)
        assertTrue(events.single().contains("overwrite"))
    }

    @Test fun sampleLoginNeverLogsCredentialsOrOffersAFontOverride() = runComposeUiTest {
        mount("me", "auth-required")
        onNodeWithContentDescription("Email").performTextInput("reader@example.invalid")
        onNodeWithContentDescription("Mật khẩu").performTextInput("demo")
        onNodeWithContentDescription("Hiện mật khẩu").performClick()
        onNodeWithContentDescription("Ẩn mật khẩu").assertExists()
        onNodeWithText("Đăng nhập").performClick()
        onNodeWithContentDescription("Đã đọc 2 giờ trước").assertExists()
        onNodeWithText("Đã lưu").assertExists()
        onNodeWithText("Hồ sơ").performClick()
        onNodeWithContentDescription("Về Tài khoản").performClick()
        onNodeWithText("Cài đặt").performClick()
        onNodeWithText("Chế độ màu").assertExists()
        onNodeWithText("Cỡ chữ").assertDoesNotExist()
        assertTrue(events.isEmpty())
    }
}
