package vink.mobile.shared.ui.reader

import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.platform.Font
import androidx.compose.ui.unit.Density
import java.io.File
import kotlin.test.Test
import kotlin.test.assertTrue
import org.jetbrains.skia.EncodedImageFormat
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
import vink.ui.MotionPreference
import vink.ui.ThemePreference
import vink.ui.VinkFontFaces
import vink.ui.VinkFonts
import vink.ui.VinkPreferences
import vink.ui.VinkTheme

/**
 * Renders [ReaderScreen] off-screen across themes, 100%/200% text scales, formats, refresh
 * states and replacements into ignored `build/captures/` for visual inspection (#1061).
 */
class ReaderCaptureTest {
    private val out = File(System.getProperty("vink.readerCaptures") ?: "build/captures")
    private val workId = WorkId("33333333-3333-4333-8333-333333333333")
    private val contexts = mutableListOf<String>()

    private fun loadFonts(): Pair<VinkFonts, String> {
        val dir = File("../../../apps/vink-preview/cmp/fonts")
        if (!dir.isDirectory) return VinkFonts() to "system-fallback"
        val files = VinkFontFaces.map { File(dir, it.file.removeSuffix(".woff2") + ".ttf") }
        if (files.any { !it.isFile }) return VinkFonts() to "system-fallback"
        val ui = FontFamily(
            Font("be-vietnam-pro-400", files[0].readBytes(), FontWeight.Normal),
            Font("be-vietnam-pro-500", files[1].readBytes(), FontWeight.Medium),
            Font("be-vietnam-pro-600", files[2].readBytes(), FontWeight.SemiBold),
        )
        val literataBytes = files[3].readBytes()
        val reading = FontFamily(
            Font("literata-400", literataBytes, FontWeight.Normal, variationSettings = FontVariation.Settings(FontVariation.weight(400))),
            Font("literata-500", literataBytes, FontWeight.Medium, variationSettings = FontVariation.Settings(FontVariation.weight(500))),
            Font("literata-600", literataBytes, FontWeight.SemiBold, variationSettings = FontVariation.Settings(FontVariation.weight(600))),
        )
        return VinkFonts(ui = ui, reading = reading) to "be-vietnam-pro+literata-ttf"
    }

    private fun capture(
        name: String,
        state: ReaderState,
        theme: ThemePreference,
        fontScale: Float = 1f,
        width: Int = 360,
        height: Int = 1100,
        fonts: Pair<VinkFonts, String>,
    ) {
        val scene = ImageComposeScene(width, height, Density(1f, fontScale)) {
            VinkTheme(
                VinkPreferences(theme = theme, motion = MotionPreference.Reduce),
                systemDark = theme == ThemePreference.Dark,
                fonts = fonts.first,
            ) {
                ReaderScreen(
                    state = state,
                    onIntent = {},
                    onBack = {},
                )
            }
        }
        try {
            val image = scene.render()
            val png = image.encodeToData(EncodedImageFormat.PNG) ?: error("no PNG for $name")
            out.mkdirs()
            val target = File(out, "$name.png")
            target.writeBytes(png.bytes)
            assertTrue(target.length() > 0)
            contexts += """"$name": {"widthDp": $width, "heightDp": $height, "density": 1.0, "fontScale": $fontScale, "theme": "${theme.value}", "fonts": "${fonts.second}"}"""
        } finally {
            scene.close()
        }
    }

    private fun poemPublication(revision: String = "rev-1"): Publication = Publication(
        workId = workId,
        revisionId = RevisionId(revision),
        title = "Mưa trên phố cũ",
        authorDisplayName = "Nhật Ánh",
        author = AuthorProjection.Linked(
            PublicAuthorRef("Nhật Ánh", "nhat-anh", "/@nhat-anh", null, isModerator = true),
        ),
        publishedAtRfc3339 = "2026-10-30T08:00:00Z",
        document = Document(
            DocumentFormat.LegacyLiteral,
            "Phố cũ mưa giăng sợi mỏng,\n  mái ngói rêu xanh.\nĐêm nay ai thức bên hiên,\n  nghe giọt rơi thềm đá.\n\nKhổ thứ hai giữ thụt đầu dòng\n\tvà chữ NFD Vie\u0323\u0302t ❤️‍🔥.",
        ),
        tags = listOf(PublicTag("t1", "form", "Thơ", "tho")),
        childTags = listOf(PublicTag("t2", "theme", "Mưa phố", "mua-pho")),
    )

    private fun markdownPublication(): Publication = Publication(
        workId = workId,
        revisionId = RevisionId("rev-md"),
        title = "Mưa trên bậc cửa",
        authorDisplayName = "Minh Anh",
        author = AuthorProjection.Linked(
            PublicAuthorRef("Minh Anh", "minh-anh", "/@minh-anh", null, isModerator = false),
        ),
        publishedAtRfc3339 = "2026-11-12T10:30:00Z",
        document = Document(
            DocumentFormat.Markdown,
            "# Mưa trên bậc cửa\n\n> Lời đề *rất khẽ* cho buổi chiều.\n\nDòng đầu bài viết với **chữ đậm**, `mã nội dòng` và [liên kết mẫu](https://preview-network.invalid/link).\n\n## Những bậc thềm\n\n1. Nhịp đầu tiên\n2. Nhịp tiếp theo\n\n~~~text\n  giu-nguyen-thut-le-trong-khoi-ma-khong-tran-ngang-man-hep\n~~~",
        ),
        tags = listOf(PublicTag("t1", "form", "Tùy bút", "tuy-but")),
        childTags = emptyList(),
    )

    @Test
    fun capturesReaderStatesAtNarrowAnd200PercentScale() {
        val fonts = loadFonts()
        val m1 = ReaderState.mount(workId)
        val publishedPoem = m1.state.complete(m1.load!!, ReaderOutcome.Published(poemPublication()))

        capture("reader-default-poetry--light--narrow", publishedPoem, ThemePreference.Light, fonts = fonts)
        capture("reader-default-poetry--dark--narrow", publishedPoem, ThemePreference.Dark, fonts = fonts)
        capture("reader-default-poetry--light--narrow--text200", publishedPoem, ThemePreference.Light, fontScale = 2f, height = 1800, fonts = fonts)

        val m2 = ReaderState.mount(workId)
        val publishedMd = m2.state.complete(m2.load!!, ReaderOutcome.Published(markdownPublication()))
        capture("reader-markdown-corpus--light--narrow", publishedMd, ThemePreference.Light, fonts = fonts)
        capture("reader-markdown-corpus--dark--narrow", publishedMd, ThemePreference.Dark, fonts = fonts)

        val refreshUpdate = publishedPoem.accept(ReaderIntent.Refresh).let {
            it.state.complete(it.load!!, ReaderOutcome.Published(poemPublication("rev-2")))
        }
        capture("reader-refresh-update--light--narrow", refreshUpdate, ThemePreference.Light, fonts = fonts)
        capture("reader-refresh-update--dark--narrow--text200", refreshUpdate, ThemePreference.Dark, fontScale = 2f, height = 640, fonts = fonts)

        val refreshFailed = publishedPoem.accept(ReaderIntent.Refresh).let {
            it.state.complete(it.load!!, ReadFailure.Unavailable)
        }
        capture("reader-background-refresh-failed--light--narrow", refreshFailed, ThemePreference.Light, fonts = fonts)

        val m3 = ReaderState.mount(workId)
        val withdrawn = m3.state.complete(m3.load!!, ReaderOutcome.ReviewWithdrawn(workId, "Nhật Ánh"))
        capture("reader-review-withdrawn--light--narrow", withdrawn, ThemePreference.Light, height = 640, fonts = fonts)

        val m4 = ReaderState.mount(workId)
        val hidden = m4.state.complete(m4.load!!, ReaderOutcome.Hidden(workId))
        capture("reader-hidden--dark--narrow", hidden, ThemePreference.Dark, height = 640, fonts = fonts)

        val m5 = ReaderState.mount(workId)
        val unavailable = m5.state.complete(m5.load!!, ReadFailure.Unavailable)
        capture("reader-unavailable--light--narrow", unavailable, ThemePreference.Light, height = 640, fonts = fonts)

        val longBotName = "Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền Thượng"
        val botPub = Publication(
            workId = workId,
            revisionId = RevisionId("rev-bot"),
            title = "Ghi chú sáng từ thị trấn miền thượng",
            authorDisplayName = longBotName,
            author = AuthorProjection.Linked(
                PublicAuthorRef(longBotName, "goi-chuyen-7k2m", "/@goi-chuyen-7k2m", null, isModerator = false, accountKind = AccountKind.Bot),
            ),
            publishedAtRfc3339 = "2026-10-30T08:00:00Z",
            document = Document(DocumentFormat.Markdown, "# Ghi chú sáng từ thị trấn miền thượng\n\nNội dung kiểm nhãn Bot."),
            tags = emptyList(),
            childTags = emptyList(),
        )
        val m6 = ReaderState.mount(workId)
        val botPublished = m6.state.complete(m6.load!!, ReaderOutcome.Published(botPub))
        capture("reader-bot-published--light--narrow", botPublished, ThemePreference.Light, height = 640, fonts = fonts)
        capture("reader-bot-published--dark--narrow", botPublished, ThemePreference.Dark, height = 640, fonts = fonts)
        capture("reader-bot-published--light--narrow--text200", botPublished, ThemePreference.Light, fontScale = 2f, height = 1000, fonts = fonts)
        capture("reader-bot-published--dark--narrow--text200", botPublished, ThemePreference.Dark, fontScale = 2f, height = 1000, fonts = fonts)

        val m7 = ReaderState.mount(workId)
        val botWithdrawn = m7.state.complete(m7.load!!, ReaderOutcome.ReviewWithdrawn(workId, longBotName, AccountKind.Bot))
        capture("reader-bot-withdrawn--light--narrow--text200", botWithdrawn, ThemePreference.Light, fontScale = 2f, height = 800, fonts = fonts)
        capture("reader-bot-withdrawn--dark--narrow--text200", botWithdrawn, ThemePreference.Dark, fontScale = 2f, height = 800, fonts = fonts)

        out.mkdirs()
        File(out, "contexts.json").writeText("{\n  ${contexts.joinToString(",\n  ")}\n}\n")
    }
}
