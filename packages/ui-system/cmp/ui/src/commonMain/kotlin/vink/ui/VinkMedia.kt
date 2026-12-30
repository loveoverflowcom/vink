package vink.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Identity and media (shared/components.md). Components receive resolved facts — a name, a
 * stable key, a decoded image — and never look up a profile, an email or an authorised image.
 * Network, authorisation and decoding live in the host's adapter.
 */
enum class IconSize(val dp: Dp) { Small(VinkDimens.SizeIconSm), Medium(VinkDimens.SizeIcon) }

private val vectors = mutableMapOf<IconName, ImageVector>()

/** Default glyph for actions, including pressed and pending states. */
fun IconName.outlined(): IconName = glyph()

/** The default vector, cached by rendered glyph. */
fun IconName.vector(): ImageVector = outlined().registryVector()

private fun IconName.registryVector(): ImageVector = vectors.getOrPut(this) {
    ImageVector.Builder(id, VinkDimens.SizeIcon, VinkDimens.SizeIcon, VinkIconSource.VIEWPORT, VinkIconSource.VIEWPORT)
        .addPath(addPathNodes(path), fill = SolidColor(Color.Black))
        .build()
}

/** A registry icon tinted with the content colour; without [label] it is decorative. */
@Composable
fun VinkIcon(name: IconName, modifier: Modifier = Modifier, label: String? = null, size: IconSize = IconSize.Medium, tint: Color = LocalContentColor.current) {
    Icon(name.vector(), contentDescription = label, modifier = modifier.size(size.dp), tint = tint)
}

/** Selection belongs to the navigation host. Other controls always use the outlined vector. */
@Composable
internal fun NavigationIcon(name: IconName, selected: Boolean) {
    Icon(name.glyph(selectedNavigation = selected).registryVector(), contentDescription = null, modifier = Modifier.size(IconSize.Medium.dp))
}

/** A decoded image the host resolved. Only [Ready] shows; a decode failure is the host's [Failed]. */
sealed interface ImageState {
    data object Absent : ImageState

    data object Loading : ImageState

    data class Ready(val painter: Painter) : ImageState

    data object Failed : ImageState
}

/** Wide/narrow sizes; [narrow] is chosen by the host from its window width (< 760dp). */
enum class AvatarSize(val id: String, val wide: Dp, val narrow: Dp) {
    Small("sm", VinkDimens.SizeAvatarSm, VinkDimens.SizeAvatarSm),
    Medium("md", VinkDimens.SizeAvatarMd, VinkDimens.SizeAvatarMd),
    List("list", VinkDimens.SizeAvatarList, VinkDimens.SizeAvatarList),
    Feed("feed", VinkDimens.SizeAvatarFeed, VinkDimens.SizeAvatarFeedNarrow),
    Spotlight("spotlight", VinkDimens.SizeAvatarSpotlight, VinkDimens.SizeAvatarSpotlightNarrow),
    Reader("reader", VinkDimens.SizeAvatarReader, VinkDimens.SizeAvatarReaderNarrow),
    ;

    fun at(narrow: Boolean): Dp = if (narrow) this.narrow else wide
}

/**
 * Author and account avatars are different identities; one never stands in for the other. A
 * collection is not a person: a rounded square (about 28% of the side) with a bookmark fallback.
 */
enum class AvatarKind { Author, Account, Collection }

/**
 * A circular avatar: a ready image over the initials, the initials over a person mark. Its tone
 * comes from [identityKey] only. [decorative] hides it when a visible name sits next to it.
 * [kind] marks author vs account for callers and tests; both render alike. [AvatarKind.Collection]
 * takes its tone from the collection ID, so a rename keeps the colour.
 */
@Composable
fun VinkAvatar(
    name: String?,
    identityKey: String?,
    modifier: Modifier = Modifier,
    image: ImageState = ImageState.Absent,
    size: AvatarSize = AvatarSize.Medium,
    kind: AvatarKind = AvatarKind.Author,
    decorative: Boolean = false,
    narrow: Boolean = false,
) {
    val letters = remember(name) { initials(name) }
    val (bg, fg) = avatarRoles(remember(identityKey) { tone(identityKey) })
    val c = LocalVink.current.colors
    val diameter = size.at(narrow)
    val collection = kind == AvatarKind.Collection
    val label = name?.takeIf { it.isNotBlank() } ?: if (collection) "Tuyển tập chưa có tên" else "Chưa có tên hiển thị"
    val shape = if (collection) RoundedCornerShape(28) else CircleShape
    val semantics = if (decorative) {
        Modifier.clearAndSetSemantics {}
    } else {
        Modifier.clearAndSetSemantics {
            contentDescription = label
            role = Role.Image
        }
    }
    // Pictorial: the circle keeps its token size at any font scale, and so do the initials.
    val letterSize = with(LocalDensity.current) { (diameter * 0.4f).toSp() }
    Box(
        modifier.then(semantics).size(diameter).clip(shape).background(c[bg]),
        contentAlignment = Alignment.Center,
    ) {
        if (letters != null) {
            // The inherited line height does grow with the font scale; unbounded, it stays centred on the circle.
            Text(
                letters, Modifier.wrapContentHeight(unbounded = true),
                color = c[fg], fontSize = letterSize, fontWeight = FontWeight(VinkTextRoles.Label.weight), maxLines = 1, softWrap = false,
            )
        } else {
            Icon((if (collection) IconName.Bookmark else IconName.Person).vector(), null, Modifier.size(diameter * 0.6f), tint = c[fg])
        }
        if (image is ImageState.Ready) {
            Image(image.painter, null, Modifier.matchParentSize(), contentScale = ContentScale.Crop)
        }
    }
}

/** Up to [maxVisible] decorative avatars and one group name; no focus stops inside. */
@Composable
fun VinkAvatarGroup(
    people: List<Person>,
    label: String,
    modifier: Modifier = Modifier,
    maxVisible: Int = 3,
    total: Int? = null,
    size: AvatarSize = AvatarSize.Small,
) {
    val c = LocalVink.current.colors
    val summary = groupSummary(label, people, maxVisible, total)
    val visible = people.take(maxVisible)
    val more = overflow(visible.size, total)
    val diameter = size.at(false)
    Row(
        modifier.clearAndSetSemantics { contentDescription = summary },
        horizontalArrangement = Arrangement.spacedBy(-VinkDimens.Space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        visible.forEach { p ->
            VinkAvatar(p.name, p.key, Modifier.border(2.dp, c[ColorRole.Surface], CircleShape), image = p.image, size = size, decorative = true)
        }
        if (more != null) {
            Box(
                Modifier.defaultMinSize(diameter, diameter).border(2.dp, c[ColorRole.Surface], CircleShape)
                    .background(c[ColorRole.SurfaceContainerHighest], CircleShape).padding(horizontal = VinkDimens.Space1),
                contentAlignment = Alignment.Center,
            ) {
                Text("+$more", style = LocalVink.current.text(VinkTextRoles.Caption), color = c[ColorRole.OnSurface], fontWeight = FontWeight(VinkTextRoles.Label.weight))
            }
        }
    }
}

/**
 * Account kind pill (`Bot`), not a role or interactive control. The robot icon is decorative so
 * screen readers announce only [label] once. Uses tonal `tertiary-container` without a border
 * per `VDR-BOT-LABEL@r1` (D1/D8).
 */
@Composable
fun VinkBotBadge(label: String = "Bot", modifier: Modifier = Modifier) {
    val vink = LocalVink.current
    val iconSize = 14.dp * LocalDensity.current.fontScale
    Row(
        modifier = modifier
            .heightIn(min = 22.dp)
            .clip(RoundedCornerShape(VinkDimens.RadiusFull))
            .background(vink.colors[ColorRole.TertiaryContainer])
            .padding(start = 6.dp, top = 2.dp, end = 8.dp, bottom = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            IconName.SmartToy.vector(),
            contentDescription = null,
            modifier = Modifier.size(iconSize),
            tint = vink.colors[ColorRole.OnTertiaryContainer],
        )
        Text(
            label,
            style = vink.text(VinkTextRoles.BotBadge),
            color = vink.colors[ColorRole.OnTertiaryContainer],
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun AuthorNameText(shown: String, blank: Boolean, onOpenProfile: (() -> Unit)?) {
    val vink = LocalVink.current
    if (onOpenProfile != null && !blank) {
        // Same look as the Web byline link: the bold name colour, underlined.
        val link = SpanStyle(color = vink.colors[ColorRole.OnSurface], fontWeight = FontWeight(VinkTextRoles.Label.weight), textDecoration = TextDecoration.Underline)
        Text(
            buildAnnotatedString { withLink(LinkAnnotation.Clickable("profile", TextLinkStyles(link)) { onOpenProfile() }) { append(shown) } },
            style = vink.text(VinkTextRoles.Body),
        )
    } else {
        Text(
            shown,
            style = vink.text(VinkTextRoles.Body),
            fontWeight = if (blank) null else FontWeight(VinkTextRoles.Label.weight),
            color = vink.colors[if (blank) ColorRole.OnSurfaceVariant else ColorRole.OnSurface],
        )
    }
}

/**
 * Author name (bold; a link only when the host passes [onOpenProfile] for a verified profile)
 * before optional [VinkBotBadge] and muted metadata. The avatar is decorative so the name is read
 * once, and semantics order stays name → Bot → metadata (D8).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VinkAuthorByline(
    name: String,
    identityKey: String?,
    modifier: Modifier = Modifier,
    image: ImageState = ImageState.Absent,
    meta: List<String> = emptyList(),
    size: AvatarSize = AvatarSize.Feed,
    narrow: Boolean = false,
    isBot: Boolean = false,
    botLabel: String = "Bot",
    onOpenProfile: (() -> Unit)? = null,
) {
    val blank = name.isBlank()
    val shown = if (blank) "Chưa có tên tác giả" else name
    val showBot = isBot && !blank
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space3), verticalAlignment = Alignment.CenterVertically) {
        VinkAvatar(name.takeUnless { blank }, identityKey, image = image, size = size, decorative = true, narrow = narrow)
        Column(Modifier.weight(1f, fill = false)) {
            if (showBot) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
                    verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    AuthorNameText(shown = shown, blank = blank, onOpenProfile = onOpenProfile)
                    VinkBotBadge(label = botLabel)
                }
            } else {
                AuthorNameText(shown = shown, blank = blank, onOpenProfile = onOpenProfile)
            }
            val details = meta.filter { it.isNotBlank() }
            if (details.isNotEmpty()) VinkText(details.joinToString(" · "), role = TypeRole.Caption, tone = TextTone.Muted)
        }
    }
}

enum class AspectRatio(val id: String, val ratio: Float) { Square("square", 1f), Landscape("landscape", 4f / 3f), Wide("wide", 16f / 9f) }

/** A fixed-ratio image; absent, loading and failed images show a quiet neutral fallback with text. */
@Composable
fun VinkImageFrame(image: ImageState, alt: String, modifier: Modifier = Modifier, ratio: AspectRatio = AspectRatio.Landscape) {
    val c = LocalVink.current.colors
    val decorative = alt.isBlank()
    Box(
        modifier.fillMaxWidth().aspectRatio(ratio.ratio).clip(RoundedCornerShape(VinkDimens.RadiusLg)).background(c[ColorRole.SurfaceContainerHigh]),
        contentAlignment = Alignment.Center,
    ) {
        if (image is ImageState.Ready) {
            Image(image.painter, alt.takeUnless { decorative }, Modifier.matchParentSize(), contentScale = ContentScale.Crop)
        } else {
            val text = when (image) {
                ImageState.Failed -> "Không tải được ảnh"
                ImageState.Loading -> "Đang tải ảnh"
                else -> "Chưa có ảnh"
            }
            Column(
                Modifier.clearAndSetSemantics { if (!decorative) contentDescription = "$alt — $text" }.padding(VinkDimens.Space3),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
            ) {
                VinkIcon(IconName.Image, tint = c[ColorRole.OnSurfaceVariant])
                VinkText(text, role = TypeRole.Caption, tone = TextTone.Muted)
            }
        }
    }
}
