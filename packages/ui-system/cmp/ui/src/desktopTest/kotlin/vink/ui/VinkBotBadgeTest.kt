package vink.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performFirstLinkClick
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

@OptIn(ExperimentalTestApi::class)
class VinkBotBadgeTest {
    private fun collectTexts(node: SemanticsNode, out: MutableList<String>) {
        // A cleared avatar can still add its own description. A decorative icon must add none.
        assertEquals(null, node.config.getOrNull(SemanticsProperties.ContentDescription))
        node.config.getOrNull(SemanticsProperties.Text)?.forEach { value ->
            if (value.text.isNotEmpty()) out += value.text
        }
        if (node.config.isClearingSemantics) return
        node.children.forEach { child -> collectTexts(child, out) }
    }

    @Test
    fun botBadgeSitsOutsideProfileLinkAndBetweenNameAndDate() = runComposeUiTest {
        var opened = 0
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                VinkAuthorByline(
                    name = "Gợi Chuyện",
                    identityKey = "goi-chuyen-7k2m",
                    modifier = Modifier.testTag("byline"),
                    meta = listOf("30/10/2026 (UTC)"),
                    size = AvatarSize.Reader,
                    onOpenProfile = { opened++ },
                    isBot = true,
                )
            }
        }
        waitForIdle()

        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(1)
        onNode(hasText("Bot") and hasClickAction(), useUnmergedTree = true).assertDoesNotExist()
        onNodeWithText("Gợi Chuyện", useUnmergedTree = true).performFirstLinkClick()
        waitForIdle()
        assertEquals(1, opened)

        val ordered = mutableListOf<String>()
        collectTexts(onNodeWithTag("byline", useUnmergedTree = true).fetchSemanticsNode(), ordered)
        assertEquals(listOf("Gợi Chuyện", "Bot", "30/10/2026 (UTC)"), ordered)
    }

    @Test
    fun wholeBadgeMeetsMinimumHeightAtDefaultScaleAndHasNoClickTarget() = runComposeUiTest {
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                VinkBotBadge(modifier = Modifier.testTag("badge"))
            }
        }
        val bounds = onNodeWithTag("badge").assertIsDisplayed().getUnclippedBoundsInRoot()
        assertTrue(bounds.bottom - bounds.top >= 22.dp, "Badge shorter than 22dp: $bounds")
        onAllNodes(hasClickAction(), useUnmergedTree = true).assertCountEquals(0)
    }

    @Test
    fun blankNameOrMemberNamedBotRendersNoBadge() = runComposeUiTest {
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                Box {
                    VinkAuthorByline(name = "  ", identityKey = null, isBot = true)
                    VinkAuthorByline(name = "Bot", identityKey = "member-bot", isBot = false)
                }
            }
        }
        waitForIdle()

        // Only the member's own pen name "Bot" exists; neither line adds a BotBadge pill.
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(1)
    }

    @Test
    fun longBotNameWrapsBadgeBelowNameAt320dpAnd200PercentScale() = runComposeUiTest {
        val longName = "Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền Thượng"
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(density = 1f, fontScale = 2f)) {
                VinkTheme(VinkPreferences(), systemDark = true) {
                    Box(Modifier.width(320.dp)) {
                        VinkAuthorByline(
                            name = longName,
                            identityKey = "goi-chuyen-long",
                            meta = listOf("30/10/2026 (UTC)"),
                            size = AvatarSize.Reader,
                            narrow = true,
                            isBot = true,
                        )
                    }
                }
            }
        }
        waitForIdle()

        val nameBounds = onNodeWithText(longName, useUnmergedTree = true).assertIsDisplayed().getUnclippedBoundsInRoot()
        val badgeBounds = onNodeWithText("Bot", useUnmergedTree = true).assertIsDisplayed().getUnclippedBoundsInRoot()
        assertTrue(badgeBounds.left >= 0.dp && badgeBounds.right <= 320.dp, "Bot badge clipped horizontally: $badgeBounds")
        assertTrue(badgeBounds.top >= nameBounds.bottom - 1.dp, "Expected Bot badge below wrapped long name: name=$nameBounds badge=$badgeBounds")
    }
}
