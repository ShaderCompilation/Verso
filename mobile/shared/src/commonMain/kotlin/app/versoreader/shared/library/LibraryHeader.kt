package app.versoreader.shared.library

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroupSort
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoScreenHeader
import app.versoreader.shared.design.VersoSection
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons as UiIcons

/** The title bar's least height; it only grows for large text. */
private val BarHeight = 56.dp

private enum class HeaderSheet { View, Add }

/** Whether the open group has actions of its own (rename, search, delete); other groups are only a view. */
internal fun hasGroupActions(browse: LibraryBrowse, path: List<LibrarySegment>): Boolean =
    path.isNotEmpty() && (browse == LibraryBrowse.Folders || browse == LibraryBrowse.Collections)

/**
 * Library's title bar and the two sheets it opens. An open folder or collection shows its actions
 * in place of Settings: with Back there is no room for five buttons on a narrow phone.
 */
@Composable
internal fun LibraryTitleBar(
    state: LibraryUiState,
    onCloseSearch: () -> Unit,
    onCloseGroup: () -> Unit,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenCurrentGroupActions: () -> Unit,
    onViewModeChange: (LibraryViewMode) -> Unit,
    onSortChange: (LibrarySort) -> Unit,
    onMediaChange: (LibraryMediaFilter) -> Unit,
    onGroupSortChange: (LibraryGroupSort) -> Unit,
    onStartSelection: () -> Unit,
    onImport: () -> Unit,
    onAddFolder: () -> Unit,
    onBrowseStoryteller: () -> Unit = {},
    onNewCollection: () -> Unit,
    onNewFolder: () -> Unit,
) {
    var sheet by remember { mutableStateOf<HeaderSheet?>(null) }
    val nested = state.path.isNotEmpty()
    val canGoBack = state.searchActive || nested || state.fromDetails
    val title = when {
        state.searchActive -> tr("library-search")
        nested -> segmentName(state.path.last(), state.browse)
        else -> tr("library-title")
    }
    VersoScreenHeader(
        title = title,
        backLabel = if (canGoBack) {
            tr(if (state.searchActive || (state.fromDetails && !nested)) "library-back" else "library-go-up")
        } else {
            null
        },
        onBack = if (canGoBack) {
            { if (state.searchActive) onCloseSearch() else onCloseGroup() }
        } else {
            null
        },
        titleStyle = if (!state.searchActive && !nested) {
            MaterialTheme.typography.headlineMedium
        } else {
            MaterialTheme.typography.headlineSmall
        },
        minHeight = BarHeight,
    ) {
        if (!state.searchActive) {
            BarButton(UiIcons.Search, tr("library-search"), onOpenSearch)
        }
        BarButton(
            icon = if (state.viewMode == LibraryViewMode.Grid) UiIcons.Grid else UiIcons.List,
            label = tr("library-view"),
            onClick = { sheet = HeaderSheet.View },
        )
        if (!state.searchActive) {
            BarButton(UiIcons.Add, tr("library-add"), { sheet = HeaderSheet.Add })
            // A single linked root has no tile to hold, so it counts as open at the Folders top.
            val singleRoot = state.browse == LibraryBrowse.Folders && !nested && isLinkedFolderPath(state.currentFolder)
            if (hasGroupActions(state.browse, state.path) || singleRoot) {
                BarButton(
                    icon = DesignIcons.More,
                    label = tr("group-actions-for", mapOf("name" to if (singleRoot) tr("browse-folders") else title)),
                    onClick = onOpenCurrentGroupActions,
                )
            } else {
                BarButton(UiIcons.Settings, tr("settings-title"), onOpenSettings)
            }
        }
    }
    val close = { sheet = null }
    when (sheet) {
        HeaderSheet.View -> LibraryViewSheet(
            state = state,
            onDismiss = close,
            onViewModeChange = { close(); onViewModeChange(it) },
            onSortChange = { close(); onSortChange(it) },
            onMediaChange = { close(); onMediaChange(it) },
            onGroupSortChange = { close(); onGroupSortChange(it) },
            onStartSelection = { close(); onStartSelection() },
        )
        HeaderSheet.Add -> VersoSheet(
            title = tr("library-add"),
            closeLabel = tr("common-close"),
            onDismiss = close,
        ) {
            Column {
                VersoRow(
                    tr("import-books"), hint = tr("library-import-books-hint"),
                    icon = DesignIcons.File, showArrow = false,
                ) {
                    close()
                    onImport()
                }
                VersoRow(
                    tr("discovery-add-folder"), hint = tr("library-add-folder-hint"),
                    icon = DesignIcons.Folder, showArrow = false,
                ) {
                    close()
                    onAddFolder()
                }
                VersoRow(tr("storyteller-browse"), icon = DesignIcons.Cloud, showArrow = false) {
                    close()
                    onBrowseStoryteller()
                }
                VersoRow(tr("library-new-collection"), icon = DesignIcons.Library, showArrow = false) {
                    close()
                    onNewCollection()
                }
                if (state.browse == LibraryBrowse.Folders && isLinkedFolderPath(state.currentFolder)) {
                    VersoRow(tr("library-new-folder"), icon = DesignIcons.Folder, showArrow = false) {
                        close()
                        onNewFolder()
                    }
                }
            }
        }
        null -> Unit
    }
}

@Composable
private fun BarButton(icon: ImageVector, label: String, onClick: () -> Unit) {
    IconButton(onClick = onClick) { Icon(icon, contentDescription = label) }
}

/** The title bar while books or groups are being selected, at any level and in search. */
@Composable
internal fun LibrarySelectionBar(
    count: Int,
    gutter: Dp,
    onCancel: () -> Unit,
    onSelectAll: () -> Unit,
    onActions: () -> Unit,
) {
    val edge = Modifier.fillMaxWidth().padding(horizontal = (gutter - 10.dp).coerceAtLeast(0.dp))
    val counter: @Composable (Modifier) -> Unit = { modifier ->
        Row(modifier.heightIn(min = BarHeight), verticalAlignment = Alignment.CenterVertically) {
            BarButton(DesignIcons.Close, tr("library-select-cancel"), onCancel)
            Text(
                text = tr("library-selected-count", mapOf("count" to count.toString())),
                modifier = Modifier.semantics { heading() },
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
    val buttons: @Composable () -> Unit = {
        TextButton(onClick = onSelectAll, shape = Layout.controlShape) { Text(tr("library-select-all"), maxLines = 1) }
        TextButton(onClick = onActions, shape = Layout.controlShape, enabled = count > 0) { Text(tr("library-actions"), maxLines = 1) }
    }
    if (LocalDensity.current.fontScale > 1.3f) {
        // Large text leaves no room for the count beside the buttons.
        Column(edge) {
            counter(Modifier)
            Row(Modifier.align(Alignment.End)) { buttons() }
        }
    } else {
        Row(edge, verticalAlignment = Alignment.CenterVertically) {
            counter(Modifier.weight(1f))
            buttons()
        }
    }
}

/** Grid or list, the kind of book, the order, and Select. */
@Composable
private fun LibraryViewSheet(
    state: LibraryUiState,
    onDismiss: () -> Unit,
    onViewModeChange: (LibraryViewMode) -> Unit,
    onSortChange: (LibrarySort) -> Unit,
    onMediaChange: (LibraryMediaFilter) -> Unit,
    onGroupSortChange: (LibraryGroupSort) -> Unit,
    onStartSelection: () -> Unit,
) {
    val hasItems = state.books?.isNotEmpty() == true || state.groups.isNotEmpty()
    val statusRoot = !state.searchActive && state.browse == LibraryBrowse.Status && state.path.isEmpty()
    val layouts = mapOf(
        LibraryViewMode.Grid to tr("library-view-grid"),
        LibraryViewMode.List to tr("library-view-list"),
    )
    VersoSheet(title = tr("library-view"), closeLabel = tr("common-close"), onDismiss = onDismiss) {
        VersoChoices(LibraryViewMode.entries, state.viewMode, layouts::getValue, onViewModeChange)
        // Also with nothing listed: the filter may be why.
        Column {
            VersoSection(tr("library-media"))
            val kinds = LibraryMediaFilter.entries.associateWith { tr(mediaLabelId(it)) }
            VersoChoices(LibraryMediaFilter.entries, state.media, kinds::getValue, onMediaChange)
        }
        if (hasItems && !statusRoot) {
            Column(Modifier.selectableGroup()) {
                VersoSection(tr("library-sort"))
                when {
                    state.seriesOrder -> Text(
                        text = tr("library-series-order"),
                        modifier = Modifier.padding(vertical = Space.s),
                        style = MaterialTheme.typography.titleMedium,
                    )
                    !state.searchActive && libraryUsesGroupSort(state.browse, state.path) ->
                        LibraryGroupSort.entries.forEach { sort ->
                            SortRow(tr(groupSortLabelId(sort)), sort == state.groupSort) { onGroupSortChange(sort) }
                        }
                    else -> LibrarySort.entries.forEach { sort ->
                        SortRow(tr(sortLabelId(sort)), sort == state.sort) { onSortChange(sort) }
                    }
                }
            }
        }
        if (hasItems) {
            VersoRow(tr("library-select"), icon = DesignIcons.CheckAll, showArrow = false, onClick = onStartSelection)
        }
    }
}

@Composable
private fun SortRow(label: String, selected: Boolean, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget)
            .selectable(selected, role = Role.RadioButton, onClick = onClick)
            .padding(vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, modifier = Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        if (selected) Icon(DesignIcons.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
    }
}

internal fun mediaLabelId(media: LibraryMediaFilter): String = when (media) {
    LibraryMediaFilter.All -> "library-media-all"
    LibraryMediaFilter.Books -> "library-media-books"
    LibraryMediaFilter.Audiobooks -> "library-media-audiobooks"
}

/** What an empty view under a filter says. */
internal fun emptyMediaMessageId(media: LibraryMediaFilter): String =
    if (media == LibraryMediaFilter.Audiobooks) "library-empty-audiobooks" else "library-empty-group"

private fun sortLabelId(sort: LibrarySort): String = when (sort) {
    LibrarySort.Title -> "sort-title"
    LibrarySort.Author -> "sort-author"
    LibrarySort.Series -> "sort-series"
    LibrarySort.RecentlyRead -> "sort-recently-read"
    LibrarySort.RecentlyAdded -> "sort-recently-added"
}

private fun groupSortLabelId(sort: LibraryGroupSort): String = when (sort) {
    LibraryGroupSort.Name -> "sort-name"
    LibraryGroupSort.RecentlyRead -> "sort-recently-read"
    LibraryGroupSort.RecentlyAdded -> "sort-recently-added"
    LibraryGroupSort.MostBooks -> "sort-most-books"
}
