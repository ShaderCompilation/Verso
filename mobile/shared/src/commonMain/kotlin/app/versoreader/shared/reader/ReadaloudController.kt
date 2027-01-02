package app.versoreader.shared.reader

import app.versoreader.shared.core.AudioPlayer
import app.versoreader.shared.core.AudioPoint
import app.versoreader.shared.core.CueGeometry
import app.versoreader.shared.core.PlaybackProblem
import app.versoreader.shared.core.PlaybackState
import app.versoreader.shared.core.PlaybackStatus
import app.versoreader.shared.core.ReaderCue
import app.versoreader.shared.core.ReaderNarration
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.WHOLE_CUE
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.launch
import kotlin.math.ceil

/** The longest silence between two clips in which the first one's sentence stays marked. */
private const val HELD_GAP_MS = 1_000L

/** The sleep between looks at a playing readaloud, bounded as its place may drift or be told late. */
private val LOOK_MS = 50L..1_000L

/** The longest sleep while silence is skipped, as nobody can tell how far that takes the place. */
private const val SKIPPING_LOOK_MS = 100L

/** What of the player's state wakes the loop: not its place, which the loop asks for itself. */
private data class Wake(
    val bookId: String,
    val status: PlaybackStatus,
    val jumps: Int,
    val speed: Float,
    val skipsSilence: Boolean,
    val track: Int,
    val problem: PlaybackProblem?,
)

/** What the reader shows of the player, without the place that changes all the time. */
data class NarrationPlayback(val active: Boolean, val problem: PlaybackProblem?)

/** A readaloud open in the reader. */
data class ReadaloudState(
    val cue: Int?,
    val geometry: CueGeometry?,
    /** The reader was browsed away from the audio's place, and stays where it is until the two meet. */
    val freeRoam: Boolean,
    val generation: Long?,
    val page: Int?,
    /** The player's, while it has this book; null with no narration to control. */
    val playback: NarrationPlayback? = null,
) {
    /** Whether to offer the way back to the audio's place. */
    val offersSync: Boolean get() = freeRoam && playback != null

    /** The sentence to mark on a page. Nothing is marked for who only reads. */
    val marked: CueGeometry? get() = geometry.takeIf { playback != null }
}

/**
 * Follows the application player while this reader is bound, sleeping until the next clip begins or
 * ends, or the narrator should reach the next page within a sentence; a jump, a new speed or track and
 * a change of status wake it at once. The clip index stays stable across layouts. Only a place the page
 * doesn't hold needs the book thread.
 * The clips come after the book is open, and only once they are wanted: when the player has the
 * book, double-tap to play is enabled, or something here needs a place. What asked for one waits in [waiting].
 * The controls here ask the player, whose state comes back in [ReadaloudState.playback].
 */
class ReadaloudController internal constructor(private val scope: CoroutineScope, private val player: AudioPlayer?) {
    private val mutable = MutableStateFlow<ReadaloudState?>(null)
    val state = mutable.asStateFlow()
    private var reader: ReaderSession? = null
    private var ticks: Job? = null
    private var foreground = true

    // Settings and narration can arrive in either order.
    internal var doubleTapEnabled = false
        set(value) {
            if (value && !field && !loaded) reader?.attachNarration()
            field = value
        }

    /** The clips have come. */
    private var loaded = false
    private var cues = emptyList<ReaderCue>()
    private var tracks = emptyMap<Int, List<Int>>()
    private var shown: ReaderPage? = null

    /** The sentences of pages drawn without them, by page of the layout [shapesOf]. */
    private val shapes = mutableMapOf<Int, List<CueGeometry>>()
    private var shapesOf = -1L
    private var at: AudioPoint? = null

    /** Heard last, but a page was read since: it holds only while the first page shows its sentence. */
    private var heard: AudioPoint? = null
    private var browsing = false

    /** Browsing, the page asked for hasn't come to rest: one passed on the way there doesn't sync. */
    private var moving = false

    /** The page browsed away from, until another is shown: a jump takes a while to leave it. */
    private var leaving: ReaderPage? = null

    /** The audio's place was asked for, also before the book is open. */
    private var synced = false

    /** The paused player may stand behind what was read since: the first page then stays. */
    private var readSince = false
    private var previewing = false

    /** Something over the page is in use, which a page turned by the audio would close. */
    private var held = false
    private var request = 0L

    /** What waits for the place of the visible page or a selection; null tells that nothing is narrated there. */
    private var starting: ((AudioPoint?) -> Unit)? = null
    private var locatedCue: Int? = null

    /** The page shown when [locatedCue] was asked for: a sentence over several is asked for on each. */
    private var locatedFrom: Int? = null

    /** The sentence started from a page it only continues on, which stays until its part there is read. */
    private var keeps: Int? = null

    /** Asked for before the clips or the page's sentences came. */
    private var waiting: (() -> Unit)? = null

    /** The book is narrated: first without its clips, then again with them. */
    internal fun open(session: ReaderSession, narration: ReaderNarration) {
        if (reader !== session) {
            reader = session
            readSince = !narration.listened && !synced && playback()?.active == false
            shown = session.page.value
            // A previous screen may already have received the page's sentences.
            if (doubleTapEnabled || narration.cues != null) session.attachNarration()
        }
        narration.cues?.let { clips ->
            loaded = true
            cues = clips
            tracks = cues.indices.groupBy { cues[it].track }
                .mapValues { (_, indices) -> indices.sortedBy { cues[it].beginMs } }
            at = at ?: narration.place?.takeIf { narration.listened }
            heard = narration.place?.takeIf { !narration.listened }
        }
        watch()
    }

    /** The narration of [session] can't be read after all. */
    internal fun withdraw(session: ReaderSession) {
        if (reader === session) close()
    }

    internal fun pageCues(event: ReaderEvent.PageCues) {
        if (event.generation < shapesOf) return
        if (event.generation > shapesOf) shapes.clear()
        shapesOf = event.generation
        shapes[event.page] = event.cueRects
        if (shown?.let { it.generation == event.generation && it.page == event.page } != true) return
        update()
        watch()
    }

    /** The page's sentences; null while they aren't known. */
    private fun ReaderPage.sentences(): List<CueGeometry>? =
        cueRects ?: shapes[page]?.takeIf { shapesOf == generation }

    /** Whether places can be told: the clips are there, and the sentences of the page shown. */
    private fun ready(): Boolean = loaded && shown?.sentences() != null

    /** Does [action] once places can be told. */
    private fun whenReady(action: () -> Unit) {
        waiting = action
        reader?.attachNarration()
        update()
    }

    internal fun foreground(visible: Boolean) {
        if (foreground == visible) return
        foreground = visible
        waiting = null
        invalidate()
        ticks?.cancel()
        if (visible) watch()
    }

    private fun watch() {
        if (!foreground) return
        val player = player ?: return
        val session = reader ?: return
        ticks?.cancel()
        ticks = scope.launch {
            player.state
                .distinctUntilChangedBy { it?.run { Wake(bookId, status, jumps, speed, skipsSilence, at.track, problem) } }
                .collectLatest { playback ->
                    if (!loaded && !doubleTapEnabled && playback?.bookId == session.bookId) session.attachNarration()
                    if (playback?.bookId != session.bookId || playback.status == PlaybackStatus.Loading) {
                        update()
                        return@collectLatest
                    }
                    do {
                        val now = player.position() ?: playback.at
                        at = now
                        update()
                        if (playback.status != PlaybackStatus.Playing) break
                        val sleep = untilChange(now, playback.speed)
                        delay(if (playback.skipsSilence) minOf(sleep, SKIPPING_LOOK_MS) else sleep)
                    } while (true)
                }
        }
    }

    internal fun close() {
        ticks?.cancel()
        ticks = null
        reader = null
        loaded = false
        waiting = null
        shapes.clear()
        shapesOf = -1
        cues = emptyList()
        tracks = emptyMap()
        at = null
        heard = null
        shown = null
        browsing = false
        moving = false
        leaving = null
        synced = false
        readSince = false
        previewing = false
        keeps = null
        invalidate()
        mutable.value = null
    }

    private fun invalidate() {
        request++
        starting = null
        locatedCue = null
    }

    internal fun layout(generation: Long) {
        if (shown?.generation == generation) return
        invalidate()
        shown = null
        update()
    }

    internal fun page(page: ReaderPage) {
        if (reader?.layout?.value?.generation != page.generation || shown == page) return
        if (shown?.generation != page.generation) invalidate()
        shown = page
        if (leaving?.let { it.generation == page.generation && it.page == page.page } == false) leaving = null
        update()
        // The page says when to turn it.
        watch()
    }

    internal fun preview(active: Boolean) {
        previewing = active
        invalidate()
        update()
    }

    /** Pages stay while [active], then go to where the audio is by then. */
    internal fun hold(active: Boolean) {
        if (held == active) return
        held = active
        // The menu that asked for a place closes with it.
        if (starting == null) invalidate()
        update()
    }

    /** The reader leaves [from] for another page, which stays unless the audio is on it or comes to it. */
    internal fun browse(from: ReaderPage?) {
        browsing = true
        moving = true
        leaving = from
        synced = false
        keeps = null
        invalidate()
        update()
    }

    /** The page shown is at rest, with no turn under way. */
    internal fun rested() {
        if (!moving || leaving != null) return
        moving = false
        update()
    }

    /** Goes to the audio's place and follows it from there. */
    fun syncToAudio() {
        keeps = null
        follow()
    }

    private fun follow() {
        browsing = false
        synced = true
        readSince = false
        invalidate()
        update()
    }

    /** Start at the selected XPointer or the top of the page. */
    fun playFromHere(position: String? = null) {
        if (reader == null) return
        if (ready()) locate(position) { it?.let(::start) } else whenReady { playFromHere(position) }
    }

    /** Asks for the first narrated place from [position], or from the top of the page. False where it can't. */
    private fun locate(position: String?, found: (AudioPoint?) -> Unit): Boolean {
        val page = shown ?: return false
        val session = reader ?: return false
        if (previewing) return false
        invalidate()
        starting = found
        session.locateCue(page.generation, request, null, null, position)
        return true
    }

    private fun start(from: AudioPoint) {
        val session = reader ?: return
        waiting = null
        at = from
        player?.play(session.bookId, from)
        keeps = nearest(from)
        follow()
    }

    /** The sentence at a point of the page, in its pixels. */
    /** The first clip of the sentence at ([x], [y]), or of the nearest one at most [slack] pixels away. */
    internal fun cueAt(x: Int, y: Int, slack: Int): Int? {
        var best: CueGeometry? = null
        var bestAway = slack
        for (shape in shown?.sentences().orEmpty()) for (rect in shape.rects) {
            val away = maxOf(rect.x - x, x - rect.x - rect.width, rect.y - y, y - rect.y - rect.height, 0)
            if (away < bestAway || (best == null && away == bestAway)) {
                best = shape
                bestAway = away
            }
        }
        return best?.cues?.firstOrNull()
    }

    internal fun playCue(index: Int) {
        val cue = cues.getOrNull(index) ?: return
        invalidate()
        start(AudioPoint(cue.track, cue.beginMs))
    }

    fun play() {
        val session = reader ?: return
        val player = player ?: return
        when {
            // Past the last narrated page it goes on from its own place.
            browsing || at == null -> if (ready()) {
                locate(null) { if (it == null) player.play(session.bookId) else start(it) }
            } else {
                whenReady(::play)
            }
            // It goes on where it stands, or from the start once it played out.
            playback() != null -> player.play(session.bookId)
            else -> player.play(session.bookId, at)
        }
    }

    fun playOrPause() {
        if (playback()?.active != true) return play()
        waiting = null
        player?.pause()
    }

    fun skipBack() = skip { it.skipBack() }

    fun skipForward() = skip { it.skipForward() }

    private fun skip(step: (AudioPlayer) -> Unit) {
        if (playback() != null) player?.let(step)
    }

    /** Stops the narration and closes the player. The page stays. */
    fun stop() {
        waiting = null
        val player = player?.takeIf { playback() != null } ?: return
        scope.launch { player.close() }
    }

    /**
     * Opens the book in the player for listening only, then [show]s that. Playing, it goes on. Otherwise it is
     * paused at the reader's place: the audio's, or the page's once the reader was browsed.
     */
    fun listen(show: () -> Unit) {
        val session = reader ?: return
        val player = player ?: return
        val here = at
        fun open(at: AudioPoint?) {
            player.open(session.bookId)
            at?.let(player::seekTo)
            show()
        }
        when {
            playback()?.active == true || playback() != null && !browsing -> show()
            !browsing && here != null -> open(here)
            !ready() -> whenReady { listen(show) }
            !locate(null, ::open) -> open(null)
        }
    }

    /** The player's state, if it has this book. */
    private fun playback(): PlaybackState? = player?.state?.value?.takeIf { it.bookId == reader?.bookId }

    internal fun located(answer: ReaderEvent.CueLocated) {
        val session = reader ?: return
        val page = shown ?: return
        if (!foreground || previewing || answer.requestId != request || answer.generation != page.generation ||
            session.layout.value?.generation != page.generation
        ) return
        val found = starting
        if (found != null) {
            starting = null
            found(answer.cue?.let(cues::getOrNull)?.let { AudioPoint(it.track, it.beginMs) })
        } else if (!browsing && !held && answer.cue == locatedCue && answer.page != null && answer.page != page.page) {
            session.followCue(page.generation, answer.page)
        }
    }

    private fun ReaderPage.shape(cue: Int?): CueGeometry? =
        if (cue == null) null else sentences()?.firstOrNull { cue in it.cues }

    /** Whether the page has the part of [cue] that is read at [point]. */
    private fun ReaderPage.holds(cue: Int?, point: AudioPoint): Boolean {
        val shape = shape(cue) ?: return false
        val from = turnAt(cue!!, shape.from) ?: return true
        val to = turnAt(cue, shape.to) ?: return true
        return (shape.from == 0 || point.positionMs >= from || cue == keeps) &&
            (shape.to == WHOLE_CUE || point.positionMs < to)
    }

    /** When [share] of [cue] has been read at a constant pace; null for a clip without an end. */
    private fun turnAt(cue: Int, share: Int): Long? = cues[cue].run {
        // Rounded up, as [progress] is down: Rust then finds the next page from this moment on.
        endMs?.let { beginMs + ((it - beginMs) * share + WHOLE_CUE - 1) / WHOLE_CUE }
    }

    private fun progress(cue: Int, point: AudioPoint): Int? = cues[cue].run {
        endMs?.let {
            ((point.positionMs - beginMs) * WHOLE_CUE / (it - beginMs)).coerceIn(0L, WHOLE_CUE.toLong()).toInt()
        }
    }

    /** The clip that plays at [point]; null between clips. */
    private fun active(point: AudioPoint): Int? = nearest(point)?.takeIf {
        point.positionMs >= cues[it].beginMs && point.positionMs < (cues[it].endMs ?: Long.MAX_VALUE)
    }

    /** The clip marked at [point]: the one that plays, or in a short silence the one before, so the mark doesn't blink. */
    private fun markedAt(point: AudioPoint): Int? {
        active(point)?.let { return it }
        val before = nearest(point) ?: return null
        val end = cues[before].endMs?.takeIf { point.positionMs >= it } ?: return null
        val next = after(point) ?: return null
        return before.takeIf { cues[next].beginMs - end <= HELD_GAP_MS }
    }

    /** How long the player takes from [point] to where a clip begins, or the one heard ends or leaves the page. */
    private fun untilChange(point: AudioPoint, speed: Float): Long {
        val cue = nearest(point)
        val heard = cue?.let(cues::get)
        val turn = shown?.shape(cue)?.takeIf { it.to < WHOLE_CUE }?.let { turnAt(cue!!, it.to) }
        val change = listOfNotNull(heard?.beginMs, heard?.endMs, turn, after(point)?.let { cues[it].beginMs })
            .filter { it > point.positionMs }.minOrNull() ?: return LOOK_MS.last
        return ceil((change - point.positionMs) / speed.toDouble()).toLong().coerceIn(LOOK_MS)
    }

    /** The clip whose page [point] belongs to: the last one begun, or the track's first before that. */
    private fun nearest(point: AudioPoint): Int? = tracks[point.track]?.let { it[slot(it, point)] }

    /** The clip that follows [nearest] in its track. */
    private fun after(point: AudioPoint): Int? = tracks[point.track]?.let { it.getOrNull(slot(it, point) + 1) }

    private fun slot(indices: List<Int>, point: AudioPoint): Int {
        var low = 0
        var high = indices.size
        while (low < high) {
            val mid = (low + high) / 2
            if (cues[indices[mid]].beginMs <= point.positionMs) low = mid + 1 else high = mid
        }
        return (low - 1).coerceAtLeast(0)
    }

    private fun update() {
        val session = reader ?: return
        val page = shown
        // Until then there is nothing to compare the page with.
        val told = ready()
        if (page != null && (told || browsing)) {
            heard?.let { place -> if (at == null && !browsing && page.holds(active(place), place)) at = place }
            heard = null
        }
        val point = at
        val target = point?.let(::nearest)
        if (page != null && told && readSince && point != null) {
            readSince = false
            if (!page.holds(target, point)) browsing = true
        }
        // The player's place and the page have met again. Who only reads has nothing to follow.
        if (browsing && !moving && told && page != null && point != null && playback() != null &&
            page.holds(target, point)
        ) browsing = false
        keeps?.let { cue ->
            val from = page?.shape(cue)?.let { turnAt(cue, it.from) }
            if (point == null || cue != target || from != null && point.positionMs >= from) keeps = null
        }
        val cue = at?.let(::active)
        val marked = at?.let(::markedAt)
        val geometry = if (previewing || marked == null) null else page?.sentences()?.firstOrNull { marked in it.cues }
        mutable.value = ReadaloudState(
            cue, geometry, browsing && at != null, page?.generation, page?.page,
            playback()?.let { NarrationPlayback(it.active, it.problem) },
        )
        if (!foreground || previewing || !told || page == null) return
        waiting?.let { action ->
            waiting = null
            return action()
        }
        if (held || starting != null || browsing) return
        if (target == null || page.holds(target, point)) {
            if (locatedCue != null) invalidate()
        } else if (locatedCue != target || locatedFrom != page.page) {
            locatedCue = target
            locatedFrom = page.page
            session.locateCue(page.generation, ++request, target, progress(target, point), null)
        }
    }
}
