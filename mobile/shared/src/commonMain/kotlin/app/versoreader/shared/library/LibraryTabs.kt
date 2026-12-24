package app.versoreader.shared.library

import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.blockHorizontalScrollConnection
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.versoControlBounds
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.pagerTabPosition
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first

/** A tab chip's place along the row, in pixels. */
internal data class TabBounds(val left: Float, val width: Float)

/** The highlight's place when the pager is at [position], between two chips while it travels. */
internal fun tabHighlight(tabs: List<TabBounds>, position: Float): TabBounds {
    val at = position.coerceIn(0f, (tabs.size - 1).toFloat())
    val from = tabs[at.toInt()]
    val to = tabs[min(at.toInt() + 1, tabs.lastIndex)]
    val part = at - at.toInt()
    return TabBounds(from.left + (to.left - from.left) * part, from.width + (to.width - from.width) * part)
}

/**
 * Whether the highlight goes straight to [position]: it does while it follows
 * the pager. Only a jump over pages, which the pager itself doesn't animate, is
 * slid, in step with [LibraryTabSlide].
 */
internal fun highlightSnaps(shown: Float, position: Float, reduced: Boolean): Boolean =
    reduced || abs(position - shown) <= 1f

/**
 * Where the row scrolls to for the tab at [index], or null when it is already
 * fully visible: just far enough to show it and [peek] pixels of the tab beyond
 * it. [tabs] are measured from the row's start edge, so this serves both
 * layout directions.
 */
internal fun tabScrollTarget(
    tabs: List<TabBounds>,
    index: Int,
    viewport: Int,
    scroll: Int,
    peek: Float,
    maxScroll: Int,
): Int? {
    val tab = tabs.getOrNull(index) ?: return null
    val start = tab.left
    val end = start + tab.width
    if (start >= scroll && end <= scroll + viewport) return null
    val target = if (start < scroll) {
        val beyond = if (index == 0) 0f else tabs[index - 1].let { it.left + it.width } - peek
        max(beyond, end - viewport)
    } else {
        if (index == tabs.lastIndex) maxScroll.toFloat() else tabs[index + 1].left + peek - viewport
    }
    // A tab wider than the row shows its start.
    return min(target, start).roundToInt().coerceIn(0, maxScroll)
}

/**
 * Taps on a row that is still moving, or easing back from its end. Whatever scrolls (the row, or
 * the pager around it) takes such a touch to stop itself, so the chips never see it as a tap.
 * [onTap] gets its place in the row.
 */
@Composable
private fun Modifier.tapsWhileMoving(onTap: (Float) -> Unit): Modifier {
    val latestOnTap by rememberUpdatedState(onTap)
    val row = remember { arrayOfNulls<LayoutCoordinates>(1) }
    return onPlaced { row[0] = it }.pointerInput(Unit) {
        // The row follows the finger, so how far that went is measured on the screen.
        fun onScreen(at: Offset): Offset = row[0]?.takeIf { it.isAttached }?.localToRoot(at) ?: at
        awaitEachGesture {
            // The first pass: only what is around the row can have used the touch by then.
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            if (!down.isConsumed) return@awaitEachGesture
            val start = onScreen(down.position)
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.singleOrNull()?.takeIf { it.id == down.id } ?: break
                if ((onScreen(change.position) - start).getDistance() > viewConfiguration.touchSlop) break
                if (change.changedToUpIgnoreConsumed()) {
                    // The scroller uses the up as well. A cancelled touch ends with a made-up one,
                    // which repeats the last event's time.
                    if (change.uptimeMillis != change.previousUptimeMillis) latestOnTap(down.position.x)
                    break
                }
            }
        }
    }
}

/** Library's tab chips, with one highlight that slides between them and follows a swipe. */
@Composable
internal fun LibraryTabs(
    selected: LibraryBrowse,
    pagerState: PagerState,
    gutter: Dp,
    label: @Composable (LibraryBrowse) -> String,
    onBrowseChange: (LibraryBrowse) -> Unit,
) {
    val tabs = LibraryBrowse.entries
    val scroll = rememberScrollState()
    val reduced = LocalReducedMotion.current
    val scrollBlocker = remember { blockHorizontalScrollConnection() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val density = LocalDensity.current
    val bounds = remember { mutableStateMapOf<Int, TabBounds>() }
    var position by remember { mutableFloatStateOf(selected.ordinal.toFloat()) }
    val placed = remember { booleanArrayOf(false) }

    LaunchedEffect(pagerState, reduced) {
        snapshotFlow {
            pagerTabPosition(pagerState.currentPage, pagerState.currentPageOffsetFraction, tabs.size)
        }.collectLatest { at ->
            if (highlightSnaps(position, at, reduced)) {
                position = at
            } else {
                val from = position
                animateTabJump { position = from + (at - from) * it }
            }
        }
    }
    LaunchedEffect(selected, reduced, rtl) {
        snapshotFlow { bounds.size == tabs.size && scroll.viewportSize > 0 && scroll.maxValue < Int.MAX_VALUE }
            .first { it }
        val edge = with(density) { gutter.toPx() }
        // The chips are placed inside the row's gutters; scrolling counts from its start edge.
        val rowWidth = scroll.viewportSize + scroll.maxValue - 2 * edge
        val fromStart = tabs.indices.map { index ->
            val tab = bounds.getValue(index)
            TabBounds(edge + if (rtl) rowWidth - tab.left - tab.width else tab.left, tab.width)
        }
        val target = tabScrollTarget(
            fromStart,
            selected.ordinal,
            scroll.viewportSize,
            scroll.value,
            peek = with(density) { TabPeek.toPx() },
            maxScroll = scroll.maxValue,
        )
        val first = !placed[0]
        placed[0] = true
        if (target != null) {
            if (first || reduced) scroll.scrollTo(target) else scroll.animateScrollTo(target, tween(STANDARD_MS))
        }
    }

    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth().nestedScroll(scrollBlocker).horizontalScroll(scroll)
            .padding(horizontal = gutter)
            .tapsWhileMoving { x ->
                tabs.getOrNull(tabs.indices.indexOfFirst { index ->
                    bounds[index]?.let { x >= it.left && x < it.left + it.width } == true
                })?.let(onBrowseChange)
            }
            .selectableGroup()
            .drawBehind {
                if (bounds.size < tabs.size) return@drawBehind
                val places = tabs.indices.map { bounds.getValue(it) }
                fun chip(at: TabBounds, color: Color) = drawRoundRect(
                    color,
                    topLeft = Offset(at.left, Layout.controlInset.toPx()),
                    size = Size(at.width, size.height - 2 * Layout.controlInset.toPx()),
                    cornerRadius = CornerRadius(Layout.controlCorner.toPx()),
                )
                places.forEach { chip(it, colors.surface) }
                chip(tabHighlight(places, position), colors.primary)
            },
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        tabs.forEachIndexed { index, browse ->
            val source = remember { MutableInteractionSource() }
            Box(
                modifier = Modifier
                    .onPlaced {
                        bounds[index] = TabBounds(it.positionInParent().x, it.size.width.toFloat())
                    }
                    .heightIn(min = Layout.touchTarget)
                    .selectable(
                        selected = selected == browse, interactionSource = source, indication = null,
                        role = Role.Tab,
                    ) { onBrowseChange(browse) },
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.matchParentSize().versoControlBounds(source, ripple = false))
                BasicText(
                    text = label(browse),
                    modifier = Modifier.padding(horizontal = Space.m, vertical = Space.s),
                    style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold),
                    maxLines = 1,
                    // Read while drawing, so a swipe doesn't recompose the chips.
                    color = {
                        val under = (1f - abs(position - index)).coerceIn(0f, 1f)
                        lerp(colors.onSurfaceVariant, colors.onPrimary, under)
                    },
                )
            }
        }
    }
}

/** How much of the next tab shows after the chosen one: the gap and the start of its chip. */
private val TabPeek = 32.dp
