package app.versoreader.shared.reader

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.SelectionAdjust
import app.versoreader.shared.design.AccessibilityAnnouncement
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.PressIndication
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.i18n.tr

/*
 * What can be done with selected text, for whatever shows it: the row of
 * actions, the strip that changes the selection step by step, and where the
 * floating menu that holds them sits.
 */

/** A strip button's drawn height; its touch area is taller. */
private val STRIP_HEIGHT = 36.dp

/** Where the menu was last put; it stays there while the selection changes. */
internal class MenuPlace {
    var left: Float? = null
    var top: Float? = null
}

/**
 * The top of a menu [height] tall between [top] and [bottom], for a selection
 * from [anchorTop] to [anchorBottom]. A menu already at [kept] stays there until
 * the selection would go under it. It then leaves the selection the most room to
 * grow, so that a passage growing line by line doesn't push it along each time.
 */
internal fun selectionMenuTop(
    anchorTop: Float,
    anchorBottom: Float,
    height: Float,
    top: Float,
    bottom: Float,
    gap: Float,
    kept: Float? = null,
): Float {
    val lowest = maxOf(top, bottom - height)
    val below = anchorBottom + gap
    val above = anchorTop - gap - height
    val stay = kept?.coerceIn(top, lowest)
    return when {
        stay != null && (stay >= anchorBottom || stay + height <= anchorTop) -> stay
        stay != null && above >= top -> above
        stay != null && below <= lowest -> lowest
        below <= lowest -> below
        above >= top -> above
        // Covered either way: moving would gain nothing.
        stay != null -> stay
        bottom - anchorBottom >= anchorTop - top -> lowest
        else -> top
    }
}

/** One action of a [SelectionActionRow]; a hold does [onHold]. */
internal class SelectionAction(
    val label: String,
    val icon: ImageVector,
    val enabled: Boolean = true,
    val onHold: (() -> Unit)? = null,
    val holdLabel: String? = null,
    val onClick: () -> Unit,
)

/**
 * The actions on the selected text, [first] before the ones every place has.
 * Fills the width it gets.
 */
@Composable
internal fun SelectionActionRow(
    first: SelectionAction,
    canSave: Boolean,
    onHighlight: () -> Unit,
    onHighlightHold: () -> Unit,
    onNote: () -> Unit,
    onCopy: () -> Unit,
    onSearch: () -> Unit,
    onShare: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val actions = listOf(
        first,
        SelectionAction(
            label = tr("reader-selection-highlight"),
            icon = VersoIcons.Highlighter,
            enabled = canSave,
            onHold = onHighlightHold,
            holdLabel = tr("reader-selection-highlight-hold"),
            onClick = onHighlight,
        ),
        SelectionAction(tr("reader-selection-note"), VersoIcons.Pencil, canSave, onClick = onNote),
        SelectionAction(tr("reader-action-copy"), VersoIcons.Copy, onClick = onCopy),
        SelectionAction(tr("reader-search"), VersoIcons.Search, onClick = onSearch),
        SelectionAction(tr("reader-action-share"), VersoIcons.Share, onClick = onShare),
    )
    EvenRows(modifier) { actions.forEach { ActionCell(it) } }
}

@Composable
private fun ActionCell(action: SelectionAction) {
    Column(
        modifier = Modifier
            .heightIn(min = Sizes.touchTarget)
            .clip(Sizes.itemShape)
            .combinedClickable(
                enabled = action.enabled,
                role = Role.Button,
                onClick = action.onClick,
                onLongClickLabel = action.holdLabel,
                onLongClick = action.onHold,
            )
            .alpha(enabledAlpha(action.enabled))
            .padding(horizontal = 2.dp, vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
    ) {
        Icon(action.icon, contentDescription = null, modifier = Modifier.size(20.dp))
        Text(
            text = action.label,
            style = MaterialTheme.typography.labelSmall,
            textAlign = TextAlign.Center,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * All cells in one row where they fit: of one width, or, when only the widest
 * is too wide for that, each its own width plus an equal share of what is left.
 * Else cells of one width over two rows, or two to a row.
 */
@Composable
private fun EvenRows(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { measurables, constraints ->
        val count = measurables.size
        val width = constraints.maxWidth
        val widths = measurables.map { it.maxIntrinsicWidth(Constraints.Infinity) }
        val widest = widths.max()
        val own = widths.map { maxOf(it, Sizes.touchTarget.roundToPx()) }
        val spare = width - own.sum()
        if (widest * count > width && spare >= 0) {
            val cells = own.map { it + spare / count }
            val height = measurables.zip(cells).maxOf { (cell, wide) -> cell.maxIntrinsicHeight(wide) }
            val placeables = measurables.zip(cells).map { (cell, wide) -> cell.measure(Constraints.fixed(wide, height)) }
            return@Layout layout(width, height) {
                var x = spare % count / 2
                for (placeable in placeables) {
                    placeable.placeRelative(x, 0)
                    x += placeable.width
                }
            }
        }
        val columns = listOf(count, (count + 1) / 2, 2).firstOrNull { widest * it <= width } ?: 1
        val cell = width / columns
        val height = measurables.maxOf { it.maxIntrinsicHeight(cell) }
        val placeables = measurables.map { it.measure(Constraints.fixed(cell, height)) }
        val rows = (count + columns - 1) / columns
        layout(width, rows * height) {
            placeables.forEachIndexed { index, placeable ->
                placeable.placeRelative(index % columns * cell, index / columns * height)
            }
        }
    }
}

/**
 * Changes [selection] step by step in a book of [pages] pages. It runs in the
 * text's direction, so that the button for a longer selection is on the side it
 * grows to. The direction is the start's, which the steps leave alone.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SelectionStrip(
    selection: ReaderSelection,
    pages: Int,
    onAdjust: (SelectionAdjust) -> Unit,
    modifier: Modifier = Modifier,
) {
    AccessibilityAnnouncement(tr("reader-selection-selected", mapOf("text" to spokenSelection(selection.text))))
    val direction = if (selection.startRtl) LayoutDirection.Rtl else LayoutDirection.Ltr
    CompositionLocalProvider(LocalLayoutDirection provides direction) {
        // From the start, and with a button dimmed instead of gone, so that the word ones stay under the finger.
        FlowRow(modifier.padding(horizontal = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            StripButton(
                tr("reader-selection-word-less"),
                tr("reader-selection-shorten-word"),
                enabled = selection.canShorten,
            ) { onAdjust(SelectionAdjust.ShortenWord) }
            StripButton(tr("reader-selection-word-more"), tr("reader-selection-extend-word")) {
                onAdjust(SelectionAdjust.ExtendWord)
            }
            for (step in selectionSteps(selection, pages)) {
                when (step) {
                    SelectionAdjust.SelectSentence ->
                        StripButton(tr("reader-selection-sentence"), tr("reader-selection-select-sentence")) { onAdjust(step) }
                    SelectionAdjust.ShowStart -> StripButton(tr("reader-selection-show-start")) { onAdjust(step) }
                    SelectionAdjust.ShowEnd -> StripButton(tr("reader-selection-show-end")) { onAdjust(step) }
                    SelectionAdjust.ContinueNextPage ->
                        StripButton(tr("reader-next-page"), tr("reader-selection-continue-next")) { onAdjust(step) }
                    SelectionAdjust.ExtendWord, SelectionAdjust.ShortenWord -> {}
                }
            }
        }
    }
}

/** The steps that apply to [selection] beside the word ones, which always show. */
internal fun selectionSteps(selection: ReaderSelection, pages: Int): List<SelectionAdjust> = buildList {
    if (selection.startPage == selection.endPage) add(SelectionAdjust.SelectSentence)
    if (selection.page != selection.startPage) add(SelectionAdjust.ShowStart)
    if (selection.page != selection.endPage) add(SelectionAdjust.ShowEnd)
    // From an earlier page the next one is already selected.
    if (selection.page == selection.endPage && selection.endPage + 1 < pages) add(SelectionAdjust.ContinueNextPage)
}

/** What TalkBack reads of a selection: the two ends of a long one, as the steps change those. */
private fun spokenSelection(text: String): String {
    if (text.length <= 2 * SPOKEN_END) return text
    return text.take(SPOKEN_END).substringBeforeLast(' ') + " … " + text.takeLast(SPOKEN_END).substringAfter(' ')
}

private const val SPOKEN_END = 100

@Composable
private fun StripButton(label: String, spoken: String = label, enabled: Boolean = true, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier
            .heightIn(min = Sizes.touchTarget)
            .widthIn(min = Sizes.touchTarget)
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .alpha(enabledAlpha(enabled))
                .heightIn(min = STRIP_HEIGHT)
                .clip(Sizes.itemShape)
                .background(MaterialTheme.colorScheme.primaryContainer)
                .indication(source, PressIndication)
                .padding(horizontal = 10.dp, vertical = 6.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = label,
                modifier = Modifier.clearAndSetSemantics {},
                // In a mirrored strip the sign still stands before its word, unless the word itself reads the other way.
                style = MaterialTheme.typography.labelMedium.copy(textDirection = TextDirection.Content),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** Fades, so that an action off only until a step's answer doesn't flash. */
@Composable
private fun enabledAlpha(enabled: Boolean): Float {
    val alpha by animateFloatAsState(if (enabled) 1f else 0.38f)
    return alpha
}
