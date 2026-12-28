package vink.ui.diagnostic

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class LegalLinksTest {
    @get:Rule val ui = createAndroidComposeRule<DiagnosticActivity>()

    private fun account(scenario: String) = ui.runOnIdle {
        ui.activity.model.update("account") { it.copy(entry = "screen.me", scenario = scenario) }
    }

    private fun open(label: String, path: String) {
        val before = ui.runOnIdle { ui.activity.model.log.size }
        ui.onNode(hasText(label) and hasClickAction())
            .performScrollTo().assertIsDisplayed().assertHeightIsAtLeast(48.dp).performClick()
        ui.runOnIdle {
            val log = ui.activity.model.log
            val requests = log.take(log.size - before).filter { "openWeb → " in it }
            assertEquals(listOf("$path (sample)"), requests.map { it.substringAfter("openWeb → ") })
        }
    }

    @Test fun loginKeepsInputAndErrorAfterOpeningLegalLinks() {
        account("auth-required")
        val email = ui.onNodeWithContentDescription("Email")
        email.performScrollTo().performClick().performTextInput("sample@example.invalid")
        ui.onNodeWithText("Đăng nhập").performScrollTo().performClick()
        ui.onNodeWithText("Nhập email và mật khẩu.").assertExists()
        open("Điều khoản", "/terms")
        open("Quyền riêng tư", "/privacy")
        email.performScrollTo().assertTextContains("sample@example.invalid")
        ui.onNodeWithText("Nhập email và mật khẩu.").assertExists()
    }

    @Test fun settingsKeepsDarkThemeAfterOpeningLegalLinks() {
        account("default")
        ui.onNodeWithText("Cài đặt").performScrollTo().performClick()
        ui.onNodeWithText("Tối").performScrollTo().performClick()
        ui.onNodeWithContentDescription("Về Vink").assertExists()
        open("Điều khoản sử dụng", "/terms")
        open("Chính sách quyền riêng tư", "/privacy")
        ui.onNodeWithText("Tối").performScrollTo().assertIsSelected()
    }
}
