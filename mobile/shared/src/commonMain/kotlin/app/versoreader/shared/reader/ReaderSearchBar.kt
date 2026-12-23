package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.first

private val FOLDED_MARGIN = 12.dp
private val MATCH_GAP = 6.dp

/** The search bar's height above the bottom inset. It grows with system text. */
internal fun searchBarHeight(fontScale: Float): Dp = maxOf(52f, 22f * fontScale + 16f).dp

/** Whether any line of the opened match reaches below [barTop]. All in the same pixels. */
internal fun matchUnderBar(match: List<SelectionRect>, barTop: Int): Boolean =
    match.any { it.y + it.height > barTop }

/** The opened match's lines on the screen, where [shown] has their page now in Continuous. */
internal fun matchOnScreen(mark: SearchHitMark, shown: FixedPlaceImage?, viewport: ReaderViewport): List<SelectionRect> =
    markRects(mark, shown, viewport).map {
        val (left, top) = it.left.roundToInt() to it.top.roundToInt()
        SelectionRect(left, top, it.right.roundToInt() - left, it.bottom.roundToInt() - top)
    }

/**
 * Where the folded bar goes in [area]: at the bottom, at the end away from the
 * [match], or as little above as keeps all of the match's lines clear.
 */
internal fun foldedBarSpot(match: List<SelectionRect>, area: IntRect, pill: IntSize, gap: Int): IntOffset {
    val left = area.left
    val right = area.right - pill.width
    val lowest = match.maxByOrNull { it.y + it.height }
    val onLeft = lowest != null && lowest.x + lowest.width / 2 < area.center.x
    val sides = if (onLeft) listOf(right, left) else listOf(left, right)
    val bottom = area.bottom - pill.height
    val heights = listOf(bottom) + match.map { it.y - gap - pill.height }.filter { it in area.top..bottom }.sortedDescending()
    for (y in heights) {
        for (x in sides) {
            val clear = match.none {
                x < it.x + it.width + gap && x + pill.width + gap > it.x &&
                    y < it.y + it.height + gap && y + pill.height + gap > it.y
            }
            if (clear) return IntOffset(x, y)
        }
    }
    return IntOffset(sides.first(), bottom)
}

/**
 * The bar over the page while visiting search hits. It stays at the bottom and
 * folds to the count and Next when it would cover the match; a tap on the count
 * unfolds it until another match is opened.
 */
@Composable
internal fun ReaderSearchBar(
    search: ReaderSearchUi,
    viewport: ReaderViewport,
    fixedPlace: ContinuousPlace,
    onShowResults: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onClose: () -> Unit,
) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val snapshot = search.snapshot
    val total = snapshot?.matches?.size ?: 0
    val current = search.current
    val canPrevious = current != null && current > 0
    val canNext = current != null && current + 1 < total
    val counter = if (current != null && current in 0 until total) {
        tr("reader-search-counter", mapOf("current" to (current + 1).toString(), "total" to total.toString()))
    } else {
        ""
    }
    // The next match's place comes a moment after the tap. Until then the bar stays as it is.
    // In Continuous it is read once, when the page is there: the bar stays put while the page scrolls.
    val match by produceState(emptyList<SelectionRect>(), search.mark, viewport) {
        val mark = search.mark ?: return@produceState
        value = snapshotFlow { matchOnScreen(mark, fixedPlace.shown, viewport) }.first { it.isNotEmpty() || !mark.ofPage }
    }
    var unfolded by remember(snapshot?.id, current) { mutableStateOf(false) }
    val barHeight = searchBarHeight(density.fontScale)
    val barHeightPx = with(density) { barHeight.roundToPx() }

    val previousLabel = tr("reader-search-previous-match")
    val nextLabel = tr("reader-search-next-match")
    val resultsLabel = tr("reader-search-all-results")
    val closeLabel = tr("common-close")

    val next: @Composable (Modifier) -> Unit = { modifier ->
        IconButton(onClick = onNext, enabled = canNext, modifier = modifier.size(Sizes.touchTarget)) {
            Icon(VersoIcons.ChevronRight, contentDescription = nextLabel)
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val barTop = constraints.maxHeight - viewport.bottom - barHeightPx
        if (unfolded || !matchUnderBar(match, barTop)) {
            ReaderBarSurface(ReaderBarEdge.Bottom, Modifier.align(Alignment.BottomCenter).fillMaxWidth()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(
                            start = with(density) { viewport.startInset(direction).toDp() },
                            end = with(density) { viewport.endInset(direction).toDp() },
                            bottom = with(density) { viewport.bottom.toDp() },
                        )
                        .height(barHeight)
                        .padding(horizontal = Space.s),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f)) {
                        SearchCount(
                            counter = counter,
                            enabled = current != null && total > 0,
                            // Large text needs the room for the numbers.
                            icon = density.fontScale < 1.5f,
                            modifier = Modifier.semantics { onClick(label = resultsLabel, action = null) },
                            onClick = onShowResults,
                        )
                    }
                    IconButton(onClick = onPrevious, enabled = canPrevious, modifier = Modifier.size(Sizes.touchTarget)) {
                        Icon(VersoIcons.ChevronLeft, contentDescription = previousLabel)
                    }
                    next(Modifier)
                    IconButton(onClick = onClose, modifier = Modifier.size(Sizes.touchTarget)) {
                        Icon(VersoIcons.Close, contentDescription = closeLabel)
                    }
                }
            }
        } else {
            // Screen readers reach what the folded bar leaves out from either of its buttons.
            val hidden = Modifier.semantics {
                customActions = buildList {
                    if (canPrevious) add(CustomAccessibilityAction(previousLabel) { onPrevious(); true })
                    add(CustomAccessibilityAction(resultsLabel) { onShowResults(); true })
                    add(CustomAccessibilityAction(closeLabel) { onClose(); true })
                }
            }
            val unfoldLabel = tr("reader-search-show-controls")
            Layout(
                content = {
                    ReaderBarSurface(ReaderBarEdge.None) {
                        Row(
                            modifier = Modifier.height(barHeight).padding(horizontal = Space.xs),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            SearchCount(
                                counter = counter,
                                enabled = true,
                                icon = false,
                                modifier = hidden.semantics { onClick(label = unfoldLabel, action = null) },
                                onClick = { unfolded = true },
                            )
                            next(hidden)
                        }
                    }
                },
            ) { measurables, constraints ->
                val margin = FOLDED_MARGIN.roundToPx()
                val area = IntRect(
                    left = viewport.left + margin,
                    top = viewport.top,
                    right = constraints.maxWidth - viewport.right - margin,
                    bottom = constraints.maxHeight - viewport.bottom - margin,
                )
                val pill = measurables.single().measure(Constraints(maxWidth = area.width))
                layout(constraints.maxWidth, constraints.maxHeight) {
                    pill.place(foldedBarSpot(match, area, IntSize(pill.width, pill.height), MATCH_GAP.roundToPx()))
                }
            }
        }
    }
}

/** Which match is open, in the accent color on its own opaque ground. */
@Composable
private fun SearchCount(
    counter: String,
    enabled: Boolean,
    icon: Boolean,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    TextButton(
        onClick = onClick,
        enabled = enabled,
        shape = Sizes.controlShape,
        colors = ButtonDefaults.textButtonColors(
            containerColor = MaterialTheme.colorScheme.primaryContainer,
            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
        ),
        contentPadding = PaddingValues(horizontal = Space.m),
        modifier = modifier.heightIn(min = Sizes.controlHeight),
    ) {
        if (icon) {
            Icon(VersoIcons.List, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(Space.s))
        }
        Text(text = counter, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
