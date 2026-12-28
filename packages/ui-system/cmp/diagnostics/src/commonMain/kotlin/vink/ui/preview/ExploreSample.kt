package vink.ui.preview

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.autoSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import vink.patterns.*
import vink.ui.*

/** A sample tells its host when it shows a child screen, which has no bottom bar. */
val LocalChildScreen = staticCompositionLocalOf<(Boolean) -> Unit> { {} }

private enum class SearchScope(val label: String) { All("Tất cả"), Works("Tác phẩm"), Authors("Tác giả") }

private data class ExploreWork(val id: String, val work: WorkSummary, val themes: List<String>)

private fun work(
    id: String, title: String, author: Person, form: String?, date: String?, excerpt: String?,
    stats: WorkStats?, vararg themes: String,
) = ExploreWork(id, WorkSummary(title, "#screen.reader/$id", author, "#author/${author.key}", form, date, excerpt, stats), themes.toList())

private val tuyet = Person("anhtuyet", "Nguyễn Thị Ánh Tuyết")
private val exploreWorks = listOf(
    work("street", VinkFixture.TITLE.removePrefix("[Mẫu] "), tuyet, "Tản văn", "18/12/2026",
        VinkFixture.READING.substringBefore("\n\n"), WorkStats(17, 3, 1204), "Phố", "Ký ức"),
    work("alley", "Ngõ chiều mưa", Person("hoaithuong", "Nguyễn Hoài Thương"), "Thơ", "17/12/2026",
        "Mưa khẽ chạm vào ô cửa nhỏ\nMột dòng còn đợi nét mực khô\nAi gọi con về bên bếp lửa\nMái hiên nghiêng giữ tiếng mưa thưa", WorkStats(0, 0, 12), "Mưa", "Phố"),
    work("water", "Người đàn bà đi qua ba mùa nước nổi", Person("lemai", "Lê Mai"), "Truyện ngắn", "12/12/2026",
        "Nước lên từ đêm. Sáng ra, chiếc xuồng đã nằm ngang bậu cửa, còn bà thì ngồi vá lưới như thể mùa nước nào cũng chỉ đến để hỏi thăm.",
        WorkStats(1_234, 12_500, 1_200_000), "Gia đình"),
    work("quilt", "Tháng Chạp, ngày không gió", Person("quocbao", "Trần Quốc Bảo"), "Tản văn", "09/12/2026",
        "Sáng nay bà phơi lại tấm chăn bông. Nắng mỏng, mà cả sân thơm mùi vải cũ.", WorkStats(8, 1, 73), "Gia đình", "Ký ức"),
    work("bridge", "Mưa trên cầu Long Biên", tuyet, "Thơ", "02/12/2026",
        "Cầu cũ nằm nghe mưa\nđếm từng nhịp tàu chậm", WorkStats(5, 0, 41), "Mưa"),
    // A cached work: the host has no form, excerpt or confirmed totals yet.
    work("letters", "Những lá thư mẹ viết rồi cất trong hộp bánh quy thiếc", Person("minhkhue", "Đặng Minh Khuê"), null, "28/11/2026", null, null),
)
private val longWorks = listOf(
    work("long", VinkFixture.LONG_TITLE, Person("tuyet", VinkFixture.COMBINING), "Truyện ngắn", "18/12/2026",
        VinkFixture.READING, WorkStats(1_234_567, 2_500_000, 12_000_000), "Phố"),
) + exploreWorks

/** Khám phá with flat rows, the tag in use, and search as its child screen (#1347). */
@Composable
internal fun ExploreSample(scenario: String, navigate: (String) -> Unit, report: (String) -> Unit) {
    val works = when (scenario) {
        "empty" -> emptyList()
        "low" -> exploreWorks.take(1)
        "long" -> longWorks
        else -> exploreWorks
    }
    var searching by rememberSaveable { mutableStateOf(scenario == "no-results") }
    // Opened by the reader, not by the scenario: only then does the keyboard come up.
    var opened by rememberSaveable { mutableStateOf(false) }
    var tag by rememberSaveable { mutableStateOf<String?>(null) }
    // Kept above the branch, so Back finds the list where it was. A new tag is a new list.
    val feed = key(tag) { rememberScrollState() }
    val opener = remember { FocusRequester() }
    var returning by remember { mutableStateOf(false) }
    val childScreen = LocalChildScreen.current
    // The host hears of a change in the same frame, before it measures either screen.
    val show = { search: Boolean -> searching = search; childScreen(search) }
    DisposableEffect(Unit) {
        childScreen(searching)
        onDispose { childScreen(false) }
    }
    if (searching) {
        ExploreSearch(
            works, scenario, !opened, tag,
            onTag = { tag = it; show(false) },
            onBack = { show(false); returning = true },
            navigate, report,
        )
        return
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        VinkBrandMark(Modifier.size(32.dp))
        VinkHeading("Khám phá", HeadingLevel.H1, Modifier.weight(1f), TypeRole.PageTitle)
        VinkIconButton(IconName.Search, "Tìm kiếm", { opened = true; show(true) }, Modifier.focusRequester(opener))
    }
    LaunchedEffect(Unit) {
        if (returning) opener.requestFocus()
        returning = false
    }
    if (scenario == "empty") {
        ArtworkEmptyState(EmptyArtwork.NoPublicWorks, "Chưa có tác phẩm công khai.", "Bắt đầu viết") { navigate("#screen.editor/dirty") }
        return
    }
    tag?.let { current ->
        VinkFilterChip(current, true, { tag = null }, Modifier.semantics { onClick("Bỏ lọc", null) })
    }
    Viewport(feed) {
        ExploreRegion(scenario, report) {
            WorkList(works.filter { tag == null || it.work.form == tag || tag in it.themes }, navigate)
        }
    }
}

/** Query, then tags while the field is empty, or scopes and grouped results for a keyword. */
@Composable
private fun ExploreSearch(
    works: List<ExploreWork>, scenario: String, miss: Boolean, tag: String?,
    onTag: (String?) -> Unit, onBack: () -> Unit, navigate: (String) -> Unit, report: (String) -> Unit,
) {
    val log = LocalPreviewLog.current
    val seed = if (miss) "hoàng hôn" else ""
    var query by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(seed, TextRange(seed.length))) }
    // Results answer the submitted keyword, so they stay still while an input method composes.
    var term by rememberSaveable { mutableStateOf(seed) }
    var scope by rememberSaveable { mutableStateOf(SearchScope.All) }
    val field = remember { FocusRequester() }
    // The saver copies the value, so the focus lost while the screen is removed cannot change what was saved.
    var typing by rememberSaveable(stateSaver = autoSaver()) { mutableStateOf(!miss) }
    val focusOnEntry = remember { typing }
    LaunchedEffect(Unit) { if (focusOnEntry) field.requestFocus() }
    LocalEditorBack.current(onBack)
    Row(verticalAlignment = Alignment.CenterVertically) {
        VinkIconButton(IconName.ArrowBack, "Quay lại", onBack)
        UnderlineField("Tìm tác phẩm hoặc tác giả", query, {
            query = it
            if (it.text.isEmpty()) term = ""
        }, Modifier.focusRequester(field).onFocusChanged { typing = it.isFocused }, search = { term = query.text.trim() }, placeholder = "Tìm kiếm")
    }
    if (query.text.isNotEmpty()) {
        Chips(SearchScope.entries, { it.label }, scope) { chosen ->
            // A touch keyboard composes the last word until a space; the press ends that word.
            query = query.copy(composition = null)
            term = query.text.trim()
            scope = chosen
        }
    }
    val scroll = key(term, scope) { rememberScrollState() }
    Viewport(scroll) {
        when {
            query.text.isEmpty() -> Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space3)) {
                for ((title, tags) in listOf(
                    "Dạng bài" to works.mapNotNull { it.work.form }.distinct(),
                    "Chủ đề" to works.flatMap { it.themes }.distinct(),
                )) {
                    VinkHeading(title, HeadingLevel.H2, role = TypeRole.Section)
                    Chips(tags, { it }, tag) { onTag(it.takeIf { it != tag }) }
                }
            }
            term.isNotEmpty() -> ExploreRegion(scenario, report) {
                Results(works, term, scope, navigate) {
                    query = TextFieldValue()
                    term = ""
                    report("Mẫu · Đã xóa tìm kiếm; không gọi dịch vụ.")
                    log("screen → clear search (sample)")
                }
            }
        }
    }
}

@Composable
private fun Results(works: List<ExploreWork>, term: String, scope: SearchScope, navigate: (String) -> Unit, clear: () -> Unit) {
    val words = fold(term).split(' ').filter { it.isNotEmpty() }
    fun hit(text: String) = fold(text).let { key -> words.all { it in key } }
    val found = works.filter { scope != SearchScope.Authors && hit("${it.work.title} ${it.work.author.name}") }
    val people = works.map { it.work.author }.distinctBy { it.key }.filter { scope != SearchScope.Works && hit(it.name.orEmpty()) }
    if (found.isEmpty() && people.isEmpty()) {
        ArtworkEmptyState(EmptyArtwork.NoResults, "Không tìm thấy kết quả", "Xóa tìm kiếm", clear)
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space6)) {
        if (found.isNotEmpty()) Column {
            VinkHeading("Tác phẩm", HeadingLevel.H2, role = TypeRole.Section)
            WorkList(found, navigate, term)
        }
        if (people.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2)) {
            VinkHeading("Tác giả", HeadingLevel.H2, role = TypeRole.Section)
            for (person in people) key(person.key) {
                Row(
                    Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = "Mở hồ sơ") { navigate("#author/${person.key}") }
                        .heightIn(min = 56.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    VinkAvatar(person.name, person.key, decorative = true)
                    Column {
                        val name = person.name.orEmpty()
                        Text(markMatches(name, matchRanges(name, term), LocalVink.current.colors), style = LocalVink.current.text(VinkTextRoles.Label))
                        VinkText("@${person.key}", role = TypeRole.Caption, tone = TextTone.Muted)
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkList(works: List<ExploreWork>, navigate: (String) -> Unit, term: String = "") {
    Column {
        works.forEachIndexed { index, item ->
            key(item.id) { WorkRow(item.work, navigate, first = index == 0, matches = { matchRanges(it, term) }) }
        }
    }
}

@Composable
private fun <T> Chips(items: List<T>, label: (T) -> String, selected: T?, onChoose: (T) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (item in items) VinkFilterChip(label(item), item == selected, { onChoose(item) })
    }
}

/** Loading, failure and refresh of either list through the shared region; one line and one action each. */
@Composable
private fun ExploreRegion(scenario: String, report: (String) -> Unit, content: @Composable () -> Unit) {
    val log = LocalPreviewLog.current
    val problem = remember {
        Problem(ProblemKind.Unavailable, "Chưa tải được tác phẩm", "").withAction(RecoveryIntent.Retry, "Thử lại")!!
    }
    val state = when (scenario) {
        "loading" -> RegionState(Content.Absent, Phase.Loading())
        "error" -> RegionState(Content.Absent, Phase.Failed(ProblemKind.Unavailable))
        "refresh" -> RegionState(Content.Present(), Phase.Loading())
        else -> RegionState(Content.Present(), Phase.Idle)
    }
    VinkContentRegion(
        state, "Tác phẩm",
        onRecover = {
            report("Mẫu · Đã yêu cầu tải lại; không gọi dịch vụ.")
            log("screen → retry (sample)")
        },
        problem = problem, copy = RegionCopy(loadingLabel = "Đang tải tác phẩm"), skeleton = SkeletonShape.WorkRow(), content = content,
    )
}

/** A bounded host keeps the top row still and scrolls the list; an unbounded host scrolls the page. */
@Composable
private fun Viewport(scroll: ScrollState, content: @Composable () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val own = if (constraints.hasBoundedHeight) Modifier.verticalScroll(scroll) else Modifier
        // The space above the first row leaves its focus ring inside the scroll clip.
        Box(own.fillMaxWidth().padding(vertical = VinkDimens.Space2).testTag("explore-list")) { content() }
    }
}

/**
 * Ranges of [text] that match a word of [query], ignoring case and marks. They index [text] as
 * written, and a letter keeps the combining marks after it.
 */
internal fun matchRanges(text: String, query: String): List<IntRange> {
    val starts = mutableListOf<Int>()
    val key = buildString {
        text.forEachIndexed { index, c -> foldLetter(c.lowercaseChar())?.let { append(it); starts += index } }
    }
    val marked = BooleanArray(text.length)
    for (word in fold(query).split(' ').filter { it.isNotEmpty() }) {
        var at = key.indexOf(word)
        while (at >= 0) {
            for (index in starts[at] until starts.getOrElse(at + word.length) { text.length }) marked[index] = true
            at = key.indexOf(word, at + 1)
        }
    }
    val ranges = mutableListOf<IntRange>()
    for (index in marked.indices) {
        if (!marked[index]) continue
        val last = ranges.lastOrNull()
        if (last?.last == index - 1) ranges[ranges.lastIndex] = last.first..index else ranges += index..index
    }
    return ranges
}
