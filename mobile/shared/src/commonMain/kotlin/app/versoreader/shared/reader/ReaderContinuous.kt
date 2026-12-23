package app.versoreader.shared.reader

import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.DecayAnimationSpec
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animateDecay
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import app.versoreader.shared.core.AreaPixels
import app.versoreader.shared.core.FixedArea
import app.versoreader.shared.core.FixedAreaPage
import app.versoreader.shared.core.FixedLayout
import app.versoreader.shared.core.FixedViewport
import app.versoreader.shared.core.ReaderLayout
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.design.FlingMotion
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.roundToInt
import kotlin.time.TimeSource
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Whether the book is a PDF or comic scrolling through its pages. */
internal val ReaderLayout.continuous: Boolean
    get() = fixed && fixedView?.layout == FixedLayout.Continuous

/**
 * A place of a Continuous book in the area drawn around it: [page] leading, at [panX] of its sideways
 * travel and [panY] of its slot. Moving the place moves the drawing; nothing is drawn again.
 */
data class FixedPlaceImage(
    val area: FixedArea,
    val bitmap: AreaBitmap?,
    val page: Int,
    val panX: Float,
    val panY: Float,
) {
    /** The bitmap's row at the top of the view; the bitmap may end before the view does. */
    val row: Int
        get() = area.geometry(page).let { (it.top + panY * it.slotHeight).roundToInt() }

    /** Whether nothing the view shows is still to be drawn. */
    val drawn: Boolean
        get() = visible().all { page ->
            val top = maxOf(page.top, row.toFloat())
            val bottom = minOf(page.top + page.height, (row + area.viewHeight).toFloat())
            val left = if (page.travelX > 0.5f) panX * page.travelX else 0f
            page.drawnTop <= top + 1f && page.drawnTop + page.drawnHeight >= bottom - 1f &&
                (page.travelX <= 0.5f || page.drawnX <= left + 1f &&
                    page.drawnX + page.drawnWidth >= left + area.viewWidth - 1f)
        }

    /** The bottom of the book's last page is at the bottom of the view. */
    val atEnd: Boolean
        get() = page == area.bookPages - 1 &&
            (area.lastPan(page) - panY) * area.geometry(page).slotHeight <= 1f

    /** The pages in the view, also those no area holds yet. */
    fun visible(): List<FixedAreaPage> = buildList {
        for (index in page until area.bookPages) {
            val at = area.geometry(index)
            if (at.top >= row + area.viewHeight) break
            if (at.top + at.height > row) add(at)
        }
    }

    /** Where [drawn]'s drawn part goes, across the view. */
    fun left(drawn: FixedAreaPage): Int = if (drawn.travelX > 0.5f) {
        (drawn.drawnX - panX * drawn.travelX).roundToInt()
    } else {
        ((area.viewWidth - drawn.width) / 2f).roundToInt().coerceAtLeast(0)
    }
}

/** Page [page], as if like the nearest known one when it isn't known itself. */
internal fun FixedArea.geometry(page: Int): FixedAreaPage {
    val first = pages.first()
    val last = pages.last()
    return when {
        page < first.page ->
            first.copy(page = page, top = first.top - (first.page - page) * first.slotHeight, drawnHeight = 0)
        page > last.page ->
            last.copy(page = page, top = last.top + (page - last.page) * last.slotHeight, drawnHeight = 0)
        else -> pages[page - first.page]
    }
}

/** The most [page] scrolls, as a share of its slot: the last one stops with its bottom in the view. */
internal fun FixedArea.lastPan(page: Int): Float = if (page < bookPages - 1) {
    1f
} else {
    geometry(page).let { ((it.height - viewHeight) / it.slotHeight).coerceIn(0f, 1f) }
}

/** [viewport]'s place in this area; null when it is of another layout or zoom, or its page isn't here. */
internal fun FixedArea.placeOf(viewport: FixedViewport, bitmap: AreaBitmap?): FixedPlaceImage? =
    if (viewport.generation == generation && viewport.zoomId == zoomId && pages.any { it.page == viewport.page }) {
        FixedPlaceImage(this, bitmap, viewport.page, viewport.panX, viewport.panY)
    } else {
        null
    }

/** Where [mark]'s rectangles are on the screen: on their page as [shown] has it, if they are the page's. */
internal fun markRects(mark: SearchHitMark, shown: FixedPlaceImage?, viewport: ReaderViewport): List<Rect> {
    if (!mark.ofPage) {
        return mark.rects.map {
            Rect(Offset(viewport.left + it.x.toFloat(), viewport.top + it.y.toFloat()), Size(it.width.toFloat(), it.height.toFloat()))
        }
    }
    val page = shown?.takeIf { it.area.generation == mark.generation }?.visible()?.find { it.page == mark.page }
        ?: return emptyList()
    val area = shown.area
    val x = viewport.left + area.viewLeft + (shown.left(page) - page.drawnX).toFloat()
    val y = viewport.top + area.viewTop + page.top - shown.row
    val view = Rect(
        Offset((viewport.left + area.viewLeft).toFloat(), (viewport.top + area.viewTop).toFloat()),
        Size(area.viewWidth.toFloat(), area.viewHeight.toFloat()),
    )
    return mark.rects.map {
        Rect(
            Offset(x + it.x * page.width / PAGE_SHARES, y + it.y * page.height / PAGE_SHARES),
            Size(it.width * page.width / PAGE_SHARES, it.height * page.height / PAGE_SHARES),
        ).intersect(view)
    }.filter { !it.isEmpty }
}

/** What [SearchHitMark.ofPage] rectangles divide a page into, each way. */
private const val PAGE_SHARES = 10_000f

/** Draws the place, moved sideways by [xOffset]; where nothing is drawn yet the paper color shows. */
internal fun DrawScope.drawFixedPlace(shown: FixedPlaceImage, viewport: ReaderViewport, paper: Color, xOffset: Float) {
    val area = shown.area
    val left = viewport.left + xOffset.roundToInt()
    drawRect(
        color = Color(area.marginColor),
        topLeft = Offset(left.toFloat(), viewport.top.toFloat()),
        size = Size(viewport.screen.width.toFloat(), viewport.screen.height.toFloat()),
    )
    val viewLeft = left + area.viewLeft
    val viewTop = viewport.top + area.viewTop
    val row = shown.row
    clipRect(
        left = viewLeft.toFloat(),
        top = viewTop.toFloat(),
        right = (viewLeft + area.viewWidth).toFloat(),
        bottom = (viewTop + area.viewHeight).toFloat(),
    ) {
        drawRect(color = Color(area.gapColor))
        for (page in shown.visible()) {
            val top = page.top - row
            val x = if (page.travelX > 0.5f) 0 else shown.left(page)
            val width = if (page.travelX > 0.5f) area.viewWidth else page.width.roundToInt()
            drawRect(
                color = paper,
                topLeft = Offset((viewLeft + x).toFloat(), (viewTop + top.roundToInt()).toFloat()),
                size = Size(width.toFloat(), page.height),
            )
            val bitmap = shown.bitmap ?: continue
            if (page.drawnHeight <= 0) continue
            // Only what shows: a strip off the screen isn't worth its upload in this frame.
            val rows = maxOf(page.drawnTop, row)..<minOf(page.drawnTop + page.drawnHeight, row + area.viewHeight)
            for ((index, stripRows) in stripsOf(rows, bitmap.rows)) {
                val size = IntSize(page.drawnWidth, stripRows.last - stripRows.first + 1)
                drawImage(
                    image = bitmap.strips.getOrNull(index) ?: break,
                    srcOffset = IntOffset(0, stripRows.first - index * bitmap.rows),
                    srcSize = size,
                    dstOffset = IntOffset(viewLeft + shown.left(page), viewTop + stripRows.first - row),
                    dstSize = size,
                    filterQuality = FilterQuality.None,
                )
            }
        }
    }
}

/** What the screen asks of [ContinuousPlace]'s owner. */
internal interface ContinuousPlaceListener {
    /** The finger or a fling moved the place by this many pixels, positive down and forward. */
    fun moved(place: FixedPlaceImage, placeId: Long, dx: Float, dy: Float)

    /** The place stays where it is, once drawn. */
    fun rested()

    /** A finger pulled on past the end of the book, from rest there. */
    fun pulledPastEnd()
}

/**
 * The place of a Continuous book on the screen. The finger and a fling move it here, in the frame they
 * happen, over what is drawn and past it; Rust only hears of it, and draws ahead. A place Rust sets
 * itself, by a jump, a step or a zoom, comes with a new [FixedViewport.placeId] and replaces it once an
 * area holds it. Everything else Rust says of a place is an echo.
 *
 * [shown] changes with every frame of a scroll: read it only while drawing.
 */
@Stable
class ContinuousPlace internal constructor(private val listener: ContinuousPlaceListener) {
    var shown: FixedPlaceImage? by mutableStateOf(null)
        private set

    /** Neither a finger nor a fling moves it. */
    var atRest = true
        private set

    private var placeId = -1L
    /** A place set by Rust that no area here holds yet. */
    private var waiting: FixedViewport? = null
    /** Grows with everything that ends a fling. */
    private var flight = 0L
    private var held = false
    private var fromEnd = false
    private var pulled = 0f

    /** Whether the page moves sideways too. */
    val movesSideways: Boolean
        get() = shown?.let { it.area.geometry(it.page).travelX > 0.5f } == true

    internal fun onViewport(viewport: FixedViewport) {
        if (viewport.placeId == placeId && viewport.generation == shown?.area?.generation) return
        waiting = viewport
        shown?.let { show(it.area, it.bitmap) }
    }

    /** Shows the place in this area; false when it holds only others. */
    internal fun show(area: FixedArea, bitmap: AreaBitmap?): Boolean {
        val set = waiting
        if (set != null) {
            shown = area.placeOf(set, bitmap) ?: return false
            waiting = null
            placeId = set.placeId
            flight++
            fromEnd = false
            if (!held) atRest = true
            return true
        }
        val old = shown?.takeIf { area.generation == it.area.generation && area.zoomId == it.area.zoomId } ?: return false
        if (area.pages.none { it.page == old.page }) return false
        // Its size was a guess if it was past what was known.
        shown = old.copy(area = area, bitmap = bitmap).let { it.copy(panY = minOf(it.panY, area.lastPan(it.page))) }
        return true
    }

    /** A finger is down: a fling stops under it. True when there was one. */
    fun grab(): Boolean {
        val flying = !atRest
        flight++
        fromEnd = atRest && shown?.atEnd == true
        pulled = 0f
        return flying
    }

    /** The finger moved the page by this much; [pullPx] past the end of the book opens Finish. */
    fun drag(dx: Float, dy: Float, pullPx: Float) {
        held = true
        atRest = false
        val past = move(dx, dy)
        if (dy < 0f) fromEnd = false
        if (!fromEnd) return
        pulled += past
        if (pulled >= pullPx) {
            fromEnd = false
            listener.pulledPastEnd()
        }
    }

    /** The finger is gone, and the page stays. */
    fun release() {
        held = false
        if (atRest) return
        atRest = true
        listener.rested()
    }

    /** The finger is gone, and the page goes on at [velocity] pixels a second until [decay] stops it. */
    suspend fun fling(velocity: Offset, decay: DecayAnimationSpec<Offset>) {
        held = false
        atRest = false
        val mine = ++flight
        var before = Offset.Zero
        try {
            withContext(FlingMotion) {
                AnimationState(Offset.VectorConverter, Offset.Zero, velocity).animateDecay(decay) {
                    val delta = value - before
                    before = value
                    if (flight != mine) return@animateDecay cancelAnimation()
                    val from = shown
                    move(delta.x, delta.y)
                    // At an edge there is nowhere to go on to.
                    if (delta != Offset.Zero && shown == from) cancelAnimation()
                }
            }
        } finally {
            if (flight == mine) release()
        }
    }

    /** Ends a fling where it is. */
    internal fun stop() {
        flight++
        release()
    }

    internal fun clear() {
        flight++
        shown = null
        waiting = null
        placeId = -1
        atRest = true
        held = false
        fromEnd = false
    }

    /** Moves the place, also over pages nothing is known of yet; how far it went past the end of the book. */
    private fun move(dx: Float, dy: Float): Float {
        val from = shown ?: return 0f
        val area = from.area
        var page = from.page
        var at = area.geometry(page)
        val panX = if (at.travelX > 0.5f) (from.panX + dx / at.travelX).coerceIn(0f, 1f) else from.panX
        var y = from.panY * at.slotHeight + dy
        while (y >= at.slotHeight && page < area.bookPages - 1) {
            y -= at.slotHeight
            at = area.geometry(++page)
        }
        while (y < 0f && page > 0) {
            at = area.geometry(--page)
            y += at.slotHeight
        }
        val end = if (page == area.bookPages - 1) area.lastPan(page) * at.slotHeight else Float.MAX_VALUE
        val to = from.copy(page = page, panX = panX, panY = (y.coerceIn(0f, end) / at.slotHeight).coerceAtMost(1f))
        if (to != from) {
            shown = to
            listener.moved(to, placeId, dx, dy)
        }
        return (y - end).coerceAtLeast(0f)
    }
}

/** The strips of [height] rows that [rows] of an area lie in, with the rows in each. */
internal fun stripsOf(rows: IntRange, height: Int): List<Pair<Int, IntRange>> =
    if (rows.isEmpty()) {
        emptyList()
    } else {
        (rows.first / height..rows.last / height).map { index ->
            index to maxOf(rows.first, index * height)..minOf(rows.last, (index + 1) * height - 1)
        }
    }

/**
 * Copies drawn areas into bitmaps, one at a time and always the latest. Two areas' bitmaps are all
 * there are: those on the screen, and those the next area is copied into, which are free
 * again only once the screen has shown the others ([onFrame]).
 */
internal class FixedAreaLoader(
    private val scope: CoroutineScope,
    private val decoder: PageDecoder,
    /** Shows the area; false when the place to show isn't in it. */
    private val show: (FixedArea, AreaBitmap?) -> Boolean,
    /** An area couldn't be copied, twice, so the place it was for shows blank. */
    private val onFailed: (FixedArea) -> Unit = {},
) {
    private var next: Pair<ReaderSession, FixedArea>? = null
    private var job: Job? = null
    private var shownId: Long? = null
    private var shown: AreaBitmap? = null
    private var spare: AreaBitmap? = null
    /** Waits for the screen to leave [spare]; null when it already has. */
    private var leaving: CompletableDeferred<Unit>? = null

    fun load(session: ReaderSession, area: FixedArea) {
        next = session to area
        if (job?.isActive == true) return
        job = scope.launch {
            while (next != null) {
                leaving?.await()
                val (from, latest) = next ?: break
                next = null
                copy(from, latest)
            }
        }
    }

    private suspend fun copy(session: ReaderSession, area: FixedArea) {
        val trimsBefore = trims
        val start = TimeSource.Monotonic.markNow()
        val pixels: AreaPixels = session.areaPixels(area.id) ?: return
        val loaded = pixels.use {
            load(it, spare) ?: run {
                // Out of memory, most likely: the spare's may be enough.
                spare = null
                load(it, null)
            }
        }
        if (loaded == null) return onFailed(area)
        decoder.logDebug(
            "ReaderPerf",
            "area id=${area.id} ${area.width}x${area.height} copy=${start.elapsedNow().inWholeMicroseconds}us",
        )
        if (!show(area, loaded)) {
            // The place moved on while it was copied, and another area is coming.
            spare = loaded.takeIf { trims == trimsBefore }
            return
        }
        spare = shown.takeIf { trims == trimsBefore }
        if (shownId != null) leaving = CompletableDeferred()
        shown = loaded
        shownId = area.id
    }

    private suspend fun load(pixels: AreaPixels, reuse: AreaBitmap?): AreaBitmap? = try {
        decoder.loadArea(pixels, reuse)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        decoder.logDebug("Reader", "copying an area failed: $e")
        null
    }

    /** Counts [trim]s, so a copy under way during one doesn't keep a spare either. */
    private var trims = 0

    /** Lets the bitmaps not on the screen go; the next area makes new ones. */
    fun trim() {
        trims++
        spare = null
    }

    /** The screen drew a frame with area [id]. */
    fun onFrame(id: Long) {
        if (id != shownId) return
        leaving?.complete(Unit)
        leaving = null
    }

    /** Lets both bitmaps go: the book closed or no longer scrolls. */
    fun clear() {
        job?.cancel()
        job = null
        next = null
        shownId = null
        shown = null
        spare = null
        leaving = null
    }
}
