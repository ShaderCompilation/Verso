package app.versoreader.shared.library

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.remember
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.BookDetails
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookLink
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.design.AlertDialog
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.versoControlBounds
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.VersoSection
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.stats.date
import coil3.ImageLoader

internal enum class DetailsLinkKind { Author, Series, Folder }

internal data class DetailsGroupLink(
    val kind: DetailsLinkKind,
    val label: String,
    val browse: LibraryBrowse,
    val path: List<LibrarySegment>,
)

/** The synopsis text when the book has one; empty markup is left out. */
internal fun detailsSynopsis(details: BookDetails?): String? =
    details?.synopsis?.trim()?.takeIf { it.isNotEmpty() }

/** Genres that have a real Library group the details chip can open. */
internal fun detailsGenres(details: BookDetails?): List<BookLink> =
    details?.genres.orEmpty().filter { it.key.isNotBlank() && it.name.isNotBlank() }

/** Metadata links from Book Details into Library groups, omitting missing values. */
internal fun detailsGroupLinks(book: BookItem, details: BookDetails): List<DetailsGroupLink> = buildList {
    details.authors.forEach { author ->
        if (author.key.isNotBlank() && author.name.isNotBlank()) {
            add(
                DetailsGroupLink(
                    kind = DetailsLinkKind.Author,
                    label = author.name,
                    browse = LibraryBrowse.Authors,
                    path = listOf(LibrarySegment(author.key, author.name)),
                ),
            )
        }
    }
    details.series?.takeIf { it.key.isNotBlank() && it.name.isNotBlank() }?.let { series ->
        add(
            DetailsGroupLink(
                kind = DetailsLinkKind.Series,
                label = series.name,
                browse = LibraryBrowse.Series,
                path = listOf(LibrarySegment(series.key, series.name)),
            ),
        )
    }
    details.folder?.let { folder ->
        val segments = folder.segments
            .filter { it.key.isNotBlank() && it.name.isNotBlank() }
            .map { LibrarySegment(it.key, it.name) }
        add(
            DetailsGroupLink(
                kind = DetailsLinkKind.Folder,
                label = folder.name,
                browse = LibraryBrowse.Folders,
                path = segments,
            ),
        )
    }
}

/** A file size in MB with one decimal place, without the unit. */
internal fun fileSizeNumber(bytes: Long): String {
    val tenths = (bytes.coerceAtLeast(0) * 10 + 524_288) / 1_048_576
    return "${tenths / 10}.${tenths % 10}"
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BookDetailsScreen(
    book: BookItem,
    details: BookDetails?,
    loading: Boolean,
    imageLoader: ImageLoader,
    onBack: () -> Unit,
    onRead: () -> Unit,
    onDelete: () -> Unit,
    onMarkFinished: (Boolean) -> Unit,
    onOpenGroup: (LibraryBrowse, List<LibrarySegment>) -> Unit = { _, _ -> },
    onMoreActions: (() -> Unit)? = null,
    /** Opens the book's saved passages in Notes. */
    onNotes: () -> Unit = {},
    /** Opens the book's reading statistics page. */
    onStatistics: () -> Unit = {},
) {
    var confirmDelete by rememberSaveable(book.id) { mutableStateOf(false) }
    var synopsisExpanded by rememberSaveable(book.id) { mutableStateOf(false) }
    val strings = LocalStrings.current
    val screenHeight = LocalWindowInfo.current.containerDpSize.height
    val headerHeight = (screenHeight * 0.09f).coerceIn(60.dp, 80.dp)
    val status = details?.status ?: book.status
    val finished = details?.finished ?: (book.status == BookStatus.Finished)
    val own = details?.progress ?: book.progress
    val progress = if (finished) own else shownProgress(book.id, own)
    val percent = ((progress + 50) / 100).coerceIn(0, 100)
    val synopsis = detailsSynopsis(details)
    val longSynopsis = synopsis != null && synopsis.length > 150
    val genres = detailsGenres(details)
    val links = details?.let { detailsGroupLinks(book, it) }.orEmpty()
    val readLabel = if (progress > 0) {
        tr("book-details-resume", mapOf("percent" to percent.toString()))
    } else {
        tr("home-start-reading")
    }
    Scaffold(contentWindowInsets = WindowInsets(0, 0, 0, 0)) { padding ->
        BoxWithConstraints(
            modifier = Modifier.fillMaxSize().padding(padding).statusBarsPadding(),
        ) {
            val gutter = Layout.gutter(maxWidth)
            Column(
                modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                    .padding(bottom = Space.xl),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().height(headerHeight)
                        .padding(start = (gutter - 10.dp).coerceAtLeast(0.dp), end = gutter),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = onBack) {
                        Icon(DesignIcons.Back, contentDescription = tr("library-back"))
                    }
                    Text(
                        text = tr("book-details-title"),
                        modifier = Modifier.weight(1f),
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (onMoreActions != null) {
                        IconButton(onClick = onMoreActions) {
                            Icon(
                                imageVector = DesignIcons.More,
                                contentDescription = tr("book-actions-for", mapOf("title" to book.title)),
                            )
                        }
                    }
                }
                Column(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = gutter),
                    verticalArrangement = Arrangement.spacedBy(Space.s),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(top = Space.xs),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(Space.l),
                    ) {
                        BookCover(
                            coverKey = book.coverKey,
                            title = book.title,
                            imageLoader = imageLoader,
                            modifier = Modifier.width(112.dp).aspectRatio(2f / 3f),
                        )
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(Space.s),
                        ) {
                            Text(
                                text = book.title,
                                style = MaterialTheme.typography.headlineSmall,
                                fontWeight = FontWeight.Bold,
                            )
                            Text(
                                text = book.authors.ifBlank { tr("book-author-unknown") },
                                style = MaterialTheme.typography.bodyLarge,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(
                                text = statusLine(status, progress, finished, percent),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.primary,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }
                    VersoButton(label = readLabel, onClick = onRead)
                    if (details == null && loading) {
                        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator()
                        }
                    }
                    if (synopsis != null) {
                        VersoSection(tr("book-details-synopsis"))
                        Text(
                            text = synopsis,
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = if (longSynopsis && !synopsisExpanded) 3 else Int.MAX_VALUE,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (longSynopsis) {
                            val expandedLabel = tr("book-details-show-less")
                            val collapsedLabel = tr("book-details-show-more")
                            TextButton(
                                onClick = { synopsisExpanded = !synopsisExpanded },
                                shape = Layout.controlShape,
                                modifier = Modifier.semantics {
                                    stateDescription = if (synopsisExpanded) expandedLabel else collapsedLabel
                                },
                                contentPadding = PaddingValues(horizontal = 0.dp),
                            ) {
                                Text(
                                    text = if (synopsisExpanded) expandedLabel else collapsedLabel,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                    if (genres.isNotEmpty()) {
                        VersoSection(tr("book-details-genres"))
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(Space.s),
                            verticalArrangement = Arrangement.spacedBy(Space.s),
                        ) {
                            genres.forEach { genre ->
                                val source = remember { MutableInteractionSource() }
                                Box(
                                    modifier = Modifier.heightIn(min = Layout.touchTarget)
                                        .clickable(source, indication = null, role = Role.Button) {
                                            onOpenGroup(
                                                LibraryBrowse.Genres,
                                                listOf(LibrarySegment(genre.key, genre.name)),
                                            )
                                        }
                                        .versoControlBounds(source)
                                        .background(MaterialTheme.colorScheme.primaryContainer)
                                        .padding(horizontal = Space.l, vertical = Space.s),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        text = genre.name,
                                        color = MaterialTheme.colorScheme.primary,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                }
                            }
                        }
                    }
                    if (links.isNotEmpty()) {
                        VersoSection(tr("book-details-in-library"))
                        links.forEach { link ->
                            val title = when (link.kind) {
                                DetailsLinkKind.Author -> link.label
                                DetailsLinkKind.Series -> if (book.seriesNumber.isNotBlank() && link.label.isNotBlank()) {
                                    tr(
                                        "book-series-number",
                                        mapOf("series" to link.label, "number" to book.seriesNumber),
                                    )
                                } else {
                                    link.label
                                }
                                DetailsLinkKind.Folder -> link.label.ifBlank { tr("book-details-folder-top") }
                            }
                            val hint = when (link.kind) {
                                DetailsLinkKind.Author -> tr("book-details-author-hint")
                                DetailsLinkKind.Series -> tr("book-details-series-hint")
                                DetailsLinkKind.Folder -> tr("book-details-folder-hint")
                            }
                            DetailsLinkRow(
                                hint = hint,
                                title = title,
                                onClick = { onOpenGroup(link.browse, link.path) },
                            )
                        }
                    }
                    DetailsActionRow(label = tr("home-stats-title"), onClick = onStatistics)
                    DetailsNotesRow(count = details?.annotations ?: 0, onClick = onNotes)
                    if (details != null) {
                        val nameLabel = tr("book-details-name")
                        val formatLabel = tr("book-details-label-format")
                        val languageLabel = tr("book-details-label-language")
                        val addedLabel = tr("book-details-label-added")
                        val fileName = details.fileName.takeIf { it.isNotBlank() }
                        val size = details.fileSize.takeIf { it > 0 }
                        val formatValue = when {
                            book.format.isNotBlank() && size != null -> tr(
                                "book-details-format-size",
                                mapOf("format" to book.format, "size" to fileSizeNumber(size)),
                            )
                            book.format.isNotBlank() -> book.format
                            size != null -> tr("book-details-size", mapOf("size" to fileSizeNumber(size)))
                            else -> null
                        }
                        val language = details.language.trim().takeIf { it.isNotEmpty() }
                        val added = details.addedDay.trim().takeIf { it.isNotEmpty() }?.let { strings.date(it) }
                        if (fileName != null || formatValue != null || language != null || added != null) {
                            VersoSection(tr("book-details-file"))
                            fileName?.let { DetailsFactRow(nameLabel, it) }
                            formatValue?.let { DetailsFactRow(formatLabel, it) }
                            language?.let { DetailsFactRow(languageLabel, it) }
                            added?.let { DetailsFactRow(addedLabel, it) }
                        }
                    }
                    if (details != null) {
                        Spacer(Modifier.height(Space.xs))
                        VersoButton(
                            label = tr(
                                if (finished) "library-action-mark-unfinished" else "library-action-mark-finished",
                            ),
                            secondary = true,
                            onClick = { onMarkFinished(!finished) },
                        )
                    }
                    if (!(details?.book ?: book).linked) {
                        Spacer(Modifier.height(Space.xs))
                        VersoButton(
                            label = tr("library-action-delete"),
                            secondary = true,
                            icon = DesignIcons.Trash,
                            onClick = { confirmDelete = true },
                        )
                    }
                }
            }
        }
    }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text(tr("library-delete-book-title")) },
            text = { Text(tr("library-delete-book-body", mapOf("title" to isolateBidi(book.title)))) },
            confirmButton = {
                TextButton(
                    shape = Layout.controlShape,
                    onClick = {
                        confirmDelete = false
                        onDelete()
                    },
                ) {
                    Text(tr("library-action-delete"))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmDelete = false }, shape = Layout.controlShape) {
                    Text(tr("common-cancel"))
                }
            },
        )
    }
}

/** The row into the book's saved passages, with how many it has. */
@Composable
private fun DetailsNotesRow(count: Int, onClick: () -> Unit) {
    DetailsActionRow(
        label = if (count > 0) {
            tr("book-details-notes-count", mapOf("count" to count.toString()))
        } else {
            tr("book-details-notes")
        },
        onClick = onClick,
    )
}

/** A single-line row that opens another surface, with a chevron. */
@Composable
private fun DetailsActionRow(label: String, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(false))
            .clickable(role = Role.Button, onClick = onClick).padding(vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyLarge,
            modifier = Modifier.weight(1f),
        )
        Icon(
            imageVector = DesignIcons.Next,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
        )
    }
}

@Composable
private fun DetailsLinkRow(hint: String, title: String, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(true))
            .clickable(role = Role.Button, onClick = onClick).padding(vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = hint,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge,
            )
        }
        Icon(
            imageVector = DesignIcons.Next,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
        )
    }
}

@Composable
private fun DetailsFactRow(label: String, value: String) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(vertical = Space.s),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = value,
            style = MaterialTheme.typography.bodyLarge,
        )
    }
}

@Composable
private fun statusLine(status: BookStatus, progress: Int, finished: Boolean, percent: Int): String {
    val label = statusLabel(status)
    return if (!finished && progress > 0) {
        tr("book-details-status-progress", mapOf("status" to label, "percent" to percent.toString()))
    } else {
        label
    }
}

@Composable
private fun statusLabel(status: BookStatus): String = tr(
    when (status) {
        BookStatus.Reading -> "book-status-reading"
        BookStatus.Unread -> "book-status-unread"
        BookStatus.Finished -> "book-status-finished"
        BookStatus.DidNotFinish -> "book-status-did-not-finish"
    },
)
