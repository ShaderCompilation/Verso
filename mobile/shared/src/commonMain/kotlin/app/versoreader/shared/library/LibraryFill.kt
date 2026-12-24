package app.versoreader.shared.library

import androidx.compose.foundation.pager.PagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.withFrameNanos
import app.versoreader.shared.core.LibraryBrowse
import kotlinx.coroutines.flow.collectLatest

/**
 * Whether [page] needs its covers and buttons in the frame that builds it: it is in view, is where
 * the pager is going, or a finger may bring it in. [offset] is the pager's from [current], in pages.
 */
internal fun fillsAtOnce(
    page: Int,
    selected: Int,
    current: Int,
    target: Int,
    offset: Float,
    dragging: Boolean,
    covered: Boolean,
): Boolean = when {
    // Nobody sees it, and what was in view before keeps what it had.
    covered -> false
    dragging || page == selected || page == current || page == target -> true
    // Less than a pixel is only rounding.
    else -> page == current + 1 && offset > 0.001f || page == current - 1 && offset < -0.001f
}

/**
 * Fills the Library pages beside the one in view. Their items start as shells, with their text but
 * no covers or buttons, and get the rest one a frame while the pager rests. A shell has its item's
 * final size, so the page's scroll place holds.
 */
internal class LibraryFill(
    private val pager: PagerState,
    private val browse: State<LibraryBrowse>,
    private val covered: State<Boolean>,
) {
    /** A finger holds the pager. */
    var dragging by mutableStateOf(false)
    private val waiting = mutableStateListOf<Item>()
    private val pages = LibraryBrowse.entries.map { Page(it.ordinal) }

    fun page(tab: LibraryBrowse): Page = pages[tab.ordinal]

    /** Fills what waits, a little each frame, while [resting] says that nothing moves. */
    @Composable
    fun Run(resting: () -> Boolean) {
        val latestResting by rememberUpdatedState(resting)
        LaunchedEffect(this) {
            snapshotFlow { waiting.isNotEmpty() && !pager.isScrollInProgress && latestResting() }
                .collectLatest { go ->
                    while (go) {
                        withFrameNanos { }
                        if (waiting.isNotEmpty()) waiting.removeAt(0).filled = true
                    }
                }
        }
    }

    private class Item(filled: Boolean) {
        /** Never goes back, so an item that was seen stays whole. */
        var filled by mutableStateOf(filled)
    }

    inner class Page(index: Int) {
        private val atOnce by derivedStateOf {
            fillsAtOnce(
                page = index,
                selected = browse.value.ordinal,
                current = pager.currentPage,
                target = pager.targetPage,
                offset = pager.currentPageOffsetFraction,
                dragging = dragging,
                covered = covered.value,
            )
        }

        /** Whether the list item that calls this shows everything, or is still a shell. */
        @Composable
        fun itemFilled(): Boolean {
            // Unobserved, or every item would recompose when its page goes out of view.
            val item = remember { Item(Snapshot.withoutReadObservation { atOnce }) }
            if (item.filled) return true
            if (atOnce) {
                SideEffect { item.filled = true }
                return true
            }
            DisposableEffect(item) {
                waiting += item
                onDispose { waiting -= item }
            }
            return false
        }
    }
}
