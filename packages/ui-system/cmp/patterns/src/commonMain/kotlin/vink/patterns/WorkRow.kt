package vink.patterns

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import vink.ui.*

/** Public totals of one work. Null is a number the host does not have; zero is a number. */
data class WorkStats(val endorsements: Long? = null, val comments: Long? = null, val views: Long? = null)

/**
 * One published work as a list shows it. The host formats [date] for its reader; a null or blank
 * fact removes its line. [author] keeps a null key and [authorHref] stays null when unknown.
 */
data class WorkSummary(
    val title: String,
    val href: String,
    val author: Person,
    val authorHref: String? = null,
    val form: String? = null,
    val date: String? = null,
    val excerpt: String? = null,
    val stats: WorkStats? = null,
)

/**
 * The short number of a public list (VDR-WORK-VIEWS@r6), the same rule as `format_vi_compact`:
 * rounded down, N from 1.000 and Tr from 1.000.000, one decimal while the whole part is below 10.
 */
internal fun compactCount(count: Long): String {
    fun scaled(unit: Long, suffix: String): String {
        val whole = count / unit
        val tenth = count % unit / (unit / 10)
        return if (whole >= 10 || tenth == 0L) "${CountFact.Known(whole).text} $suffix" else "$whole,$tenth $suffix"
    }
    return when {
        count < 1_000 -> count.toString()
        count < 1_000_000 -> scaled(1_000, "N")
        else -> scaled(1_000_000, "Tr")
    }
}

/** What a screen reader says for one total: the full number and its name, never the short form. */
internal fun countName(count: Long, unit: String): String =
    if (count == 0L) "Chưa có $unit" else "${CountFact.Known(count).text} $unit"

private data class Total(val count: Long, val unit: String, val icon: IconName)

/** A negative total is an integrity error, so it is absent and not a zero. */
private fun WorkStats.known(): List<Total> = listOf(
    Triple(endorsements, "Thấm", IconName.PenFlight),
    Triple(comments, "nhận xét", IconName.ChatBubbleOutline),
    Triple(views, "lượt xem", IconName.VisibilityOutline),
).mapNotNull { (count, unit, icon) -> count?.takeIf { it >= 0 }?.let { Total(it, unit, icon) } }

/** Marks the parts of a visible text that the host matched; ranges index into [text] itself. */
fun markMatches(text: String, matches: List<IntRange>, colors: VinkColors): AnnotatedString = buildAnnotatedString {
    append(text)
    val mark = SpanStyle(color = colors[ColorRole.OnSecondaryContainer], background = colors[ColorRole.SecondaryContainer])
    for (range in matches) addStyle(mark, range.first, range.last + 1)
}

/** The row's own width, not the window's, chooses the wide measures. */
private val WideRow = 512.dp
private val NarrowFoot = 320.dp
private val AvatarSide = 28.dp

/** The author's 48dp target is taller than the avatar; the paddings around it give this back. */
private val TouchTarget = 48.dp
private val TouchSlack = (TouchTarget - AvatarSide) / 2

/**
 * A work on the page background, without a card (VDR-DESK-TABS@r2). The title is the only link to
 * the work and its target covers the row; the author's name is a separate target above it. Reading
 * order is title, form and date, excerpt, author, totals, although form and date are drawn first.
 *
 * [matches] returns the ranges a search matched in the title and the author's name. The first row
 * of a list has no hairline.
 */
@Composable
fun WorkRow(
    work: WorkSummary,
    onNavigate: (String) -> Unit,
    modifier: Modifier = Modifier,
    first: Boolean = false,
    matches: (String) -> List<IntRange> = { emptyList() },
) {
    val vink = LocalVink.current
    val ink = vink.colors[ColorRole.OnSurface]
    val target = safeHref(work.href)
    Column(modifier.fillMaxWidth()) {
        if (!first) VinkDivider(decorative = true)
        BoxWithConstraints(Modifier.fillMaxWidth().semantics { isTraversalGroup = true }) {
            val wide = maxWidth >= WideRow
            val trailing = maxWidth >= NarrowFoot
            val pad = if (wide) VinkDimens.Space6 else 20.dp
            val totals = work.stats?.known().orEmpty()
            val top = if (first) VinkDimens.Space2 else pad
            if (target != null) WorkLink(work.title, top, pad, { onNavigate(target) }, Modifier.matchParentSize())
            Column(
                Modifier.fillMaxWidth().padding(top = top, bottom = pad - TouchSlack),
                verticalArrangement = Arrangement.spacedBy(if (wide) VinkDimens.Space2 else 6.dp),
            ) {
                WorkMeta(work.form, work.date)
                // The link behind the row already carries the title; without one the text does.
                val title = if (target != null) Modifier.clearAndSetSemantics {} else Modifier.semantics { heading(); traversalIndex = 0f }
                Text(markMatches(work.title, matches(work.title), vink.colors), title, color = ink, style = vink.text(VinkTextRoles.CardTitle))
                if (!work.excerpt.isNullOrBlank()) {
                    Text(
                        work.excerpt, Modifier.widthIn(max = VinkDimens.Measure).semantics { traversalIndex = 2f },
                        color = ink, style = vink.text(if (wide) VinkTextRoles.Excerpt else VinkTextRoles.CardExcerpt),
                        maxLines = 4, overflow = TextOverflow.Ellipsis,
                    )
                }
                WorkFoot(
                    trailing,
                    author = { WorkAuthor(work, matches, onNavigate) },
                    stats = { if (totals.isNotEmpty()) WorkTotals(totals, trailing) },
                )
            }
        }
    }
}

/** The row-wide target. Its feedback and focus ring clear the text by 8dp at the sides and 12dp above and below. */
@Composable
private fun WorkLink(title: String, top: Dp, bottom: Dp, onOpen: () -> Unit, modifier: Modifier) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val shape = RoundedCornerShape(VinkDimens.RadiusMd)
    val gap = VinkDimens.Space3 + VinkDimens.SizeFocusRing
    Box(
        modifier
            .clickable(source, indication = null, role = Role.Button, onClickLabel = "Đọc tác phẩm", onClick = onOpen)
            .semantics {
                text = AnnotatedString(title)
                heading()
                traversalIndex = 0f
            },
    ) {
        Box(
            Modifier.matchParentSize()
                .layout { measurable, constraints ->
                    val side = (VinkDimens.Space2 + VinkDimens.SizeFocusRing).roundToPx()
                    val above = (top - gap).roundToPx()
                    val height = constraints.maxHeight - above - (bottom - gap).roundToPx()
                    val frame = measurable.measure(Constraints.fixed(constraints.maxWidth + side * 2, height.coerceAtLeast(0)))
                    layout(constraints.maxWidth, constraints.maxHeight) { frame.place(-side, above) }
                }
                .clip(shape)
                .indication(source, LocalIndication.current)
                .then(if (focused) Modifier.border(VinkDimens.SizeFocusRing, LocalVink.current.colors[ColorRole.FocusRing], shape) else Modifier),
        )
    }
}

@Composable
private fun WorkMeta(form: String?, date: String?) {
    val facts = listOfNotNull(form?.takeIf { it.isNotBlank() }, date?.takeIf { it.isNotBlank() })
    if (facts.isEmpty()) return
    val vink = LocalVink.current
    Text(
        buildAnnotatedString {
            append(facts.joinToString(" · "))
            if (!form.isNullOrBlank()) {
                addStyle(SpanStyle(vink.colors[ColorRole.Tertiary], fontWeight = FontWeight(VinkTextRoles.Label.weight)), 0, form.length)
            }
        },
        Modifier.clearAndSetSemantics {
            contentDescription = facts.joinToString(", ")
            traversalIndex = 1f
        },
        color = vink.colors[ColorRole.OnSurfaceVariant], style = vink.text(VinkTextRoles.Caption),
    )
}

@Composable
private fun WorkAuthor(work: WorkSummary, matches: (String) -> List<IntRange>, onNavigate: (String) -> Unit) {
    val vink = LocalVink.current
    val name = work.author.name?.takeIf { it.isNotBlank() }
    val profile = if (name == null) null else work.authorHref?.let(::safeHref)
    val shape = RoundedCornerShape(VinkDimens.RadiusMd)
    var focused by remember { mutableStateOf(false) }
    val link = if (profile == null) Modifier else Modifier
        .clip(shape)
        .onFocusChanged { focused = it.isFocused }
        .clickable(role = Role.Button, onClickLabel = "Mở hồ sơ") { onNavigate(profile) }
        .then(if (focused) Modifier.border(VinkDimens.SizeFocusRing, vink.colors[ColorRole.FocusRing], shape) else Modifier)
    Row(
        link.heightIn(min = TouchTarget).padding(vertical = VinkDimens.Space1).semantics { traversalIndex = 3f },
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2), verticalAlignment = Alignment.CenterVertically,
    ) {
        VinkAvatar(name, work.author.key, Modifier.size(AvatarSide), image = work.author.image, size = AvatarSize.Small, decorative = true)
        Text(
            if (name == null) AnnotatedString("Chưa có tên tác giả") else markMatches(name, matches(name), vink.colors),
            Modifier.weight(1f, fill = false),
            color = vink.colors[if (name == null) ColorRole.OnSurfaceVariant else ColorRole.OnSurface], style = vink.text(VinkTextRoles.Label),
        )
    }
}

@Composable
private fun WorkTotals(totals: List<Total>, trailing: Boolean) {
    val vink = LocalVink.current
    val ink = vink.colors[ColorRole.OnSurfaceVariant]
    val number = vink.text(VinkTextRoles.Label.copy(weight = VinkTextRoles.Caption.weight))
    FlowRow(
        Modifier.semantics { isTraversalGroup = true; traversalIndex = 4f },
        horizontalArrangement = Arrangement.spacedBy(14.dp, if (trailing) Alignment.End else Alignment.Start),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        for ((count, unit, icon) in totals) {
            Row(
                Modifier.clearAndSetSemantics { contentDescription = countName(count, unit) },
                horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                VinkIcon(icon, size = IconSize.Small, tint = ink)
                if (count > 0) Text(compactCount(count), color = ink, style = number, maxLines = 1, softWrap = false)
            }
        }
    }
}

/** Author, then totals at the far edge. Totals that do not fit move below; the name never shrinks. */
@Composable
private fun WorkFoot(trailing: Boolean, author: @Composable () -> Unit, stats: @Composable () -> Unit) {
    Layout(listOf(author, stats), Modifier.fillMaxWidth()) { (names, totals), constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val name = names.single().measure(loose)
        val total = totals.firstOrNull()?.measure(loose)
        val width = constraints.maxWidth
        val inline = total == null || name.width + VinkDimens.Space4.roundToPx() + total.width <= width
        val slack = TouchSlack.roundToPx()
        val height = if (inline) maxOf(name.height, total?.height ?: 0) else name.height + total.height + slack
        layout(width, height) {
            name.placeRelative(0, if (inline) (height - name.height) / 2 else 0)
            total?.placeRelative(if (trailing) width - total.width else 0, if (inline) (height - total.height) / 2 else name.height)
        }
    }
}
