package app.versoreader.shared.reader

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.design.DropdownMenuItem
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.highlightSwatch
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons

private enum class AnnotationFilter { All, Highlights, Bookmarks }

/** The highlights and bookmarks tab of the contents sheet. */
@Composable
internal fun AnnotationsTabContent(
    ui: ReaderAnnotationUi,
    /** The list's place, held by the sheet so picking the other tab doesn't drop it. */
    listState: LazyListState,
    onSelect: (AnnotationItem) -> Unit,
    onEditNote: (AnnotationItem) -> Unit,
    onShare: (AnnotationItem) -> Unit,
    onDelete: (AnnotationItem) -> Unit,
) {
    val snapshot = ui.annotations
    Column(modifier = Modifier.fillMaxWidth()) {
        if (ui.exportFailed) {
            val spec = readerMessageSpec(ReaderMessage.ExportFailed)
            Text(
                text = if (spec.args.isEmpty()) tr(spec.id) else tr(spec.id, spec.args),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(bottom = Space.s),
            )
        }
        if (ui.annotationsLoadFailed && (snapshot == null || !snapshot.ready)) {
            Text(
                text = tr("reader-annotations-load-failed"),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = Space.xl),
            )
            return@Column
        }
        if (snapshot == null || !snapshot.ready) {
            Text(
                text = tr("reader-annotations-loading"),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(bottom = Space.s),
            )
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth().padding(bottom = Space.s))
            return@Column
        }
        if (snapshot.resolving) {
            Text(
                text = tr("reader-annotations-resolving"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(bottom = Space.xs),
            )
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth().padding(bottom = Space.s))
        }
        if (snapshot.items.isEmpty()) {
            Text(
                text = tr("reader-annotations-empty"),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = Space.xl),
            )
            return@Column
        }
        var filter by remember { mutableStateOf(AnnotationFilter.All) }
        Row(
            modifier = Modifier.fillMaxWidth().padding(bottom = Space.s),
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            FilterChip(
                shape = Layout.controlShape,
                modifier = Modifier.heightIn(min = Layout.controlHeight),
                selected = filter == AnnotationFilter.All,
                onClick = { filter = AnnotationFilter.All },
                label = { Text(tr("reader-annotations-filter-all"), maxLines = 1) },
            )
            FilterChip(
                shape = Layout.controlShape,
                modifier = Modifier.heightIn(min = Layout.controlHeight),
                selected = filter == AnnotationFilter.Highlights,
                onClick = { filter = AnnotationFilter.Highlights },
                label = { Text(tr("reader-annotations-filter-highlights"), maxLines = 1) },
            )
            FilterChip(
                shape = Layout.controlShape,
                modifier = Modifier.heightIn(min = Layout.controlHeight),
                selected = filter == AnnotationFilter.Bookmarks,
                onClick = { filter = AnnotationFilter.Bookmarks },
                label = { Text(tr("reader-annotations-filter-bookmarks"), maxLines = 1) },
            )
        }
        val visible = when (filter) {
            AnnotationFilter.All -> snapshot.items
            AnnotationFilter.Highlights -> snapshot.items.filter { it.kind == AnnotationKind.Highlight }
            AnnotationFilter.Bookmarks -> snapshot.items.filter { it.kind == AnnotationKind.Bookmark }
        }
        if (visible.isEmpty()) {
            val message = when (filter) {
                AnnotationFilter.All -> "reader-annotations-empty"
                AnnotationFilter.Highlights -> "reader-annotations-empty-highlights"
                AnnotationFilter.Bookmarks -> "reader-annotations-empty-bookmarks"
            }
            Text(
                text = tr(message),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = Space.xl),
            )
            return@Column
        }
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxWidth().heightIn(max = 480.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            items(visible, key = { it.id }) { item ->
                AnnotationRow(
                    item = item,
                    onSelect = onSelect,
                    onEditNote = onEditNote,
                    onShare = onShare,
                    onDelete = onDelete,
                )
            }
        }
    }
}

@Composable
private fun AnnotationRow(
    item: AnnotationItem,
    onSelect: (AnnotationItem) -> Unit,
    onEditNote: (AnnotationItem) -> Unit,
    onShare: (AnnotationItem) -> Unit,
    onDelete: (AnnotationItem) -> Unit,
) {
    var menuOpen by remember { mutableStateOf(false) }
    // The footer's numbering names the entry's pages; the raw screen pages
    // stand in only when the numbering can't (an unresolved entry).
    val pageLabel: String? = when {
        item.pageLabel != null && item.lastPageLabel != null ->
            tr(
                "reader-annotations-page-range",
                mapOf("from" to item.pageLabel, "to" to item.lastPageLabel),
            )
        item.pageLabel != null -> tr("reader-annotations-page", mapOf("page" to item.pageLabel))
        item.page != null -> {
            val page = item.page
            val last = item.lastPage
            if (last != null && last > page) {
                tr(
                    "reader-annotations-page-range",
                    mapOf("from" to (page + 1).toString(), "to" to (last + 1).toString()),
                )
            } else {
                tr("reader-annotations-page", mapOf("page" to (page + 1).toString()))
            }
        }
        else -> null
    }
    val meta = listOfNotNull(
        item.chapter.takeIf { it.isNotBlank() },
        pageLabel,
        item.created.takeIf { it.isNotBlank() },
    ).joinToString(" " + tr("reader-annotations-separator") + " ")
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(Layout.itemShape)
            .clickable { onSelect(item) }
            .padding(start = Space.xs, end = 2.dp, top = Space.s, bottom = Space.s),
        verticalAlignment = Alignment.Top,
    ) {
        Box(modifier = Modifier.width(30.dp).padding(top = 2.dp), contentAlignment = Alignment.TopCenter) {
            AnnotationCue(item)
        }
        Column(modifier = Modifier.weight(1f)) {
            if (item.quotation.isNotBlank()) {
                Text(
                    text = item.quotation,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 4,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            val note = item.note
            if (!note.isNullOrBlank()) {
                Spacer(Modifier.size(Space.xs))
                Text(
                    text = note,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (meta.isNotEmpty()) {
                Spacer(Modifier.size(Space.xs))
                Text(
                    text = meta,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Box {
            IconButton(onClick = { menuOpen = true }, modifier = Modifier.size(40.dp)) {
                Icon(
                    VersoIcons.MoreVert,
                    contentDescription = tr("reader-annotations-actions"),
                )
            }
            DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                DropdownMenuItem(
                    text = { Text(tr("reader-highlight-edit-note")) },
                    onClick = {
                        menuOpen = false
                        onEditNote(item)
                    },
                )
                DropdownMenuItem(
                    text = { Text(tr("reader-action-share")) },
                    onClick = {
                        menuOpen = false
                        onShare(item)
                    },
                )
                DropdownMenuItem(
                    text = { Text(tr("reader-highlight-delete")) },
                    onClick = {
                        menuOpen = false
                        onDelete(item)
                    },
                )
            }
        }
    }
}

@Composable
private fun AnnotationCue(item: AnnotationItem) {
    when (item.kind) {
        AnnotationKind.Bookmark -> Icon(
            VersoIcons.Bookmark,
            contentDescription = tr("reader-annotations-bookmark"),
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier.size(22.dp),
        )
        AnnotationKind.Highlight -> {
            val cue = tr(
                "reader-annotations-cue",
                mapOf(
                    "style" to tr(styleLabel(item.style)),
                    "color" to tr(colorLabel(item.color)),
                ),
            )
            val swatch = highlightSwatch(item.color)
            Canvas(
                modifier = Modifier
                    .size(22.dp)
                    .semantics { contentDescription = cue },
            ) {
                val w = size.width
                val h = size.height
                val corner = CornerRadius(w * 0.25f, h * 0.25f)
                when (item.style) {
                    HighlightStyle.Highlight -> drawRoundRect(
                        color = swatch,
                        cornerRadius = corner,
                        size = Size(w, h),
                    )
                    HighlightStyle.Underline -> {
                        drawRoundRect(
                            color = swatch.copy(alpha = 0.25f),
                            cornerRadius = corner,
                            size = Size(w, h),
                        )
                        drawLine(
                            color = swatch,
                            start = Offset(w * 0.12f, h * 0.82f),
                            end = Offset(w * 0.88f, h * 0.82f),
                            strokeWidth = h * 0.14f,
                            cap = StrokeCap.Round,
                        )
                    }
                    HighlightStyle.Strikethrough -> {
                        drawRoundRect(
                            color = swatch.copy(alpha = 0.25f),
                            cornerRadius = corner,
                            size = Size(w, h),
                        )
                        drawLine(
                            color = swatch,
                            start = Offset(w * 0.12f, h * 0.5f),
                            end = Offset(w * 0.88f, h * 0.5f),
                            strokeWidth = h * 0.14f,
                            cap = StrokeCap.Round,
                        )
                    }
                }
            }
        }
    }
}
