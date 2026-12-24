package app.versoreader.shared.library

import androidx.compose.runtime.BroadcastFrameClock
import app.versoreader.shared.core.BookItem
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest

@OptIn(ExperimentalCoroutinesApi::class)
class LibraryMotionTest {
    /** Four 100 px tabs with 4 px gaps in a 250 px row: 162 px of scroll. */
    private val tabs = List(4) { TabBounds(it * 104f, 100f) }

    private fun scrollFor(index: Int, scroll: Int, viewport: Int = 250) =
        tabScrollTarget(tabs, index, viewport, scroll, peek = 30f, maxScroll = 412 - viewport)

    @Test
    fun theTabRowScrollsOnlyForAHiddenTabAndOnlyPastItToTheNext() {
        // Fully visible, at either end of the row.
        assertEquals(null, scrollFor(0, scroll = 0))
        assertEquals(null, scrollFor(1, scroll = 0))
        assertEquals(null, scrollFor(2, scroll = 108))
        // Cut off at the end: it and 30 px of the next.
        assertEquals(92, scrollFor(2, scroll = 0))
        assertEquals(162, scrollFor(3, scroll = 0))
        // Cut off at the start: 30 px of the one before.
        assertEquals(70, scrollFor(1, scroll = 162))
        assertEquals(0, scrollFor(0, scroll = 162))
        // No room for the peek: the tab's own start stays in.
        assertEquals(208, scrollFor(2, scroll = 0, viewport = 90))
    }

    @Test
    fun theHighlightTravelsBetweenTabsAndTurnsBackFromWhereItIs() {
        val uneven = listOf(TabBounds(0f, 100f), TabBounds(104f, 60f), TabBounds(168f, 80f))
        // Out to halfway, then back: each place depends only on the pager's.
        for ((position, expected) in listOf(
            0f to TabBounds(0f, 100f),
            0.5f to TabBounds(52f, 80f),
            0.25f to TabBounds(26f, 90f),
            2f to TabBounds(168f, 80f),
        )) {
            assertEquals(expected, tabHighlight(uneven, position), "at $position")
        }
        // Right to left the chips are placed from the right, and the highlight goes with them.
        val mirrored = listOf(TabBounds(148f, 100f), TabBounds(84f, 60f))
        assertEquals(TabBounds(116f, 80f), tabHighlight(mirrored, 0.5f))
    }

    @Test
    fun onlyAPageThatMayBeSeenFillsAtOnce() {
        fun atOnce(current: Int, target: Int = current, offset: Float = 0f, dragging: Boolean = false, covered: Boolean = false) =
            (0..6).filter { fillsAtOnce(it, selected = 1, current, target, offset, dragging, covered) }
        assertEquals(listOf(1), atOnce(current = 1))
        // Both pages of a slide, at either end of it, but not the one beyond.
        assertEquals(listOf(0, 1), atOnce(current = 0, offset = 0.2f))
        assertEquals(listOf(0, 1), atOnce(current = 1, offset = -0.2f))
        assertEquals(listOf(1), atOnce(current = 1, offset = 0.0001f))
        // TalkBack scrolls the pager before the tab changes.
        assertEquals(listOf(1, 2), atOnce(current = 1, target = 2))
        assertEquals((0..6).toList(), atOnce(current = 1, dragging = true))
        assertEquals(emptyList(), atOnce(current = 1, dragging = true, covered = true))
    }

    @Test
    fun theHighlightSlidesOnlyOverATabJumpAndNeverWithReducedMotion() {
        assertTrue(highlightSnaps(shown = 1f, position = 1.4f, reduced = false))
        assertFalse(highlightSnaps(shown = 0f, position = 4f, reduced = false))
        // Turned back halfway through a slide: it still has a way to go.
        assertFalse(highlightSnaps(shown = 2.5f, position = 0f, reduced = false))
        assertTrue(highlightSnaps(shown = 0f, position = 4f, reduced = true))
    }

    @Test
    fun aTabJumpSlidesThePagesSideBySideTowardTheTabOpened() {
        for ((forward, rtl, side) in listOf(
            Triple(true, false, 1f),
            Triple(false, false, -1f),
            Triple(true, true, -1f),
            Triple(false, true, 1f),
        )) {
            val at = tabSlideOffsets(progress = 0.25f, width = 400f, forward, rtl)
            assertEquals(TabSlideOffsets(leaving = -100f * side, arriving = 300f * side), at, "forward $forward, rtl $rtl")
        }
    }

    @Test
    fun aTabJumpIsStillSeenWhenThePageHoldsUpAFrame() = runTest {
        val clock = BroadcastFrameClock()
        var progress = 0f
        val motion = launch(clock) { animateTabJump { progress = it } }
        fun frame(ms: Long) {
            runCurrent()
            clock.sendFrame(ms * 1_000_000)
            runCurrent()
        }
        frame(0)
        frame(300)
        assertTrue(progress < 0.1f, "one late frame moved it to $progress")
        for (step in 1L..11L) frame(300 + step * 20)
        assertEquals(1f, progress)
        assertTrue(motion.isCompleted)
    }

    @Test
    fun searchSwapsWhenItOpensAndWhenResultsComeOrGoNotOnEachLetter() {
        val book = BookItem("1", "Emma", "Austen", "", "", "", "EPUB", coverKey = null, available = true)
        val listing = LibraryUiState(books = emptyList())
        assertEquals(LibrarySurface.Browse, librarySurface(listing))
        assertEquals(LibrarySurface.SearchLoading, librarySurface(LibraryUiState(searchActive = true)))
        assertEquals(LibrarySurface.SearchEmpty, librarySurface(listing.copy(searchActive = true, query = "a")))
        assertEquals(LibrarySurface.SearchEmpty, librarySurface(listing.copy(searchActive = true, query = "ab")))
        val found = listing.copy(books = listOf(book), searchActive = true)
        assertEquals(LibrarySurface.SearchResults, librarySurface(found))
        assertEquals(LibrarySurface.SearchResults, librarySurface(found.copy(query = "e")))
    }
}
