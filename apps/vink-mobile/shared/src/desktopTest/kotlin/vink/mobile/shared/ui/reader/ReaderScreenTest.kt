package vink.mobile.shared.ui.reader

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performFirstLinkClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.text.TextLayoutResult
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
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.Publication
import vink.mobile.core.reader.ReadFailure
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.core.reader.ReaderOutcome
import vink.mobile.core.reader.ReaderState
import vink.ui.ColorRole
import vink.ui.LocalVink
import vink.ui.LoopRunning
import vink.ui.MotionPreference
import vink.ui.ThemePreference
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

@OptIn(ExperimentalTestApi::class)
class ReaderScreenTest {
    private val workA = WorkId("33333333-3333-4333-8333-333333333333")
    private val workB = WorkId("44444444-4444-4444-8444-444444444444")

    private fun publication(
        workId: WorkId = workA,
        revision: String = "rev-1",
        title: String = "Mưa trên phố cũ",
        document: Document = Document(
            DocumentFormat.Markdown,
            "# Mưa trên phố cũ\n\nPhố cũ mưa giăng sợi mỏng,\n  mái ngói rêu xanh.\n\nKhổ thứ hai.",
        ),
        tags: List<PublicTag> = listOf(PublicTag("t1", "form", "Thơ", "tho")),
        childTags: List<PublicTag> = listOf(PublicTag("t2", "theme", "Mưa", "mua")),
        authorName: String = "Nhật Ánh",
    ): Publication = Publication(
        workId = workId,
        revisionId = RevisionId(revision),
        title = title,
        authorDisplayName = authorName,
        author = AuthorProjection.Linked(
            PublicAuthorRef(
                penName = authorName,
                handle = "nhat-anh",
                href = "/@nhat-anh",
                avatar = null,
                isModerator = true,
            ),
        ),
        publishedAtRfc3339 = "2026-10-30T08:00:00Z",
        document = document,
        tags = tags,
        childTags = childTags,
    )

    @Test
    fun allFourOutcomesHaveAccurateSemanticsAndReplacementRemovesPriorBody() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        val published = ReaderOutcome.Published(publication())
        var state by mutableStateOf(opening.state.complete(opening.load!!, published))

        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(state = state, onIntent = {})
            }
        }
        waitForIdle()

        onNodeWithTag("reader-paper").assertExists()
        onNodeWithText("Mưa trên phố cũ").assertExists()
        onNodeWithText("Nhật Ánh").assertExists()
        onNodeWithText("Điều phối viên").assertExists()
        onNodeWithText("Thơ").assertExists()
        onNodeWithText("Mưa").assertExists()
        onNodeWithText("Phố cũ mưa giăng sợi mỏng", substring = true).assertExists()

        // Transition Published -> Hidden: prior title, body, author and tags vanish completely.
        val hiddenCheck = state.accept(ReaderIntent.Refresh)
        state = hiddenCheck.state.complete(hiddenCheck.load!!, ReaderOutcome.Hidden(workA))
        waitForIdle()

        onNodeWithTag("reader-hidden").assertExists()
        onNodeWithText("Không hiển thị").assertDoesNotExist()
        onNodeWithText("Nội dung đã được ẩn").assertExists()
        onNodeWithText("Tác phẩm này không còn hiển thị với người đọc.").assertDoesNotExist()
        onNodeWithTag("reader-paper").assertDoesNotExist()
        onNodeWithText("Mưa trên phố cũ").assertDoesNotExist()
        onNodeWithText("Nhật Ánh").assertDoesNotExist()
        onNodeWithText("Thơ").assertDoesNotExist()
        onNodeWithText("Phố cũ mưa giăng sợi mỏng", substring = true).assertDoesNotExist()

        // AuthorDeleted
        val deletedCheck = state.accept(ReaderIntent.Refresh)
        state = deletedCheck.state.complete(deletedCheck.load!!, ReaderOutcome.AuthorDeleted(workA))
        waitForIdle()
        onNodeWithTag("reader-author-deleted").assertExists()
        onNodeWithText("Đã xóa").assertDoesNotExist()
        onNodeWithText("Bạn vẫn có thể đọc các nhận xét còn hiển thị.").assertDoesNotExist()
        onNodeWithText("Tác phẩm đã bị xóa").assertExists()
        onNodeWithText("Nhật Ánh").assertDoesNotExist()

        // ReviewWithdrawn keeps authorName only, never title/body/tags.
        val withdrawnCheck = state.accept(ReaderIntent.Refresh)
        state = withdrawnCheck.state.complete(
            withdrawnCheck.load!!,
            ReaderOutcome.ReviewWithdrawn(workA, "Nhật Ánh"),
        )
        waitForIdle()
        onNodeWithTag("reader-review-withdrawn").assertExists()
        onNodeWithText("Gỡ sau kiểm duyệt").assertDoesNotExist()
        onNodeWithText("Nhật Ánh").assertExists()
        onNodeWithText("Bản này đã bị gỡ sau kiểm duyệt").assertExists()
        onNodeWithText("Mưa trên phố cũ").assertDoesNotExist()
        onNodeWithText("Thơ").assertDoesNotExist()

        // Back to Published then 404 NotFound removes everything too.
        val repub = state.accept(ReaderIntent.Refresh)
        state = repub.state.complete(repub.load!!, published)
        waitForIdle()
        onNodeWithText("Mưa trên phố cũ").assertExists()

        val notFoundCheck = state.accept(ReaderIntent.Refresh)
        state = notFoundCheck.state.complete(notFoundCheck.load!!, ReadFailure.NotFound)
        waitForIdle()
        onNodeWithText("Không tìm thấy trang này.").assertExists()
        onNode(hasText("Thử lại") and hasClickAction()).assertDoesNotExist()
        onNodeWithText("Mưa trên phố cũ").assertDoesNotExist()
    }

    @Test
    fun unavailableFailureRetainsPanelOnRetryAndMovesFocusOnSuccess() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        var state by mutableStateOf(opening.state.complete(opening.load!!, ReadFailure.Unavailable))
        val intents = mutableListOf<ReaderIntent>()

        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(
                    state = state,
                    onIntent = { intent ->
                        intents += intent
                        state = state.accept(intent).state
                    },
                )
            }
        }
        waitForIdle()

        val retry = onNode(hasText("Thử lại") and hasClickAction())
        retry.assertExists()
        retry.performSemanticsAction(SemanticsActions.RequestFocus)
        retry.assertIsFocused()
        retry.performClick()
        waitForIdle()

        assertEquals(listOf<ReaderIntent>(ReaderIntent.Retry), intents.toList())
        // Panel remains mounted and Pending while retrying, keeping focus.
        retry.assertIsFocused()
        onNodeWithText("Đang tải…").assertExists()

        // Successful load hands focus to the article heading.
        val fresh = ReaderState.mount(workA)
        state = fresh.state.complete(fresh.load!!, ReaderOutcome.Published(publication()))
        waitForIdle()
        onNodeWithTag("reader-title").assertIsFocused()
    }

    @Test
    fun defaultPoetryAndMarkdownRenderCorpusWithoutDuplicatingH1() = runComposeUiTest {
        val nfdSource = "# Dấu thăng là chữ\r\n  Mái ngói rêu ❤️‍🔥\r\n\r\n\tVie\u0323\u0302t <b>literal</b>"
        val opening = ReaderState.mount(workA)
        var state by mutableStateOf(
            opening.state.complete(
                opening.load!!,
                ReaderOutcome.Published(
                    publication(
                        title = "Tên riêng",
                        document = Document(DocumentFormat.LegacyLiteral, nfdSource),
                        tags = emptyList(),
                        childTags = emptyList(),
                    ),
                ),
            ),
        )
        val intents = mutableListOf<ReaderIntent>()
        val externalLinks = mutableListOf<String>()

        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(
                    state = state,
                    onIntent = { intents += it },
                    onOpenHref = { externalLinks += it },
                )
            }
        }
        waitForIdle()

        // Default poetry: single title, NFD and indentation untouched, no empty footer.
        onAllNodes(hasText("Tên riêng")).assertCountEquals(1)
        onNodeWithText("# Dấu thăng là chữ\n  Mái ngói rêu ❤️‍🔥").assertExists()
        onNodeWithText("\tVie\u0323\u0302t <b>literal</b>").assertExists()
        onNodeWithTag("reader-tags").assertDoesNotExist()

        // Markdown with leading H1: title rendered ONCE in header, not repeated in body.
        val mdLeading = "# Mưa đầu mùa\n\nĐọc [tác phẩm khác](/w/${workB.value}/pho) · [ngoài](https://example.invalid/x) · [script](javascript:alert(1))\n\n![Ảnh minh họa](https://example.invalid/img.png)\n\n<vink-raw>giữ nguyên</vink-raw>"
        val m1 = ReaderState.mount(workA)
        state = m1.state.complete(
            m1.load!!,
            ReaderOutcome.Published(
                publication(
                    title = "Mưa đầu mùa",
                    document = Document(DocumentFormat.Markdown, mdLeading),
                ),
            ),
        )
        waitForIdle()
        onAllNodes(hasText("Mưa đầu mùa")).assertCountEquals(1)
        onNodeWithText("Ảnh minh họa", substring = true).assertExists()
        onNodeWithText("<vink-raw>giữ nguyên</vink-raw>", substring = true).assertExists()

        // Markdown with preface before first H1: H1 stays in body, NOT duplicated in header.
        val mdPreface = "Lời đề từ.\n\n# Tên trong thân\n\nNội dung."
        val m2 = ReaderState.mount(workA)
        state = m2.state.complete(
            m2.load!!,
            ReaderOutcome.Published(
                publication(
                    title = "Tên trong thân",
                    document = Document(DocumentFormat.Markdown, mdPreface),
                ),
            ),
        )
        waitForIdle()
        onAllNodes(hasText("Tên trong thân")).assertCountEquals(1)
        onNodeWithText("Lời đề từ.").assertExists()
    }

    @Test
    fun refreshPreservesScrollAndShowsUpdateUntilAccepted() = runComposeUiTest {
        val longBody = (1..60).joinToString("\n\n") { i -> "Đoạn văn thứ $i của tác phẩm dài để kiểm vị trí cuộn." }
        val opening = ReaderState.mount(workA)
        val rev1 = publication(
            revision = "rev-1",
            title = "Bản một",
            document = Document(DocumentFormat.Markdown, "# Bản một\n\n$longBody"),
        )
        val rev2 = publication(
            revision = "rev-2",
            title = "Bản hai",
            document = Document(DocumentFormat.Markdown, "# Bản hai\n\nNội dung mới hoàn toàn.\n\n$longBody"),
        )
        var state by mutableStateOf(opening.state.complete(opening.load!!, ReaderOutcome.Published(rev1)))
        val scrollState = ScrollState(0)
        val intents = mutableListOf<ReaderIntent>()

        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                Box(Modifier.size(360.dp, 640.dp)) {
                    ReaderScreen(
                        state = state,
                        onIntent = { intent ->
                            intents += intent
                            state = state.accept(intent).state
                        },
                        scrollState = scrollState,
                    )
                }
            }
        }
        waitForIdle()

        // Scroll down mid-article.
        runBlocking { scrollState.scrollTo(240) }
        waitForIdle()
        val beforeRefresh = scrollState.value
        assertTrue(beforeRefresh > 0)

        // Background revalidation leaves the current article quiet and in place.
        val automatic = state.accept(ReaderIntent.Refresh)
        state = automatic.state.complete(automatic.load!!, ReadFailure.Unavailable)
        waitForIdle()
        onNodeWithTag("reader-refresh-failed").assertDoesNotExist()
        assertEquals(beforeRefresh, scrollState.value)

        // Trigger Refresh: top edge progress appears, scroll stays unchanged.
        onNodeWithContentDescription("Làm mới").performClick()
        waitForIdle()
        onNodeWithTag("region-progress").assertExists()
        assertEquals(beforeRefresh, scrollState.value)

        // Refresh fails first: body and scroll stay, inline warning + Retry shown.
        val r1 = ReaderState.mount(workA).let { it.state.complete(it.load!!, ReaderOutcome.Published(rev1)) }
        val refresh1 = r1.accept(ReaderIntent.Refresh)
        state = refresh1.state.complete(refresh1.load!!, ReadFailure.Unavailable)
        waitForIdle()
        assertEquals(beforeRefresh, scrollState.value)
        onNodeWithTag("reader-refresh-failed").assertExists()
        onNodeWithText("Chưa làm mới được").assertExists()
        onNode(hasText("Thử lại") and hasClickAction()).performClick()
        waitForIdle()

        // Refresh returns rev2: rev1 stays shown, scroll stays, "Có bản mới" notice appears.
        val refresh2 = r1.accept(ReaderIntent.Refresh)
        state = refresh2.state.complete(refresh2.load!!, ReaderOutcome.Published(rev2))
        waitForIdle()
        assertEquals(beforeRefresh, scrollState.value)
        onNodeWithText("Bản một").assertExists()
        onNodeWithText("Bản hai").assertDoesNotExist()
        onNodeWithTag("reader-update").assertExists()
        onNodeWithContentDescription("Xem bản mới của tác phẩm").assertExists()

        // Accept "Có bản mới": emits ShowUpdate(rev2), renders rev2, scrolls back to 0.
        intents.clear()
        onNode(hasText("Có bản mới") and hasClickAction()).performClick()
        waitForIdle()
        assertEquals(listOf<ReaderIntent>(ReaderIntent.ShowUpdate(RevisionId("rev-2"))), intents.toList())
        onNodeWithText("Bản hai").assertExists()
        onNodeWithText("Nội dung mới hoàn toàn.").assertExists()
        assertEquals(0, scrollState.value)
    }

    @Test
    fun darkThemeReducedMotionAnd200PercentScaleOnNarrowViewportWorkCleanly() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        val rev1 = publication()
        val rev2 = publication(revision = "rev-2", title = "Bản mới")
        val refresh = opening.state.complete(opening.load!!, ReaderOutcome.Published(rev1)).accept(ReaderIntent.Refresh)
        val stateWithUpdate = refresh.state.complete(refresh.load!!, ReaderOutcome.Published(rev2))
        val activeRefresh = stateWithUpdate.accept(ReaderIntent.Refresh).state

        var darkSurface = 0L
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(density = 1f, fontScale = 2f)) {
                VinkTheme(
                    VinkPreferences(theme = ThemePreference.Dark, motion = MotionPreference.Reduce),
                    systemDark = true,
                ) {
                    darkSurface = LocalVink.current.colors.argb(ColorRole.Surface)
                    Box(Modifier.size(360.dp, 640.dp)) {
                        ReaderScreen(state = activeRefresh, onIntent = {})
                    }
                }
            }
        }
        waitForIdle()

        assertEquals(ColorRole.Surface.dark, darkSurface)
        onNodeWithTag("region-progress").assert(SemanticsMatcher.expectValue(LoopRunning, false))
        onNodeWithContentDescription("Xem bản mới của tác phẩm").assertExists()
        val updateButton = onNode(hasText("Có bản mới") and hasClickAction()).assertIsDisplayed()
        val title = onNodeWithText("Mưa trên phố cũ").assertIsDisplayed()
        assertTrue(title.fetchSemanticsNode().boundsInRoot.bottom <= updateButton.fetchSemanticsNode().boundsInRoot.top)
    }

    @Test
    fun liveStateChangesUpdateScreenWithoutStabilityAnnotations() = runComposeUiTest {
        val m1 = ReaderState.mount(workA)
        var state by mutableStateOf(
            m1.state.complete(
                m1.load!!,
                ReaderOutcome.Published(
                    publication(
                        revision = "rev-a",
                        title = "Tiêu đề A",
                        tags = listOf(PublicTag("t1", "form", "Thẻ A", "the-a")),
                        childTags = emptyList(),
                    ),
                ),
            ),
        )
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(state = state, onIntent = {})
            }
        }
        waitForIdle()
        onNodeWithText("Tiêu đề A").assertExists()
        onNodeWithText("Thẻ A").assertExists()

        val m2 = ReaderState.mount(workB)
        state = m2.state.complete(
            m2.load!!,
            ReaderOutcome.Published(
                publication(
                    workId = workB,
                    revision = "rev-b",
                    title = "Tiêu đề B",
                    document = Document(DocumentFormat.Markdown, "# Tiêu đề B\n\nThân bài mới."),
                    tags = emptyList(),
                    childTags = emptyList(),
                ),
            ),
        )
        waitForIdle()
        onNodeWithText("Tiêu đề B").assertExists()
        onNodeWithTag("reader-title").assertIsFocused()
        onNodeWithText("Thân bài mới.").assertExists()
        onNodeWithText("Tiêu đề A").assertDoesNotExist()
        onNodeWithText("Thẻ A").assertDoesNotExist()
        onNodeWithTag("reader-tags").assertDoesNotExist()
    }

    @Test
    fun linkToLeadingHeadingBringsHeaderBackIntoView() = runComposeUiTest {
        val source = "# Mưa\n\n" + "Phố vắng.\n\n".repeat(30) + "[Về đầu](#muc-1)"
        val opening = ReaderState.mount(workA)
        val article = publication(title = "Mưa", document = Document(DocumentFormat.Markdown, source))
        val state = opening.state.complete(opening.load!!, ReaderOutcome.Published(article))
        val scroll = ScrollState(0)
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                Box(Modifier.size(360.dp, 480.dp)) {
                    ReaderScreen(state, onIntent = {}, scrollState = scroll)
                }
            }
        }
        val link = onNodeWithText("Về đầu")
        link.performScrollTo()
        waitForIdle()
        assertTrue(scroll.value > 0)
        link.performFirstLinkClick()
        waitForIdle()
        assertEquals(0, scroll.value)
    }

    @Test
    fun unchangedLinksDispatchThroughCurrentHostAfterRecomposition() = runComposeUiTest {
        val source = "[Bài khác](/w/${workB.value})\n\n## [Ngoài](https://example.org/)"
        val opening = ReaderState.mount(workA)
        val article = publication(document = Document(DocumentFormat.Markdown, source))
        val state = opening.state.complete(opening.load!!, ReaderOutcome.Published(article))
        val calls = mutableListOf<String>()
        var host by mutableStateOf("old")
        setContent {
            val current = host
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(
                    state,
                    onIntent = { calls += "$current $it" },
                    onOpenHref = { calls += "$current $it" },
                )
            }
        }
        waitForIdle()
        host = "new"
        waitForIdle()
        onNodeWithText("Bài khác").performFirstLinkClick()
        onNodeWithText("Ngoài").performFirstLinkClick()
        waitForIdle()
        assertEquals(listOf("new ${ReaderIntent.Open(workB)}", "new https://example.org/"), calls)
    }

    @Test
    fun navigationAndMetadataCallbacksFireWhenTapped() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        val state = opening.state.complete(opening.load!!, ReaderOutcome.Published(publication()))
        var backed = 0
        val authors = mutableListOf<String>()
        val tags = mutableListOf<String>()

        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(
                    state = state,
                    onIntent = {},
                    onBack = { backed++ },
                    onOpenAuthor = { authors += it.handle },
                    onOpenTag = { tags += it.slug },
                )
            }
        }
        waitForIdle()

        onNodeWithContentDescription("Quay lại").performClick()
        onNodeWithText("Nhật Ánh").performClick()
        onNodeWithText("Thơ").performClick()
        onNodeWithText("Mưa").performClick()
        waitForIdle()

        assertEquals(1, backed)
        assertEquals(listOf("nhat-anh"), authors)
        assertEquals(listOf("tho", "mua"), tags)
    }

    @Test
    fun errorPanelLeavesBackToTheTopBarAndOnlyOffersRetryForUnavailable() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        var state by mutableStateOf(opening.state)
        var backs = 0
        setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = true) {
                    Box(Modifier.size(360.dp, 640.dp)) {
                        ReaderScreen(state, onIntent = {}, onBack = { backs++ })
                    }
                }
            }
        }
        for (failure in listOf(ReadFailure.NotFound, ReadFailure.Unreadable, ReadFailure.Unavailable)) {
            state = opening.state.complete(opening.load!!, failure)
            waitForIdle()
            onAllNodes((hasContentDescription("Quay lại") or hasText("Quay lại")) and hasClickAction())
                .assertCountEquals(1)
            onNodeWithContentDescription("Quay lại").assertIsDisplayed().performClick()
            onAllNodes(hasText("Thử lại") and hasClickAction())
                .assertCountEquals(if (failure == ReadFailure.Unavailable) 1 else 0)
        }
        assertEquals(3, backs)
    }

    @Test
    fun sameRevisionAfterRemovalStartsAtTopEvenWhenFramesCoalesce() = runComposeUiTest {
        val opening = ReaderState.mount(workA)
        val document = Document(DocumentFormat.Markdown, "Đoạn văn dài.\n\n".repeat(50))
        val article = ReaderOutcome.Published(publication(document = document))
        var state by mutableStateOf(opening.state)
        val scroll = ScrollState(0)
        setContent {
            VinkTheme(VinkPreferences(motion = MotionPreference.Reduce), systemDark = false) {
                Box(Modifier.size(360.dp, 480.dp)) {
                    ReaderScreen(state, onIntent = {}, onBack = {}, scrollState = scroll)
                }
            }
        }
        val back = onNodeWithContentDescription("Quay lại")
        back.performSemanticsAction(SemanticsActions.RequestFocus)
        state = opening.state.complete(opening.load!!, article)
        waitForIdle()
        back.assertIsFocused()

        for (control in listOf(ReadFailure.NotFound, ReaderOutcome.Hidden(workA))) {
            back.performSemanticsAction(SemanticsActions.RequestFocus)
            runBlocking { scroll.scrollTo(600) }
            waitForIdle()
            assertTrue(scroll.value > 0)
            val refresh = state.accept(ReaderIntent.Refresh)
            val removed = refresh.state.complete(refresh.load!!, control)
            val retry = removed.accept(ReaderIntent.Retry)
            // StateFlow can conflate the intermediate removal and the retry in one UI frame.
            state = retry.state.complete(retry.load!!, article)
            waitForIdle()
            assertEquals(0, scroll.value, "Reading position survived $control")
            onNodeWithTag("reader-title").assertIsDisplayed().assertIsFocused()
        }
    }

    private fun collectTexts(node: SemanticsNode, out: MutableList<String>) {
        node.config.getOrNull(SemanticsProperties.Text)?.forEach { value ->
            if (value.text.isNotEmpty()) out += value.text
        }
        if (node.config.isClearingSemantics) return
        node.children.forEach { child -> collectTexts(child, out) }
    }

    private fun botPublication(
        authorName: String = "Gợi Chuyện",
        author: AuthorProjection? = AuthorProjection.Linked(
            PublicAuthorRef(
                penName = authorName,
                handle = "goi-chuyen-7k2m",
                href = "/@goi-chuyen-7k2m",
                avatar = null,
                isModerator = false,
                accountKind = AccountKind.Bot,
            ),
        ),
    ): Publication = Publication(
        workId = workA,
        revisionId = RevisionId("rev-bot"),
        title = "Bản tin sớm",
        authorDisplayName = authorName,
        author = author,
        publishedAtRfc3339 = "2026-10-30T08:00:00Z",
        document = Document(DocumentFormat.Markdown, "# Bản tin sớm\n\nNội dung thử."),
        tags = emptyList(),
        childTags = emptyList(),
    )

    @Test
    fun blankBotNameNeverPromotesConflictingModeratorRoleToFallback() = runComposeUiTest {
        val linked = PublicAuthorRef("  ", "bot", "/@bot", null, isModerator = true, accountKind = AccountKind.Bot)
        val publication = botPublication(authorName = "Tên dự phòng", author = AuthorProjection.Linked(linked))
        val opening = ReaderState.mount(workA)
        val state = opening.state.complete(opening.load!!, ReaderOutcome.Published(publication))
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(state = state, onIntent = {})
            }
        }
        waitForIdle()
        onNodeWithText("Tên dự phòng").assertExists()
        onNodeWithText("Điều phối viên").assertDoesNotExist()
        onNodeWithText("Bot").assertDoesNotExist()
        assertTrue(resolveAuthorUi(publication).conflictingModeratorRole)
    }

    @Test
    fun botBadgeShowsForConfirmedBotInPublishedAndWithdrawnAndWinsOnConflict() = runComposeUiTest {
        val conflicting = botPublication(
            author = AuthorProjection.Linked(
                PublicAuthorRef(
                    penName = "Gợi Chuyện",
                    handle = "goi-chuyen-7k2m",
                    href = "/@goi-chuyen-7k2m",
                    avatar = null,
                    isModerator = true,
                    accountKind = AccountKind.Bot,
                ),
            ),
        )
        val conflictingUi = resolveAuthorUi(conflicting)
        assertTrue(conflictingUi.isBot)
        assertTrue(!conflictingUi.isModerator)
        assertTrue(conflictingUi.conflictingModeratorRole)

        val opening = ReaderState.mount(workA)
        var state by mutableStateOf(opening.state.complete(opening.load!!, ReaderOutcome.Published(conflicting)))
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(state = state, onIntent = {}, onOpenAuthor = {})
            }
        }
        waitForIdle()

        // AC-01 + D1 conflict rule: Bot badge shown once, Moderator badge suppressed.
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(1)
        onNode(hasText("Bot") and hasClickAction(), useUnmergedTree = true).assertDoesNotExist()
        onNodeWithText("Điều phối viên").assertDoesNotExist()

        // AC-03 semantics traversal order: title -> penName -> Bot -> date.
        val headerTexts = mutableListOf<String>()
        collectTexts(onNodeWithTag("reader-header", useUnmergedTree = true).fetchSemanticsNode(), headerTexts)
        assertEquals(listOf("Bản tin sớm", "Gợi Chuyện", "Bot", "30/10/2026 (UTC)"), headerTexts)

        // Unavailable author with confirmed Bot kind still shows the badge.
        val unavail = state.accept(ReaderIntent.Refresh)
        state = unavail.state.complete(
            unavail.load!!,
            ReaderOutcome.Published(botPublication(author = AuthorProjection.Unavailable("Gợi Chuyện", AccountKind.Bot))),
        )
        waitForIdle()
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(1)

        // ReviewWithdrawn with confirmed Bot kind shows authorName -> Bot -> heading.
        val withdrawn = state.accept(ReaderIntent.Refresh)
        state = withdrawn.state.complete(
            withdrawn.load!!,
            ReaderOutcome.ReviewWithdrawn(workA, "Gợi Chuyện", AccountKind.Bot),
        )
        waitForIdle()
        onNodeWithTag("reader-review-withdrawn").assertExists()
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(1)
        val withdrawnTexts = mutableListOf<String>()
        collectTexts(onNodeWithTag("reader-review-withdrawn", useUnmergedTree = true).fetchSemanticsNode(), withdrawnTexts)
        assertEquals(listOf("Gợi Chuyện", "Bot", ReaderCopy.legacyVi.withdrawnTitle), withdrawnTexts)

        // Hidden and AuthorDeleted never leak identity or Bot badge.
        val hidden = state.accept(ReaderIntent.Refresh)
        state = hidden.state.complete(hidden.load!!, ReaderOutcome.Hidden(workA))
        waitForIdle()
        onNodeWithText("Gợi Chuyện").assertDoesNotExist()
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(0)

        val deleted = state.accept(ReaderIntent.Refresh)
        state = deleted.state.complete(deleted.load!!, ReaderOutcome.AuthorDeleted(workA))
        waitForIdle()
        onNodeWithText("Gợi Chuyện").assertDoesNotExist()
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(0)

        // Blank bot pen name or blank withdrawn authorName suppresses the Bot badge.
        val blankLinked = resolveAuthorUi(
            botPublication(
                authorName = "   ",
                author = AuthorProjection.Linked(
                    PublicAuthorRef("   ", "blank-bot", "/@blank-bot", null, isModerator = false, accountKind = AccountKind.Bot),
                ),
            ),
        )
        assertTrue(!blankLinked.isBot)
        val blankWithdrawn = replacementCopy(ReaderOutcome.ReviewWithdrawn(workA, "   ", AccountKind.Bot))
        assertEquals(null, blankWithdrawn.authorName)
        assertTrue(!blankWithdrawn.isBot)
    }

    @Test
    fun absentMemberUnknownDeletedAndRobotNamedMemberNeverShowBotBadge() = runComposeUiTest {
        val nonBotCases = listOf(
            botPublication(
                authorName = "Robot văn chương",
                author = AuthorProjection.Linked(
                    PublicAuthorRef("Robot văn chương", "robot-member", "/@robot-member", null, isModerator = false, accountKind = null),
                ),
            ),
            botPublication(
                authorName = "Bot",
                author = AuthorProjection.Linked(
                    PublicAuthorRef("Bot", "member-named-bot", "/@member-named-bot", null, isModerator = false, accountKind = AccountKind.Member),
                ),
            ),
            botPublication(
                authorName = "Tác giả tương lai",
                author = AuthorProjection.Linked(
                    PublicAuthorRef("Tác giả tương lai", "future", "/@future", null, isModerator = false, accountKind = AccountKind.Unknown),
                ),
            ),
            botPublication(author = AuthorProjection.Unavailable("Ẩn danh", AccountKind.Unknown)),
            botPublication(author = AuthorProjection.Deleted("Tài khoản đã xóa")),
            botPublication(author = AuthorProjection.Unsupported),
            botPublication(author = null),
        )
        nonBotCases.forEachIndexed { idx, pub ->
            assertTrue(!resolveAuthorUi(pub).isBot, "case $idx must not show Bot badge")
        }
        for (kind in listOf(null, AccountKind.Member, AccountKind.Unknown)) {
            val copy = replacementCopy(ReaderOutcome.ReviewWithdrawn(workA, "Nhật Ánh", kind))
            assertEquals("Nhật Ánh", copy.authorName)
            assertTrue(!copy.isBot, "withdrawn $kind must not show Bot badge")
        }

        val opening = ReaderState.mount(workA)
        val state = opening.state.complete(opening.load!!, ReaderOutcome.Published(nonBotCases[0]))
        setContent {
            VinkTheme(VinkPreferences(), systemDark = false) {
                ReaderScreen(state = state, onIntent = {})
            }
        }
        waitForIdle()
        onNodeWithText("Robot văn chương").assertExists()
        onAllNodes(hasText("Bot"), useUnmergedTree = true).assertCountEquals(0)
    }

    private fun checkBadgeText(node: SemanticsNodeInteraction) {
        val layouts = mutableListOf<TextLayoutResult>()
        node.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
        val layout = layouts.single()
        assertEquals(1, layout.lineCount)
        // With softWrap=false Skia can report overflow for an unconstrained paragraph.
        // Compare the actual line to the allocated width and require every letter.
        assertEquals("Bot".length, layout.getLineEnd(0, visibleEnd = true))
        assertTrue(!layout.isLineEllipsized(0) && layout.getLineLeft(0) >= 0f && layout.getLineRight(0) <= layout.size.width)
    }

    @Test
    fun longBotNameWrapsCleanlyAt320And360dpWith200PercentScaleInLightAndDark() {
        val longName = "Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền Thượng"
        val configs = listOf(
            320.dp to false,
            320.dp to true,
            360.dp to false,
            360.dp to true,
        )
        for ((width, dark) in configs) {
            runComposeUiTest {
                val opening = ReaderState.mount(workA)
                var state by mutableStateOf(
                    opening.state.complete(opening.load!!, ReaderOutcome.Published(botPublication(authorName = longName))),
                )
                setContent {
                    CompositionLocalProvider(LocalDensity provides Density(density = 1f, fontScale = 2f)) {
                        VinkTheme(
                            VinkPreferences(theme = if (dark) ThemePreference.Dark else ThemePreference.Light),
                            systemDark = dark,
                        ) {
                            Box(Modifier.width(width).size(width, 900.dp)) {
                                ReaderScreen(state = state, onIntent = {})
                            }
                        }
                    }
                }
                waitForIdle()

                val nameBounds = onNodeWithText(longName, useUnmergedTree = true).assertIsDisplayed().getUnclippedBoundsInRoot()
                val badgeBounds = onNodeWithText("Bot", useUnmergedTree = true).assertIsDisplayed()
                    .also { checkBadgeText(it) }.getUnclippedBoundsInRoot()
                assertTrue(badgeBounds.left >= 0.dp && badgeBounds.right <= width, "Published badge overflow at $width dark=$dark: $badgeBounds")
                assertTrue(badgeBounds.bottom - badgeBounds.top >= 22.dp, "Published badge height too small: $badgeBounds")
                assertTrue(badgeBounds.top >= nameBounds.bottom - 1.dp, "Expected wrapped badge below long name at $width dark=$dark")

                // ReviewWithdrawn at same narrow width + 200% scale.
                val withdrawn = state.accept(ReaderIntent.Refresh)
                state = withdrawn.state.complete(
                    withdrawn.load!!,
                    ReaderOutcome.ReviewWithdrawn(workA, longName, AccountKind.Bot),
                )
                waitForIdle()
                val wNameBounds = onNodeWithText(longName, useUnmergedTree = true).assertIsDisplayed().getUnclippedBoundsInRoot()
                val wBadgeBounds = onNodeWithText("Bot", useUnmergedTree = true).assertIsDisplayed()
                    .also { checkBadgeText(it) }.getUnclippedBoundsInRoot()
                assertTrue(wBadgeBounds.left >= 0.dp && wBadgeBounds.right <= width, "Withdrawn badge overflow at $width dark=$dark: $wBadgeBounds")
                assertTrue(wBadgeBounds.bottom - wBadgeBounds.top >= 22.dp, "Withdrawn badge height too small: $wBadgeBounds")
                assertTrue(wBadgeBounds.top >= wNameBounds.bottom - 1.dp, "Expected wrapped withdrawn badge below long name at $width dark=$dark")
            }
        }
    }
}
