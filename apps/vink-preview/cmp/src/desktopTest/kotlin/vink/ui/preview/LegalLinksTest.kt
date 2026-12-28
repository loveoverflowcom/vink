package vink.ui.preview

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.dp
import kotlin.test.*
import vink.ui.*

@OptIn(ExperimentalTestApi::class)
class LegalLinksTest {
    private val events = mutableListOf<String>()
    private val height = mutableStateOf(740.dp)

    private fun ComposeUiTest.mount(scenario: String, id: String = "screen.me") = setContent {
        CompositionLocalProvider(LocalPreviewLog provides { events.add(it) }) {
            VinkTheme(VinkPreferences(motion = MotionPreference.Reduce)) {
                Box(Modifier.size(320.dp, height.value)) { ScreenRecipe(id, scenario) }
            }
        }
    }

    private fun ComposeUiTest.open(label: String, path: String) {
        val link = onNode(hasText(label) and hasClickAction())
        link.performScrollTo().assertHeightIsAtLeast(48.dp)
        assertEquals("mở trang Web", link.fetchSemanticsNode().config[SemanticsActions.OnClick].label)
        link.performClick()
        runOnIdle {
            assertEquals(listOf("openWeb → $path (sample)"), events)
            events.clear()
        }
    }

    @Test fun discoveryHasNoLegalFooter() = runComposeUiTest {
        mount("default", "screen.explore")
        onNodeWithText("Điều khoản", substring = true).assertDoesNotExist()
        onNodeWithText("Quyền riêng tư", substring = true).assertDoesNotExist()
    }

    @Test fun readerLoginDoesNotOfferLegalLinks() = runComposeUiTest {
        mount("default", "screen.reader")
        onNodeWithContentDescription("Lưu").performClick()
        onNodeWithText("Đăng nhập để lưu bài").assertExists()
        onNodeWithText("Điều khoản", substring = true).assertDoesNotExist()
        onNodeWithText("Quyền riêng tư", substring = true).assertDoesNotExist()
    }

    @Test fun settingsKeepsAppearanceAndSeparatesAccountPrivacyFromTheLegalPage() = runComposeUiTest {
        mount("default")
        onNodeWithText("Cài đặt").performScrollTo().performClick()
        onNodeWithContentDescription("Về Vink").assertExists()
        onNodeWithText("Quyền riêng tư").assertHasClickAction()
        onNodeWithText("Tối").performScrollTo().performClick()
        open("Điều khoản sử dụng", "/terms")
        open("Chính sách quyền riêng tư", "/privacy")
        onNodeWithText("Tối").assertIsSelected()
        onNodeWithText("Đăng xuất").assertExists()
    }

    @Test fun linksScrollWithTheFormAndNeverForwardOrClearInput() = runComposeUiTest {
        mount("auth-required")
        val email = onNodeWithContentDescription("Email")
        val password = onNodeWithContentDescription("Mật khẩu")
        email.performTextInput("sample@example.invalid")
        onNodeWithText("Đăng nhập").performClick()
        onNodeWithText("Nhập email và mật khẩu.").assertExists()
        open("Điều khoản", "/terms")
        onNodeWithText("Nhập email và mật khẩu.").assertExists()
        password.performTextInput("demo")
        // Reduce the available viewport as a host with an IME would, without remounting.
        runOnIdle { height.value = 300.dp }
        onNodeWithText("Quyền riêng tư").assertIsNotDisplayed()
        open("Quyền riêng tư", "/privacy")
        open("Quyền riêng tư", "/privacy")
        runOnIdle { height.value = 740.dp }
        email.performScrollTo().assertTextContains("sample@example.invalid")
        onNodeWithContentDescription("Hiện mật khẩu").performClick()
        password.assertTextContains("demo")
    }
}
