package app.versoreader.shared.reader

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.i18n.tr
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/*
 * The one surface a lookup shows on. It sits at the bottom of the page, even
 * over the selection, and has two heights: normal, which fits its content up to a limit,
 * and full, the whole page. Only the reader changes between them. Once a second
 * tab was opened, the normal height only grows, so switching never shrinks it.
 */

/**
 * The most height the card takes at the bottom of a page [height] tall whose
 * selection ends at [bottom]: down to the selection, at most 3/5 of the page.
 * With less room than [minHeight], which a card needs to be of use, it covers
 * the selection.
 */
internal fun lookupLimit(bottom: Int, height: Int, minHeight: Int): Int =
    (height - bottom).coerceAtMost(height * 3 / 5).coerceAtLeast(minHeight).coerceAtMost(height)

/** The surface's height in pixels: at rest, under the finger and on the way between its two heights. */
@Stable
internal class LookupHeight(full: Boolean) {
    /** The height it rests at or moves to. */
    var target = full
        private set
    private var full by mutableStateOf(full)

    /** The least height while it is dragged or moves; null at rest. */
    private var moving by mutableStateOf<Float?>(null)

    // The last layout's, which a drag starts from.
    private var shown = 0
    private var limit = 0
    private var room = 0
    private var keeps = false

    /** The normal height, last or, once it is kept, so far. */
    private var normal = 0

    /**
     * What the surface may take of [room], where its normal height stops at
     * [limit]. When it [keeps] its height, that never gets less than it was.
     */
    fun range(limit: Int, room: Int, keeps: Boolean): IntRange {
        this.limit = limit.coerceAtMost(room)
        this.room = room
        this.keeps = keeps
        val moving = moving
        return when {
            moving != null -> {
                val least = moving.roundToInt().coerceIn(least(), room)
                least..least.coerceAtLeast(this.limit)
            }
            full -> room..room
            else -> least()..this.limit
        }
    }

    private fun least(): Int = if (keeps) normal.coerceAtMost(limit) else 0

    /** The height its content took of the [range]. */
    fun measured(height: Int) {
        shown = height
        if (!full && moving == null) normal = if (keeps) maxOf(normal, height) else height
    }

    /** Follows a finger that moved the inner edge [by] pixels away from the edge it sits at. */
    fun drag(by: Float) {
        moving = ((moving ?: shown.toFloat()) + by).coerceIn(0f, room.toFloat())
    }

    /** Whether a drag let go at [velocity] pixels a second goes on to the full height. */
    fun endsFull(velocity: Float, fling: Float): Boolean =
        if (abs(velocity) >= fling) velocity > 0 else (moving ?: shown.toFloat()) > (limit + room) / 2f

    /** Moves to a height; the normal one is wherever the content stops the way down. */
    suspend fun settle(full: Boolean, durationMs: Int) {
        target = full
        val from = moving ?: shown.toFloat()
        if (durationMs > 0) {
            animate(from, if (full) room.toFloat() else least().toFloat(), animationSpec = tween(durationMs)) { value, _ -> moving = value }
        }
        this.full = full
        moving = null
    }
}

/**
 * The surface: [top] stays above the scrolling [body] and [bottom] under it, at
 * both heights. The handle is on the top edge, and a drag anywhere outside the
 * body moves that edge too.
 */
@Composable
internal fun LookupSurface(
    /** Where the normal height stops, in pixels. */
    limit: Int,
    viewport: ReaderViewport,
    title: String,
    full: Boolean,
    keepsHeight: Boolean,
    onFull: (Boolean) -> Unit,
    top: @Composable () -> Unit,
    body: @Composable () -> Unit,
    bottom: @Composable () -> Unit,
) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val durationMs = if (LocalReducedMotion.current) 0 else STANDARD_MS
    val scope = rememberCoroutineScope()
    val height = remember { LookupHeight(full) }
    var move by remember { mutableStateOf<Job?>(null) }
    val latestFull by rememberUpdatedState(full)
    fun settle(to: Boolean) {
        move?.cancel()
        move = scope.launch { height.settle(to, durationMs) }
    }
    LaunchedEffect(full) { if (height.target != full) settle(full) }
    val fling = with(density) { 400.dp.toPx() }
    val ime = WindowInsets.ime
    Box(Modifier.fillMaxSize().imePadding()) {
        Surface(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .widthIn(max = 640.dp)
                .fillMaxWidth()
                .semantics { paneTitle = title }
                .blockPointerInput()
                .draggable(
                    state = rememberDraggableState { height.drag(-it) },
                    orientation = Orientation.Vertical,
                    onDragStarted = { move?.cancel() },
                    onDragStopped = { velocity ->
                        val to = height.endsFull(-velocity, fling)
                        settle(to)
                        if (to != latestFull) onFull(to)
                    },
                ),
            shape = RoundedCornerShape(topStart = Sizes.cardCorner, topEnd = Sizes.cardCorner),
            color = MaterialTheme.colorScheme.surface,
            // Parts the card from the Dark page, which is Modern dark's own surface color.
            border = bottomSurfaceBorder(),
            shadowElevation = 12.dp,
        ) {
            Layout(
                contents = listOf(
                    { LookupHandle(full, onFull) },
                    top,
                    { Box(Modifier.padding(horizontal = 16.dp), propagateMinConstraints = true) { body() } },
                    { Column(Modifier.padding(horizontal = 16.dp)) { bottom() } },
                ),
                modifier = Modifier.padding(
                    start = with(density) { viewport.startInset(direction).toDp() },
                    end = with(density) { viewport.endInset(direction).toDp() },
                ),
            ) { (handles, tops, bodies, bottoms), constraints ->
                val room = constraints.maxHeight
                val range = height.range(limit, room, keepsHeight)
                val keyboard = ime.getBottom(this)
                // The keyboard covers the inset under it, and the far inset counts once the card reaches it.
                val under = (viewport.bottom - keyboard).coerceAtLeast(0)
                val start = (range.first - room + viewport.top).coerceIn(0, viewport.top)
                val end = under + 6.dp.roundToPx()
                val free = Constraints(maxWidth = constraints.maxWidth, maxHeight = room)
                val handle = handles.first().measure(free)
                val header = tops.first().measure(free)
                var actions = bottoms.first().measure(free).takeIf { it.height > 0 }
                val taken = start + end + handle.height + header.height
                // While typing in little room, the field matters more than the actions.
                if (keyboard > 0 && range.last - taken - (actions?.height ?: 0) < LEAST_BODY.roundToPx()) actions = null
                val around = taken + (actions?.height ?: 0)
                val content = bodies.first().measure(
                    free.copy(
                        minHeight = (range.first - around).coerceAtLeast(0),
                        maxHeight = (range.last - around).coerceAtLeast(0),
                    ),
                )
                val total = (around + content.height).coerceAtMost(room)
                height.measured(total)
                layout(constraints.maxWidth, total) {
                    var y = start
                    for (part in listOf(handle, header, content, actions)) {
                        part?.placeRelative((constraints.maxWidth - part.width) / 2, y)
                        y += part?.height ?: 0
                    }
                }
            }
        }
    }
}

/** Less than this shows no more than a field. */
private val LEAST_BODY = 96.dp

/** The mark of the edge that drags; TalkBack changes the height with it. */
@Composable
private fun LookupHandle(full: Boolean, onFull: (Boolean) -> Unit) {
    val label = tr(if (full) "lookup-height-normal" else "lookup-height-full")
    Box(
        Modifier.fillMaxWidth().height(20.dp).semantics(mergeDescendants = true) {
            contentDescription = label
            role = Role.Button
            onClick {
                onFull(!full)
                true
            }
        },
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            Modifier.size(36.dp, 4.dp),
            shape = RoundedCornerShape(2.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = .45f),
        ) {}
    }
}
