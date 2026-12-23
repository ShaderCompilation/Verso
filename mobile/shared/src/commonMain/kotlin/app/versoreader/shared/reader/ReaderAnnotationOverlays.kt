package app.versoreader.shared.reader

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.SelectionHandleGeometry
import app.versoreader.shared.design.Button
import app.versoreader.shared.design.DialogMotion
import app.versoreader.shared.design.HighlightColorDots
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.VersoFilterChip
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.i18n.tr
import kotlin.math.max
import kotlin.math.roundToInt

/** The dot radius and the gap between its line and the dot, in dp. */
internal val HANDLE_DOT_RADIUS = 6.dp
internal val HANDLE_GAP = 12.dp

/** The page-space centre of a handle's dot. */
internal fun selectionHandleCenter(geometry: SelectionHandleGeometry, viewport: ReaderViewport, gap: Float): Offset {
    val x = viewport.left + geometry.edgeX + 0.5f
    val y = viewport.top + geometry.edgeY + if (geometry.above) -gap else gap
    return Offset(x, y)
}

/** How long a dragged selection/handle holds in an edge zone before turning the page. */
internal const val EDGE_TURN_HOLD_MS = 580L

/**
 * Returns `-1` (turn backward), `+1` (turn forward), or `0` (stay) when a
 * dragged selection or handle sits near the top/bottom or leading/trailing
 * edge of [viewport]. Follows [rtl] for horizontal edges and clamps by
 * [activeHandle] so a Start handle won't push forward and an End handle won't
 * pull backward.
 */
internal fun edgeContinuationDirection(
    position: Offset,
    viewport: ReaderViewport,
    rtl: Boolean,
    edgePx: Float,
    activeHandle: SelectionHandle?,
    canTurnBackward: Boolean,
    canTurnForward: Boolean,
): Int {
    val left = viewport.left.toFloat()
    val top = viewport.top.toFloat()
    val right = left + viewport.screen.width.toFloat()
    val bottom = top + viewport.screen.height.toFloat()
    val raw = when {
        position.y < top + edgePx -> -1
        position.y > bottom - edgePx -> 1
        position.x < left + edgePx -> if (rtl) 1 else -1
        position.x > right - edgePx -> if (rtl) -1 else 1
        else -> 0
    }
    if (raw == 0) return 0
    if (activeHandle == SelectionHandle.Start && raw > 0) return 0
    if (activeHandle == SelectionHandle.End && raw < 0) return 0
    if (raw > 0 && !canTurnForward) return 0
    if (raw < 0 && !canTurnBackward) return 0
    return raw
}

/** The visible handle touch targets to keep out of the system's edge back gesture. */
internal fun selectionGestureExclusions(
    selection: ReaderSelection?,
    currentPage: ReaderPage?,
    viewport: ReaderViewport,
    gap: Float,
    targetRadius: Float,
): List<ReaderGestureRect> {
    if (selection == null || currentPage == null ||
        selection.generation != currentPage.generation ||
        selection.page != currentPage.page
    ) {
        return emptyList()
    }
    return listOf(selection.startHandle, selection.endHandle)
        .filter { it.visible }
        .map { geometry ->
            val center = selectionHandleCenter(geometry, viewport, gap)
            ReaderGestureRect(
                left = (center.x - targetRadius).roundToInt(),
                top = (center.y - targetRadius).roundToInt(),
                right = (center.x + targetRadius).roundToInt(),
                bottom = (center.y + targetRadius).roundToInt(),
            )
        }
}

/** The handle under [position] whose 48dp touch target contains it, if any. */
internal fun selectionHandleAt(
    selection: ReaderSelection,
    position: Offset,
    viewport: ReaderViewport,
    gap: Float,
    targetRadius: Float,
): SelectionHandle? {
    var best: SelectionHandle? = null
    var bestDistance = Float.MAX_VALUE
    for ((handle, geometry) in listOf(
        SelectionHandle.Start to selection.startHandle,
        SelectionHandle.End to selection.endHandle,
    )) {
        if (!geometry.visible) continue
        val center = selectionHandleCenter(geometry, viewport, gap)
        val distance = (position - center).getDistance()
        if (distance <= targetRadius && distance < bestDistance) {
            best = handle
            bestDistance = distance
        }
    }
    return best
}

/** Draws the selected line rectangles and its handles over the page. */
internal fun DrawScope.drawReaderSelection(
    selection: ReaderSelection,
    viewport: ReaderViewport,
    fill: Color,
    accent: Color,
    ring: Color,
    dotRadius: Float,
    gap: Float,
    strokeWidth: Float,
) {
    for (rect in selection.rects) {
        drawRect(
            color = fill,
            topLeft = Offset(viewport.left + rect.x.toFloat(), viewport.top + rect.y.toFloat()),
            size = Size(rect.width.toFloat(), rect.height.toFloat()),
        )
    }
    for (geometry in listOf(selection.startHandle, selection.endHandle)) {
        if (!geometry.visible) continue
        val center = selectionHandleCenter(geometry, viewport, gap)
        val anchor = Offset(viewport.left + geometry.anchorX + 0.5f, viewport.top + geometry.anchorY + 0.5f)
        drawLine(color = accent, start = anchor, end = center, strokeWidth = strokeWidth)
        drawCircle(color = ring, radius = dotRadius + strokeWidth, center = center)
        drawCircle(color = accent, radius = dotRadius, center = center)
    }
}

internal fun styleLabel(style: HighlightStyle): String = when (style) {
    HighlightStyle.Highlight -> "reader-highlight-style-highlight"
    HighlightStyle.Underline -> "reader-highlight-style-underline"
    HighlightStyle.Strikethrough -> "reader-highlight-style-strikethrough"
}

internal fun colorLabel(color: HighlightColor): String = when (color) {
    HighlightColor.Yellow -> "reader-highlight-color-yellow"
    HighlightColor.Orange -> "reader-highlight-color-orange"
    HighlightColor.Blue -> "reader-highlight-color-blue"
    HighlightColor.Pink -> "reader-highlight-color-pink"
    HighlightColor.Green -> "reader-highlight-color-green"
}

/** The selection and highlight menus over the page, kept inside the cutout bounds. */
@Composable
internal fun ReaderAnnotationOverlays(
    ui: ReaderAnnotationUi,
    viewport: ReaderViewport,
    currentPage: ReaderPage?,
    /** The book's pages, for a selection to go on to. */
    pages: Int,
    actions: ReaderActions,
) {
    // A selection's menu hides under a finger or another surface and is placed anew after it.
    val place = remember(ui.selectionMenu) { MenuPlace() }
    if (ui.noteEditor != null) return
    val selection = ui.selection
    if (ui.selectionMenu && selection != null &&
        currentPage != null &&
        selection.generation == currentPage.generation &&
        selection.page == currentPage.page
    ) {
        val density = LocalDensity.current
        val anchor = selectionAnchor(
            selection = selection,
            viewport = viewport,
            gap = with(density) { HANDLE_GAP.toPx() },
            dotRadius = with(density) { HANDLE_DOT_RADIUS.toPx() },
        )
        PositionedMenu(anchor = anchor, viewport = viewport, place = place) {
            if (ui.adjusting != null) {
                AdjustMenuContent(selection, pages, actions)
            } else {
                SelectionMenuContent(selection, pages, actions)
            }
        }
    }
    val highlightMenu = ui.highlightMenu
    if (highlightMenu != null) {
        val item = ui.annotations?.items?.firstOrNull { it.id == highlightMenu.id } ?: return
        val density = LocalDensity.current
        val halfLine = with(density) { 24.dp.toPx() }
        val x = (viewport.left + highlightMenu.anchorX).toFloat()
        val y = (viewport.top + highlightMenu.anchorY).toFloat()
        val anchor = MenuAnchor(x, y - halfLine, x, y + halfLine)
        PositionedMenu(anchor = anchor, viewport = viewport, place = remember(anchor) { MenuPlace() }) {
            HighlightMenuContent(item, actions)
        }
    }
}

private data class MenuAnchor(val left: Float, val top: Float, val right: Float, val bottom: Float)

private fun selectionAnchor(
    selection: ReaderSelection,
    viewport: ReaderViewport,
    gap: Float,
    dotRadius: Float,
): MenuAnchor {
    if (selection.rects.isEmpty()) {
        val centerX = viewport.left + viewport.screen.width / 2f
        val centerY = viewport.top + viewport.screen.height / 2f
        return MenuAnchor(centerX, centerY, centerX, centerY)
    }
    var left = Float.MAX_VALUE
    var top = Float.MAX_VALUE
    var right = Float.MIN_VALUE
    var bottom = Float.MIN_VALUE
    for (rect in selection.rects) {
        val x = viewport.left + rect.x.toFloat()
        val y = viewport.top + rect.y.toFloat()
        left = minOf(left, x)
        top = minOf(top, y)
        right = maxOf(right, x + rect.width)
        bottom = maxOf(bottom, y + rect.height)
    }
    for (handle in listOf(selection.startHandle, selection.endHandle)) {
        if (!handle.visible) continue
        val center = selectionHandleCenter(handle, viewport, gap)
        left = minOf(left, center.x - dotRadius)
        top = minOf(top, center.y - dotRadius)
        right = maxOf(right, center.x + dotRadius)
        bottom = maxOf(bottom, center.y + dotRadius)
    }
    return MenuAnchor(left, top, right, bottom)
}

/** Places [content] near [anchor] without covering it, clamped to the page area, and keeps it at [place]. */
@Composable
private fun PositionedMenu(
    anchor: MenuAnchor,
    viewport: ReaderViewport,
    place: MenuPlace,
    content: @Composable () -> Unit,
) {
    val gapPx = with(LocalDensity.current) { 8.dp.toPx() }
    val marginPx = with(LocalDensity.current) { 8.dp.toPx() }
    Layout(content = content, modifier = Modifier.fillMaxSize()) { measurables, constraints ->
        val left = viewport.left + marginPx
        val top = viewport.top + marginPx
        val right = constraints.maxWidth - viewport.right - marginPx
        val bottom = constraints.maxHeight - viewport.bottom - marginPx
        val maxWidth = (right - left).toInt().coerceAtLeast(0)
        val maxHeight = (bottom - top).toInt().coerceAtLeast(0)
        val placeable = measurables.first().measure(Constraints(maxWidth = maxWidth, maxHeight = maxHeight))
        val w = placeable.width.toFloat()
        val h = placeable.height.toFloat()
        val centerX = (anchor.left + anchor.right) / 2f
        val x = (place.left ?: (centerX - w / 2f)).coerceIn(left, max(left, right - w))
        val y = selectionMenuTop(anchor.top, anchor.bottom, h, top, bottom, gapPx, place.top)
        place.left = x
        place.top = y
        layout(constraints.maxWidth, constraints.maxHeight) {
            placeable.place(x.roundToInt(), y.roundToInt())
        }
    }
}

/** The surface of both selection menus: as wide as fits, so that it stays put while its buttons change. */
@Composable
private fun SelectionMenuSurface(content: @Composable ColumnScope.() -> Unit) {
    Surface(
        modifier = Modifier.widthIn(max = 420.dp).fillMaxWidth(),
        shape = Sizes.cardShape,
        // Untinted, so that the buttons' fill shows; the line parts it from a dark page.
        color = MaterialTheme.colorScheme.surface,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        shadowElevation = 6.dp,
    ) {
        Column(
            // Large text in a low window is taller than the page.
            modifier = Modifier.blockPointerInput().verticalScroll(rememberScrollState()).padding(6.dp),
            content = content,
        )
    }
}

/** The menu while a saved highlight's range is adjusted: change, cancel or save it. */
@Composable
private fun AdjustMenuContent(selection: ReaderSelection, pages: Int, actions: ReaderActions) {
    SelectionMenuSurface {
        Text(
            text = tr("reader-highlight-adjusting"),
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SelectionStrip(selection, pages, actions.onSelectionAdjust, Modifier.fillMaxWidth())
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            MenuTextButton(label = tr("common-cancel"), onClick = actions.onHighlightAdjustCancel)
            MenuTextButton(
                label = tr("reader-highlight-save-range"),
                enabled = selection.canSave,
                color = if (selection.canSave) MaterialTheme.colorScheme.primary else Color.Unspecified,
                onClick = actions.onHighlightAdjustSave,
            )
        }
    }
}

@Composable
private fun SelectionMenuContent(selection: ReaderSelection, pages: Int, actions: ReaderActions) {
    SelectionMenuSurface {
        SelectionActionRow(
            first = SelectionAction(tr("reader-selection-lookup"), VersoIcons.BookA, onClick = actions.onSelectionLookup),
            canSave = selection.canSave,
            onHighlight = actions.onSelectionHighlight,
            onHighlightHold = actions.onSelectionHighlightHold,
            onNote = actions.onSelectionNote,
            onCopy = actions.onSelectionCopy,
            onSearch = actions.onSelectionSearch,
            onShare = actions.onSelectionShare,
        )
        SelectionStrip(selection, pages, actions.onSelectionAdjust, Modifier.fillMaxWidth())
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HighlightMenuContent(item: AnnotationItem, actions: ReaderActions) {
    val colorLabels = HighlightColor.entries.associateWith { tr(colorLabel(it)) }
    Surface(
        shape = Sizes.cardShape,
        // Untinted like the selection menu: a tinted surface swallows the chips' fill.
        color = MaterialTheme.colorScheme.surface,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        shadowElevation = 6.dp,
    ) {
        Column(
            modifier = Modifier.blockPointerInput().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                HighlightStyle.entries.forEach { style ->
                    VersoFilterChip(tr(styleLabel(style)), selected = item.style == style) {
                        actions.onHighlightStyle(style)
                    }
                }
            }
            HighlightColorDots(
                selected = item.color,
                labels = { colorLabels.getValue(it) },
                onPick = actions.onHighlightColor,
            )
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(2.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                MenuTextButton(label = tr("reader-highlight-adjust"), onClick = actions.onHighlightAdjust)
                MenuTextButton(label = tr("reader-highlight-edit-note"), onClick = actions.onHighlightNote)
                MenuTextButton(label = tr("reader-action-copy"), onClick = actions.onHighlightCopy)
                MenuTextButton(label = tr("reader-action-share"), onClick = actions.onHighlightShare)
                MenuTextButton(
                    label = tr("reader-highlight-delete"),
                    color = MaterialTheme.colorScheme.error,
                    onClick = actions.onHighlightDelete,
                )
            }
        }
    }
}

@Composable
private fun MenuTextButton(
    label: String,
    onClick: () -> Unit,
    enabled: Boolean = true,
    color: Color = Color.Unspecified,
) {
    TextButton(
        onClick = onClick,
        enabled = enabled,
        shape = Sizes.controlShape,
        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
    ) {
        Text(
            text = label,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            color = if (color == Color.Unspecified) MaterialTheme.colorScheme.primary else color,
            style = MaterialTheme.typography.labelLarge,
        )
    }
}

/** The note editor over the page; its window keeps the field above the keyboard. */
@Composable
internal fun ReaderNoteEditorDialog(
    editor: ReaderNoteEditor,
    onTextChange: (String) -> Unit,
    onSave: () -> Unit,
    onCancel: () -> Unit,
) {
    val target = editor.target
    val excerpt = when (target) {
        is ReaderNoteTarget.NewHighlight -> target.quotation
        is ReaderNoteTarget.Existing -> target.quotation
    }
    val bookmark = (target as? ReaderNoteTarget.Existing)?.takeIf { it.kind == AnnotationKind.Bookmark }
    val title = when {
        bookmark == null -> tr("reader-note-title")
        editor.original.isBlank() -> tr("reader-bookmark-note-title")
        else -> tr("reader-bookmark-note-edit-title")
    }
    val meta = bookmark?.let { note ->
        listOfNotNull(
            note.page?.let { tr("reader-annotations-page", mapOf("page" to (it + 1).toString())) },
            note.chapter.takeIf(String::isNotBlank),
        ).joinToString(" " + tr("reader-annotations-separator") + " ")
    }
    // In a phone's landscape the keyboard leaves room for little more than the
    // field: it keeps two lines, with the buttons beside it. Decided by the
    // window, not by the keyboard, so the field isn't moved while it has focus.
    val short = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() } < 480.dp
    val field: @Composable (Modifier) -> Unit = { modifier ->
        OutlinedTextField(
            shape = Sizes.controlShape,
            value = editor.text,
            onValueChange = onTextChange,
            modifier = modifier,
            enabled = !editor.saving,
            label = { Text(tr("reader-note-placeholder")) },
            supportingText = if (editor.text.length * 10 >= editor.limit * 9) {
                {
                    Text(
                        tr(
                            "reader-note-counter",
                            mapOf("count" to editor.text.length.toString(), "limit" to editor.limit.toString()),
                        ),
                    )
                }
            } else {
                null
            },
            minLines = if (short) 1 else 3,
            maxLines = if (short) 2 else 6,
        )
    }
    val buttons: @Composable () -> Unit = {
        TextButton(onClick = onCancel, enabled = !editor.saving, shape = Sizes.controlShape) { Text(tr("common-cancel")) }
        Button(onClick = onSave, enabled = !editor.saving, shape = Sizes.controlShape) { Text(tr("common-done")) }
    }
    val error: @Composable () -> Unit = {
        editor.error?.let { message ->
            val spec = readerMessageSpec(message)
            Text(
                text = if (spec.args.isEmpty()) tr(spec.id) else tr(spec.id, spec.args),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
            )
        }
    }
    Dialog(
        onDismissRequest = onCancel,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        DialogMotion()
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.32f))
                .imePadding()
                .padding(horizontal = 24.dp, vertical = if (short) 8.dp else 24.dp),
            contentAlignment = Alignment.Center,
        ) {
            Surface(
                modifier = Modifier.widthIn(max = if (short) 720.dp else 560.dp).fillMaxWidth(),
                shape = Sizes.cardShape,
                color = MaterialTheme.colorScheme.surface,
                tonalElevation = 3.dp,
                shadowElevation = 8.dp,
            ) {
                if (short) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .verticalScroll(rememberScrollState())
                            .padding(horizontal = 16.dp, vertical = 8.dp),
                    ) {
                        error()
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            field(Modifier.weight(1f))
                            buttons()
                        }
                    }
                    return@Surface
                }
                Column(
                    modifier = Modifier.fillMaxWidth().padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(title, style = MaterialTheme.typography.titleLarge)
                    if (meta != null && meta.isNotEmpty()) {
                        Text(
                            text = meta,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    if (excerpt.isNotBlank()) {
                        Text(
                            text = excerpt,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 3,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    field(Modifier.fillMaxWidth())
                    error()
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        buttons()
                    }
                }
            }
        }
    }
}
