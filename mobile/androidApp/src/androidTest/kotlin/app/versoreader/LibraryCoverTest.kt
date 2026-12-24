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
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.library.LibraryPosition
import app.versoreader.shared.library.LibraryScreen
import app.versoreader.shared.library.LibrarySegment
import app.versoreader.shared.library.LibraryTabListing
import app.versoreader.shared.library.LibraryUiState
import app.versoreader.shared.library.LibraryViewMode
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Library's tabs while a group or search covers them. */
@RunWith(AndroidJUnit4::class)
class LibraryCoverTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    /** Each tab's books are named after it. */
    private val listings = LibraryBrowse.entries.associateWith { tab -> LibraryTabListing(books = books(tab.name, 60)) }
    private var state by mutableStateOf(top(LibraryBrowse.AllBooks))

    /** What the screen asked for. */
    private val seen = mutableListOf<String>()
    private val positions = mutableMapOf<String, LibraryPosition>()
    private var saved = LibraryPosition()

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
                val frames = framesAfter(root, top(to), "Covering 0", "Folders 0")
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

    private fun books(name: String, count: Int) = (0 until count).map { index ->
        BookItem(
            id = "$name-$index", title = "$name $index", authors = "", series = "", seriesIndex = "",
            seriesNumber = "", format = "EPUB", coverKey = null, available = true,
        )
    }

    private fun top(tab: LibraryBrowse) = LibraryUiState(
        browse = tab, books = listings.getValue(tab).books, tabListings = listings, bookLayout = LibraryViewMode.List,
    )

    private fun group(tab: LibraryBrowse) =
        top(tab).copy(path = listOf(LibrarySegment("group", "Group")), books = books("Covering", 1))

    private fun search(tab: LibraryBrowse) = top(tab).copy(searchActive = true, books = books("Covering", 1))

    private fun library(test: (root: View) -> Unit) {
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            lateinit var root: View
            scenario.onActivity { activity ->
                val app = activity.application as VersoApplication
                val strings = runBlocking { app.core.strings.filterNotNull().first() }
                activity.setContent {
                    CompositionLocalProvider(LocalStrings provides strings, LocalReducedMotion provides false) {
                        VersoTheme {
                            LibraryScreen(
                                state = state,
                                importStatus = null,
                                imageLoader = app.imageLoader,
                                onViewModeChange = {}, onSortChange = {}, onBrowseChange = {}, onOpenGroup = {},
                                onCloseGroup = {}, onOpenSearch = {}, onCloseSearch = {}, onQueryChange = {},
                                onOpenBook = { seen += "open ${it.id}" }, onBookActions = { seen += "actions ${it.id}" },
                                onImport = {},
                                savedPosition = { saved },
                                onPositionChange = { key, position -> positions[key] = position },
                                onBrowseSwipe = {
                                    seen += "swipe ${it.name}"
                                    state = top(it)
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

    /** Shows [next], then where the two texts are placed, if they are, after each of the next frames. */
    private fun framesAfter(root: View, next: LibraryUiState, vararg texts: String): List<Pair<Float?, Float?>> {
        val frames = mutableListOf<Pair<Float?, Float?>>()
        val done = CountDownLatch(1)
        val handler = Handler(Looper.getMainLooper())
        fun sample(): Unit = Choreographer.getInstance().postFrameCallback {
            // Behind the frame's own layout and drawing.
            handler.postAtFrontOfQueue {
                val owner = checkNotNull(composeRoot(root)).semanticsOwner.unmergedRootSemanticsNode
                frames += left(owner, texts[0]) to left(owner, texts[1])
                if (frames.size < 40) sample() else done.countDown()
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
    }
}
