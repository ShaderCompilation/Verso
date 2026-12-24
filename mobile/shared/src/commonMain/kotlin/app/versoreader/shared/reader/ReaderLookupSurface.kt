package app.versoreader.shared.reader

import androidx.compose.animation.core.Animatable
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
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.i18n.tr
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/*
 * The one surface a lookup shows on. It sits at the bottom of the page, even
 * over the selection, and has two heights: normal, which fits its content up to a limit,
 * and full, the whole page. Only the reader changes between them, and a drag
 * below the normal one closes it. Once a second tab was opened, the normal
 * height only grows, so switching never shrinks it.
 */

/**
 * The most height the card takes at rest on a page [height] tall unless it is
 * full: 3/5 of the page, or [minHeight], which a card needs to be of use.
 */
internal fun lookupLimit(height: Int, minHeight: Int): Int = maxOf(height * 3 / 5, minHeight).coerceAtMost(height)

/** How far the whole surface is slid off the page, as it opens and closes. */
@Stable
internal class LookupSlide(open: Boolean) {
    private val away = Animatable(if (open) 0f else 1f)

    /** The part of its own height it is below its place: 1 is out of sight. */
    val part: Float get() = away.value

    suspend fun enter(durationMs: Int) = to(0f, durationMs)

    /** Does nothing after a drag that took it off the page already. */
    suspend fun exit(durationMs: Int) = to(1f, durationMs)

    /** A drag took it off the page. */
    suspend fun left() = away.snapTo(1f)

    private suspend fun to(part: Float, durationMs: Int) {
        when {
            away.value == part -> Unit
            durationMs > 0 -> away.animateTo(part, tween(durationMs, easing = StandardEasing))
            else -> away.snapTo(part)
        }
    }
}

/**
 * While [only], what is inside is still drawn in its place, but touches go to
 * what is under it: it is laid out beside the page, and drawn back where it was.
 */
internal fun Modifier.drawnOnly(only: Boolean): Modifier = if (!only) this else this
    .drawWithContent { translate(left = -2 * size.width) { this@drawWithContent.drawContent() } }
    .layout { measurable, constraints ->
        val placeable = measurable.measure(constraints)
        layout(placeable.width, placeable.height) { placeable.place(2 * placeable.width, 0) }
    }

/** Where the surface comes to rest. */
internal enum class LookupRest { Closed, Normal, Full }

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

    /** Where the content stops the surface from getting lower; 0 while that isn't known. */
    private var stop = 0

    /** Whether it goes on down past [stop], sliding off the page: under the finger, not on the way from full to normal. */
    private var sinks = false

    /** The height it is dragged or moves to, which can be less than what it shows. */
    val now: Float get() = moving ?: shown.toFloat()

    /** How far it is slid down off the page. */
    val sunk: Int
        get() {
            val moving = moving
            return if (moving == null || !sinks) 0 else (stop - moving.roundToInt()).coerceAtLeast(0)
        }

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
        val moving = moving
        if (!full && moving == null) normal = if (keeps) maxOf(normal, height) else height
        stop = when {
            moving == null -> if (full) 0 else height
            height > moving.roundToInt() -> height
            height < stop -> 0
            else -> stop
        }
    }

    /** Follows a finger that moved the inner edge [by] pixels away from the edge it sits at. */
    fun drag(by: Float) {
        // On its way to normal the target runs ahead of the content; the finger is where the edge shows.
        val from = if (sinks) now else maxOf(now, stop.toFloat())
        sinks = true
        moving = (from + by).coerceIn(0f, room.toFloat())
    }

    /** Where a drag let go at [velocity] pixels a second goes on to; a flick goes one step. */
    fun ends(velocity: Float, fling: Float): LookupRest = when {
        velocity >= fling -> if (sunk > 0) LookupRest.Normal else LookupRest.Full
        velocity <= -fling -> if (sunk > 0 && !full) LookupRest.Closed else LookupRest.Normal
        now > (limit + room) / 2f -> LookupRest.Full
        now < stop / 2f -> LookupRest.Closed
        else -> LookupRest.Normal
    }

    /** Moves to where it rests; the normal height is wherever the content stops the way down. */
    suspend fun settle(rest: LookupRest, durationMs: Int) {
        val from = now
        val to = when (rest) {
            LookupRest.Full -> room
            LookupRest.Closed -> 0
            LookupRest.Normal -> if (sunk > 0) stop else least().also { sinks = false }
        }
        if (rest != LookupRest.Closed) target = rest == LookupRest.Full
        if (durationMs > 0) {
            animate(from, to.toFloat(), animationSpec = tween(durationMs)) { value, _ -> moving = value }
        }
        if (rest == LookupRest.Closed) {
            // Stays out of sight until the reader's state drops it.
            moving = 0f
            return
        }
        full = rest == LookupRest.Full
        moving = null
        sinks = false
    }
}

/**
 * Lets a drag on the scrolling body move the surface once the body is at its
 * top. Until the finger is back where that began, the body doesn't scroll.
 */
private class LookupPull(
    private val height: LookupHeight,
    private val onStart: () -> Unit,
    /** The finger is back at the start: the surface rests again. */
    private val onReturn: () -> Unit,
    /** Let go at this many pixels a second, downwards. */
    private val onStop: (Float) -> Unit,
) : NestedScrollConnection {
    /** The height the pull began at; null without one. */
    private var start: Float? = null

    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
        val start = start
        if (start == null || source != NestedScrollSource.UserInput || available.y >= 0) return Offset.Zero
        val left = (start - height.now).coerceAtLeast(0f)
        val used = (-available.y).coerceAtMost(left)
        height.drag(used)
        if (used == left) {
            this.start = null
            onReturn()
        }
        return Offset(0f, -used)
    }

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        if (source != NestedScrollSource.UserInput || available.y <= 0) return Offset.Zero
        if (start == null) {
            onStart()
            start = height.now
        }
        height.drag(-available.y)
        return Offset(0f, available.y)
    }

    override suspend fun onPreFling(available: Velocity): Velocity {
        if (start == null) return Velocity.Zero
        start = null
        onStop(available.y)
        return available
    }
}

/**
 * The surface: [top] stays above the scrolling [body] and [bottom] under it, at
 * both heights. The handle is on the top edge, and a drag anywhere moves that
 * edge too; on the body, only a drag down once it is scrolled to its top.
 */
@Composable
internal fun LookupSurface(
    /** Where the normal height stops, in pixels. */
    limit: Int,
    slide: LookupSlide,
    viewport: ReaderViewport,
    title: String,
    full: Boolean,
    keepsHeight: Boolean,
    onFull: (Boolean) -> Unit,
    onClose: () -> Unit,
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
    val latestOnFull by rememberUpdatedState(onFull)
    val latestOnClose by rememberUpdatedState(onClose)
    val latestDuration by rememberUpdatedState(durationMs)
    fun settle(to: LookupRest) {
        move?.cancel()
        move = scope.launch {
            height.settle(to, latestDuration)
            if (to == LookupRest.Closed) {
                slide.left()
                latestOnClose()
            }
        }
    }
    LaunchedEffect(full) { if (height.target != full) settle(if (full) LookupRest.Full else LookupRest.Normal) }
    val fling = with(density) { 400.dp.toPx() }
    fun release(velocity: Float) {
        val to = height.ends(-velocity, fling)
        settle(to)
        val toFull = to == LookupRest.Full
        if (to != LookupRest.Closed && toFull != latestFull) latestOnFull(toFull)
    }
    val pull = remember(fling) {
        LookupPull(
            height,
            onStart = { move?.cancel() },
            onReturn = { settle(if (latestFull) LookupRest.Full else LookupRest.Normal) },
            onStop = ::release,
        )
    }
    val ime = WindowInsets.ime
    Box(Modifier.fillMaxSize().imePadding()) {
        Surface(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .layout { measurable, constraints ->
                    val card = measurable.measure(constraints)
                    layout(card.width, card.height) {
                        card.place(0, height.sunk + (slide.part * card.height).roundToInt())
                    }
                }
                .widthIn(max = 640.dp)
                .fillMaxWidth()
                .semantics { paneTitle = title }
                .blockPointerInput()
                .draggable(
                    state = rememberDraggableState { height.drag(-it) },
                    orientation = Orientation.Vertical,
                    onDragStarted = { move?.cancel() },
                    onDragStopped = { velocity -> release(velocity) },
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
                    { Box(Modifier.nestedScroll(pull).padding(horizontal = 16.dp), propagateMinConstraints = true) { body() } },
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
