package app.versoreader.shared.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.remember
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.covers.CoverSlot
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.versoControlBounds
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.controlTarget
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import coil3.ImageLoader

/** Renders the active shared book/group/collection sheet or confirmation dialog. */
@Composable
fun BookActionsSheets(
    state: BookActionsUiState,
    imageLoader: ImageLoader,
    onDismiss: () -> Unit,
    onOpenBook: (BookItem) -> Unit,
    onOpenDetails: (BookItem, fromHome: Boolean) -> Unit,
    onOpenGroup: (LibraryGroup) -> Unit,
    onSearchInGroup: (LibraryGroup, isCurrentOpen: Boolean) -> Unit,
    onApplyBookAction: (BookAction, List<String>) -> Unit,
    onOpenAddToCollection: (List<String>) -> Unit,
    onOpenCreateCollection: (List<String>) -> Unit,
    onOpenRenameCollection: (String, String) -> Unit,
    /** Plays an audiobook from its menu. */
    onListen: (BookItem) -> Unit,
    onOpenDeleteCollection: (String, String) -> Unit,
    onOpenDeleteBooks: (SelectionTitle, List<String>, String?, Map<String, String>) -> Unit,
    onConfirmDeleteBooks: (List<String>, Map<String, String>) -> Unit,
    onToggleCollectionMembership: (String) -> Unit,
    onRemoveFromCollection: (String, List<String>) -> Unit,
    onUpdateCollectionName: (String) -> Unit,
    onSubmitCreateCollection: () -> Unit,
    onSubmitRenameCollection: () -> Unit,
    onConfirmDeleteCollection: () -> Unit,
    onOpenDeleteLinked: (List<LinkedFileTarget>, SelectionTitle) -> Unit,
    onNewFolder: (String, String?) -> Unit,
    onRenameFolder: (String, String) -> Unit,
    onOpenMoveFolder: (String, String) -> Unit,
    onOpenMoveBook: (BookItem, String) -> Unit,
    onOpenMoveSelection: (List<MoveItem>, SelectionTitle, String) -> Unit,
    onNavigateMove: (String) -> Unit,
    onSubmitMove: () -> Unit,
    onNewFolderFromMove: () -> Unit,
    onUpdateNewFolderName: (String) -> Unit,
    onSubmitNewFolder: () -> Unit,
    onUpdateRenameFolderName: (String) -> Unit,
    onSubmitRenameFolder: () -> Unit,
    onConfirmLinkedDelete: () -> Unit,
    /** The chosen folders by the path Folders shows them under, for a root's menu. */
    linkedRoots: Map<String, LinkedFolder> = emptyMap(),
    onUnlinkFolder: (LinkedFolder) -> Unit = {},
    /** The audiobook that plays now: its menu offers Pause, through [onListen] too. */
    playingBookId: String? = null,
) {
    when (val sheet = state.sheet) {
        null -> Unit
        is ActionsSheet.BookMenu -> {
            val book = sheet.book
            val homeOptions = homeMenuOptions(book, state.home)
            val statusOptions = statusMenuOptions(listOf(book))
            val progress = if (book.status == BookStatus.Finished) book.progress else shownProgress(book.id, book.progress)
            val percent = ((progress + 50) / 100).coerceIn(0, 100)
            val audiobook = book.audio?.kind == AudioKind.Audiobook
            val readLabel = if (audiobook) {
                tr(if (book.id == playingBookId) "audio-pause" else listenLabelId(book.status, progress))
            } else if (progress > 0) {
                tr("book-details-resume", mapOf("percent" to percent.toString()))
            } else {
                tr("home-start-reading")
            }
            VersoSheet(
                title = tr("book-actions-title"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(vertical = Space.xs),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.m),
                ) {
                    CoverSlot(book, Modifier.width(52.dp), alignment = Alignment.Center) {
                        BookCover(
                            coverKey = book.coverKey,
                            title = book.title,
                            imageLoader = imageLoader,
                            modifier = Modifier.fillMaxSize(),
                            small = true,
                        )
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = book.title,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = book.authors.ifBlank { tr("book-author-unknown") },
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = tr(if (book.linked) "file-origin-original" else "file-origin-copy"),
                            style = MaterialTheme.typography.labelMedium,
                            color = if (book.linked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                VersoButton(
                    label = readLabel,
                    onClick = {
                        onDismiss()
                        if (audiobook) onListen(book) else onOpenBook(book)
                    },
                )
                // Rows bring their own spacing; the sheet's gap between them would double it.
                Column {
                    if (!sheet.fromDetails) {
                        VersoRow(
                            title = tr("book-action-details"),
                            icon = DesignIcons.Info,
                            showArrow = false,
                            onClick = {
                                onDismiss()
                                onOpenDetails(book, sheet.fromHome)
                            },
                        )
                    }
                    if (homeOptions.showPin) {
                        VersoRow(
                            title = tr(if (homeOptions.pinned) "book-action-unpin" else "book-action-pin"),
                            icon = if (homeOptions.pinned) DesignIcons.PinOff else DesignIcons.Pin,
                            showArrow = false,
                            onClick = {
                                onApplyBookAction(
                                    if (homeOptions.pinned) BookAction.Unpin else BookAction.Pin,
                                    listOf(book.id),
                                )
                            },
                        )
                    }
                    if (homeOptions.showHide) {
                        VersoRow(
                            title = tr(if (homeOptions.hidden) "book-action-show" else "book-action-hide"),
                            icon = if (homeOptions.hidden) DesignIcons.Eye else DesignIcons.EyeOff,
                            showArrow = false,
                            onClick = {
                                onApplyBookAction(
                                    if (homeOptions.hidden) BookAction.ShowOnHome else BookAction.HideFromHome,
                                    listOf(book.id),
                                )
                            },
                        )
                    }
                    val folderPath = sheet.folderPath
                    BookManagementRows(
                        bookIds = listOf(book.id),
                        statusOptions = statusOptions,
                        collectionId = sheet.collectionId,
                        onAddToCollection = { onOpenAddToCollection(listOf(book.id)) },
                        onRemoveFromCollection = { id -> onRemoveFromCollection(id, listOf(book.id)) },
                        onApplyBookAction = onApplyBookAction,
                        beforeDelete = {
                            if (book.isLinkedAudioFolder) {
                                VersoRow(
                                    title = tr("file-action-move"),
                                    hint = tr("file-audio-folder-note"),
                                    icon = DesignIcons.Folder,
                                    showArrow = false,
                                    enabled = false,
                                    onClick = {},
                                )
                            } else if (book.linked) {
                                val moveFolder = folderPath?.takeIf(::isLinkedFolderPath)
                                VersoRow(
                                    title = tr("file-action-move"),
                                    hint = tr(if (moveFolder != null) "file-move-hint" else "file-move-open-folder"),
                                    icon = DesignIcons.Folder,
                                    showArrow = false,
                                    enabled = moveFolder != null,
                                    onClick = { moveFolder?.let { onOpenMoveBook(book, it) } },
                                )
                            } else {
                                VersoRow(
                                    title = tr("file-action-move"),
                                    hint = tr("file-move-copy-note"),
                                    icon = DesignIcons.Folder,
                                    showArrow = false,
                                    enabled = false,
                                    onClick = {},
                                )
                            }
                        },
                        onDelete = if (book.isLinkedAudioFolder) {
                            null
                        } else if (book.linked) {
                            {
                                onOpenDeleteLinked(
                                    listOf(LinkedFileTarget.Book(book.id)),
                                    SelectionTitle.Single(book.title),
                                )
                            }
                        } else if (canDeleteBooks(listOf(book))) {
                            {
                                onOpenDeleteBooks(
                                    SelectionTitle.Single(book.title),
                                    listOf(book.id),
                                    book.title,
                                    mapOf(book.id to book.title),
                                )
                            }
                        } else {
                            null
                        },
                        deleteHint = tr(if (book.linked) "file-delete-original-hint" else "file-delete-copy-hint"),
                    )
                }
            }
        }
        is ActionsSheet.GroupMenu -> {
            val group = sheet.group
            // The header's menu of a single root knows only its path, not the folder's name.
            val displayName = if (group.name.isEmpty() && sheet.rootFolder) {
                safeDisplayName(linkedRoots[group.key]?.label.orEmpty()).ifBlank { tr("discovery-folder-unnamed") }
            } else {
                displayGroupLabel(group, sheet.browse)
            }
            val books = sheet.books.orEmpty()
            val bookIds = books.map { it.id }
            val count = sheet.books?.size ?: group.bookCount
            val statusOptions = statusMenuOptions(books)
            val searchLabel = when (sheet.browse) {
                LibraryBrowse.Folders -> tr("group-actions-search-folder")
                LibraryBrowse.Collections -> tr("group-actions-search-collection")
                else -> tr("group-actions-search-group")
            }
            VersoSheet(
                title = displayName,
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                if (!sheet.loading || count > 0) {
                    Text(
                        text = when {
                            count > 0 -> tr("library-book-count", count.toLong())
                            sheet.media == LibraryMediaFilter.All -> tr("library-group-empty")
                            else -> tr(emptyMediaMessageId(sheet.media))
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                if (sheet.browse == LibraryBrowse.Folders) {
                    Text(
                        text = tr(if (sheet.linkedFolder) "file-origin-original-folder" else "file-origin-copy-folder"),
                        style = MaterialTheme.typography.labelMedium,
                        color = if (sheet.linkedFolder) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                    )
                }
                // Rows bring their own spacing; the sheet's gap between them would double it.
                Column {
                    if (!sheet.isCurrentOpen) {
                        VersoRow(
                            title = tr("group-actions-open"),
                            icon = if (sheet.browse == LibraryBrowse.Folders) DesignIcons.Folder else DesignIcons.Library,
                            showArrow = false,
                            onClick = {
                                onDismiss()
                                onOpenGroup(group)
                            },
                        )
                    }
                    if (count > 0) {
                        VersoRow(
                            title = searchLabel,
                            icon = DesignIcons.Search,
                            showArrow = false,
                            onClick = {
                                onDismiss()
                                onSearchInGroup(group, sheet.isCurrentOpen)
                            },
                        )
                    }
                    if (sheet.loading) {
                        Box(
                            modifier = Modifier.fillMaxWidth().padding(vertical = Space.m),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator()
                        }
                    } else if (bookIds.isNotEmpty()) {
                        VersoRow(
                            title = tr("group-actions-add-collection"),
                            icon = DesignIcons.Heart,
                            showArrow = false,
                            onClick = { onOpenAddToCollection(bookIds) },
                        )
                        VersoRow(
                            title = tr(
                                if (statusOptions.allFinished) {
                                    "group-actions-mark-unfinished"
                                } else {
                                    "group-actions-mark-finished"
                                },
                            ),
                            icon = DesignIcons.CheckAll,
                            showArrow = false,
                            onClick = {
                                onApplyBookAction(
                                    if (statusOptions.allFinished) BookAction.MarkUnfinished else BookAction.MarkFinished,
                                    bookIds,
                                )
                            },
                        )
                    }
                    if (sheet.browse == LibraryBrowse.Folders) {
                        if (sheet.linkedFolder) {
                            VersoRow(
                                title = tr("file-folder-actions-new-inside"),
                                icon = DesignIcons.Plus,
                                showArrow = false,
                                onClick = {
                                    onDismiss()
                                    onNewFolder(group.key, displayName)
                                },
                            )
                            if (sheet.rootFolder) {
                                linkedRoots[group.key]?.let { folder ->
                                    VersoRow(
                                        title = tr("discovery-folder-unlink"),
                                        icon = DesignIcons.Trash,
                                        showArrow = false,
                                        onClick = {
                                            onDismiss()
                                            onUnlinkFolder(folder)
                                        },
                                    )
                                }
                                Text(
                                    text = tr("file-root-note"),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            } else if (sheet.holdsAudioFolder) {
                                // The files of an audiobook in it would go along.
                                Text(
                                    text = tr("file-audio-folder-group-note"),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            } else if (!sheet.loading) {
                                val leafName = group.key.substringAfterLast('/').ifEmpty { displayName }
                                VersoRow(
                                    title = tr("file-folder-actions-rename"),
                                    icon = DesignIcons.Pencil,
                                    showArrow = false,
                                    onClick = {
                                        onDismiss()
                                        onRenameFolder(group.key, leafName)
                                    },
                                )
                                VersoRow(
                                    title = tr("file-action-move"),
                                    icon = DesignIcons.Folder,
                                    showArrow = false,
                                    onClick = {
                                        onDismiss()
                                        onOpenMoveFolder(group.key, displayName)
                                    },
                                )
                                VersoRow(
                                    title = tr("file-action-delete"),
                                    icon = DesignIcons.Trash,
                                    showArrow = false,
                                    onClick = {
                                        onDismiss()
                                        onOpenDeleteLinked(
                                            listOf(LinkedFileTarget.Folder(group.key)),
                                            SelectionTitle.Single(displayName),
                                        )
                                    },
                                )
                            }
                        } else {
                            Text(
                                text = tr("discovery-copies-hint"),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    if (sheet.browse == LibraryBrowse.Collections) {
                        VersoRow(
                            title = tr("group-actions-rename-collection"),
                            icon = DesignIcons.Pencil,
                            showArrow = false,
                            onClick = { onOpenRenameCollection(group.key, group.name) },
                        )
                        VersoRow(
                            title = tr("group-actions-delete-collection"),
                            icon = DesignIcons.Trash,
                            showArrow = false,
                            onClick = { onOpenDeleteCollection(group.key, group.name) },
                        )
                    }
                }
            }
        }
        is ActionsSheet.BatchMenu -> {
            val title = formatSelectionTitle(sheet.title)
            val bookIds = sheet.books.map { it.id }
            val statusOptions = statusMenuOptions(sheet.books)
            val files = sheet.files
            val moveRoot = files.moveRoot?.takeIf {
                files.moveBlock == null && files.moveItems.isNotEmpty()
            }
            val moveHint = files.moveBlock?.let { tr(fileMoveBlockMessageId(it)) } ?: tr("file-move-hint")
            val moveRow: @Composable () -> Unit = {
                if (files.hasFileActions) {
                    VersoRow(
                        title = tr("file-action-move"),
                        hint = moveHint,
                        icon = DesignIcons.Folder,
                        enabled = moveRoot != null,
                        showArrow = false,
                        onClick = {
                            moveRoot?.let { root ->
                                onOpenMoveSelection(files.moveItems, sheet.title, root)
                            }
                        },
                    )
                }
            }
            val linkedDelete = files.deleteBlock == null &&
                files.canDeleteOriginals && files.linkedTargets.isNotEmpty()
            val copyDelete = files.deleteBlock == null && files.linkedTargets.isEmpty() &&
                sheet.allowFileDelete && sheet.deleteBooks.isNotEmpty()
            val hasDeleteRow = files.deleteBlock != null || linkedDelete || copyDelete
            val deleteHint = when {
                files.deleteBlock != null -> tr(fileDeleteBlockMessageId(files.deleteBlock))
                linkedDelete -> tr("file-delete-original-hint")
                copyDelete -> tr("file-delete-copy-hint")
                else -> null
            }
            val deleteEnabled = files.deleteBlock == null
            val deleteAction: () -> Unit = {
                if (linkedDelete) {
                    onOpenDeleteLinked(files.linkedTargets, sheet.title)
                } else if (copyDelete) {
                    onOpenDeleteBooks(
                        sheet.title,
                        sheet.deleteBooks.map { it.id },
                        sheet.deleteBooks.singleOrNull()?.title,
                        sheet.deleteBooks.associate { it.id to it.title },
                    )
                }
            }
            VersoSheet(
                title = title,
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                if (sheet.loading) {
                    Box(
                        modifier = Modifier.fillMaxWidth().padding(vertical = Space.l),
                        contentAlignment = Alignment.Center,
                    ) {
                        CircularProgressIndicator()
                    }
                } else {
                    if (files.summary.hasAny) {
                        Text(
                            text = fileSummaryText(files.summary),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    // Rows bring their own spacing; the sheet's gap between them would double it.
                    Column {
                        if (bookIds.isNotEmpty()) {
                            BookManagementRows(
                                bookIds = bookIds,
                                statusOptions = statusOptions,
                                collectionId = sheet.collectionId,
                                onAddToCollection = { onOpenAddToCollection(bookIds) },
                                onRemoveFromCollection = { id -> onRemoveFromCollection(id, bookIds) },
                                onApplyBookAction = onApplyBookAction,
                                beforeDelete = if (files.hasFileActions) moveRow else null,
                                onDelete = if (hasDeleteRow) deleteAction else null,
                                deleteHint = deleteHint,
                                deleteEnabled = deleteEnabled,
                            )
                        } else {
                            if (!files.hasFileActions || !files.summary.hasAny) {
                                Text(
                                    text = tr("library-empty-group"),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            moveRow()
                            if (hasDeleteRow) {
                                VersoRow(
                                    title = tr("file-action-delete"),
                                    hint = deleteHint,
                                    icon = DesignIcons.Trash,
                                    enabled = deleteEnabled,
                                    showArrow = false,
                                    onClick = { if (deleteEnabled) deleteAction() },
                                )
                            }
                        }
                        sheet.deleteCollection?.let { collection ->
                            VersoRow(
                                title = tr("group-actions-delete-collection"),
                                icon = DesignIcons.Trash,
                                showArrow = false,
                                onClick = { onOpenDeleteCollection(collection.key, collection.name) },
                            )
                        }
                    }
                }
            }
        }
        is ActionsSheet.AddToCollection -> {
            VersoSheet(
                title = tr("collection-add-title"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                // Rows bring their own spacing; the sheet's gap between them would double it.
                Column {
                    VersoRow(
                        title = tr("library-new-collection"),
                        icon = DesignIcons.Plus,
                        showArrow = false,
                        onClick = { onOpenCreateCollection(sheet.bookIds) },
                    )
                    when {
                        sheet.loading -> Box(
                            modifier = Modifier.fillMaxWidth().padding(vertical = Space.l),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator()
                        }
                        sheet.error != null -> Text(
                            text = tr(collectionErrorMessageId(sheet.error)),
                            color = MaterialTheme.colorScheme.error,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        else -> sheet.collections.forEach { collection ->
                            val held = collection.id in sheet.holdingIds
                            Row(
                                modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(true))
                                    .semantics { selected = held }
                                    .clickable(role = Role.Button) {
                                        onToggleCollectionMembership(collection.id)
                                    }
                                    .padding(vertical = Space.s),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = collection.name,
                                        style = MaterialTheme.typography.bodyLarge,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = if (collection.availableCount <= 0) {
                                            tr("library-group-empty")
                                        } else {
                                            tr("library-book-count", collection.availableCount.toLong())
                                        },
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                if (held) {
                                    Spacer(Modifier.width(Space.s))
                                    Icon(
                                        imageVector = DesignIcons.Check,
                                        contentDescription = tr("collection-in-collection"),
                                        tint = MaterialTheme.colorScheme.primary,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        is ActionsSheet.CreateCollection -> {
            VersoSheet(
                title = tr("collection-new-title"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                OutlinedTextField(
                    shape = Layout.controlShape,
                    value = sheet.name,
                    onValueChange = onUpdateCollectionName,
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true,
                    placeholder = { Text(tr("collection-name-placeholder")) },
                    isError = sheet.error != null,
                    supportingText = sheet.error?.let { err -> { Text(tr(collectionErrorMessageId(err))) } },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { onSubmitCreateCollection() }),
                )
                VersoButton(
                    label = tr("collection-create"),
                    enabled = !sheet.busy,
                    onClick = onSubmitCreateCollection,
                )
            }
        }
        is ActionsSheet.RenameCollection -> {
            VersoSheet(
                title = tr("collection-rename-title"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                OutlinedTextField(
                    shape = Layout.controlShape,
                    value = sheet.name,
                    onValueChange = onUpdateCollectionName,
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true,
                    placeholder = { Text(tr("collection-name-placeholder")) },
                    isError = sheet.error != null,
                    supportingText = sheet.error?.let { err -> { Text(tr(collectionErrorMessageId(err))) } },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { onSubmitRenameCollection() }),
                )
                VersoButton(
                    label = tr("collection-rename"),
                    enabled = !sheet.busy,
                    onClick = onSubmitRenameCollection,
                )
            }
        }
        is ActionsSheet.ConfirmDeleteCollection -> {
            VersoConfirmation(
                title = tr("collection-delete-title", mapOf("name" to isolateBidi(sheet.name))),
                message = tr("collection-delete-body"),
                confirmLabel = tr("library-action-delete"),
                cancelLabel = tr("common-cancel"),
                onDismiss = onDismiss,
                onConfirm = onConfirmDeleteCollection,
            )
        }
        is ActionsSheet.ConfirmDeleteBooks -> {
            val single = sheet.singleBookTitle
            val title = if (single != null && sheet.bookIds.size == 1) {
                tr("library-delete-book-title")
            } else {
                tr("library-delete-books-title", mapOf("target" to isolateBidi(formatSelectionTitle(sheet.title))))
            }
            val body = if (single != null && sheet.bookIds.size == 1) {
                tr("library-delete-book-body", mapOf("title" to isolateBidi(single)))
            } else {
                tr("library-delete-books-body", sheet.bookIds.size.toLong())
            }
            VersoConfirmation(
                title = title,
                message = body,
                confirmLabel = tr("library-action-delete"),
                cancelLabel = tr("common-cancel"),
                onDismiss = onDismiss,
                onConfirm = {
                    onDismiss()
                    val titles = sheet.titlesById.ifEmpty {
                        if (single != null && sheet.bookIds.size == 1) {
                            mapOf(sheet.bookIds.first() to single)
                        } else {
                            emptyMap()
                        }
                    }
                    onConfirmDeleteBooks(sheet.bookIds, titles)
                },
            )
        }
        is ActionsSheet.NewFolder -> {
            val title = if (sheet.parentName != null) {
                tr("file-new-folder-in", mapOf("name" to isolateBidi(sheet.parentName)))
            } else {
                tr("file-new-folder-title")
            }
            VersoSheet(
                title = title,
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                val error = sheet.error
                OutlinedTextField(
                    shape = Layout.controlShape,
                    value = sheet.name,
                    onValueChange = onUpdateNewFolderName,
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !sheet.busy,
                    singleLine = true,
                    placeholder = { Text(tr("file-new-folder-placeholder")) },
                    isError = error != null,
                    supportingText = if (error != null) {
                        { Text(tr(linkedErrorMessageId(error))) }
                    } else {
                        null
                    },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { onSubmitNewFolder() }),
                )
                VersoButton(
                    label = tr("file-create"),
                    enabled = !sheet.busy,
                    onClick = onSubmitNewFolder,
                )
            }
        }
        is ActionsSheet.RenameFolder -> {
            VersoSheet(
                title = tr("file-rename-title"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                val error = sheet.error
                OutlinedTextField(
                    shape = Layout.controlShape,
                    value = sheet.name,
                    onValueChange = onUpdateRenameFolderName,
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !sheet.busy,
                    singleLine = true,
                    placeholder = { Text(tr("file-new-folder-placeholder")) },
                    isError = error != null,
                    supportingText = if (error != null) {
                        { Text(tr(linkedErrorMessageId(error))) }
                    } else {
                        null
                    },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { onSubmitRenameFolder() }),
                )
                VersoButton(
                    label = tr("file-rename"),
                    enabled = !sheet.busy,
                    onClick = onSubmitRenameFolder,
                )
            }
        }
        is ActionsSheet.MoveItems -> {
            val title = tr(
                "file-move-title",
                mapOf("target" to isolateBidi(formatSelectionTitle(sheet.title))),
            )
            val relative = sheet.destination
                .removePrefix(sheet.treeRoot)
                .trim('/')
                .split('/')
                .filter { it.isNotEmpty() }
            val insideItself = sheet.items.any { item ->
                val folder = (item.target as? LinkedFileTarget.Folder)?.path ?: return@any false
                sheet.destination == folder || sheet.destination.startsWith("$folder/")
            }
            val moving = sheet.items.count { it.parent != sheet.destination }
            val alreadyHere = moving == 0 && !insideItself
            VersoSheet(
                title = title,
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
                scrolls = false,
                footer = {
                    val error = sheet.error
                    if (error != null) {
                        Text(
                            text = tr(linkedErrorMessageId(error)),
                            color = MaterialTheme.colorScheme.error,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                    if (insideItself) {
                        Text(
                            text = tr("file-move-inside-itself"),
                            color = MaterialTheme.colorScheme.error,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                    if (sheet.busy) {
                        Box(
                            modifier = Modifier.fillMaxWidth().padding(vertical = Space.xs),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator()
                        }
                    }
                    VersoButton(
                        label = tr(if (alreadyHere) "file-move-already-here" else "file-move-here"),
                        enabled = !alreadyHere && !insideItself && !sheet.loading && !sheet.busy,
                        onClick = onSubmitMove,
                    )
                },
            ) {
                // One list, so a short window can still scroll to every folder. New folder comes first
                // to stay within reach above a long list.
                key(sheet.destination) {
                    LazyColumn {
                        item {
                            Row(
                                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(2.dp),
                            ) {
                                if (relative.isEmpty()) {
                                    Text(
                                        text = tr("file-move-root"),
                                        style = MaterialTheme.typography.titleSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                } else {
                                    val rootSource = remember { MutableInteractionSource() }
                                    Box(
                                        modifier = controlTarget
                                            .clickable(rootSource, indication = null, enabled = !sheet.busy, role = Role.Button) {
                                                onNavigateMove(sheet.treeRoot)
                                            }
                                            .versoControlBounds(rootSource)
                                            .padding(horizontal = Space.s),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Text(
                                            text = tr("file-move-root"),
                                            color = MaterialTheme.colorScheme.primary,
                                            style = MaterialTheme.typography.labelLarge,
                                            fontWeight = FontWeight.SemiBold,
                                        )
                                    }
                                    relative.forEachIndexed { index, name ->
                                        Icon(
                                            imageVector = DesignIcons.Next,
                                            contentDescription = null,
                                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.size(14.dp),
                                        )
                                        val path = sheet.treeRoot + "/" + relative.take(index + 1).joinToString("/")
                                        if (index == relative.lastIndex) {
                                            Text(
                                                text = name,
                                                modifier = Modifier.padding(horizontal = Space.xs),
                                                style = MaterialTheme.typography.bodyMedium,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                maxLines = 1,
                                            )
                                        } else {
                                            val source = remember { MutableInteractionSource() }
                                            Box(
                                                modifier = controlTarget
                                                    .clickable(source, indication = null, enabled = !sheet.busy, role = Role.Button) {
                                                        onNavigateMove(path)
                                                    }
                                                    .versoControlBounds(source)
                                                    .padding(horizontal = Space.s),
                                                contentAlignment = Alignment.Center,
                                            ) {
                                                Text(
                                                    text = name,
                                                    color = MaterialTheme.colorScheme.primary,
                                                    style = MaterialTheme.typography.labelLarge,
                                                    fontWeight = FontWeight.SemiBold,
                                                    maxLines = 1,
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        item {
                            VersoRow(
                                title = tr("file-move-new-folder"),
                                icon = DesignIcons.Plus,
                                showArrow = false,
                                enabled = !sheet.busy,
                                onClick = onNewFolderFromMove,
                            )
                        }
                        if (sheet.loading || sheet.loadFailed || sheet.folders.isEmpty()) {
                            item {
                                when {
                                    sheet.loading -> Box(
                                        modifier = Modifier.fillMaxWidth().padding(vertical = Space.m),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        CircularProgressIndicator()
                                    }
                                    sheet.loadFailed -> Text(
                                        text = tr("file-move-load-failed"),
                                        color = MaterialTheme.colorScheme.error,
                                        style = MaterialTheme.typography.bodyMedium,
                                    )
                                    else -> Text(
                                        text = tr("file-move-empty"),
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        } else {
                            items(sheet.folders, key = { it.key }) { folder ->
                                VersoRow(
                                    title = folder.name.ifEmpty { folder.key.substringAfterLast('/') },
                                    icon = DesignIcons.Folder,
                                    showArrow = true,
                                    enabled = !sheet.busy,
                                    onClick = { onNavigateMove(folder.key) },
                                )
                            }
                        }
                    }
                }
            }
        }
        is ActionsSheet.PendingDelete -> {
            VersoSheet(
                title = tr("file-action-delete"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                Box(
                    modifier = Modifier.fillMaxWidth().padding(vertical = Space.m),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator()
                }
                Text(
                    text = tr("file-delete-checking"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        is ActionsSheet.ConfirmLinkedDelete -> {
            val single = sheet.title as? SelectionTitle.Single
            val singleTitle = single?.name?.takeIf { sheet.preview.books == 1 && sheet.preview.folders == 0 }
            val title = if (singleTitle != null) {
                tr("file-delete-original-title")
            } else {
                tr("file-delete-originals-title")
            }
            val body = if (singleTitle != null) {
                tr("file-delete-original-body", mapOf("title" to isolateBidi(singleTitle)))
            } else {
                tr("file-delete-originals-body", sheet.preview.books.toLong())
            }
            VersoConfirmation(
                title = title,
                message = body,
                confirmLabel = tr("library-action-delete"),
                cancelLabel = tr("common-cancel"),
                onDismiss = onDismiss,
                onConfirm = onConfirmLinkedDelete,
            )
        }
        is ActionsSheet.DeleteBlocked -> {
            VersoSheet(
                title = tr("file-delete-blocked-title"),
                closeLabel = tr("common-close"),
                onDismiss = onDismiss,
            ) {
                Text(
                    text = tr(
                        "file-delete-blocked-body",
                        mapOf(
                            "folders" to tr("library-selection-folder-count", sheet.preview.folders.toLong()),
                            "books" to tr("library-book-count", sheet.preview.books.toLong()),
                        ),
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = tr("file-delete-blocked-hint"),
                    style = MaterialTheme.typography.bodyMedium,
                )
                VersoButton(
                    label = tr("common-close"),
                    secondary = true,
                    onClick = onDismiss,
                )
            }
        }
    }
}

@Composable
private fun BookManagementRows(
    bookIds: List<String>,
    statusOptions: StatusMenuOptions,
    collectionId: String?,
    onAddToCollection: () -> Unit,
    onRemoveFromCollection: (String) -> Unit,
    onApplyBookAction: (BookAction, List<String>) -> Unit,
    onDelete: (() -> Unit)?,
    deleteHint: String? = null,
    deleteEnabled: Boolean = true,
    beforeDelete: (@Composable () -> Unit)? = null,
) {
    VersoRow(
        title = tr("book-action-add-collection"),
        icon = DesignIcons.Heart,
        showArrow = false,
        onClick = onAddToCollection,
    )
    if (collectionId != null) {
        VersoRow(
            title = tr("book-action-remove-collection"),
            icon = DesignIcons.Minus,
            showArrow = false,
            onClick = { onRemoveFromCollection(collectionId) },
        )
    }
    VersoRow(
        title = tr(
            if (statusOptions.allFinished) "library-action-mark-unfinished" else "library-action-mark-finished",
        ),
        icon = DesignIcons.Check,
        showArrow = false,
        onClick = {
            onApplyBookAction(
                if (statusOptions.allFinished) BookAction.MarkUnfinished else BookAction.MarkFinished,
                bookIds,
            )
        },
    )
    if (statusOptions.showDnf) {
        VersoRow(
            title = tr(
                if (statusOptions.allDnf) "library-action-mark-unfinished" else "library-action-mark-dnf",
            ),
            icon = if (statusOptions.allDnf) DesignIcons.Undo else DesignIcons.BookX,
            showArrow = false,
            onClick = {
                onApplyBookAction(
                    if (statusOptions.allDnf) BookAction.MarkUnfinished else BookAction.MarkDidNotFinish,
                    bookIds,
                )
            },
        )
    }
    beforeDelete?.invoke()
    if (onDelete != null) {
        VersoRow(
            title = tr("book-action-delete-ellipsis"),
            hint = deleteHint,
            icon = DesignIcons.Trash,
            showArrow = false,
            enabled = deleteEnabled,
            onClick = { if (deleteEnabled) onDelete() },
        )
    }
}

@Composable
private fun fileSummaryText(summary: FileSelectionSummary): String {
    val parts = buildList {
        if (summary.originalFolders > 0) add(tr("file-count-original-folders", summary.originalFolders.toLong()))
        if (summary.originalBooks > 0) add(tr("file-count-original-books", summary.originalBooks.toLong()))
        if (summary.copyFolders > 0) add(tr("file-count-copy-folders", summary.copyFolders.toLong()))
        if (summary.copyBooks > 0) add(tr("file-count-copy-books", summary.copyBooks.toLong()))
    }
    return parts.joinToString(" · ")
}

@Composable
private fun formatSelectionTitle(title: SelectionTitle): String = when (title) {
    is SelectionTitle.Single -> title.name
    is SelectionTitle.Books -> tr("library-book-count", title.count.toLong())
    is SelectionTitle.Groups -> tr(
        if (title.isFolders) "library-selection-folder-count" else "library-selection-group-count",
        title.count.toLong(),
    )
    is SelectionTitle.Mixed -> if (title.isFolders) {
        tr(
            "library-selection-folders-and-books",
            mapOf(
                "folders" to tr("library-selection-folder-count", title.groupCount.toLong()),
                "books" to tr("library-book-count", title.bookCount.toLong()),
            ),
        )
    } else {
        tr(
            "library-selection-groups-and-books",
            mapOf(
                "groups" to tr("library-selection-group-count", title.groupCount.toLong()),
                "books" to tr("library-book-count", title.bookCount.toLong()),
            ),
        )
    }
}

@Composable
private fun displayGroupLabel(group: LibraryGroup, browse: LibraryBrowse): String {
    if (group.name.isNotEmpty()) return group.name
    return when (browse) {
        LibraryBrowse.Authors -> tr("library-unknown-author")
        LibraryBrowse.Series -> tr("library-standalones")
        LibraryBrowse.Status -> when (group.key) {
            "reading" -> tr("book-status-reading")
            "unread" -> tr("book-status-unread")
            "finished" -> tr("book-status-finished")
            "did-not-finish" -> tr("book-status-did-not-finish")
            else -> group.key
        }
        else -> group.key
    }
}
