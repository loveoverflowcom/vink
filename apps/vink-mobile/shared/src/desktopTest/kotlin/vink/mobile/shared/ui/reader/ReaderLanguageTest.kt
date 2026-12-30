package vink.mobile.shared.ui.reader

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.test.v2.runSkikoComposeUiTest
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking
import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.reader.AccountKind
import vink.mobile.core.reader.AuthorProjection
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguageReadResult
import vink.mobile.core.reader.ReadingLanguageState
import vink.ui.MotionPreference
import vink.ui.ThemePreference
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

@OptIn(ExperimentalTestApi::class)
class ReaderLanguageTest {
    private val workA = WorkId("33333333-3333-4333-8333-333333333333")

    private fun publication(revision: String = "rev-1"): Publication {
        val longPoem = (1..30).joinToString("\n\n") { "Khổ thơ thứ $it vẫn giữ nguyên tiếng Việt." }
        return Publication(
            workId = workA,
            revisionId = RevisionId(revision),
            title = "Mưa trên phố cũ",
            authorDisplayName = "Nhật Ánh",
            author = AuthorProjection.Linked(
                PublicAuthorRef(
                    penName = "Nhật Ánh",
                    handle = "nhat-anh",
                    href = "/@nhat-anh",
                    avatar = null,
                    isModerator = false,
                ),
            ),
            publishedAtRfc3339 = "2026-10-30T08:00:00Z",
            document = Document(DocumentFormat.Markdown, "# Mưa trên phố cũ\n\n$longPoem"),
            tags = emptyList(),
            childTags = emptyList(),
        )
    }

    @Test
    fun englishRefreshIsQuietInBackgroundAndRemovesStaleContentWhenHidden() = runComposeUiTest {
        val initial = ReaderState.mount(workA)
        val article = initial.state.complete(initial.load!!, ReaderOutcome.Published(publication()))
        var refresh = article.accept(ReaderIntent.Refresh)
        var state by mutableStateOf(refresh.state.complete(refresh.load!!, ReadFailure.Unavailable))
        val language = ReadingLanguageState.load(ReadingLanguageReadResult.Ok(null), listOf("en-US"))
        val opened = mutableListOf<String>()
        setContent {
            VinkTheme(VinkPreferences()) {
                ReaderScreen(state = state, onIntent = { refresh = state.accept(it); state = refresh.state },
                    onOpenHref = { opened.add(it) }, language = ReaderLanguageUi(language, {}, {}))
            }
        }
        onNodeWithText("Couldn’t refresh").assertDoesNotExist()
        onNodeWithContentDescription("Refresh").performClick()
        state = state.complete(refresh.load!!, ReadFailure.Unavailable)
        onNodeWithText("Couldn’t refresh").assertExists()
        onNodeWithText("Retry").performClick()
        val newer = publication("rev-2")
        state = state.complete(refresh.load!!, ReaderOutcome.Published(newer))
        onNodeWithText("Update available").assertExists()
        onNodeWithContentDescription("Refresh").performClick()
        state = state.complete(refresh.load!!, ReadFailure.Unavailable)
        onNodeWithText("Couldn’t refresh").assertIsDisplayed()
        onNodeWithText("Update available").assertIsDisplayed()
        onNodeWithText("Retry").performClick()
        state = state.complete(refresh.load!!, ReaderOutcome.Published(newer))
        onNodeWithText("Couldn’t refresh").assertDoesNotExist()
        onNodeWithContentDescription("View the new version of this work").performClick()
        onNodeWithContentDescription("Refresh").performClick()
        state = state.complete(refresh.load!!, ReaderOutcome.Hidden(workA))
        onNodeWithText("This work is hidden").assertExists()
        onNodeWithText("Mưa trên phố cũ").assertDoesNotExist()
        onNodeWithText("Explore").performClick()
        assertEquals(listOf("https://vink.forum/"), opened)
    }

    @Test
    fun switchingModesPreservesArticleScrollDoesNotAutoCloseOrFetchAndHandlesSaveError() = runSkikoComposeUiTest(size = Size(360f, 800f)) {
        val opening = ReaderState.mount(workA)
        val readerState = opening.state.complete(opening.load!!, ReaderOutcome.Published(publication()))
        val scroll = ScrollState(0)
        val intents = mutableListOf<ReaderIntent>()
        var failSaves = true
        var langState by mutableStateOf(
            ReadingLanguageState.load(ReadingLanguageReadResult.Ok(null), listOf("vi-VN")),
        )

        setContent {
            VinkTheme(VinkPreferences(theme = ThemePreference.Light, motion = MotionPreference.Reduce), systemDark = false) {
                Box(Modifier.size(360.dp, 800.dp)) {
                    ReaderScreen(
                        state = readerState,
                        onIntent = { intents += it },
                        onBack = {},
                        scrollState = scroll,
                        language = ReaderLanguageUi(
                            state = langState,
                            onSelect = { manual ->
                                val t = langState.select(manual)
                                langState = t.state.completeWrite(t.writeToken!!, succeeded = !failSaves)
                            },
                            onRetrySave = {
                                val t = langState.retry()
                                langState = t.state.completeWrite(t.writeToken!!, succeeded = !failSaves)
                            },
                        ),
                    )
                }
            }
        }
        waitForIdle()

        runBlocking { scroll.scrollTo(240) }
        waitForIdle()
        val beforeScroll = scroll.value
        assertTrue(beforeScroll > 0)

        val trigger = onNodeWithTag("reader-language")
        trigger.assert(SemanticsMatcher.expectValue(SemanticsProperties.ContentDescription, listOf("Ngôn ngữ · Language: Tiếng Việt")))
        trigger.performClick()
        waitForIdle()

        // Minimal sheet stays open with hidden scope description and Auto stateDescription.
        onNodeWithTag("reader-language-dialog")
            .also { assertEquals(360, it.fetchSemanticsNode().size.width) }
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.ContentDescription,
                    listOf("Chỉ áp dụng cho các màn đọc. Lưu trên thiết bị này."),
                ),
            )
        onNodeWithText("Ngôn ngữ").assertExists()
        onNodeWithContentDescription("Ngôn ngữ")
            .assert(SemanticsMatcher.keyIsDefined(SemanticsProperties.SelectableGroup))
        onNodeWithText("Tự động")
            .assertIsFocused()
            .assertIsSelected()
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "(hiện là Tiếng Việt)"))

        // Select English while store fails: sheet stays open, copy switches in place, error shows.
        onNodeWithText("English").performClick()
        waitForIdle()
        onNodeWithTag("reader-language-dialog").assertExists()
        onNodeWithText("Language").assertExists()
        onNodeWithText("Automatic").assertExists()
        onNodeWithText("Couldn’t save").assertExists()
        onNodeWithTag("reader-language-error")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Assertive))

        onNodeWithContentDescription("Close").performTouchInput { click(topCenter) }
        waitForIdle()
        onNodeWithTag("reader-language-dialog").assertDoesNotExist()
        trigger.assertIsFocused().performClick()
        waitForIdle()
        onNodeWithText("English").assertIsSelected().assertIsFocused()
        onNodeWithText("Couldn’t save").assertExists()

        // Retry succeeds: error disappears, polite saved live region appears, sheet stays open.
        failSaves = false
        onNode(hasText("Retry") and hasClickAction()).performClick()
        waitForIdle()
        onNodeWithTag("reader-language-error").assertDoesNotExist()
        onNodeWithTag("reader-language-status")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.ContentDescription,
                    listOf("Selection saved on this device."),
                ),
            )

        // Arrow key moves selection back to Tiếng Việt without closing the sheet.
        onNodeWithText("English").performSemanticsAction(SemanticsActions.RequestFocus)
        waitForIdle()
        onNodeWithText("English").performKeyInput { pressKey(Key.DirectionUp) }
        waitForIdle()
        onNodeWithText("Tiếng Việt").assertIsSelected()
        onNodeWithText("Ngôn ngữ").assertExists()

        // Close returns focus to the globe button and keeps article + scroll untouched.
        onNode(hasText("Đóng") and hasClickAction()).performClick()
        waitForIdle()
        onNodeWithTag("reader-language-dialog").assertDoesNotExist()
        trigger.assertIsFocused()
        onNodeWithText("Mưa trên phố cũ").assertExists()
        assertEquals(beforeScroll, scroll.value)
        assertTrue(intents.isEmpty(), "Changing UI language must never dispatch ReaderIntent: $intents")
    }

    @Test
    fun localeAndWidthCanChangeDuringLoadWithoutReplacingTicket() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        var width by mutableStateOf(360.dp)
        var language by mutableStateOf(ReadingLanguageState.load(ReadingLanguageReadResult.Failed, listOf("vi")))
        val intents = mutableListOf<ReaderIntent>()
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                VinkTheme(VinkPreferences(theme = ThemePreference.Dark, motion = MotionPreference.Reduce), systemDark = true) {
                    Box(Modifier.size(width, 800.dp)) {
                        ReaderScreen(
                            state = opening.state,
                            onIntent = { intents += it },
                            language = ReaderLanguageUi(language, onSelect = {
                                val next = language.select(it)
                                language = next.state.completeWrite(next.writeToken!!, false)
                            }, onRetrySave = {}),
                        )
                    }
                }
            }
        }
        val trigger = onNodeWithTag("reader-language")
        trigger.performClick()
        onNodeWithContentDescription("Chưa đọc được lựa chọn đã lưu.")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        runOnIdle { language = language.withDeviceLanguages(listOf("en")) }
        onNodeWithText("Automatic").assertIsSelected()
        onNodeWithText("English").performClick()
        onNodeWithText("Couldn’t save").assertExists()
        runOnIdle { width = 600.dp }
        onNodeWithContentDescription("Close").assertDoesNotExist()
        onNodeWithText("English").assertIsSelected()
        onNodeWithText("Retry").assertIsDisplayed()
        runOnIdle { width = 360.dp }
        onNodeWithContentDescription("Close").assertExists()
        onNodeWithText("English").assertIsSelected().performKeyInput { pressKey(Key.Escape) }
        trigger.assertIsFocused()
        onNodeWithContentDescription("Opening work…").assertExists()
        onNode(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "Loading…")).assertExists()
        assertTrue(intents.isEmpty())
    }

    @Test
    fun errorAndReplacementStatesStayDistinctInEnglishAndTriggerRemainsVisible() = runSkikoComposeUiTest(size = Size(600f, 900f)) {
        val opening = ReaderState.mount(workA)
        var readerState by mutableStateOf(opening.state.complete(opening.load!!, ReadFailure.NotFound))
        val enState = ReadingLanguageState.load(ReadingLanguageReadResult.Ok("en"), listOf("vi"))

        setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                VinkTheme(VinkPreferences(theme = ThemePreference.Dark, motion = MotionPreference.Reduce), systemDark = true) {
                    Box(Modifier.size(600.dp, 900.dp)) {
                        ReaderScreen(
                            state = readerState,
                            onIntent = {},
                            onBack = {},
                            language = ReaderLanguageUi(enState, onSelect = {}, onRetrySave = {}),
                        )
                    }
                }
            }
        }
        waitForIdle()

        onNodeWithContentDescription("Back").assertIsDisplayed()
        onNodeWithTag("reader-language").assertIsDisplayed()
        onNodeWithText("Work not found").assertExists()
        assertEquals("Không tìm thấy tác phẩm", ReaderCopy.Vi.notFoundTitle)
        onNode(hasText("Retry") and hasClickAction()).assertDoesNotExist()

        readerState = opening.state.complete(opening.load!!, ReadFailure.Unavailable)
        waitForIdle()
        onNodeWithText("Couldn’t load this work.").assertExists()
        onNode(hasText("Retry") and hasClickAction()).assertExists()

        readerState = opening.state.complete(opening.load!!, ReaderOutcome.ReviewWithdrawn(workA, "Nhật Ánh"))
        waitForIdle()
        onNodeWithText("Removed after review").assertDoesNotExist()
        onNodeWithText("This version was removed after review").assertExists()
        onNodeWithText("Nhật Ánh").assertExists()
        onNode(hasText("Retry") and hasClickAction()).assertDoesNotExist()

        // 600 dp uses Dialog with English copy cleanly at 200% font scale.
        onNodeWithTag("reader-language").performClick()
        waitForIdle()
        onNodeWithText("Language").assertIsDisplayed()
        assertTrue(onNodeWithTag("reader-language-dialog").fetchSemanticsNode().size.width in 1..560)
        onNodeWithText("Close").assertIsDisplayed()
    }

    @Test
    fun slowInitialReadShowsNeutralWaitWithoutLocaleLabelsUntilResolved() = runSkikoComposeUiTest(size = Size(360f, 800f)) {
        val opening = ReaderState.mount(workA)
        var readerState by mutableStateOf(opening.state)
        var langState by mutableStateOf(ReadingLanguageState.loading(listOf("fr-FR", "en-GB")))

        setContent {
            VinkTheme(VinkPreferences(theme = ThemePreference.Light, motion = MotionPreference.Reduce), systemDark = false) {
                Box(Modifier.size(360.dp, 800.dp)) {
                    ReaderScreen(
                        state = readerState,
                        onIntent = {},
                        onBack = {},
                        language = ReaderLanguageUi(langState, onSelect = {}, onRetrySave = {}),
                    )
                }
            }
        }
        waitForIdle()

        // Neutral wait hides every locale-dependent label so English never flashes before Vietnamese.
        onNodeWithTag("reader-language-loading").assertIsDisplayed()
        onNodeWithTag("reader-language").assertDoesNotExist()
        onNodeWithContentDescription("Quay lại").assertDoesNotExist()
        onNodeWithContentDescription("Back").assertDoesNotExist()
        onNodeWithContentDescription("Đang mở tác phẩm…").assertDoesNotExist()
        onNodeWithContentDescription("Opening work…").assertDoesNotExist()

        // Content arriving while storage is still resolving must not crash focus handling.
        runOnIdle {
            readerState = opening.state.complete(opening.load!!, ReaderOutcome.Published(publication()))
        }
        waitForIdle()
        onNodeWithTag("reader-language-loading").assertIsDisplayed()

        // Saved Vietnamese resolves cleanly without flashing English chrome.
        runOnIdle {
            langState = langState.completeRead(ReadingLanguageReadResult.Ok("vi"), listOf("fr-FR", "en-GB"))
        }
        waitForIdle()
        onNodeWithTag("reader-language-loading").assertDoesNotExist()
        onNodeWithTag("reader-language")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.ContentDescription, listOf("Ngôn ngữ · Language: Tiếng Việt")))
        onNodeWithContentDescription("Quay lại").assertIsDisplayed()
        onNodeWithText("Mưa trên phố cũ").assertExists()

        // Timeout fallback switches out of neutral wait into provisional device locale + Unknown status.
        runOnIdle {
            langState = ReadingLanguageState.loading(listOf("fr-FR", "en-GB")).timeoutRead()
        }
        waitForIdle()
        onNodeWithTag("reader-language-loading").assertDoesNotExist()
        onNodeWithContentDescription("Back").assertIsDisplayed()
        onNodeWithTag("reader-language").performClick()
        waitForIdle()
        onNodeWithContentDescription("Couldn’t read the saved selection.")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
    }

    @Test
    fun disabledLanguageHidesTriggerAndKeepsVietnamese() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        val readerState = opening.state.complete(opening.load!!, ReadFailure.Unavailable)
        val off = ReadingLanguageState.disabled()
        val en = ReadingLanguageState.load(ReadingLanguageReadResult.Ok("en"), listOf("vi"))

        setContent {
            VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = false) {
                ReaderScreen(
                    state = readerState,
                    onIntent = {},
                    onBack = {},
                    language = ReaderLanguageUi(off, onSelect = {}, onRetrySave = {}),
                )
            }
        }
        waitForIdle()
        onNodeWithTag("reader-language").assertDoesNotExist()
        onNodeWithText("Tạm thời chưa đọc được nội dung.").assertExists()

        // Verify explicit parameter allows EN independently without CompositionLocal leaks.
        val copy = ReaderCopy.forLanguage(en.effective)
        assertEquals("Couldn’t load this work.", copy.unavailableTitle)
        assertEquals("Ngôn ngữ · Language: English", copy.pickerTrigger(en.effective))
    }

    @Test
    fun botLabelStaysBotAcrossVietnameseAndEnglishWithoutDispatchingReaderIntent() = runSkikoComposeUiTest(size = Size(360f, 800f)) {
        val botPub = Publication(
            workId = workA,
            revisionId = RevisionId("rev-bot"),
            title = "Ghi chú sáng",
            authorDisplayName = "Gợi Chuyện",
            author = AuthorProjection.Linked(
                PublicAuthorRef(
                    penName = "Gợi Chuyện",
                    handle = "goi-chuyen-7k2m",
                    href = "/@goi-chuyen-7k2m",
                    avatar = null,
                    isModerator = false,
                    accountKind = AccountKind.Bot,
                ),
            ),
            publishedAtRfc3339 = "2026-10-30T08:00:00Z",
            document = Document(DocumentFormat.Markdown, "# Ghi chú sáng\n\nNội dung."),
            tags = emptyList(),
            childTags = emptyList(),
        )
        val opening = ReaderState.mount(workA)
        var readerState by mutableStateOf(opening.state.complete(opening.load!!, ReaderOutcome.Published(botPub)))
        var langState by mutableStateOf(ReadingLanguageState.load(ReadingLanguageReadResult.Ok("vi"), listOf("vi-VN")))
        val intents = mutableListOf<ReaderIntent>()

        setContent {
            VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = false) {
                Box(Modifier.size(360.dp, 800.dp)) {
                    ReaderScreen(
                        state = readerState,
                        onIntent = { intents += it },
                        language = ReaderLanguageUi(
                            state = langState,
                            onSelect = { manual ->
                                val next = langState.select(manual)
                                langState = next.state.completeWrite(next.writeToken!!, succeeded = true)
                            },
                            onRetrySave = {},
                        ),
                    )
                }
            }
        }
        waitForIdle()
        onNodeWithText("Bot", useUnmergedTree = true).assertIsDisplayed()
        assertEquals("Bot", ReaderCopy.Vi.botBadge)
        assertEquals("Bot", ReaderCopy.En.botBadge)

        onNodeWithTag("reader-language").performClick()
        waitForIdle()
        onNodeWithText("English").performClick()
        waitForIdle()
        onNode(hasText("Close") and hasClickAction()).performClick()
        waitForIdle()
        onNodeWithText("Bot", useUnmergedTree = true).assertIsDisplayed()
        assertTrue(intents.isEmpty(), "Switching language must not dispatch ReaderIntent: $intents")

        val withdrawn = readerState.accept(ReaderIntent.Refresh)
        readerState = withdrawn.state.complete(
            withdrawn.load!!,
            ReaderOutcome.ReviewWithdrawn(workA, "Gợi Chuyện", AccountKind.Bot),
        )
        waitForIdle()
        onNodeWithText("This version was removed after review").assertExists()
        onNodeWithText("Bot", useUnmergedTree = true).assertIsDisplayed()
    }
}
