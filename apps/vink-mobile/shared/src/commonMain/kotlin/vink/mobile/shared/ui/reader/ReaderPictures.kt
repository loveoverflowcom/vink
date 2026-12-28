package vink.mobile.shared.ui.reader

import androidx.compose.foundation.Image
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.DisableSelection
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import vink.mobile.core.reader.ReaderImage
import vink.mobile.core.reader.ReaderImageAnswer
import vink.mobile.core.reader.ReaderImageTicket
import vink.ui.ButtonVariant
import vink.ui.ColorRole
import vink.ui.IconName
import vink.ui.LocalVink
import vink.ui.VinkButton
import vink.ui.VinkDimens
import vink.ui.VinkTextRoles

/** Fetches one picture for as long as the caller waits; `null` when the ticket stopped counting. */
typealias ReaderImageLoad = suspend (ReaderImageTicket) -> ReaderImageAnswer?

/** Everything a picture between two paragraphs needs from the screen that shows it. */
internal class ReaderPictureHost(
    /** `null` once the revision may not show the picture any more: the whole frame goes. */
    val ticket: (ReaderImage) -> ReaderImageTicket?,
    val load: ReaderImageLoad,
    val copy: ReaderCopy,
    val screenHeight: Dp,
    val viewport: ReaderPictureViewport,
)

/** Where the frames stand against the scrolled area, in pixels. Read outside composition only. */
internal class ReaderPictureViewport {
    private class Placement(val top: Float, val height: Int)

    private var area by mutableStateOf<Placement?>(null)
    private val frames = mutableMapOf<Int, Placement>()
    private val left = mutableListOf<Placement>()

    fun place(coordinates: LayoutCoordinates) {
        area = Placement(coordinates.positionInRoot().y, coordinates.size.height)
    }

    fun place(number: Int, coordinates: LayoutCoordinates): Float {
        val top = coordinates.positionInRoot().y
        frames[number] = Placement(top, coordinates.size.height)
        return top
    }

    /** The frame left the composition; its last place waits for [settle]. */
    fun leave(number: Int) {
        frames.remove(number)?.let { left += it }
    }

    /** How many viewport heights separate a frame from the viewport; 0 while any part is inside. */
    fun distance(top: Float, height: Int): Float {
        val area = area?.takeIf { it.height > 0 } ?: return Float.MAX_VALUE
        return maxOf(top - (area.top + area.height), area.top - (top + height), 0f) / area.height
    }

    /**
     * Pictures that lost their right leave no empty space behind. With [hold], move the scroll by
     * what vanishes above the first visible line, before the next layout, so the line being read
     * stays put. Every departure is settled once.
     */
    fun settle(scroll: ScrollState, gap: Float, hold: Boolean) {
        val area = area
        if (hold && area != null) {
            var above = 0f
            for (frame in left) {
                // A frame already out of sight takes the gap below it along; a cut one its hidden part.
                above += if (frame.top + frame.height <= area.top) frame.height + gap else maxOf(0f, area.top - frame.top)
            }
            if (above > 0f) scroll.dispatchRawDelta(-above)
        }
        left.clear()
    }
}

/** Fetch a frame this many viewport heights ahead, and let its pixels go once it is this far behind. */
private const val FETCH_WITHIN = 1f
private const val RELEASE_BEYOND = 3f

// WR-08 R2, shared with Product Web: `clamp(320px, 65svh, 720px)`, never above the source except
// a picture of at least 90% of the column, which meets both margins.
private val MIN_CAP = 320.dp
private val MAX_CAP = 720.dp

internal fun Density.pictureFrame(columnPx: Int, image: ReaderImage, screenHeight: Dp): IntSize {
    val ratio = image.width.toFloat() / image.height
    val cap = (screenHeight * 0.65f).coerceIn(MIN_CAP, MAX_CAP).toPx() * ratio
    val natural = image.width.dp.toPx()
    val wanted = if (natural >= columnPx * 0.9f) columnPx.toFloat() else natural
    val width = minOf(wanted, cap, columnPx.toFloat())
    return IntSize(width.roundToInt().coerceAtLeast(1), (width / ratio).roundToInt().coerceAtLeast(1))
}

/** Decode no more pixels than the frame shows, and never more than the file has. */
internal fun decodeSize(frame: IntSize, image: ReaderImage): IntSize {
    val scale = minOf(1.0, maxOf(frame.width.toDouble() / image.width, frame.height.toDouble() / image.height))
    return IntSize(
        ceil(image.width * scale).toInt().coerceIn(1, image.width),
        ceil(image.height * scale).toInt().coerceIn(1, image.height),
    )
}

// One picture at a time: several frames near the viewport never hold several decoders' memory.
private val pictureWorker = Dispatchers.Default.limitedParallelism(1)

/** Decode off the UI thread. `null` for a file the platform codec refuses. */
internal suspend fun decodeReaderPicture(
    bytes: ByteArray,
    image: ReaderImage,
    output: IntSize,
    worker: CoroutineDispatcher = pictureWorker,
): ImageBitmap? = withContext(worker) {
    try {
        decodePicture(bytes, IntSize(image.width, image.height), output)?.also { it.prepareToDraw() }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        null
    }
}

/** Decode [bytes], already checked to be a still WebP of [source] size, into [output] pixels. */
internal expect fun decodePicture(bytes: ByteArray, source: IntSize, output: IntSize): ImageBitmap?

private sealed interface PictureState {
    data object Waiting : PictureState
    data object Failed : PictureState
    class Ready(val bitmap: ImageBitmap) : PictureState {
        fun covers(size: IntSize) = bitmap.width >= size.width && bitmap.height >= size.height
    }
}

/**
 * One picture in the reading column. The frame has its final size before any byte arrives and
 * keeps it through loading, failure and success, so the text around it does not move.
 */
@Composable
internal fun ReaderPicture(
    block: ReaderBlock.Picture,
    ticket: ReaderImageTicket,
    host: ReaderPictureHost,
) {
    val density = LocalDensity.current
    var column by remember { mutableIntStateOf(0) }
    val target = remember(column, density, host.screenHeight, block.image) {
        if (column == 0) IntSize.Zero
        else decodeSize(density.pictureFrame(column, block.image, host.screenHeight), block.image)
    }
    var state by remember(ticket) { mutableStateOf<PictureState>(PictureState.Waiting) }
    var attempt by remember(ticket) { mutableIntStateOf(0) }

    var top by remember { mutableStateOf<Float?>(null) }
    var height by remember { mutableIntStateOf(0) }
    var near by remember { mutableStateOf(false) }
    LaunchedEffect(host.viewport) {
        snapshotFlow { top?.let { host.viewport.distance(it, height) } ?: Float.MAX_VALUE }
            .collect { distance -> near = distance <= if (near) RELEASE_BEYOND else FETCH_WITHIN }
    }

    DisposableEffect(host.viewport, block.number) {
        onDispose { host.viewport.leave(block.number) }
    }

    LaunchedEffect(ticket, attempt, near, target, host.load) {
        val shown = state
        if (shown == PictureState.Failed || target == IntSize.Zero) return@LaunchedEffect
        if (!near) {
            state = PictureState.Waiting
            return@LaunchedEffect
        }
        if (shown is PictureState.Ready && shown.covers(target)) return@LaunchedEffect
        val bitmap = when (val answer = host.load(ticket)) {
            null -> return@LaunchedEffect
            is ReaderImageAnswer.Loaded -> decodeReaderPicture(answer.bytes, block.image, target)
            ReaderImageAnswer.Refused, ReaderImageAnswer.Failed -> null
        }
        when {
            bitmap != null -> state = PictureState.Ready(bitmap)
            // A larger copy that did not arrive leaves the smaller one on screen.
            state !is PictureState.Ready -> state = PictureState.Failed
        }
    }

    val vink = LocalVink.current
    val failed = state == PictureState.Failed
    DisableSelection {
        Box(
            Modifier
                .onSizeChanged { column = it.width }
                .onGloballyPositioned {
                    top = host.viewport.place(block.number, it)
                    height = it.size.height
                }
                .pictureFrame(block.image, host.screenHeight, growing = failed)
                .clip(RoundedCornerShape(VinkDimens.RadiusMd))
                .testTag("reader-picture-${block.number}"),
            // Either content fills the reserved frame; the failure panel may outgrow it.
            propagateMinConstraints = true,
        ) {
            if (failed) {
                PictureProblem(block, host.copy) {
                    state = PictureState.Waiting
                    attempt++
                }
            } else {
                Box(
                    Modifier
                        .fillMaxSize()
                        .background(vink.colors[ColorRole.PictureMatte])
                        .semantics {
                            contentDescription = block.alt
                            role = Role.Image
                        },
                ) {
                    (state as? PictureState.Ready)?.let { ready ->
                        Image(
                            painter = remember(ready) { BitmapPainter(ready.bitmap) },
                            contentDescription = null,
                            modifier = Modifier.fillMaxSize().testTag("reader-picture-pixels"),
                            contentScale = ContentScale.FillBounds,
                        )
                    }
                }
            }
        }
    }
}

/** The frame reserved for [image], centred in the column. Supports intrinsic size, as quotes need. */
private fun Modifier.pictureFrame(image: ReaderImage, screenHeight: Dp, growing: Boolean): Modifier =
    layout { measurable, constraints ->
        val column = if (constraints.hasBoundedWidth) constraints.maxWidth else image.width.dp.roundToPx()
        val frame = pictureFrame(column, image, screenHeight)
        // Words need the column; a narrow picture must not squeeze them. Large text may add height.
        val width = if (growing) column else frame.width
        val placeable = measurable.measure(
            Constraints(
                minWidth = width,
                maxWidth = width,
                minHeight = frame.height,
                maxHeight = if (growing) Constraints.Infinity else frame.height,
            ),
        )
        layout(column, placeable.height) { placeable.place((column - placeable.width) / 2, 0) }
    }

@Composable
private fun PictureProblem(block: ReaderBlock.Picture, copy: ReaderCopy, onRetry: () -> Unit) {
    val vink = LocalVink.current
    Column(
        modifier = Modifier
            .testTag("reader-picture-problem")
            .background(vink.colors[ColorRole.SurfaceContainerLow])
            .padding(VinkDimens.Space4),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = block.alt,
            style = vink.text(VinkTextRoles.Reading),
            color = vink.colors[ColorRole.OnSurfaceVariant],
            textAlign = TextAlign.Center,
        )
        Text(
            text = copy.imageFailed,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            style = vink.text(VinkTextRoles.Label),
            color = vink.colors[ColorRole.OnSurface],
            textAlign = TextAlign.Center,
        )
        VinkButton(
            label = copy.retry,
            onPress = onRetry,
            // One name that tells the pictures apart. Merging would read the visible label again.
            modifier = Modifier.clearAndSetSemantics {
                contentDescription = copy.retryImage(block.number)
                role = Role.Button
                onClick { onRetry(); true }
            },
            variant = ButtonVariant.Tonal,
            leading = IconName.Refresh,
        )
    }
}
