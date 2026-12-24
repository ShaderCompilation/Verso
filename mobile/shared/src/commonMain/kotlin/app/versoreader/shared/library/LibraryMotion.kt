package app.versoreader.shared.library

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.animation.core.Transition
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.updateTransition
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import app.versoreader.shared.LONG_MS
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.design.fadeOver
import app.versoreader.shared.design.inTurn
import app.versoreader.shared.design.motionMillis
import app.versoreader.shared.design.swapSurface
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/** How grid turns into list and back. */
private enum class LayoutMotion {
    /** Covers on screen move and resize into their new places. */
    Covers,

    /** A slower fade with a slight change of size, for phones that can't hold the covers' frame time. */
    Fade,
}

private val LAYOUT_MOTION = LayoutMotion.Fade

/** What a cover needs to move between the two layouts; absent while nothing moves. */
@OptIn(ExperimentalSharedTransitionApi::class)
private class CoverMotion(
    val shared: SharedTransitionScope,
    val visibility: AnimatedVisibilityScope,
    val millis: Int,
)

private val LocalCoverMotion = compositionLocalOf<CoverMotion?> { null }

/**
 * The cover of the item called [key], which moves to its place in the other
 * layout. Only attached while the layout changes, so scrolling pays nothing.
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
internal fun Modifier.movingCover(key: String): Modifier {
    val motion = LocalCoverMotion.current ?: return this
    return with(motion.shared) {
        this@movingCover.sharedBounds(
            rememberSharedContentState(key),
            motion.visibility,
            // No fades: two half-faded covers let the page show through.
            enter = EnterTransition.None,
            exit = ExitTransition.None,
            boundsTransform = { _, _ -> tween(motion.millis) },
            // The leaving one is on top until it lands: its art is loaded, while the
            // arriving size may still be a placeholder. Also so after a turn back.
            zIndexInOverlay = if (motion.visibility.transition.targetState == EnterExitState.Visible) 0f else 1f,
        )
    }
}

/**
 * A layout on screen. Turning back makes a new one rather than reviving the one
 * that is leaving: a revived layout's covers jump to their places in it, while
 * new ones start from where the covers are.
 */
private data class ShownLayout(val mode: LibraryViewMode, val turn: Int)

/**
 * Grid or list. A change to [mode] moves the covers both layouts show; a change
 * back halfway returns them from where they are.
 *
 * The new layout arrives a frame late: the covers on screen first have to take
 * [movingCover] and be placed, or there is nowhere to move from. [onSwitch] runs
 * just before, to hand the scroll place over.
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
internal fun LibraryLayoutSwitch(
    mode: LibraryViewMode,
    /** False for a page nobody sees. */
    animate: Boolean,
    onSwitch: (from: LibraryViewMode, to: LibraryViewMode) -> Unit,
    /** [current] is false for a layout on its way out. */
    content: @Composable (mode: LibraryViewMode, current: Boolean) -> Unit,
) {
    val moves = animate && !LocalReducedMotion.current
    var shown by remember { mutableStateOf(ShownLayout(mode, 0)) }
    val transition = updateTransition(shown, label = "library-layout")
    // Held until the motion is over: the transition itself reads as settled for
    // a composition when it turns back, which would drop the covers in flight.
    var inFlight by remember { mutableStateOf(false) }
    // A motion under way finishes as it began, also when a tab change takes the page away.
    val moving = inFlight || (moves && mode != shown.mode)
    val latestOnSwitch by rememberUpdatedState(onSwitch)
    LaunchedEffect(mode) {
        if (shown.mode != mode) {
            inFlight = inFlight || moves
            // Only moving covers need a frame to take their places first.
            if (moves && LAYOUT_MOTION == LayoutMotion.Covers) withFrameNanos { }
            latestOnSwitch(shown.mode, mode)
            shown = ShownLayout(mode, shown.turn + 1)
        }
        if (inFlight) {
            // Two frames for the transition to start.
            repeat(2) { withFrameNanos { } }
            snapshotFlow { !transition.isRunning && transition.currentState == transition.targetState }.first { it }
            inFlight = false
        }
    }
    val millis = when {
        !moves && !inFlight -> 0
        LAYOUT_MOTION == LayoutMotion.Fade -> LONG_MS
        else -> motionMillis(reducedMotion = false)
    }
    // The covers draw in this layout's overlay, which must not spill over the header.
    // The shared-transition container measures its content twice, so it is only there
    // while covers move; scrolling a layout has none of it.
    if (moving && LAYOUT_MOTION == LayoutMotion.Covers) {
        SharedTransitionLayout(Modifier.fillMaxSize().clipToBounds()) {
            LayoutSwitchContent(transition, shown, moving, millis, this, content)
        }
    } else {
        LayoutSwitchContent(transition, shown, moving, millis, null, content)
    }
}

@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
private fun LayoutSwitchContent(
    transition: Transition<ShownLayout>,
    shown: ShownLayout,
    moving: Boolean,
    millis: Int,
    shared: SharedTransitionScope?,
    content: @Composable (mode: LibraryViewMode, current: Boolean) -> Unit,
) {
    transition.AnimatedContent(
        transitionSpec = {
            val enter = fadeIn(tween(millis))
            if (LAYOUT_MOTION == LayoutMotion.Fade) {
                (enter + scaleIn(tween(millis), initialScale = 0.96f)) togetherWith fadeOut(tween(millis))
            } else {
                // The old titles leave early, so the two sets of text barely overlap.
                enter togetherWith fadeOut(tween(millis / 2))
            }.using(null)
        },
    ) { layout ->
        val cover = if (moving && LAYOUT_MOTION == LayoutMotion.Covers && shared != null) {
            remember(millis) { CoverMotion(shared, this, millis) }
        } else {
            null
        }
        CompositionLocalProvider(LocalCoverMotion provides cover) {
            Box(Modifier.fillMaxSize().swapSurface(active = layout == shown)) {
                content(layout.mode, layout == shown)
            }
        }
    }
}

/**
 * Whether the group or search over the tabs has its list and is done arriving; until then, work
 * nobody sees would hold up its frames. Starts again for another [browse].
 */
@Composable
internal fun coverSettled(browse: LibraryBrowse, loaded: Boolean): Boolean {
    var settled by remember(browse) { mutableStateOf(false) }
    LaunchedEffect(browse, loaded) {
        if (loaded) {
            delay(LONG_MS.toLong())
            settled = true
        }
    }
    return settled
}

/**
 * Keeps the tabs under a group or search. Once fully covered they are measured, so that they are
 * ready at once, but not placed. A group covers at once; [searching] fades the tabs out and back in.
 */
@Composable
internal fun Modifier.underCover(searching: Boolean, inGroup: Boolean): Modifier {
    val millis = motionMillis(LocalReducedMotion.current)
    val fade = animateFloatAsState(if (searching) 0f else 1f, tween(millis), label = "library-tabs")
    val gone by remember { derivedStateOf { fade.value == 0f } }
    // Search opened over a group has nothing of the tabs to fade.
    val groupBelow = remember { booleanArrayOf(inGroup) }
    if (!searching) groupBelow[0] = inGroup
    val hidden = inGroup || groupBelow[0]
    val measured = remember { arrayOfNulls<Constraints>(1) }
    return layout { measurable, constraints ->
        // A covered page keeps its height, or the keyboard would lay it out again on every frame.
        val kept = measured[0]?.takeIf { (searching || inGroup) && it.maxWidth == constraints.maxWidth }
        val used = kept ?: constraints
        measured[0] = used
        val pages = measurable.measure(used)
        layout(constraints.maxWidth, constraints.maxHeight) {
            when {
                hidden || searching && gone -> {}
                // Whichever is arriving is on top, to take touches at once.
                else -> pages.place(0, 0, if (searching) 0f else 1f)
            }
        }
    }.fadeOver(MaterialTheme.colorScheme.background) { inTurn(fade.value) }
}

/** The parts of Library's content that swap rather than update in place. */
internal enum class LibrarySurface { Browse, SearchLoading, SearchEmpty, SearchResults }

/** A new letter keeps the surface; opening search and gaining or losing results changes it. */
internal fun librarySurface(state: LibraryUiState): LibrarySurface = when {
    !state.searchActive -> LibrarySurface.Browse
    state.books == null -> LibrarySurface.SearchLoading
    state.books.isEmpty() -> LibrarySurface.SearchEmpty
    else -> LibrarySurface.SearchResults
}
