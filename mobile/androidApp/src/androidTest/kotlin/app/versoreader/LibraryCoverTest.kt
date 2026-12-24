package app.versoreader

import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Choreographer
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.library.LibraryPosition
import app.versoreader.shared.library.LibraryScreen
import app.versoreader.shared.library.LibrarySegment
import app.versoreader.shared.library.LibraryTabListing
import app.versoreader.shared.library.LibraryUiState
import app.versoreader.shared.library.LibraryViewMode
import coil3.EventListener
import coil3.ImageLoader
import coil3.request.ImageRequest
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Library's tabs while a group or search covers them, and the pages beside the one in view. */
@RunWith(AndroidJUnit4::class)
class LibraryCoverTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    /** Each tab's books are named after it. */
    private val listings = LibraryBrowse.entries.associateWith { tab -> LibraryTabListing(books = books(tab.name, 60)) }
    private var state by mutableStateOf(top(LibraryBrowse.AllBooks))

    /** What the screen asked for. */
    private val seen = mutableListOf<String>()
    private val positions = mutableMapOf<String, LibraryPosition>()
    private val history = CopyOnWriteArrayList<Pair<String, LibraryPosition>>()
    private var saved = LibraryPosition()

    /** The covers that started to load, by title: an item that is still a shell has none. */
    private val covers = CopyOnWriteArrayList<String>()
    private val loader = ImageLoader.Builder(instrumentation.targetContext).eventListener(
        object : EventListener() {
            override fun onStart(request: ImageRequest) {
                covers += request.data.toString().substringAfter("key=").substringBefore(',')
            }
        },
    ).build()

    @After
    fun shutDown() = loader.shutdown()

    @Test
    fun aSwipeStillSettlingNeverChangesTheTabUnderACover() = library { _ ->
        swipeToNextTab()
        await("the swipe alone picks the next tab") { "swipe Folders" in seen }
        for (cover in listOf(group(LibraryBrowse.AllBooks), search(LibraryBrowse.AllBooks))) {
            show(top(LibraryBrowse.AllBooks))
            SystemClock.sleep(SETTLE_MS)
            seen.clear()
            swipeToNextTab()
            show(cover)
            SystemClock.sleep(SETTLE_MS)
            show(top(LibraryBrowse.AllBooks))
            await("the tab again") { find("AllBooks 0") != null }
            SystemClock.sleep(SETTLE_MS)
            assertEquals(emptyList<String>(), seen.toList())
        }
    }

    @Test
    fun backKeepsTheTabsScrollPlace() {
        saved = LibraryPosition(index = 24, offset = 37)
        library { _ ->
            await("first layout") { positions["AllBooks||List|books"] == saved }
            val before = await("the tab") { find("AllBooks 26") }
            // A page built again would start here instead.
            saved = LibraryPosition()
            for (cover in listOf(group(LibraryBrowse.AllBooks), search(LibraryBrowse.AllBooks))) {
                show(cover)
                await("the cover") { find("Covering 0") != null }
                SystemClock.sleep(SETTLE_MS)
                show(top(LibraryBrowse.AllBooks))
                await("the tab again") { find("AllBooks 26") != null }
                SystemClock.sleep(SETTLE_MS)
                assertEquals(before, find("AllBooks 26"))
            }
        }
    }

    @Test
    fun aTabFarFromAGroupsSortGoesToTheTopOfItsNewOrder() {
        saved = LibraryPosition(index = 24)
        library { _ ->
            await("the tab") { find("AllBooks 26") }
            show(top(LibraryBrowse.Status))
            SystemClock.sleep(SETTLE_MS)
            // A sort forgets the scroll places.
            saved = LibraryPosition()
            show(group(LibraryBrowse.Status).copy(sortRevision = 1))
            SystemClock.sleep(SETTLE_MS)
            positions.clear()
            // The old order shows until the new one arrives.
            show(top(LibraryBrowse.AllBooks).copy(sortRevision = 1))
            await("the old order") { positions.isNotEmpty() }
            val books = listings.getValue(LibraryBrowse.AllBooks).books!!.reversed()
            show(
                top(LibraryBrowse.AllBooks).copy(
                    sortRevision = 1,
                    books = books,
                    tabListings = listings + (LibraryBrowse.AllBooks to LibraryTabListing(books = books)),
                    tabRevisions = mapOf(LibraryBrowse.AllBooks to 1L),
                ),
            )
            SystemClock.sleep(SETTLE_MS)
            assertEquals(LibraryPosition(), positions["AllBooks||List|books"])
        }
    }

    @Test
    fun aTabChangedUnderACoverIsThereAtOnce() = library { root ->
        val to = LibraryBrowse.Folders
        for (from in listOf(top(LibraryBrowse.AllBooks), group(LibraryBrowse.AllBooks))) {
            // Uncovered both before and after the pager has moved by itself.
            for (wait in listOf(100L, SETTLE_MS)) {
                show(top(LibraryBrowse.AllBooks))
                SystemClock.sleep(SETTLE_MS)
                show(from)
                SystemClock.sleep(SETTLE_MS)
                show(group(to))
                SystemClock.sleep(wait)
                val frames = framesAfter(root, top(to)) { left(it, "Covering 0") to left(it, "Folders 0") }
                val uncovered = frames.dropWhile { it.first != null }.map { it.second }
                assertTrue("uncovered", uncovered.isNotEmpty())
                assertEquals("where the tab was in each frame", setOf(uncovered.last()), uncovered.toSet())
                assertTrue("the tab shows", uncovered.last() != null)
            }
        }
    }

    @Test
    fun aCoveredPageTakesNoFocusTouchOrTalkBack() = library { _ ->
        for (cover in listOf(group(LibraryBrowse.AllBooks), search(LibraryBrowse.AllBooks))) {
            show(top(LibraryBrowse.AllBooks))
            val place = await("the tab") { find("AllBooks 4") }
            // Focus a book, as a keyboard does.
            seen.clear()
            var tabs = 0
            while (seen.none { it.startsWith("open") }) {
                check(tabs++ < 40) { "no book took focus" }
                key(KeyEvent.KEYCODE_TAB)
                if (focusedBook()) key(KeyEvent.KEYCODE_ENTER)
            }
            show(cover)
            await("the cover") { find("Covering 0") != null }
            SystemClock.sleep(SETTLE_MS)
            seen.clear()
            assertEquals(null, find("AllBooks 4"))
            key(KeyEvent.KEYCODE_ENTER)
            // The cover has one book, so there is nothing of its own here.
            tap(place)
            SystemClock.sleep(SETTLE_MS)
            assertEquals(emptyList<String>(), seen.toList())
        }
    }

    @Test
    fun aPageBesideFillsBitByBitOnceTheSlideIsOver() {
        // One tab on, where the page is live once the slide is over, and a jump, whose page is live
        // before the slide that is drawn over it.
        for ((to, beside, slide) in listOf(
            Triple(LibraryBrowse.Folders, listOf(LibraryBrowse.Authors), 0L),
            Triple(LibraryBrowse.Genres, listOf(LibraryBrowse.Series, LibraryBrowse.Status), SLIDE_MS),
        )) {
            state = top(LibraryBrowse.AllBooks)
            library { root ->
                SystemClock.sleep(SETTLE_MS)
                covers.clear()
                var live = 0L
                val frames = framesAfter(root, top(to), count = 80) {
                    if (live == 0L && items(it, to.name).isNotEmpty()) live = SystemClock.uptimeMillis()
                    // How long the page has been live, or -1.
                    (if (live == 0L) -1 else SystemClock.uptimeMillis() - live) to beside.map(::coversOf)
                }
                for ((index, tab) in beside.withIndex()) {
                    val counts = frames.map { it.second[index] }
                    assertTrue("$tab fills by itself", counts.last() > 4)
                    val first = frames.first { it.second[index] > 0 }.first
                    assertTrue("$tab began to fill during the slide, at $first ms", first >= slide)
                    val steps = counts.zipWithNext { before, after -> after - before }
                    assertTrue("$tab filled in steps of $steps", steps.max() <= 2)
                }
            }
        }
    }

    @Test
    fun aSlideOrAnArrivingCoverHoldsTheFillUp() {
        for (next in listOf(top(LibraryBrowse.AllBooks), group(LibraryBrowse.Folders))) {
            state = top(LibraryBrowse.AllBooks)
            library { root ->
                SystemClock.sleep(SETTLE_MS)
                covers.clear()
                var since = 0L
                val frames = framesAfter(root, top(LibraryBrowse.Folders), count = 80) {
                    val filled = coversOf(LibraryBrowse.Authors)
                    if (since == 0L && filled >= 2) {
                        since = SystemClock.uptimeMillis()
                        state = next
                    }
                    (if (since == 0L) -1 else SystemClock.uptimeMillis() - since) to filled
                }
                val during = frames.filter { it.first in 0..SLIDE_MS }.map { it.second }
                // The frames until the motion begins may still fill two.
                assertTrue("filled during the motion: $frames", during.last() <= during.first() + 2)
                // A slide back drops the page; under a cover it goes on.
                if (next.path.isNotEmpty()) assertTrue("goes on after: $frames", frames.last().second > during.last())
            }
        }
    }

    @Test
    fun aDragFillsThePagesBesideAtOnce() = library { _ ->
        // A page fills within a few frames, so some touches may come too late to tell.
        val early = List(5) {
            show(top(LibraryBrowse.AllBooks))
            SystemClock.sleep(SETTLE_MS)
            covers.clear()
            show(top(LibraryBrowse.Folders))
            await("the page beside begins to fill") { coversOf(LibraryBrowse.Authors) > 0 }
            val metrics = instrumentation.targetContext.resources.displayMetrics
            val y = metrics.heightPixels * 0.6f
            val down = SystemClock.uptimeMillis()
            val before = coversOf(LibraryBrowse.Authors)
            touch(MotionEvent.ACTION_DOWN, down, metrics.widthPixels * 0.4f, y)
            // Toward the tab before, so that nothing brings this page into view.
            touch(MotionEvent.ACTION_MOVE, down, metrics.widthPixels * 0.5f, y)
            touch(MotionEvent.ACTION_MOVE, down, metrics.widthPixels * 0.55f, y)
            // Held, the pager never rests, so nothing fills bit by bit.
            SystemClock.sleep(SETTLE_MS)
            val held = coversOf(LibraryBrowse.Authors)
            touch(MotionEvent.ACTION_UP, down, metrics.widthPixels * 0.55f, y)
            SystemClock.sleep(SETTLE_MS)
            assertEquals("covers while held, then after", held, coversOf(LibraryBrowse.Authors))
            before < held
        }
        assertTrue("a touch came before the page was full", early.any { it })
    }

    @Test
    fun aPageInViewIsNeverAShell() {
        val sequences = listOf(
            "turned back" to listOf(top(LibraryBrowse.Folders), top(LibraryBrowse.AllBooks)),
            "sent on" to listOf(top(LibraryBrowse.Folders), top(LibraryBrowse.Authors)),
            "covered midway" to listOf(
                top(LibraryBrowse.Folders), group(LibraryBrowse.Folders), top(LibraryBrowse.Folders),
            ),
            "another tab under a cover" to listOf(group(LibraryBrowse.Status), top(LibraryBrowse.Status)),
        )
        for (reduced in listOf(false, true)) {
            library(reduced) { root ->
                for ((name, states) in sequences) {
                    // Before, during and after a slide, a cover's arrival and the fill.
                    for (wait in listOf(30L, 120L, 320L, 400L)) {
                        show(top(LibraryBrowse.AllBooks))
                        SystemClock.sleep(SETTLE_MS)
                        for (next in states.dropLast(1)) {
                            show(next)
                            SystemClock.sleep(wait)
                        }
                        val tab = states.last().browse.name
                        val frames = framesAfter(root, states.last()) { items(it, tab) }
                        val shown = frames.filter { it.isNotEmpty() }
                        assertTrue("$name after $wait ms: the page shows", shown.isNotEmpty())
                        assertEquals("$name after $wait ms: shells", emptyList<String>(), shown.flatten().filter { !it.second })
                    }
                }
            }
        }
    }

    @Test
    fun booksThatArriveWhileSearchFadesTheTabOutAreWhole() = library { root ->
        SystemClock.sleep(SETTLE_MS)
        val books = books("AllBooks", 120).drop(60)
        val arrived = listings + (LibraryBrowse.AllBooks to LibraryTabListing(books = books))
        show(search(LibraryBrowse.AllBooks))
        val frames = framesAfter(root, search(LibraryBrowse.AllBooks).copy(tabListings = arrived)) { items(it, "AllBooks") }
        val new = frames.flatten().filter { it.first.substringAfter(' ').toInt() >= 60 }
        assertTrue("the new books show", new.isNotEmpty())
        assertEquals("shells", emptyList<String>(), new.filter { !it.second })
    }

    @Test
    fun aScrollPlaceSurvivesTheShell() {
        // At the very end the place is what the last items' heights leave.
        saved = LibraryPosition(index = 60)
        for (mode in LibraryViewMode.entries) {
            for (withGroups in listOf(false, true)) {
                val listing = mixedListing(withGroups)
                val folders = listings + (LibraryBrowse.Folders to listing)
                fun at(tab: LibraryBrowse) = folders.getValue(tab).let {
                    LibraryUiState(
                        browse = tab, books = it.books, groups = it.groups, tabListings = folders,
                        bookLayout = mode, groupLayout = mode,
                    )
                }
                val key = "Folders||${mode.name}|${if (withGroups) "groups" else "books"}"
                val places = listOf(at(LibraryBrowse.Folders), at(LibraryBrowse.AllBooks)).map { first ->
                    state = first
                    history.clear()
                    library { _ ->
                        await(key) { history.any { it.first == key } }
                        SystemClock.sleep(SETTLE_MS)
                    }
                    history.filter { it.first == key }.map { it.second }
                }
                assertEquals("$key, whole and then from a shell", places[0], places[1])
            }
        }
    }

    /** Items of every height: long and short titles, with and without the lines below them. */
    private fun mixedListing(withGroups: Boolean): LibraryTabListing {
        fun name(index: Int) =
            "Folders $index" + if (index % 3 == 0) " with a name that needs a second line in any layout there is" else ""
        val books = books("Folders", if (withGroups) 4 else 40).mapIndexed { index, book ->
            book.copy(
                title = name(index), authors = if (index % 4 == 0) "" else "An Author",
                series = if (index % 5 == 0) "A Series" else "", seriesNumber = "1", progress = if (index % 7 == 0) 5_000 else 0, linked = index % 2 == 0,
            )
        }
        val groups = if (withGroups) List(30) { LibraryGroup(key = "$it", name = name(it), bookCount = it) } else emptyList()
        return LibraryTabListing(books = books, groups = groups)
    }

    private fun coversOf(tab: LibraryBrowse) = covers.count { it.startsWith("${tab.name} ") }

    private fun books(name: String, count: Int) = (0 until count).map { index ->
        BookItem(
            id = "$name-$index", title = "$name $index", authors = "", series = "", seriesIndex = "",
            seriesNumber = "", format = "EPUB", coverKey = "$name $index", available = true,
        )
    }

    private fun top(tab: LibraryBrowse) = LibraryUiState(
        browse = tab, books = listings.getValue(tab).books, tabListings = listings, bookLayout = LibraryViewMode.List,
    )

    private fun group(tab: LibraryBrowse) =
        top(tab).copy(path = listOf(LibrarySegment("group", "Group")), books = books("Covering", 1))

    private fun search(tab: LibraryBrowse) = top(tab).copy(searchActive = true, books = books("Covering", 1))

    private fun library(reduced: Boolean = false, test: (root: View) -> Unit) {
        positions.clear()
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            lateinit var root: View
            scenario.onActivity { activity ->
                val app = activity.application as VersoApplication
                val strings = runBlocking { app.core.strings.filterNotNull().first() }
                activity.setContent {
                    CompositionLocalProvider(LocalStrings provides strings, LocalReducedMotion provides reduced) {
                        VersoTheme {
                            LibraryScreen(
                                state = state,
                                importStatus = null,
                                imageLoader = loader,
                                onViewModeChange = {}, onSortChange = {}, onBrowseChange = {}, onOpenGroup = {},
                                onCloseGroup = {}, onOpenSearch = {}, onCloseSearch = {}, onQueryChange = {},
                                onOpenBook = { seen += "open ${it.id}" }, onBookActions = { seen += "actions ${it.id}" },
                                onImport = {},
                                savedPosition = { saved },
                                onPositionChange = { key, position ->
                                    positions[key] = position
                                    history += key to position
                                },
                                onBrowseSwipe = { _, to ->
                                    seen += "swipe ${to.name}"
                                    state = top(to)
                                },
                            )
                        }
                    }
                }
                root = activity.window.decorView
            }
            await("first layout") { positions.isNotEmpty() }
            test(root)
        }
    }

    private fun show(next: LibraryUiState) = instrumentation.runOnMainSync { state = next }

    /** Shows [next], then what [read] finds on screen after each of the next frames. */
    private fun <T> framesAfter(root: View, next: LibraryUiState, count: Int = 40, read: (SemanticsNode) -> T): List<T> {
        val frames = mutableListOf<T>()
        val done = CountDownLatch(1)
        val handler = Handler(Looper.getMainLooper())
        fun sample(): Unit = Choreographer.getInstance().postFrameCallback {
            // Behind the frame's own layout and drawing.
            handler.postAtFrontOfQueue {
                frames += read(checkNotNull(composeRoot(root)).semanticsOwner.unmergedRootSemanticsNode)
                if (frames.size < count) sample() else done.countDown()
            }
        }
        instrumentation.runOnMainSync {
            state = next
            sample()
        }
        check(done.await(10, TimeUnit.SECONDS)) { "no frames" }
        return frames
    }

    private fun composeRoot(view: View): RootForTest? = view as? RootForTest
        ?: (view as? ViewGroup)?.let { group ->
            (0 until group.childCount).firstNotNullOfOrNull { composeRoot(group.getChildAt(it)) }
        }

    private fun left(node: SemanticsNode, text: String): Float? =
        if (node.layoutInfo.isPlaced && node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == text } == true) {
            node.positionInRoot.x
        } else {
            node.children.firstNotNullOfOrNull { left(it, text) }
        }

    /** The titles of [tab]'s placed items, each with whether its cover is there. */
    private fun items(root: SemanticsNode, tab: String): List<Pair<String, Boolean>> {
        val titles = mutableListOf<String>()
        val covers = mutableSetOf<String>()
        fun read(node: SemanticsNode) {
            if (!node.layoutInfo.isPlaced) return
            node.config.getOrNull(SemanticsProperties.Text)?.forEach { if (it.text.startsWith("$tab ")) titles += it.text }
            node.config.getOrNull(SemanticsProperties.ContentDescription)?.forEach { covers += it.removePrefix("Cover of ") }
            node.children.forEach(::read)
        }
        read(root)
        return titles.map { it to (it in covers) }
    }

    /** Lets go halfway to the next tab, so that the pager settles on it by itself. */
    private fun swipeToNextTab() {
        val metrics = instrumentation.targetContext.resources.displayMetrics
        val from = metrics.widthPixels * 0.9f
        val y = metrics.heightPixels * 0.6f
        val down = SystemClock.uptimeMillis()
        for (step in 0..10) {
            touch(if (step == 0) MotionEvent.ACTION_DOWN else MotionEvent.ACTION_MOVE, down, from - from * 0.07f * step, y)
            SystemClock.sleep(10)
        }
        touch(MotionEvent.ACTION_UP, down, from * 0.3f, y)
    }

    private fun tap(at: Rect) {
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, at.exactCenterX(), at.exactCenterY())
        touch(MotionEvent.ACTION_UP, down, at.exactCenterX(), at.exactCenterY())
    }

    private fun touch(action: Int, down: Long, x: Float, y: Float) {
        val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, x, y, 0)
        event.source = InputDevice.SOURCE_TOUCHSCREEN
        instrumentation.uiAutomation.injectInputEvent(event, true)
        event.recycle()
    }

    private fun key(code: Int) {
        instrumentation.sendKeyDownUpSync(code)
        SystemClock.sleep(100)
    }

    private fun focusedBook(): Boolean {
        val node = instrumentation.uiAutomation.rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
        fun named(at: AccessibilityNodeInfo): Boolean = at.text?.startsWith("AllBooks ") == true ||
            (0 until at.childCount).any { index -> at.getChild(index)?.let(::named) == true }
        return node != null && node.isClickable && named(node)
    }

    private fun find(text: String): Rect? {
        fun find(node: AccessibilityNodeInfo?): AccessibilityNodeInfo? = when {
            node == null -> null
            node.isVisibleToUser && node.text?.toString() == text -> node
            else -> (0 until node.childCount).firstNotNullOfOrNull { find(node.getChild(it)) }
        }
        return find(instrumentation.uiAutomation.rootInActiveWindow)?.let { Rect().apply(it::getBoundsInScreen) }
    }

    private fun <T : Any> await(what: String, value: () -> T?): T {
        val deadline = SystemClock.uptimeMillis() + 10_000
        while (true) {
            value()?.takeIf { it != false }?.let { return it }
            check(SystemClock.uptimeMillis() < deadline) { "timed out: $what" }
            SystemClock.sleep(50)
        }
    }

    private companion object {
        /** Longer than a swipe's settling and the wait before a covered pager moves. */
        const val SETTLE_MS = 1_000L

        /** Most of a slide between tabs, which takes 200 ms. */
        const val SLIDE_MS = 150L
    }
}
