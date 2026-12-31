package app.versoreader.shared.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalPageShown
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.NoteEntry
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesBookLine
import app.versoreader.shared.core.NotesBookSort
import app.versoreader.shared.core.NotesCounts
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesShow
import app.versoreader.shared.core.NotesSort
import app.versoreader.shared.covers.AudioBadge
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.covers.CoverSlot
import app.versoreader.shared.design.Button
import app.versoreader.shared.design.DropdownMenuItem
import app.versoreader.shared.design.HighlightColorDots
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.versoControlBounds
import app.versoreader.shared.design.versoControlFill
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.design.VersoFilterChip
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.VersoScreenHeader
import app.versoreader.shared.design.VersoSwap
import app.versoreader.shared.design.highlightLine
import app.versoreader.shared.design.highlightSwatch
import app.versoreader.shared.design.readingFont
import app.versoreader.shared.design.shortDate
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.reader.colorLabel
import app.versoreader.shared.reader.styleLabel
import coil3.ImageLoader
import kotlinx.coroutines.flow.distinctUntilChanged

/** How an audio bookmark reads, "14:22 · Ch. 3"; null for a passage. The chapter is the file's own text. */
internal val NoteEntry.audioLabel: String?
    get() = audio?.let { place ->
        listOfNotNull(place.time, safeDisplayName(chapter).takeIf { it.isNotBlank() }?.let(::isolateBidi))
            .joinToString(" · ")
    }

/** What copying or sharing an entry gives: a passage, or an audio bookmark's place and what was spoken there. */
internal val NoteEntry.plainText: String
    get() = listOfNotNull(audioLabel, quotation.takeIf { it.isNotBlank() }).joinToString("\n")

/** What the Notes screens ask of their view model. */
class NotesActions(
    val onTab: (NotesTab) -> Unit,
    val onToggleSearch: () -> Unit,
    val onQuery: (String) -> Unit,
    val onShow: (NotesShow) -> Unit,
    val onColor: (HighlightColor?) -> Unit,
    val onSort: (NotesSort) -> Unit,
    val onBooksSort: (NotesBookSort) -> Unit,
    val onClearFilters: () -> Unit,
    val onOpenBook: (NotesBook) -> Unit,
    /** Opens the reader at the entry's passage (or says why it can't). */
    val onJump: (NoteEntry) -> Unit,
    val capNote: (String) -> String,
    val onEditNote: (String, NoteEntry) -> Unit,
    val onCloseNote: () -> Unit,
    val onSetNote: (NoteEntry, String?) -> Unit,
    /** A null style or colour is one the user didn't touch. */
    val onSetStyle: (NoteEntry, HighlightStyle?, HighlightColor?) -> Unit,
    val onRemove: (NoteEntry) -> Unit,
    val onCopy: (NoteEntry) -> Unit,
    val onShare: (NoteEntry) -> Unit,
    val onCloseScoped: () -> Unit,
    val onScopedToggleSearch: () -> Unit,
    val onScopedQuery: (String) -> Unit,
    val onScopedShow: (NotesShow) -> Unit,
    val onScopedColor: (HighlightColor?) -> Unit,
    val onScopedSort: (NotesSort) -> Unit,
    val onScopedClearFilters: () -> Unit,
    val onLoadMoreEntries: () -> Unit,
    val onLoadMoreBooks: () -> Unit,
    val onLoadMoreScoped: () -> Unit,
    val onRetry: () -> Unit,
    val onShown: () -> Unit,
    val onScopedShown: () -> Unit,
    val onBrowseLibrary: () -> Unit,
    /** Opens the export preview for the shown list (the All tab or a scoped book). */
    val onExport: () -> Unit,
    val onExportFormat: (NotesExportFormat) -> Unit,
    val onExportClose: () -> Unit,
    val onExportCopy: () -> Unit,
    val onExportShare: () -> Unit,
    val onExportSave: () -> Unit,
)

/** The Notes tab: every saved passage, or the books that have them. */
@Composable
fun NotesScreen(
    state: NotesUiState,
    imageLoader: ImageLoader,
    actions: NotesActions,
    savedPosition: (String) -> NotesPosition = { NotesPosition() },
    onPositionChange: (String, NotesPosition) -> Unit = { _, _ -> },
) {
    val shown = LocalPageShown.current
    // The first list loads as soon as the page is built, so that it doesn't slide in blank.
    val loaded = when (state.tab) {
        NotesTab.All -> state.entries.loaded
        NotesTab.Books -> state.books.loaded
    }
    LaunchedEffect(state.tab, shown) { if (shown || !loaded) actions.onShown() }
    Scaffold(modifier = Modifier.imePadding(), contentWindowInsets = WindowInsets(0, 0, 0, 0)) { padding ->
        BoxWithConstraints(modifier = Modifier.fillMaxSize().padding(padding).statusBarsPadding()) {
            val gutter = Layout.gutter(maxWidth)
            Column(modifier = Modifier.fillMaxSize()) {
                NotesHeader(state.searchOpen, actions, canExport = state.entries.entries.isNotEmpty())
                VersoSwap(target = state.searchOpen, modifier = Modifier.fillMaxWidth()) { open ->
                    if (open) {
                        NotesSearchField(
                            query = state.query,
                            placeholder = tr("notes-search-placeholder"),
                            onQuery = actions.onQuery,
                            onClose = actions.onToggleSearch,
                            gutter = gutter,
                        )
                    }
                }
                NotesTabBar(state, actions, gutter)
                VersoSwap(target = state.tab, modifier = Modifier.fillMaxSize()) { tab ->
                    if (tab == NotesTab.All) {
                        Column(modifier = Modifier.fillMaxSize()) {
                            NotesFilterRow(
                                show = state.show,
                                color = state.color,
                                onShow = actions.onShow,
                                onColor = actions.onColor,
                                gutter = gutter,
                            )
                            EntriesList(
                                list = state.entries,
                                scoped = false,
                                covers = state.covers,
                                imageLoader = imageLoader,
                                viewKey = "notes:all",
                                emptyFiltered = state.show != NotesShow.All || state.color != null || state.query.isNotBlank(),
                                savedPosition = savedPosition,
                                onPositionChange = onPositionChange,
                                onLoadMore = actions.onLoadMoreEntries,
                                onRetry = actions.onRetry,
                                onClearFilters = actions.onClearFilters,
                                onBrowseLibrary = actions.onBrowseLibrary,
                                gutter = gutter,
                                actions = actions,
                                editing = state.editing,
                            )
                        }
                    } else {
                        BooksList(
                            list = state.books,
                            covers = state.covers,
                            imageLoader = imageLoader,
                            searched = state.query.isNotBlank(),
                            viewKey = "notes:books",
                            savedPosition = savedPosition,
                            onPositionChange = onPositionChange,
                            onOpenBook = actions.onOpenBook,
                            onLoadMore = actions.onLoadMoreBooks,
                            onRetry = actions.onRetry,
                            gutter = gutter,
                        )
                    }
                }
            }
        }
        if (state.export.open) NotesExportSheet(state.export, actions)
    }
}

/** One book's saved passages, pushed over the Notes tab. */
@Composable
fun ScopedNotesScreen(
    scoped: ScopedNotes,
    export: NotesExportState,
    imageLoader: ImageLoader,
    actions: NotesActions,
    editing: NotesEditing? = null,
    savedPosition: (String) -> NotesPosition = { NotesPosition() },
    onPositionChange: (String, NotesPosition) -> Unit = { _, _ -> },
    /** The Mini-Player, which a tapped audio bookmark brings up. */
    bottomBar: @Composable () -> Unit = {},
) {
    LaunchedEffect(scoped.scope) { actions.onScopedShown() }
    Scaffold(
        modifier = Modifier.imePadding(),
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
        bottomBar = bottomBar,
    ) { padding ->
        BoxWithConstraints(modifier = Modifier.fillMaxSize().padding(padding).statusBarsPadding()) {
            val gutter = Layout.gutter(maxWidth)
            Column(modifier = Modifier.fillMaxSize()) {
                ScopedHeader(scoped, actions, canExport = scoped.entries.entries.isNotEmpty())
                ScopedStateLine(scoped.book, gutter)
                VersoSwap(target = scoped.searchOpen, modifier = Modifier.fillMaxWidth()) { open ->
                    if (open) {
                        NotesSearchField(
                            query = scoped.query,
                            placeholder = tr("notes-search-scoped-placeholder"),
                            onQuery = actions.onScopedQuery,
                            onClose = actions.onScopedToggleSearch,
                            gutter = gutter,
                        )
                    }
                }
                ScopedBar(scoped, actions, gutter)
                NotesFilterRow(
                    show = scoped.show,
                    color = scoped.color,
                    onShow = actions.onScopedShow,
                    onColor = actions.onScopedColor,
                    gutter = gutter,
                )
                EntriesList(
                    list = scoped.entries,
                    scoped = true,
                    covers = emptyMap(),
                    imageLoader = imageLoader,
                    viewKey = "notes:book:" + scoped.scope.toString(),
                    emptyFiltered = scoped.show != NotesShow.All || scoped.color != null || scoped.query.isNotBlank(),
                    savedPosition = savedPosition,
                    onPositionChange = onPositionChange,
                    onLoadMore = actions.onLoadMoreScoped,
                    onRetry = actions.onRetry,
                    onClearFilters = actions.onScopedClearFilters,
                    onBrowseLibrary = null,
                    gutter = gutter,
                    actions = actions,
                    editing = editing,
                )
            }
        }
        if (export.open) NotesExportSheet(export, actions)
    }
}

@Composable
private fun NotesHeader(searchOpen: Boolean, actions: NotesActions, canExport: Boolean) {
    VersoScreenHeader(title = tr("nav-notes")) {
        IconButton(onClick = actions.onToggleSearch) {
            Icon(
                imageVector = if (searchOpen) DesignIcons.Close else DesignIcons.Search,
                contentDescription = tr(if (searchOpen) "notes-search-close" else "notes-search"),
            )
        }
        if (canExport) {
            IconButton(onClick = actions.onExport) {
                Icon(DesignIcons.Upload, contentDescription = tr("notes-export"))
            }
        }
    }
}

/** Why the scoped book's entries can't be opened, when its file is gone. */
@Composable
private fun ScopedStateLine(book: NotesBook?, gutter: Dp) {
    val state = when {
        book == null -> null
        book.removed -> "notes-removed-from-library"
        !book.available -> "notes-unavailable"
        else -> null
    } ?: return
    Text(
        text = tr(state),
        style = MaterialTheme.typography.labelMedium,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = gutter, vertical = 2.dp),
    )
}

@Composable
private fun ScopedHeader(scoped: ScopedNotes, actions: NotesActions, canExport: Boolean) {
    VersoScreenHeader(
        title = scoped.book?.title?.takeIf { it.isNotBlank() } ?: tr("nav-notes"),
        backLabel = tr("library-back"),
        onBack = actions.onCloseScoped,
        titleStyle = MaterialTheme.typography.headlineSmall,
    ) {
        IconButton(onClick = actions.onScopedToggleSearch) {
            Icon(
                imageVector = if (scoped.searchOpen) DesignIcons.Close else DesignIcons.Search,
                contentDescription = tr(if (scoped.searchOpen) "notes-search-close" else "notes-search"),
            )
        }
        if (canExport) {
            IconButton(onClick = actions.onExport) {
                Icon(DesignIcons.Upload, contentDescription = tr("notes-export"))
            }
        }
    }
}

/**
 * The export preview, as the prototype's sheet has it: the format, the file it makes and how
 * many entries it holds, the text itself, and Save, Share and Copy all.
 */
@Composable
private fun NotesExportSheet(export: NotesExportState, actions: NotesActions) {
    val ready = !export.loading && !export.failed && export.export.text.isNotEmpty()
    VersoSheet(
        title = tr("notes-export"),
        closeLabel = tr("common-close"),
        onDismiss = actions.onExportClose,
        footer = {
            VersoButton(label = tr("notes-export-save"), enabled = ready, onClick = actions.onExportSave)
            VersoButton(
                label = tr("notes-export-share"),
                secondary = true,
                enabled = ready,
                onClick = actions.onExportShare,
            )
            VersoButton(
                label = tr("notes-export-copy"),
                secondary = true,
                enabled = ready,
                onClick = actions.onExportCopy,
            )
        },
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().height(IntrinsicSize.Min).selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            ExportFormatButton(
                label = tr("notes-export-markdown"),
                selected = export.format == NotesExportFormat.Markdown,
                modifier = Modifier.weight(1f),
            ) {
                actions.onExportFormat(NotesExportFormat.Markdown)
            }
            ExportFormatButton(
                label = tr("notes-export-text"),
                selected = export.format == NotesExportFormat.Text,
                modifier = Modifier.weight(1f),
            ) {
                actions.onExportFormat(NotesExportFormat.Text)
            }
        }
        if (export.export.total > 0) {
            val parts = listOfNotNull(
                export.export.fileName.takeIf { it.isNotBlank() }?.let(::isolateBidi),
                tr("notes-export-entries", export.export.included.toLong()),
            )
            Text(
                text = parts.joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (export.failed) {
            Text(
                text = tr("notes-export-error"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
            )
        } else if (export.export.truncated) {
            Text(
                text = tr(
                    "notes-export-limited",
                    mapOf(
                        "included" to export.export.included.toString(),
                        "total" to export.export.total.toString(),
                    ),
                ),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Box(
            modifier = Modifier.fillMaxWidth().heightIn(min = 132.dp, max = 260.dp)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, MaterialTheme.shapes.medium)
                .padding(Space.m),
        ) {
            if (export.loading) {
                CircularProgressIndicator(
                    modifier = Modifier.align(Alignment.Center).size(22.dp),
                    strokeWidth = 2.dp,
                )
            } else {
                // The preview shows the start only: laying out a whole 256 KiB
                // export in one Text would hold the frame. Save, Share and Copy
                // all take the full text.
                val text = export.export.text
                Text(
                    text = if (text.length > EXPORT_PREVIEW_CHARS) text.take(EXPORT_PREVIEW_CHARS) + "\n…" else text,
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

/** One of the export's formats: a wide button, outlined and accent-tinted when chosen. */
@Composable
private fun ExportFormatButton(
    label: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = modifier.heightIn(min = Layout.touchTarget)
            .selectable(selected, source, indication = null, role = Role.RadioButton, onClick = onClick)
            .versoControlBounds(source)
            .background(if (selected) colors.primaryContainer else Color.Transparent)
            .then(
                if (selected) {
                    Modifier
                } else {
                    Modifier.border(1.dp, colors.outlineVariant, Layout.controlShape)
                },
            ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (selected) colors.primary else colors.onSurface,
            style = MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@Composable
private fun NotesSearchField(
    query: String,
    placeholder: String,
    onQuery: (String) -> Unit,
    onClose: () -> Unit,
    gutter: Dp,
) {
    val focusRequester = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    // Once, when the user can see it: a page built beside the one in view must not raise the keyboard.
    val shown = LocalPageShown.current
    var focused by remember { mutableStateOf(false) }
    LaunchedEffect(shown) {
        if (!shown || focused) return@LaunchedEffect
        focused = true
        focusRequester.requestFocus()
        keyboard?.show()
    }
    OutlinedTextField(
        shape = Layout.controlShape,
        value = query,
        onValueChange = onQuery,
        modifier = Modifier.fillMaxWidth().padding(horizontal = gutter, vertical = Space.xs)
            .focusRequester(focusRequester),
        singleLine = true,
        placeholder = { Text(placeholder) },
        leadingIcon = { Icon(DesignIcons.Search, contentDescription = null) },
        trailingIcon = {
            if (query.isNotEmpty()) {
                IconButton(onClick = { onQuery("") }) {
                    Icon(DesignIcons.Close, contentDescription = tr("library-search-clear"))
                }
            } else {
                IconButton(onClick = onClose) {
                    Icon(DesignIcons.Close, contentDescription = tr("notes-search-close"))
                }
            }
        },
    )
}

@Composable
private fun NotesTabBar(state: NotesUiState, actions: NotesActions, gutter: Dp) {
    // The sort button goes to its own line when large text leaves no room beside.
    FlowRow(
        modifier = Modifier.fillMaxWidth().padding(horizontal = gutter, vertical = Space.xs),
        horizontalArrangement = Arrangement.SpaceBetween,
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        NotesSegment(tab = state.tab, onTab = actions.onTab)
        if (state.tab == NotesTab.All) {
            val labels = allSorts.map { tr(sortLabelId(it)) }
            SortMenuButton(
                label = tr(sortButtonId(state.sort)),
                options = labels,
                selectedIndex = allSorts.indexOf(state.sort).coerceAtLeast(0),
                onPick = { actions.onSort(allSorts[it]) },
            )
        } else {
            val labels = NotesBookSort.entries.map { tr(bookSortLabelId(it)) }
            SortMenuButton(
                label = tr(bookSortButtonId(state.booksSort)),
                options = labels,
                selectedIndex = state.booksSort.ordinal,
                onPick = { actions.onBooksSort(NotesBookSort.entries[it]) },
            )
        }
    }
}

@Composable
private fun ScopedBar(scoped: ScopedNotes, actions: NotesActions, gutter: Dp) {
    // The sort button goes to its own line when large text leaves no room beside.
    FlowRow(
        modifier = Modifier.fillMaxWidth().padding(horizontal = gutter, vertical = Space.xs),
        horizontalArrangement = Arrangement.SpaceBetween,
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        val source = remember { MutableInteractionSource() }
        Row(
            modifier = Modifier.heightIn(min = Layout.touchTarget)
                .clickable(source, indication = null, role = Role.Button, onClick = actions.onCloseScoped)
                .versoControlBounds(source)
                .background(MaterialTheme.colorScheme.surfaceVariant)
                .padding(horizontal = Space.m),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            Icon(
                imageVector = DesignIcons.Notes,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(16.dp),
            )
            Text(
                text = tr("notes-all-books"),
                color = MaterialTheme.colorScheme.primary,
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
            )
        }
        val labels = scopedSorts.map { tr(scopedSortLabelId(it)) }
        SortMenuButton(
            label = tr(scopedSortLabelId(scoped.sort)),
            options = labels,
            selectedIndex = scopedSorts.indexOf(scoped.sort).coerceAtLeast(0),
            onPick = { actions.onScopedSort(scopedSorts[it]) },
        )
    }
}

/** The All tab's sorts, in the order the menu lists them. */
private val allSorts = listOf(NotesSort.Newest, NotesSort.Oldest, NotesSort.ByBook)

/** The scoped view's sorts, in the order the menu lists them. */
private val scopedSorts = listOf(NotesSort.BookOrder, NotesSort.Newest, NotesSort.Oldest)

@Composable
private fun NotesSegment(tab: NotesTab, onTab: (NotesTab) -> Unit) {
    Row(
        modifier = Modifier.selectableGroup().versoControlFill(MaterialTheme.colorScheme.surfaceVariant)
            .padding(horizontal = 2.dp),
    ) {
        SegmentButton(tr("notes-tab-all"), tab == NotesTab.All) { onTab(NotesTab.All) }
        SegmentButton(tr("notes-tab-books"), tab == NotesTab.Books) { onTab(NotesTab.Books) }
    }
}

/** One segment, its fill 2 dp inside the group's. */
@Composable
private fun SegmentButton(label: String, selected: Boolean, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier.heightIn(min = Layout.touchTarget)
            .selectable(selected, source, indication = null, role = Role.Tab, onClick = onClick)
            .padding(vertical = 2.dp)
            .versoControlBounds(source, Layout.itemShape)
            .background(if (selected) MaterialTheme.colorScheme.surface else Color.Transparent)
            .padding(horizontal = Space.l),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (selected) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@Composable
private fun SortMenuButton(label: String, options: List<String>, selectedIndex: Int, onPick: (Int) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val description = tr("notes-sort-current", mapOf("sort" to label))
    val source = remember { MutableInteractionSource() }
    Box {
        Row(
            modifier = Modifier.heightIn(min = Layout.touchTarget)
                .clickable(source, indication = null, role = Role.Button) { open = true }
                .versoControlBounds(source)
                .semantics { contentDescription = description }
                .padding(horizontal = Space.s),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            Icon(
                imageVector = DesignIcons.ArrowDownUp,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(16.dp),
            )
            Text(
                text = label,
                color = MaterialTheme.colorScheme.primary,
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEachIndexed { index, option ->
                DropdownMenuItem(
                    text = { Text(option) },
                    onClick = {
                        open = false
                        onPick(index)
                    },
                    trailingIcon = {
                        if (index == selectedIndex) Icon(DesignIcons.Check, contentDescription = null)
                    },
                )
            }
        }
    }
}

@Composable
private fun NotesFilterRow(
    show: NotesShow,
    color: HighlightColor?,
    onShow: (NotesShow) -> Unit,
    onColor: (HighlightColor?) -> Unit,
    gutter: Dp,
) {
    Row(
        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())
            .padding(horizontal = gutter, vertical = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        VersoFilterChip(label = tr("notes-filter-all"), selected = show == NotesShow.All) {
            onShow(NotesShow.All)
        }
        VersoFilterChip(label = tr("notes-filter-notes"), selected = show == NotesShow.Notes) {
            onShow(NotesShow.Notes)
        }
        VersoFilterChip(label = tr("notes-filter-highlights"), selected = show == NotesShow.Highlights) {
            onShow(NotesShow.Highlights)
        }
        VersoFilterChip(label = tr("notes-filter-bookmarks"), selected = show == NotesShow.Bookmarks) {
            onShow(NotesShow.Bookmarks)
        }
        if (show != NotesShow.Bookmarks) ColorFilterChip(color = color, onColor = onColor)
    }
}

@Composable
private fun ColorFilterChip(color: HighlightColor?, onColor: (HighlightColor?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        VersoFilterChip(
            label = if (color == null) tr("notes-color") else tr(colorLabel(color)),
            selected = color != null,
            swatch = color?.let { highlightSwatch(it) },
        ) {
            open = true
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(tr("notes-color-all")) },
                onClick = {
                    open = false
                    onColor(null)
                },
                trailingIcon = { if (color == null) Icon(DesignIcons.Check, contentDescription = null) },
            )
            HighlightColor.entries.forEach { option ->
                DropdownMenuItem(
                    text = {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(Space.s),
                        ) {
                            Box(Modifier.size(16.dp).clip(CircleShape).background(highlightSwatch(option)))
                            Text(tr(colorLabel(option)))
                        }
                    },
                    onClick = {
                        open = false
                        onColor(option)
                    },
                    trailingIcon = { if (color == option) Icon(DesignIcons.Check, contentDescription = null) },
                )
            }
        }
    }
}

@Composable
private fun EntriesList(
    list: NotesEntriesState,
    scoped: Boolean,
    covers: Map<String, BookItem>,
    imageLoader: ImageLoader,
    viewKey: String,
    emptyFiltered: Boolean,
    savedPosition: (String) -> NotesPosition,
    onPositionChange: (String, NotesPosition) -> Unit,
    onLoadMore: () -> Unit,
    onRetry: () -> Unit,
    onClearFilters: () -> Unit,
    onBrowseLibrary: (() -> Unit)?,
    gutter: Dp,
    actions: NotesActions,
    editing: NotesEditing?,
) {
    if (list.loaded && list.entries.isEmpty()) {
        NotesEmpty(
            icon = DesignIcons.Bookmark,
            title = tr(if (emptyFiltered) "notes-empty-search-title" else "notes-empty-title"),
            body = tr(if (emptyFiltered) "notes-empty-search-note" else "notes-empty-note"),
            actionLabel = when {
                emptyFiltered -> tr("notes-clear-filters")
                onBrowseLibrary != null -> tr("notes-browse-library")
                else -> null
            },
            onAction = when {
                emptyFiltered -> onClearFilters
                onBrowseLibrary != null -> onBrowseLibrary
                else -> null
            },
        )
        return
    }
    if (!list.loaded && list.failed) {
        NotesEmpty(
            icon = DesignIcons.Bookmark,
            title = tr("notes-load-failed"),
            body = null,
            actionLabel = tr("notes-retry"),
            onAction = onRetry,
        )
        return
    }
    if (!list.loaded) {
        // The tab switch starts this list's load; a spinner keeps the fade from
        // landing on a blank area until the rows arrive (as the Library does).
        // Not on a page beside the one in view, which would spin until it is visited.
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            if (LocalPageShown.current) CircularProgressIndicator()
        }
        return
    }
    val position = savedPosition(viewKey)
    val listState = rememberLazyListState(position.index, position.offset)
    LaunchedEffect(listState, viewKey) {
        snapshotFlow { NotesPosition(listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset) }
            .distinctUntilChanged()
            .collect { onPositionChange(viewKey, it) }
    }
    // An edit replaces the record. Keep its sheet on the same row, even when
    // another book or highlight has exactly the same start position.
    var menuKey by remember { mutableStateOf<String?>(null) }
    var removeKey by remember { mutableStateOf<String?>(null) }
    fun target(key: String?) = key?.let { list.entries.firstOrNull { it.rowKey == key } }
    val menuEntry = target(menuKey)
    // The one the editor opened on stays should a reload drop its row, so the draft isn't lost.
    val editEntry = editing?.takeIf { it.view == viewKey }?.let { target(it.entry.rowKey) ?: it.entry }
    val removeEntry = target(removeKey)
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = gutter, end = gutter, top = Space.xs, bottom = Space.xl),
    ) {
        items(list.entries, key = { it.rowKey }, contentType = { it.kind }) { entry ->
            NotesEntryCard(
                entry = entry,
                scoped = scoped,
                book = entry.book.bookId?.let { covers[it] },
                imageLoader = imageLoader,
                onOpen = { actions.onJump(entry) },
                onMenu = { menuKey = entry.rowKey },
            )
        }
        if (list.failed) {
            item(key = "retry", contentType = "retry") {
                Box(Modifier.fillMaxWidth().padding(vertical = Space.s), contentAlignment = Alignment.Center) {
                    TextButton(shape = Layout.controlShape, onClick = onRetry) { Text(tr("notes-retry")) }
                }
            }
        } else if (list.hasMore) {
            item(key = "more:" + list.list + ":" + list.entries.size, contentType = "more") {
                LaunchedEffect(list.list, list.entries.size) { onLoadMore() }
                Box(Modifier.fillMaxWidth().padding(vertical = Space.l), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(modifier = Modifier.size(22.dp), strokeWidth = 2.dp)
                }
            }
        }
    }
    if (menuEntry != null) {
        NotesEntryMenuSheet(
            entry = menuEntry,
            actions = actions,
            onDismiss = { menuKey = null },
            onEditNote = {
                menuKey = null
                actions.onEditNote(viewKey, menuEntry)
            },
            onRemove = {
                menuKey = null
                if (menuEntry.kind == AnnotationKind.Bookmark && !menuEntry.note.isNullOrBlank()) {
                    removeKey = menuEntry.rowKey
                } else {
                    actions.onRemove(menuEntry)
                }
            },
        )
    }
    if (editEntry != null) {
        NoteEditorSheet(
            note = editEntry.note,
            capNote = actions.capNote,
            onDismiss = actions.onCloseNote,
            onSave = { note -> actions.onSetNote(editEntry, note) },
            notice = { editing?.error?.let { Text(tr(it), color = MaterialTheme.colorScheme.error) } },
        )
    }
    if (removeEntry != null) {
        VersoConfirmation(
            title = tr("reader-bookmark-confirm-title"),
            message = tr("reader-bookmark-confirm-body"),
            confirmLabel = tr("reader-bookmark-confirm-remove"),
            cancelLabel = tr("common-cancel"),
            onDismiss = { removeKey = null },
            onConfirm = {
                removeKey = null
                actions.onRemove(removeEntry)
            },
        )
    }
}

@Composable
private fun BooksList(
    list: NotesBooksState,
    covers: Map<String, BookItem>,
    imageLoader: ImageLoader,
    searched: Boolean,
    viewKey: String,
    savedPosition: (String) -> NotesPosition,
    onPositionChange: (String, NotesPosition) -> Unit,
    onOpenBook: (NotesBook) -> Unit,
    onLoadMore: () -> Unit,
    onRetry: () -> Unit,
    gutter: Dp,
) {
    if (list.loaded && list.lines.isEmpty()) {
        NotesEmpty(
            icon = DesignIcons.Notes,
            title = tr(if (searched) "notes-empty-books-search-title" else "notes-empty-books-title"),
            body = tr(if (searched) "notes-empty-books-search-note" else "notes-empty-books-note"),
            actionLabel = null,
            onAction = null,
        )
        return
    }
    if (!list.loaded && list.failed) {
        NotesEmpty(
            icon = DesignIcons.Notes,
            title = tr("notes-load-failed"),
            body = null,
            actionLabel = tr("notes-retry"),
            onAction = onRetry,
        )
        return
    }
    if (!list.loaded) {
        // The tab switch starts this list's load; a spinner keeps the fade from
        // landing on a blank area until the rows arrive (as the Library does).
        // Not on a page beside the one in view, which would spin until it is visited.
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            if (LocalPageShown.current) CircularProgressIndicator()
        }
        return
    }
    val position = savedPosition(viewKey)
    val listState = rememberLazyListState(position.index, position.offset)
    LaunchedEffect(listState, viewKey) {
        snapshotFlow { NotesPosition(listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset) }
            .distinctUntilChanged()
            .collect { onPositionChange(viewKey, it) }
    }
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = gutter, end = gutter, top = Space.xs, bottom = Space.xl),
    ) {
        items(list.lines, key = { it.book.key }, contentType = { "book" }) { line ->
            NotesBookRow(
                line = line,
                book = line.book.bookId?.let { covers[it] },
                imageLoader = imageLoader,
                onClick = { onOpenBook(line.book) },
            )
        }
        if (list.failed) {
            item(key = "retry", contentType = "retry") {
                Box(Modifier.fillMaxWidth().padding(vertical = Space.s), contentAlignment = Alignment.Center) {
                    TextButton(shape = Layout.controlShape, onClick = onRetry) { Text(tr("notes-retry")) }
                }
            }
        } else if (list.hasMore) {
            item(key = "more:" + list.list + ":" + list.lines.size, contentType = "more") {
                LaunchedEffect(list.list, list.lines.size) { onLoadMore() }
                Box(Modifier.fillMaxWidth().padding(vertical = Space.l), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(modifier = Modifier.size(22.dp), strokeWidth = 2.dp)
                }
            }
        }
    }
}

@Composable
private fun NotesEmpty(
    icon: ImageVector,
    title: String,
    body: String?,
    actionLabel: String?,
    onAction: (() -> Unit)?,
) {
    Column(
        modifier = Modifier.fillMaxSize().padding(horizontal = Space.xl, vertical = Space.xl),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(30.dp))
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = Space.m),
        )
        if (body != null) {
            Text(
                text = body,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = Space.s),
            )
        }
        if (actionLabel != null && onAction != null) {
            TextButton(shape = Layout.controlShape, onClick = onAction, modifier = Modifier.padding(top = Space.s)) { Text(actionLabel) }
        }
    }
}

@Composable
private fun NotesEntryCard(
    entry: NoteEntry,
    scoped: Boolean,
    book: BookItem?,
    imageLoader: ImageLoader,
    onOpen: () -> Unit,
    onMenu: () -> Unit,
) {
    val reading = readingFont()
    Column(
        modifier = Modifier.fillMaxWidth()
            .clickable(role = Role.Button, onClick = onOpen)
            .padding(vertical = Space.m),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (!scoped) {
                RowCover(book, entry.book.title, imageLoader, width = 34.dp, elevation = 1.dp)
                Spacer(Modifier.width(Space.m))
            }
            Column(modifier = Modifier.weight(1f)) {
                if (!scoped) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = entry.book.title,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        BookStateTag(entry.book)
                    }
                }
                val meta = entryMeta(entry)
                if (meta.isNotEmpty()) {
                    Text(
                        text = meta,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = if (scoped) 0.dp else 2.dp),
                    )
                }
            }
            IconButton(onClick = onMenu) {
                Icon(
                    imageVector = DesignIcons.More,
                    contentDescription = tr("notes-entry-actions"),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.height(Space.s))
        val note = entry.note
        when (entry.kind) {
            AnnotationKind.Bookmark -> Column {
                Row(verticalAlignment = Alignment.Top) {
                    Icon(
                        imageVector = if (entry.audio == null) DesignIcons.Bookmark else DesignIcons.Headphones,
                        contentDescription = tr("reader-annotations-bookmark"),
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(18.dp).padding(top = 1.dp),
                    )
                    Spacer(Modifier.width(Space.s))
                    Text(
                        text = entry.audioLabel ?: entry.quotation.ifBlank { tr("notes-bookmarked-page") },
                        style = MaterialTheme.typography.bodyMedium.copy(fontFamily = reading),
                    )
                }
                if (entry.audio != null && entry.quotation.isNotBlank()) {
                    Text(
                        text = entry.quotation,
                        style = MaterialTheme.typography.bodyLarge.copy(fontFamily = reading),
                        modifier = Modifier.padding(top = Space.xs),
                    )
                }
                if (!note.isNullOrBlank()) {
                    // The mockup sets both notes at the quote's indent, not the bookmark's text.
                    Text(
                        text = note,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(top = Space.s, start = Space.l),
                    )
                }
            }
            AnnotationKind.Highlight -> Row(modifier = Modifier.height(IntrinsicSize.Min)) {
                Box(
                    modifier = Modifier.width(3.dp).fillMaxHeight().background(
                        highlightLine(entry.color, MaterialTheme.colorScheme.surface.luminance() < 0.5f),
                    ),
                )
                Spacer(Modifier.width(Space.m))
                Column {
                    Text(
                        text = entry.quotation,
                        style = MaterialTheme.typography.bodyLarge.copy(
                            fontFamily = reading,
                            textDecoration = when (entry.style) {
                                HighlightStyle.Underline -> TextDecoration.Underline
                                HighlightStyle.Strikethrough -> TextDecoration.LineThrough
                                HighlightStyle.Highlight -> null
                            },
                        ),
                    )
                    if (!note.isNullOrBlank()) {
                        Text(
                            text = note,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(top = Space.s),
                        )
                    }
                }
            }
        }
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
}

/** The menu one saved passage's row opens: note, style, copy, share and remove. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
private fun NotesEntryMenuSheet(
    entry: NoteEntry,
    actions: NotesActions,
    onDismiss: () -> Unit,
    onEditNote: () -> Unit,
    onRemove: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(horizontal = Space.xl).padding(bottom = Space.xl),
            verticalArrangement = Arrangement.spacedBy(Space.xs),
        ) {
            Text(
                text = tr(
                    if (entry.kind == AnnotationKind.Bookmark) "reader-annotations-bookmark" else "reader-selection-highlight",
                ),
                style = MaterialTheme.typography.titleLarge,
            )
            if (entry.kind == AnnotationKind.Highlight) {
                val colorLabels = HighlightColor.entries.associateWith { tr(colorLabel(it)) }
                HighlightColorDots(
                    selected = entry.color,
                    labels = { colorLabels.getValue(it) },
                    onPick = { actions.onSetStyle(entry, null, it) },
                )
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(Space.s),
                    verticalArrangement = Arrangement.spacedBy(Space.xs),
                ) {
                    HighlightStyle.entries.forEach { style ->
                        VersoFilterChip(label = tr(styleLabel(style)), selected = entry.style == style) {
                            actions.onSetStyle(entry, style, null)
                        }
                    }
                }
            }
            VersoRow(
                title = tr(if (entry.note.isNullOrBlank()) "reader-bookmark-add-note" else "reader-highlight-edit-note"),
                icon = DesignIcons.Pencil,
                showArrow = false,
                onClick = onEditNote,
            )
            VersoRow(
                title = tr("reader-action-copy"),
                icon = DesignIcons.Copy,
                showArrow = false,
                onClick = {
                    actions.onCopy(entry)
                    onDismiss()
                },
            )
            VersoRow(
                title = tr("reader-action-share"),
                icon = DesignIcons.Share,
                showArrow = false,
                onClick = {
                    actions.onShare(entry)
                    onDismiss()
                },
            )
            VersoRow(
                title = tr("reader-highlight-delete"),
                icon = DesignIcons.Trash,
                showArrow = false,
                onClick = onRemove,
            )
        }
    }
}

/** The note editor for one saved entry; an unsaved draft asks before it goes. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun NoteEditorSheet(
    note: String?,
    capNote: (String) -> String,
    onDismiss: () -> Unit,
    onSave: (String) -> Unit,
    /** Shown above the button: what the sheet would otherwise hide. */
    notice: @Composable () -> Unit = {},
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    // Not by the id: an edit still under way gives the entry a new one, and the draft must stay.
    // Saved across the activity being recreated, as by rotation.
    var text by rememberSaveable { mutableStateOf(note.orEmpty()) }
    var confirmDiscard by rememberSaveable { mutableStateOf(false) }
    ModalBottomSheet(
        onDismissRequest = { if (text.trim() == note.orEmpty().trim()) onDismiss() else confirmDiscard = true },
        sheetState = sheetState,
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().imePadding().padding(horizontal = Space.xl).padding(bottom = Space.xl),
            verticalArrangement = Arrangement.spacedBy(Space.m),
        ) {
            Text(tr("reader-note-title"), style = MaterialTheme.typography.titleLarge)
            OutlinedTextField(
                shape = Layout.controlShape,
                value = text,
                onValueChange = { text = capNote(it) },
                modifier = Modifier.fillMaxWidth(),
                placeholder = { Text(tr("reader-note-placeholder")) },
                minLines = 3,
                maxLines = 6,
            )
            notice()
            Button(onClick = { onSave(text) }, shape = Layout.controlShape, modifier = Modifier.fillMaxWidth()) {
                Text(tr("common-done"))
            }
        }
    }
    if (confirmDiscard) {
        VersoConfirmation(
            title = tr("reader-note-keep-title"),
            message = tr("reader-note-keep-body"),
            confirmLabel = tr("reader-note-discard"),
            cancelLabel = tr("reader-note-keep-editing"),
            onDismiss = { confirmDiscard = false },
            onConfirm = {
                confirmDiscard = false
                onDismiss()
            },
        )
    }
}

/** A row's cover, [width] wide in the room of a tall one; [book] is null once it left the library. */
@Composable
private fun RowCover(
    book: BookItem?,
    title: String,
    imageLoader: ImageLoader,
    width: Dp,
    elevation: Dp = 2.dp,
    badge: Boolean = false,
) {
    if (book == null) {
        BookCover(null, title, imageLoader, Modifier.width(width).aspectRatio(2f / 3f), small = true, elevation = elevation)
        return
    }
    CoverSlot(book, Modifier.width(width), Alignment.Center) {
        BookCover(book.coverKey, title, imageLoader, Modifier.fillMaxSize(), small = true, elevation = elevation)
        val kind = book.audio?.kind
        if (badge && kind != null) AudioBadge(kind, Modifier.align(Alignment.BottomEnd).padding(2.dp), small = true)
    }
}

/** The Removed or Unavailable tag beside a book's name. */
@Composable
private fun BookStateTag(book: NotesBook) {
    val label = when {
        book.removed -> "notes-removed"
        !book.available -> "notes-unavailable"
        else -> return
    }
    Spacer(Modifier.width(Space.s))
    Text(
        text = tr(label),
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.clip(Layout.itemShape).background(MaterialTheme.colorScheme.surfaceVariant)
            .padding(horizontal = Space.s, vertical = 2.dp),
    )
}

@Composable
private fun NotesBookRow(
    line: NotesBookLine,
    book: BookItem?,
    imageLoader: ImageLoader,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RowCover(book, line.book.title, imageLoader, width = 50.dp, badge = true)
        Spacer(Modifier.width(Space.l))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = line.book.title.ifBlank { tr("notes-untitled") },
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Bold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (line.book.authors.isNotBlank()) {
                Text(
                    text = line.book.authors,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
            val counts = countsLine(line.counts)
            val sub = if (line.book.removed) {
                listOfNotNull(counts.takeIf { it.isNotEmpty() }, tr("notes-removed-from-library")).joinToString(" · ")
            } else {
                counts
            }
            if (sub.isNotEmpty()) {
                Text(
                    text = sub,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
        }
        Icon(DesignIcons.ChevronRight, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
}

@Composable
private fun entryMeta(entry: NoteEntry): String = listOfNotNull(
    if (entry.kind == AnnotationKind.Bookmark) tr("reader-annotations-bookmark") else null,
    // An audio bookmark's line already says its chapter.
    entry.chapter.takeIf { entry.audio == null && it.isNotBlank() },
    entry.pageLabel?.takeIf { it.isNotBlank() }?.let { tr("reader-annotations-page", mapOf("page" to it)) },
    entry.created.takeIf { it.isNotBlank() }?.let { shortDate(it) }?.takeIf { it.isNotBlank() },
).joinToString(" · ")

@Composable
private fun countsLine(counts: NotesCounts): String {
    val parts = buildList {
        if (counts.highlights > 0) add(tr("notes-count-highlights", counts.highlights.toLong()))
        if (counts.bookmarks > 0) add(tr("notes-count-bookmarks", counts.bookmarks.toLong()))
        if (counts.notes > 0) add(tr("notes-count-notes", counts.notes.toLong()))
    }
    return parts.joinToString(" · ")
}

private fun sortLabelId(sort: NotesSort): String = when (sort) {
    NotesSort.Newest -> "notes-sort-newest-first"
    NotesSort.Oldest -> "notes-sort-oldest-first"
    NotesSort.ByBook -> "notes-sort-by-book"
    NotesSort.BookOrder -> "notes-sort-book-order"
}

private fun sortButtonId(sort: NotesSort): String = when (sort) {
    NotesSort.Newest -> "notes-sort-newest"
    NotesSort.Oldest -> "notes-sort-oldest"
    NotesSort.ByBook -> "notes-sort-by-book"
    NotesSort.BookOrder -> "notes-sort-book-order"
}

private fun bookSortLabelId(sort: NotesBookSort): String = when (sort) {
    NotesBookSort.Recent -> "notes-sort-recently-annotated"
    NotesBookSort.MostEntries -> "notes-sort-most-notes"
    NotesBookSort.Title -> "notes-sort-title"
}

private fun bookSortButtonId(sort: NotesBookSort): String = when (sort) {
    NotesBookSort.Recent -> "notes-sort-recent"
    NotesBookSort.MostEntries -> "notes-sort-most-notes"
    NotesBookSort.Title -> "notes-sort-title"
}

private fun scopedSortLabelId(sort: NotesSort): String = when (sort) {
    NotesSort.BookOrder -> "notes-sort-book-order"
    NotesSort.Newest -> "notes-sort-newest-first"
    NotesSort.Oldest -> "notes-sort-oldest-first"
    NotesSort.ByBook -> "notes-sort-by-book"
}
/** How much of an export the preview lays out. */
private const val EXPORT_PREVIEW_CHARS = 12_000
