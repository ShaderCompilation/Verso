package app.versoreader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import androidx.activity.BackEventCompat
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.asImageBitmap
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.Destination
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.NavigationSurface
import app.versoreader.shared.core.AnnotationsSnapshot
import app.versoreader.shared.core.ReaderLayout
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.core.SelectionHandleGeometry
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.core.Strings
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.navTarget
import app.versoreader.shared.reader.ContinuousPlace
import app.versoreader.shared.reader.ReaderActions
import app.versoreader.shared.reader.ReaderAnnotationUi
import app.versoreader.shared.reader.ReaderPageImage
import app.versoreader.shared.reader.ReaderScreen
import app.versoreader.shared.reader.ReaderSearchUi
import app.versoreader.shared.reader.ReaderSearchView
import app.versoreader.shared.reader.ReaderSlide
import app.versoreader.shared.reader.ReaderUiState
import app.versoreader.shared.reader.ReaderViewport
import java.lang.reflect.Proxy
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import app.versoreader.shared.core.ReaderScreen as PageSize

/** The page slide and a finger's drag: what each frame shows, and that neither composes the reader. */
@RunWith(AndroidJUnit4::class)
class ReaderSlideTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun aTurnStartsOnTheOldPageAndSlidesWithoutComposing() {
        for (rtl in listOf(false, true)) {
            reader(rtl) {
                val frames = framesAfter({ turn(0f) }) { state.value.slide == null }
                assertEdge("the first frame of a turn", 0, frames.first().edge)
                val moving = frames.filter { it.sliding }
                assertTrue("the page moved, rtl $rtl: ${moving.map { it.edge }}", moving.map { it.edge }.distinct().size > 2)
                assertEquals("compositions while sliding", 1, moving.map { it.compositions }.distinct().size)
                // The next turn starts where the last slide left its progress.
                val next = framesAfter({ turn(0f) }) { state.value.slide == null }
                assertEdge("the first frame of the next turn", 0, next.first().edge)
            }
        }
    }

    @Test
    fun aDragMovesThePageWithoutComposingAndTheTurnGoesOnFromTheFinger() {
        for (rtl in listOf(false, true)) {
            reader(rtl) {
                // Towards the next page: leftwards, or rightwards in a right-to-left book.
                val sign = if (rtl) 1 else -1
                val from = width * (if (rtl) 0.3f else 0.7f)
                down(from)
                move(from + sign * width * 0.1f)
                val compositions = compositions()
                for (part in listOf(0.2f, 0.3f, 0.4f)) {
                    move(from + sign * width * part)
                    assertEdge("dragged $part, rtl $rtl", (width * part).toInt(), edge())
                }
                assertEquals("compositions while dragging", compositions, compositions())
                val frames = framesAfter({ up(from + sign * width * 0.4f) }, arrange = false) {
                    state.value.page == next && state.value.slide == null
                }
                val first = frames.first { it.sliding }
                assertEdge("the first frame after letting go", (width * 0.4f).toInt(), first.edge)
            }
        }
    }

    @Test
    fun aDragBegunDuringASlideGoesOnWhenTheSlideEnds() {
        reader(rtl = false) {
            // The slide ends on the page it left, so that the next one can be told from it.
            onMain {
                rested.clear()
                turn(0f, land = from)
            }
            down(width * 0.7f)
            move(width * 0.6f, settled = false)
            move(width * 0.5f, settled = false)
            assertTrue("the drag began during the slide", onMain { state.value.slide != null })
            settle()
            assertTrue("the slide ended", onMain { state.value.slide == null })
            // Android may report quick moves a little further than they were sent.
            val moved = edge()
            assertTrue("the page stays under the finger: $moved", moved > width * 0.15f && moved < width * 0.4f)
            onMain { assertTrue("a report during a drag", rested.isEmpty()) }
            up(width * 0.5f)
        }
    }

    @Test
    fun aTouchThatStopsAPageSettlingBackLetsItGoOn() {
        reader(rtl = false) {
            down(width * 0.6f)
            move(width * 0.5f)
            // Held long enough that letting go this close turns nothing.
            SystemClock.sleep(600)
            up(width * 0.5f)
            down(width * 0.5f)
            assertTrue("the touch stopped the page on its way", edge() > 3)
            up(width * 0.5f)
            settle()
            assertEdge("after the touch", 0, edge())
        }
    }

    @Test
    fun marksHideWhileThePageMovesAndComeBack() {
        reader(rtl = false) {
            val page = from.page
            onMain {
                state.value = state.value.copy(
                    search = ReaderSearchUi(
                        query = "a",
                        view = ReaderSearchView.Bar,
                        mark = SearchHitMark(
                            generation = page.generation,
                            page = page.page,
                            part = page.part,
                            searchId = 1L,
                            index = 0,
                            ofPage = false,
                            rects = listOf(SelectionRect(40, 300, 200, 80)),
                        ),
                    ),
                )
                annotations.value = ReaderAnnotationUi(
                    annotations = AnnotationsSnapshot(page.generation, true, false, emptyList(), listOf(page.page), false),
                )
            }
            val density = instrumentation.targetContext.resources.displayMetrics.density
            val search = 140 to 340
            val bookmark = (width - 21 * density).toInt() to (18 * density).toInt()
            val selection = 140 to 540
            fun assertShown(what: String, vararg at: Pair<Int, Int>) {
                for ((x, y) in at) assertNotEquals("$what at $x, $y", RED, pixel(x, y))
            }
            settle()
            assertShown("a mark at rest", search, bookmark)

            down(width * 0.6f)
            move(width * 0.5f)
            // Where a mark would be, only one of the two pages shows.
            for ((x, y) in listOf(search, bookmark)) assertPage("a mark during a drag", pixel(x, y))
            // Held long enough that letting go this close turns nothing.
            SystemClock.sleep(600)
            up(width * 0.5f)
            settle()
            assertShown("a mark after the drag settled back", search, bookmark)

            // A selection keeps a finger from turning, so only a turn moves the page under it.
            val handle = SelectionHandleGeometry(0, 0, 0, 0, above = true, visible = false, rtl = false)
            onMain {
                annotations.value = annotations.value.copy(
                    selection = ReaderSelection(
                        generation = page.generation,
                        page = page.page,
                        text = "a",
                        rects = listOf(SelectionRect(40, 500, 200, 80)),
                        startVisible = false,
                        endVisible = false,
                        startRtl = false,
                        endRtl = false,
                        startPosition = "",
                        endPosition = "",
                        startPage = page.page,
                        startHandle = handle,
                        endHandle = handle,
                        canSave = true,
                    ),
                )
            }
            settle()
            assertShown("a mark at rest", search, bookmark, selection)
            // The slide ends on the page it left, where the marks belong.
            val frames = framesAfter({ turn(0f, land = from) }, probes = listOf(search, bookmark, selection)) {
                state.value.slide == null
            }
            for (frame in frames.filter { it.sliding }) {
                for (color in frame.probed) assertPage("a mark during a slide", color)
            }
            settle()
            assertShown("a mark after the slide", search, bookmark, selection)
        }
    }

    @Test
    fun aPageIsReportedOnlyAfterAFrameAtRest() {
        for (reduced in listOf(false, true)) {
            reader(rtl = false, reduced = reduced) {
                onMain { rested.clear() }
                framesAfter({ rested.clear(); turn(0f) }) { state.value.slide == null }
                settle()
                onMain {
                    assertTrue("a report during a slide, reduced $reduced", rested.none { it.moving })
                    assertTrue("a report inside a frame, reduced $reduced", rested.none { it.inFrame })
                    assertEquals("the page reported, reduced $reduced", setOf(next), rested.map { it.page }.toSet())
                }
            }
        }
        reader(rtl = false) {
            down(width * 0.7f)
            move(width * 0.6f)
            onMain { rested.clear() }
            move(width * 0.55f)
            // A neighbour that arrives under the finger draws the page again.
            onMain { state.value = state.value.copy(previous = next) }
            settle()
            onMain { assertTrue("a report during a drag", rested.isEmpty()) }
            up(width * 0.55f)
            settle()
            onMain { assertEquals("after the drag settled back", setOf(from), rested.map { it.page }.toSet()) }

            // One that arrives at rest does too, and is reported without a turn.
            onMain {
                rested.clear()
                state.value = state.value.copy(previous = null)
            }
            settle()
            onMain { assertEquals("after a neighbour arrived", setOf(from), rested.map { it.page }.toSet()) }
        }
    }

    @Test
    fun aPageIsReportedOnlyOnceTheScreensOwnMotionEnds() = reader(rtl = false) {
        fun neighbour(page: ReaderPageImage?) = onMain { state.value = state.value.copy(previous = page) }
        // Opening a book, also when another change of screen cuts the motion short.
        for (changes in listOf(listOf(Destination.Home), listOf(Destination.Reader, Destination.Home, Destination.Reader))) {
            var started = 0L
            onMain { rested.clear() }
            for (change in changes) {
                onMain {
                    started = SystemClock.uptimeMillis()
                    target.value = navTarget(change)
                }
                SystemClock.sleep(50)
                // A neighbour that arrives meanwhile draws the page again.
                neighbour(if (state.value.previous == null) next else null)
                SystemClock.sleep(20)
            }
            settle()
            onMain {
                assertEquals("after the motion", setOf(from), rested.map { it.page }.toSet())
                val after = rested.first().at - started
                assertTrue("a report $after ms into the motion to ${changes.last()}", after >= 200)
            }
        }

        // The finger holds the Back gesture halfway, then goes back.
        for (again in 1..2) {
            onMain {
                activity.onBackPressedDispatcher.dispatchOnBackStarted(back(0f))
                activity.onBackPressedDispatcher.dispatchOnBackProgressed(back(0.5f))
            }
            settle()
            onMain { rested.clear() }
            neighbour(next)
            settle()
            neighbour(null)
            settle()
            onMain { assertTrue("a report during Back, time $again", rested.isEmpty()) }
            onMain { activity.onBackPressedDispatcher.dispatchOnBackCancelled() }
            settle()
            onMain { assertEquals("after Back was cancelled, time $again", setOf(from), rested.map { it.page }.toSet()) }
            onMain { rested.clear() }
            neighbour(next)
            settle()
            onMain { assertEquals("at rest again, time $again", setOf(from), rested.map { it.page }.toSet()) }
            neighbour(null)
        }
    }

    private fun back(progress: Float) = BackEventCompat(0f, 0f, progress, BackEventCompat.EDGE_LEFT)

    private fun assertPage(what: String, color: Int) = assertTrue(what, color == RED || color == BLUE)

    private fun assertEdge(what: String, expected: Int, actual: Int) =
        assertTrue("$what: the pages meet $actual px from the start, not $expected", abs(expected - actual) <= 3)

    private class Frame(val sliding: Boolean, val compositions: Int, val edge: Int, val probed: List<Int>)

    private class Rested(val page: ReaderPageImage, val moving: Boolean, val inFrame: Boolean) {
        val at = SystemClock.uptimeMillis()
    }

    /** The reader over two plain pages, red now and blue next. */
    private inner class Reader(
        val rtl: Boolean, val activity: ComponentActivity, val view: View, val width: Int, val height: Int,
    ) {
        /** The screen the reader's surface shows; the reader is drawn whatever it is. */
        val target = mutableStateOf(navTarget(Destination.Reader))
        val from = page(0, RED)
        val next = page(1, BLUE)
        val state = mutableStateOf(
            ReaderUiState(
                layout = ReaderLayout(1L, "", "", 10, 1, fixed = false, rtl = rtl, textColor = -0x1000000, backgroundColor = -1),
                page = from,
                next = next,
            ),
        )
        val annotations = mutableStateOf(ReaderAnnotationUi())
        private var composed = 0
        private var slides = 0L
        private var landing = next
        private var downTime = 0L

        /** The pages reported at rest. */
        val rested = mutableListOf<Rested>()
        private var inFrame = false

        /** The reader words its page's description each time it composes. */
        val strings = object : Strings {
            override val code = "en"
            override val name = "English"
            override fun t(id: String) = id
            override fun count(id: String, count: Long) = id
            override fun fmt(id: String, args: Map<String, String>): String {
                if (id == "reader-position-page") composed++
                return id
            }
        }

        val actions = stub(ReaderActions::class.java).copy(
            onTurn = { _, progress -> turn(progress) },
            onSlideFrame = {},
            onSlideFinished = { state.value = state.value.copy(page = landing, slide = null) },
            onPageRested = { rested += Rested(it, state.value.slide != null, inFrame) },
        )

        private fun page(number: Int, color: Int) = ReaderPageImage(
            ReaderPage(1L, 1L, number, 0, 1, 0, 0, label = "${number + 1} / 10"),
            Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).apply { eraseColor(color) }.asImageBitmap(),
        )

        /** Starts a slide from the first page; call on the main thread. */
        fun turn(progress: Float, land: ReaderPageImage = next) {
            landing = land
            state.value = state.value.copy(page = from, slide = ReaderSlide(++slides, from, next, true, progress))
        }

        fun <T> onMain(block: () -> T): T {
            var result: T? = null
            instrumentation.runOnMainSync { result = block() }
            @Suppress("UNCHECKED_CAST")
            return result as T
        }

        fun compositions() = onMain { composed }

        fun settle() {
            instrumentation.waitForIdleSync()
            SystemClock.sleep(500)
        }

        /** One row of what the view draws now, on the main thread. */
        private fun row(y: Int): IntArray {
            val bitmap = Bitmap.createBitmap(width, 1, Bitmap.Config.ARGB_8888)
            Canvas(bitmap).apply { translate(0f, -y.toFloat()) }.also(view::draw)
            return IntArray(width).also { bitmap.getPixels(it, 0, width, 0, 0, width, 1) }
        }

        fun pixel(x: Int, y: Int): Int = onMain { row(y)[x] }

        /** How far the pages have moved: the width of the next page in the middle row. */
        private fun movedNow(): Int = row(height / 2).count { it == BLUE }

        fun edge(): Int = onMain { movedNow() }

        /** Every frame drawn after [change], until [done]. */
        fun framesAfter(
            change: () -> Unit,
            probes: List<Pair<Int, Int>> = emptyList(),
            arrange: Boolean = true,
            done: () -> Boolean,
        ): List<Frame> {
            if (arrange) {
                onMain { state.value = state.value.copy(page = from, slide = null) }
                settle()
            }
            val frames = mutableListOf<Frame>()
            var finished = false
            val before = compositions()
            val listener = ViewTreeObserver.OnPreDrawListener {
                // Until the frame's own message ends, which is after it is handed over.
                inFrame = true
                view.handler.postAtFrontOfQueue { inFrame = false }
                // Only frames composed with the change.
                if (composed > before && !finished) {
                    frames += Frame(state.value.slide != null, composed, movedNow(), probes.map { (x, y) -> row(y)[x] })
                    finished = done()
                }
                true
            }
            onMain { view.viewTreeObserver.addOnPreDrawListener(listener) }
            try {
                if (arrange) onMain(change) else change()
                val deadline = SystemClock.uptimeMillis() + 5000
                while (!onMain { finished }) {
                    check(SystemClock.uptimeMillis() < deadline) { "timed out after ${frames.size} frames" }
                    SystemClock.sleep(20)
                }
            } finally {
                onMain { view.viewTreeObserver.removeOnPreDrawListener(listener) }
            }
            return frames
        }

        fun down(x: Float) {
            downTime = SystemClock.uptimeMillis()
            send(MotionEvent.ACTION_DOWN, x)
        }

        fun move(x: Float, settled: Boolean = true) {
            send(MotionEvent.ACTION_MOVE, x)
            if (settled) settle()
        }

        fun up(x: Float) = send(MotionEvent.ACTION_UP, x)

        private fun send(action: Int, x: Float) {
            val place = IntArray(2).also { onMain { view.getLocationOnScreen(it) } }
            val event = MotionEvent.obtain(
                downTime, SystemClock.uptimeMillis(), action, place[0] + x, place[1] + height * 0.6f, 0,
            )
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }

    private fun reader(rtl: Boolean, reduced: Boolean = false, test: Reader.() -> Unit) {
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            instrumentation.waitForIdleSync()
            lateinit var reader: Reader
            scenario.onActivity { activity ->
                val content = activity.findViewById<ViewGroup>(android.R.id.content)
                val width = content.width
                val height = content.height
                val place = stub(ContinuousPlace::class.java)
                val dpi = activity.resources.displayMetrics.densityDpi
                activity.setContent {
                    VersoTheme {
                        CompositionLocalProvider(LocalStrings provides reader.strings, LocalReducedMotion provides reduced) {
                            NavigationSurface(reader.target.value, modal = false, onBack = {}) {
                                ReaderScreen(
                                    state = reader.state.value,
                                    annotations = reader.annotations.value,
                                    viewport = ReaderViewport(PageSize(width, height, dpi)),
                                    fixedPlace = place,
                                    actions = reader.actions,
                                )
                            }
                        }
                    }
                }
                reader = Reader(rtl, activity, content, width, height)
            }
            instrumentation.waitForIdleSync()
            SystemClock.sleep(500)
            reader.test()
        }
    }

    /** An object whose callbacks all do nothing, for constructors with more of them than a test uses. */
    private fun <T> stub(type: Class<T>): T {
        if (type.isInterface) {
            val proxy = Proxy.newProxyInstance(type.classLoader, arrayOf(type)) { _, method, _ ->
                when (method.returnType) {
                    Boolean::class.javaPrimitiveType -> false
                    Void.TYPE -> null
                    else -> Unit
                }
            }
            return type.cast(proxy)!!
        }
        val constructor = type.declaredConstructors
            .filter { one -> one.parameterTypes.none { it.simpleName == "DefaultConstructorMarker" } }
            .maxBy { it.parameterCount }
        constructor.isAccessible = true
        val arguments = constructor.parameterTypes.map { stub(it) }.toTypedArray()
        return type.cast(constructor.newInstance(*arguments))!!
    }

    private companion object {
        const val RED = 0xFFFF0000.toInt()
        const val BLUE = 0xFF0000FF.toInt()
    }
}
