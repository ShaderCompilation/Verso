package app.versoreader.shared.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookActionError
import app.versoreader.shared.core.BookActionResult
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.CollectionAction
import app.versoreader.shared.core.CollectionEditResult
import app.versoreader.shared.core.CollectionError
import app.versoreader.shared.core.CollectionResult
import app.versoreader.shared.core.CollectionSummary
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryGroupSort
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.core.LinkedDeletePreview
import app.versoreader.shared.core.LinkedFileChange
import app.versoreader.shared.core.LinkedFileEdit
import app.versoreader.shared.core.LinkedFileError
import app.versoreader.shared.core.LinkedFileResult
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.core.VersoCore
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Which Home-specific menu actions apply to a book right now. */
internal data class HomeMenuOptions(
    val showPin: Boolean,
    val pinned: Boolean,
    val showHide: Boolean,
    val hidden: Boolean,
)

/** Which status menu actions apply to one or more books right now. */
internal data class StatusMenuOptions(
    val allFinished: Boolean,
    val showDnf: Boolean,
    val allDnf: Boolean,
)

internal fun homeMenuOptions(book: BookItem, home: HomeSnapshot?): HomeMenuOptions {
    if (book.status == BookStatus.DidNotFinish) {
        return HomeMenuOptions(showPin = false, pinned = false, showHide = false, hidden = false)
    }
    val pinned = book.pinned ||
        home?.current?.takeIf { it.book.id == book.id }?.pinned == true ||
        home?.others?.any { it.book.id == book.id && it.pinned } == true
    val onHome = home?.current?.book?.id == book.id ||
        home?.others?.any { it.book.id == book.id } == true
    val shown = onHome || (!book.hidden && book.status == BookStatus.Reading)
    return HomeMenuOptions(
        showPin = true,
        pinned = pinned,
        showHide = book.hidden || shown,
        hidden = book.hidden,
    )
}

internal fun statusMenuOptions(books: List<BookItem>): StatusMenuOptions {
    val allFinished = books.isNotEmpty() && books.all { it.status == BookStatus.Finished }
    val allDnf = books.isNotEmpty() && books.all { it.status == BookStatus.DidNotFinish }
    return StatusMenuOptions(
        allFinished = allFinished,
        showDnf = !allFinished,
        allDnf = allDnf,
    )
}

/** A folder of audio files read in place: Verso can't move or delete it, nor the folders around it. */
internal val BookItem.isLinkedAudioFolder: Boolean get() = linked && audio?.folder == true

/** Whether file deletion is offered for a single book or batch selection. */
internal fun canDeleteBooks(
    books: List<BookItem>,
    selectedGroupsCount: Int = 0,
    browse: LibraryBrowse = LibraryBrowse.AllBooks,
): Boolean {
    if (books.isEmpty()) return false
    if (selectedGroupsCount > 0 && browse != LibraryBrowse.Folders) return false
    return books.none { it.linked }
}

/** How the title of a batch actions sheet is formed. */
sealed interface SelectionTitle {
    data class Single(val name: String) : SelectionTitle
    data class Books(val count: Int) : SelectionTitle
    data class Groups(val count: Int, val isFolders: Boolean) : SelectionTitle
    data class Mixed(val groupCount: Int, val bookCount: Int, val isFolders: Boolean) : SelectionTitle
}

sealed interface UndoKind {
    /** [undo] is the action's [BookActionResult.undo]. */
    data class Book(val undo: Long) : UndoKind

    /** A finish the reader left a closed book with. */
    data class Finish(val undo: FinishUndo) : UndoKind

    /** [undo] is the edit's [CollectionEditResult.undo]. */
    data class Collection(val undo: Long) : UndoKind
    data class File(val requestId: Long) : UndoKind
}

data class ActionNotice(
    val id: Long,
    val messageId: String,
    val args: Map<String, String> = emptyMap(),
    val count: Long? = null,
    val undo: UndoKind? = null,
)

/** One original item the file manager can move, with its current parent folder. */
data class MoveItem(
    val target: LinkedFileTarget,
    val parent: String?,
    val name: String,
)

/** Counts of selected original and copied items for selection actions. */
data class FileSelectionSummary(
    val originalFolders: Int = 0,
    val originalBooks: Int = 0,
    val copyFolders: Int = 0,
    val copyBooks: Int = 0,
) {
    val totalOriginal: Int get() = originalFolders + originalBooks
    val totalCopy: Int get() = copyFolders + copyBooks
    val hasAny: Boolean get() = totalOriginal + totalCopy > 0
}

/** Why moving a selection is unavailable. */
enum class FileMoveBlock { Copies, Mixed, DifferentTrees, Root, NotFolders, NoItems, AudioFolder }

/** Why deleting a selection is unavailable. */
enum class FileDeleteBlock { Mixed, Root, AudioFolder }

/** Which selected items are originals or copies, and which file actions apply. */
data class FileSelectionInfo(
    val linkedTargets: List<LinkedFileTarget> = emptyList(),
    val moveItems: List<MoveItem> = emptyList(),
    val moveRoot: String? = null,
    val moveBlock: FileMoveBlock? = null,
    val deleteBlock: FileDeleteBlock? = null,
    val summary: FileSelectionSummary = FileSelectionSummary(),
    val canDeleteOriginals: Boolean = false,
    val hasFileActions: Boolean = false,
)

sealed interface ActionsSheet {
    data class BookMenu(
        val book: BookItem,
        val fromDetails: Boolean = false,
        val fromHome: Boolean = false,
        val collectionId: String? = null,
        val folderPath: String? = null,
    ) : ActionsSheet

    data class GroupMenu(
        val group: LibraryGroup,
        val browse: LibraryBrowse,
        val path: List<LibrarySegment>,
        val books: List<BookItem>? = null,
        val loading: Boolean = true,
        val isCurrentOpen: Boolean = false,
        val linkedFolder: Boolean = false,
        val rootFolder: Boolean = false,
        /** The Library's filter: [books] are only that kind. */
        val media: LibraryMediaFilter = LibraryMediaFilter.All,
        /** An audiobook made of a folder of files is in here, shown or not. */
        val holdsAudioFolder: Boolean = false,
    ) : ActionsSheet

    data class BatchMenu(
        val title: SelectionTitle,
        val books: List<BookItem> = emptyList(),
        val loading: Boolean = true,
        val collectionId: String? = null,
        val allowFileDelete: Boolean = false,
        val deleteCollection: LibraryGroup? = null,
        val browse: LibraryBrowse = LibraryBrowse.AllBooks,
        val files: FileSelectionInfo = FileSelectionInfo(),
        /** What deleting the copies removes: a selected folder goes with the books the filter hides. */
        val deleteBooks: List<BookItem> = books,
    ) : ActionsSheet

    data class AddToCollection(
        val bookIds: List<String>,
        val collections: List<CollectionSummary> = emptyList(),
        val holdingIds: Set<String> = emptySet(),
        val loading: Boolean = true,
        val error: CollectionError? = null,
    ) : ActionsSheet

    data class CreateCollection(
        val bookIds: List<String> = emptyList(),
        val name: String = "",
        val error: CollectionError? = null,
        val busy: Boolean = false,
        val token: Long = 0,
    ) : ActionsSheet

    data class RenameCollection(
        val collectionId: String,
        val originalName: String,
        val name: String,
        val error: CollectionError? = null,
        val busy: Boolean = false,
        val token: Long = 0,
    ) : ActionsSheet

    data class ConfirmDeleteCollection(
        val collectionId: String,
        val name: String,
    ) : ActionsSheet

    data class ConfirmDeleteBooks(
        val title: SelectionTitle,
        val bookIds: List<String>,
        val singleBookTitle: String? = null,
        val titlesById: Map<String, String> = emptyMap(),
    ) : ActionsSheet

    data class NewFolder(
        val parent: String,
        val parentName: String? = null,
        val name: String = "",
        val error: LinkedFileError? = null,
        val busy: Boolean = false,
        val token: Long = 0,
        val returnToMove: MoveItems? = null,
    ) : ActionsSheet

    data class RenameFolder(
        val folder: String,
        val originalName: String,
        val name: String,
        val error: LinkedFileError? = null,
        val busy: Boolean = false,
        val token: Long = 0,
    ) : ActionsSheet

    data class MoveItems(
        val items: List<MoveItem>,
        val title: SelectionTitle,
        val treeRoot: String,
        val destination: String,
        val folders: List<LibraryGroup> = emptyList(),
        val loading: Boolean = true,
        val loadFailed: Boolean = false,
        val error: LinkedFileError? = null,
        val busy: Boolean = false,
        val token: Long = 0,
    ) : ActionsSheet

    data class PendingDelete(
        val targets: List<LinkedFileTarget>,
        val title: SelectionTitle,
        val token: Long = 0,
    ) : ActionsSheet

    data class ConfirmLinkedDelete(
        val preview: LinkedDeletePreview,
        val title: SelectionTitle,
        val targets: List<LinkedFileTarget>,
        val token: Long = 0,
    ) : ActionsSheet

    data class DeleteBlocked(
        val preview: LinkedDeletePreview,
        val title: SelectionTitle,
    ) : ActionsSheet
}

data class BookActionsUiState(
    val sheet: ActionsSheet? = null,
    val home: HomeSnapshot? = null,
    val notice: ActionNotice? = null,
)

/**
 * Builds the scope query for resolving the books inside a Library group: those [media] shows, so
 * that a batch action leaves hidden books alone. Acting on a folder's files asks for all.
 */
internal fun groupScopeQuery(
    browse: LibraryBrowse,
    path: List<LibrarySegment>,
    group: LibraryGroup,
    media: LibraryMediaFilter,
): LibraryQuery = when (browse) {
    LibraryBrowse.Folders -> LibraryQuery(browse = LibraryBrowse.Folders, folder = group.key)
    LibraryBrowse.Authors, LibraryBrowse.Genres -> if (path.isEmpty()) {
        LibraryQuery(browse = browse, group = group.key)
    } else {
        LibraryQuery(browse = browse, group = path[0].key, series = group.key)
    }
    LibraryBrowse.Series, LibraryBrowse.Status, LibraryBrowse.Collections ->
        LibraryQuery(browse = browse, group = group.key)
    LibraryBrowse.AllBooks -> LibraryQuery(browse = LibraryBrowse.AllBooks)
}.copy(media = media)

/** Shared menus, collection management, batch actions and Undo across Home, Library and search. */
class BookActionsViewModel(
    private val core: VersoCore,
    private val onActionDone: (deletedCollectionId: String?) -> Unit = {},
    private val onLinkedFilesChanged: (LinkedFileChange) -> Unit = {},
) : ViewModel() {
    private val _state = MutableStateFlow(BookActionsUiState(home = core.library.homeSnapshot.value))
    val state: StateFlow<BookActionsUiState> = _state.asStateFlow()

    private var scopeJob: Job? = null
    private var collectionsJob: Job? = null
    private var fileBrowseJob: Job? = null
    private var noticeSeq = 0L
    private var fileSheetSeq = 0L
    private var moveLoadSeq = 0L

    private enum class LinkedEditKind { Create, Rename, Move }

    private data class PendingLinkedEdit(
        val kind: LinkedEditKind,
        val token: Long,
        val returnToMove: ActionsSheet.MoveItems? = null,
    )

    private fun nextFileToken(): Long = ++fileSheetSeq

    init {
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.library.homeSnapshot.collect { home ->
                _state.update { it.copy(home = home) }
            }
        }
    }

    fun openBookMenu(
        book: BookItem,
        fromDetails: Boolean = false,
        fromHome: Boolean = false,
        collectionId: String? = null,
        folderPath: String? = null,
    ) {
        scopeJob?.cancel()
        _state.update {
            it.copy(
                sheet = ActionsSheet.BookMenu(
                    book = book,
                    fromDetails = fromDetails,
                    fromHome = fromHome,
                    collectionId = collectionId,
                    folderPath = folderPath,
                ),
            )
        }
    }

    fun openGroupMenu(
        group: LibraryGroup,
        browse: LibraryBrowse,
        path: List<LibrarySegment>,
        media: LibraryMediaFilter,
        isCurrentOpen: Boolean = false,
    ) {
        scopeJob?.cancel()
        val query = if (isCurrentOpen) {
            when (browse) {
                LibraryBrowse.Folders -> LibraryQuery(browse = browse, folder = path.lastOrNull()?.key)
                LibraryBrowse.Authors, LibraryBrowse.Genres -> LibraryQuery(
                    browse = browse,
                    group = path.getOrNull(0)?.key,
                    series = path.getOrNull(1)?.key,
                )
                else -> LibraryQuery(browse = browse, group = path.getOrNull(0)?.key)
            }.copy(media = media)
        } else {
            groupScopeQuery(browse, path, group, media)
        }
        val isFolder = browse == LibraryBrowse.Folders
        val linked = isFolder && isLinkedFolderPath(group.key)
        _state.update {
            it.copy(
                sheet = ActionsSheet.GroupMenu(
                    group = group,
                    browse = browse,
                    path = path,
                    books = null,
                    loading = true,
                    isCurrentOpen = isCurrentOpen,
                    linkedFolder = linked,
                    rootFolder = linked && linkedRootOf(group.key) == group.key,
                    media = media,
                ),
            )
        }
        scopeJob = viewModelScope.launch {
            val books = core.library.scopeBooks(query).orEmpty()
            // Renaming, moving or deleting the folder takes the hidden books along.
            val all = if (linked && media != LibraryMediaFilter.All) {
                core.library.scopeBooks(query.copy(media = LibraryMediaFilter.All)).orEmpty()
            } else {
                books
            }
            _state.update { current ->
                val sheet = current.sheet as? ActionsSheet.GroupMenu ?: return@update current
                if (sheet.group.key != group.key || sheet.browse != browse) return@update current
                current.copy(
                    sheet = sheet.copy(
                        books = books,
                        loading = false,
                        holdsAudioFolder = all.any { it.isLinkedAudioFolder },
                    ),
                )
            }
        }
    }

    fun openSelectionActions(
        browse: LibraryBrowse,
        path: List<LibrarySegment>,
        selectedBooks: List<BookItem>,
        selectedGroups: List<LibraryGroup>,
        media: LibraryMediaFilter,
        collectionId: String? = null,
        folderKey: String? = null,
    ) {
        if (selectedBooks.isEmpty() && selectedGroups.isEmpty()) return
        scopeJob?.cancel()
        val isFolders = browse == LibraryBrowse.Folders
        val initialTitle = selectionTitle(
            selectedGroups = selectedGroups,
            looseBookCount = selectedBooks.size,
            singleBookTitle = selectedBooks.singleOrNull()?.title,
            isFolders = isFolders,
        )
        if (selectedGroups.isEmpty()) {
            val uniqueBooks = selectedBooks.distinctBy { it.id }
            val files = buildFileSelection(browse, uniqueBooks, emptyList(), emptyMap(), folderKey)
            _state.update {
                it.copy(
                    sheet = ActionsSheet.BatchMenu(
                        title = initialTitle,
                        books = uniqueBooks,
                        loading = false,
                        collectionId = collectionId,
                        allowFileDelete = canDeleteBooks(uniqueBooks, selectedGroupsCount = 0, browse = browse),
                        browse = browse,
                        files = files,
                    ),
                )
            }
            return
        }
        val singleCollection = if (
            browse == LibraryBrowse.Collections &&
            selectedBooks.isEmpty() &&
            selectedGroups.size == 1
        ) {
            selectedGroups.single()
        } else {
            null
        }
        _state.update {
            it.copy(
                sheet = ActionsSheet.BatchMenu(
                    title = initialTitle,
                    books = emptyList(),
                    loading = true,
                    collectionId = collectionId,
                    allowFileDelete = false,
                    deleteCollection = singleCollection,
                    browse = browse,
                ),
            )
        }
        scopeJob = viewModelScope.launch {
            val groupBookIds = linkedSetOf<String>()
            val resolved = linkedMapOf<String, BookItem>()
            // A folder's files go or stay together, whatever the filter shows.
            val folderBooks = linkedMapOf<String, List<BookItem>>()
            for (group in selectedGroups) {
                val query = groupScopeQuery(browse, path, group, media)
                val books = core.library.scopeBooks(query).orEmpty()
                folderBooks[group.key] = if (isFolders && media != LibraryMediaFilter.All) {
                    core.library.scopeBooks(query.copy(media = LibraryMediaFilter.All)).orEmpty()
                } else {
                    books
                }
                for (book in books) {
                    groupBookIds += book.id
                    resolved.putIfAbsent(book.id, book)
                }
            }
            val looseBooks = selectedBooks.filter { it.id !in groupBookIds }
            for (book in looseBooks) {
                resolved.putIfAbsent(book.id, book)
            }
            val finalTitle = selectionTitle(
                selectedGroups = selectedGroups,
                looseBookCount = looseBooks.size,
                singleBookTitle = looseBooks.singleOrNull()?.title,
                isFolders = isFolders,
            )
            val resolvedBooks = resolved.values.toList()
            val files = buildFileSelection(browse, selectedBooks, selectedGroups, folderBooks, folderKey)
            val deleteBooks = if (isFolders) {
                (folderBooks.values.flatten() + looseBooks).distinctBy { it.id }
            } else {
                resolvedBooks
            }
            _state.update { current ->
                val sheet = current.sheet as? ActionsSheet.BatchMenu ?: return@update current
                current.copy(
                    sheet = sheet.copy(
                        title = finalTitle,
                        books = resolvedBooks,
                        loading = false,
                        deleteBooks = deleteBooks,
                        allowFileDelete = canDeleteBooks(
                            books = deleteBooks,
                            selectedGroupsCount = selectedGroups.size,
                            browse = browse,
                        ),
                        files = files,
                    ),
                )
            }
        }
    }

    private fun buildFileSelection(
        browse: LibraryBrowse,
        selectedBooks: List<BookItem>,
        selectedGroups: List<LibraryGroup>,
        groupBooks: Map<String, List<BookItem>>,
        folderKey: String?,
    ): FileSelectionInfo {
        val isFolders = browse == LibraryBrowse.Folders
        val linkedFolders = if (isFolders) selectedGroups.filter { isLinkedFolderPath(it.key) } else emptyList()
        val copyFolders = if (isFolders) selectedGroups.filterNot { isLinkedFolderPath(it.key) } else emptyList()
        val linkedBooks = selectedBooks.filter { it.linked }
        val copyBooks = selectedBooks.filterNot { it.linked }
        val copyFolderBookIds = if (isFolders) {
            copyFolders.flatMap { group ->
                groupBooks[group.key].orEmpty().filterNot { it.linked }.map { it.id }
            }.distinct()
        } else {
            emptyList()
        }
        val copyBookIds = (copyBooks.map { it.id } + copyFolderBookIds).distinct()
        val linkedTargets = buildList {
            if (isFolders) {
                linkedFolders.forEach { add(LinkedFileTarget.Folder(it.key)) }
                linkedBooks.forEach { add(LinkedFileTarget.Book(it.id)) }
            } else if (selectedGroups.isEmpty()) {
                linkedBooks.forEach { add(LinkedFileTarget.Book(it.id)) }
            }
        }
        val summary = FileSelectionSummary(
            originalFolders = linkedFolders.size,
            originalBooks = linkedBooks.size,
            copyFolders = copyFolders.size,
            copyBooks = copyBooks.size,
        )
        val hasCopy = copyBooks.isNotEmpty() || copyFolders.isNotEmpty() || copyBookIds.isNotEmpty()
        val hasOriginal = linkedTargets.isNotEmpty()
        val hasRootFolder = linkedFolders.any { linkedRootOf(it.key) == it.key }
        val hasAudioFolder = linkedBooks.any { it.isLinkedAudioFolder } ||
            linkedFolders.any { group -> groupBooks[group.key].orEmpty().any { it.isLinkedAudioFolder } }
        val deleteBlock = when {
            hasRootFolder && (hasOriginal || hasCopy) -> FileDeleteBlock.Root
            hasOriginal && hasCopy -> FileDeleteBlock.Mixed
            hasAudioFolder -> FileDeleteBlock.AudioFolder
            else -> null
        }
        val canDeleteOriginals = hasOriginal && !hasCopy && deleteBlock == null
        var moveItems: List<MoveItem> = emptyList()
        var moveRoot: String? = null
        var moveBlock: FileMoveBlock? = null
        if (summary.hasAny || linkedTargets.isNotEmpty() || copyBookIds.isNotEmpty()) {
            moveBlock = when {
                hasOriginal && hasCopy -> FileMoveBlock.Mixed
                !hasOriginal && hasCopy -> FileMoveBlock.Copies
                hasAudioFolder -> FileMoveBlock.AudioFolder
                !isFolders -> FileMoveBlock.NotFolders
                else -> null
            }
            if (moveBlock == null) {
                val items = buildList {
                    linkedFolders.forEach { folder ->
                        add(
                            MoveItem(
                                target = LinkedFileTarget.Folder(folder.key),
                                parent = folder.key.substringBeforeLast('/').takeIf { it.isNotEmpty() },
                                name = folder.key.substringAfterLast('/'),
                            ),
                        )
                    }
                    linkedBooks.forEach { book ->
                        add(
                            MoveItem(
                                target = LinkedFileTarget.Book(book.id),
                                parent = folderKey,
                                name = book.title,
                            ),
                        )
                    }
                }
                val roots = items.map { item ->
                    when (val target = item.target) {
                        is LinkedFileTarget.Folder -> linkedRootOf(target.path)
                        is LinkedFileTarget.Book -> linkedRootOf(item.parent)
                    }
                }
                val rootFolder = items.any { item ->
                    (item.target as? LinkedFileTarget.Folder)?.let { target ->
                        linkedRootOf(target.path) == target.path
                    } == true
                }
                when {
                    items.isEmpty() -> moveBlock = FileMoveBlock.NoItems
                    rootFolder -> moveBlock = FileMoveBlock.Root
                    roots.any { it == null } -> moveBlock = FileMoveBlock.NotFolders
                    roots.distinct().size > 1 -> moveBlock = FileMoveBlock.DifferentTrees
                    else -> {
                        moveItems = items
                        moveRoot = roots.first()
                    }
                }
            }
        }
        return FileSelectionInfo(
            linkedTargets = linkedTargets,
            moveItems = moveItems,
            moveRoot = moveRoot,
            moveBlock = moveBlock,
            deleteBlock = deleteBlock,
            summary = summary,
            canDeleteOriginals = canDeleteOriginals,
            hasFileActions = summary.hasAny || linkedTargets.isNotEmpty() || copyBookIds.isNotEmpty(),
        )
    }

    fun openAddToCollection(bookIds: List<String>) {
        if (bookIds.isEmpty()) return
        collectionsJob?.cancel()
        val ids = bookIds.distinct()
        _state.update {
            it.copy(
                sheet = ActionsSheet.AddToCollection(
                    bookIds = ids,
                    loading = true,
                ),
            )
        }
        collectionsJob = viewModelScope.launch {
            val listResult = core.library.collections()
            val holdingResult = core.library.collectionsHolding(ids)
            _state.update { current ->
                val sheet = current.sheet as? ActionsSheet.AddToCollection ?: return@update current
                if (sheet.bookIds != ids) return@update current
                when {
                    listResult is CollectionResult.Failed -> current.copy(
                        sheet = sheet.copy(loading = false, error = listResult.error),
                    )
                    holdingResult is CollectionResult.Failed -> current.copy(
                        sheet = sheet.copy(loading = false, error = holdingResult.error),
                    )
                    listResult is CollectionResult.Loaded && holdingResult is CollectionResult.Loaded -> current.copy(
                        sheet = sheet.copy(
                            collections = listResult.value,
                            holdingIds = holdingResult.value.toSet(),
                            loading = false,
                            error = null,
                        ),
                    )
                    else -> current
                }
            }
        }
    }

    fun openCreateCollection(bookIds: List<String> = emptyList()) {
        _state.update {
            it.copy(sheet = ActionsSheet.CreateCollection(bookIds = bookIds.distinct(), token = nextFileToken()))
        }
    }

    fun openRenameCollection(collectionId: String, currentName: String) {
        _state.update {
            it.copy(
                sheet = ActionsSheet.RenameCollection(
                    collectionId = collectionId,
                    originalName = currentName,
                    name = currentName,
                    token = nextFileToken(),
                ),
            )
        }
    }

    fun openDeleteCollection(collectionId: String, name: String) {
        _state.update {
            it.copy(sheet = ActionsSheet.ConfirmDeleteCollection(collectionId = collectionId, name = name))
        }
    }

    fun openDeleteBooks(
        title: SelectionTitle,
        bookIds: List<String>,
        singleBookTitle: String? = null,
        titlesById: Map<String, String> = emptyMap(),
    ) {
        if (bookIds.isEmpty()) return
        _state.update {
            it.copy(
                sheet = ActionsSheet.ConfirmDeleteBooks(
                    title = title,
                    bookIds = bookIds.distinct(),
                    singleBookTitle = singleBookTitle,
                    titlesById = titlesById,
                ),
            )
        }
    }

    fun openNewFolder(parent: String, parentName: String? = null) {
        if (!isLinkedFolderPath(parent)) return
        _state.update {
            it.copy(sheet = ActionsSheet.NewFolder(parent = parent, parentName = parentName, token = nextFileToken()))
        }
    }

    fun updateNewFolderName(name: String) {
        val trimmed = name.take(FILE_NAME_MAX_CHARS)
        _state.update { current ->
            val sheet = current.sheet as? ActionsSheet.NewFolder ?: return@update current
            if (sheet.busy) current else current.copy(sheet = sheet.copy(name = trimmed, error = null))
        }
    }

    fun submitNewFolder() {
        val sheet = _state.value.sheet as? ActionsSheet.NewFolder ?: return
        if (sheet.busy) return
        val name = sheet.name.trim()
        val token = sheet.token
        if (name.isEmpty()) {
            _state.update { current ->
                val active = current.sheet as? ActionsSheet.NewFolder ?: return@update current
                if (active.token != token) current else current.copy(sheet = active.copy(error = LinkedFileError.InvalidName))
            }
            return
        }
        _state.update { current ->
            val active = current.sheet as? ActionsSheet.NewFolder ?: return@update current
            if (active.token != token) current else current.copy(sheet = active.copy(busy = true, error = null))
        }
        viewModelScope.launch {
            val result = core.linked.createLinkedFolder(sheet.parent, name)
            onEdited(PendingLinkedEdit(LinkedEditKind.Create, token, sheet.returnToMove), result ?: UNAVAILABLE)
        }
    }

    fun openRenameFolder(folder: String, currentName: String) {
        if (!isLinkedFolderPath(folder) || folder == linkedRootOf(folder)) return
        _state.update {
            it.copy(
                sheet = ActionsSheet.RenameFolder(
                    folder = folder,
                    originalName = currentName,
                    name = currentName,
                    token = nextFileToken(),
                ),
            )
        }
    }

    fun updateRenameFolderName(name: String) {
        val trimmed = name.take(FILE_NAME_MAX_CHARS)
        _state.update { current ->
            val sheet = current.sheet as? ActionsSheet.RenameFolder ?: return@update current
            if (sheet.busy) current else current.copy(sheet = sheet.copy(name = trimmed, error = null))
        }
    }

    fun submitRenameFolder() {
        val sheet = _state.value.sheet as? ActionsSheet.RenameFolder ?: return
        if (sheet.busy) return
        val name = sheet.name.trim()
        val token = sheet.token
        if (name.isEmpty()) {
            _state.update { current ->
                val active = current.sheet as? ActionsSheet.RenameFolder ?: return@update current
                if (active.token != token) current else current.copy(sheet = active.copy(error = LinkedFileError.InvalidName))
            }
            return
        }
        if (name == sheet.originalName) {
            dismissSheet()
            return
        }
        _state.update { current ->
            val active = current.sheet as? ActionsSheet.RenameFolder ?: return@update current
            if (active.token != token) current else current.copy(sheet = active.copy(busy = true, error = null))
        }
        viewModelScope.launch {
            val result = core.linked.renameLinkedFolder(sheet.folder, name)
            onEdited(PendingLinkedEdit(LinkedEditKind.Rename, token), result ?: UNAVAILABLE)
        }
    }

    fun openMoveFolder(folder: String, name: String) {
        val root = linkedRootOf(folder) ?: return
        if (folder == root) return
        val parent = folder.substringBeforeLast('/')
        openMoveSelection(
            items = listOf(MoveItem(LinkedFileTarget.Folder(folder), parent, name)),
            title = SelectionTitle.Single(name),
            root = root,
            initialDestination = parent,
        )
    }

    fun openMoveBook(book: BookItem, folderPath: String) {
        if (!book.linked) return
        val root = linkedRootOf(folderPath) ?: return
        openMoveSelection(
            items = listOf(MoveItem(LinkedFileTarget.Book(book.id), folderPath, book.title)),
            title = SelectionTitle.Single(book.title),
            root = root,
            initialDestination = folderPath,
        )
    }

    fun openMoveSelection(
        items: List<MoveItem>,
        title: SelectionTitle,
        root: String,
        initialDestination: String? = null,
    ) {
        if (items.isEmpty()) return
        val candidate = initialDestination ?: items.mapNotNull { it.parent }.distinct().singleOrNull() ?: root
        val destination = if (candidate == root || candidate.startsWith("$root/")) candidate else root
        val token = nextFileToken()
        fileBrowseJob?.cancel()
        _state.update {
            it.copy(
                sheet = ActionsSheet.MoveItems(
                    items = items,
                    title = title,
                    treeRoot = root,
                    destination = destination,
                    loading = true,
                    token = token,
                ),
            )
        }
        loadMoveFolders(destination, token)
    }

    fun navigateMoveTo(destination: String) {
        val sheet = _state.value.sheet as? ActionsSheet.MoveItems ?: return
        if (sheet.busy) return
        if (destination != sheet.treeRoot && !destination.startsWith("${sheet.treeRoot}/")) return
        val token = sheet.token
        fileBrowseJob?.cancel()
        moveLoadSeq++
        _state.update { current ->
            val active = current.sheet as? ActionsSheet.MoveItems ?: return@update current
            if (active.token != token) {
                current
            } else {
                current.copy(
                    sheet = active.copy(
                        destination = destination,
                        folders = emptyList(),
                        loading = true,
                        loadFailed = false,
                        error = null,
                    ),
                )
            }
        }
        loadMoveFolders(destination, token)
    }

    fun openNewFolderFromMove() {
        val move = _state.value.sheet as? ActionsSheet.MoveItems ?: return
        if (move.busy) return
        val parentName = move.destination
            .takeIf { it != move.treeRoot }
            ?.substringAfterLast('/')
            ?.takeIf { it.isNotBlank() }
        _state.update {
            it.copy(
                sheet = ActionsSheet.NewFolder(
                    parent = move.destination,
                    parentName = parentName,
                    token = nextFileToken(),
                    returnToMove = move,
                ),
            )
        }
    }

    fun submitMove() {
        val sheet = _state.value.sheet as? ActionsSheet.MoveItems ?: return
        if (sheet.busy || sheet.loading) return
        val moving = sheet.items.filter { it.parent != sheet.destination }
        val insideItself = sheet.items.any { item ->
            val folder = (item.target as? LinkedFileTarget.Folder)?.path ?: return@any false
            sheet.destination == folder || sheet.destination.startsWith("$folder/")
        }
        if (moving.isEmpty() || insideItself) return
        val token = sheet.token
        _state.update { current ->
            val active = current.sheet as? ActionsSheet.MoveItems ?: return@update current
            if (active.token != token) current else current.copy(sheet = active.copy(busy = true, error = null))
        }
        viewModelScope.launch {
            val result = core.linked.moveLinkedItems(moving.map { it.target }, sheet.destination)
            onEdited(PendingLinkedEdit(LinkedEditKind.Move, token), result ?: UNAVAILABLE)
        }
    }

    private fun loadMoveFolders(destination: String, token: Long) {
        fileBrowseJob?.cancel()
        val sequence = ++moveLoadSeq
        fileBrowseJob = viewModelScope.launch {
            val listing = core.library.libraryListing(
                LibraryQuery(
                    sort = LibrarySort.Title,
                    groupSort = LibraryGroupSort.Name,
                    browse = LibraryBrowse.Folders,
                    folder = destination,
                ),
                LibraryQuerySource.Files,
            )
            if (sequence != moveLoadSeq) return@launch
            _state.update { current ->
                val sheet = current.sheet as? ActionsSheet.MoveItems ?: return@update current
                if (sheet.token != token || sheet.destination != destination) return@update current
                val movingFolders = sheet.items.mapNotNull { item ->
                    (item.target as? LinkedFileTarget.Folder)?.path
                }.toSet()
                current.copy(
                    sheet = sheet.copy(
                        folders = listing?.groups?.filterNot { it.key in movingFolders }.orEmpty(),
                        loading = false,
                        loadFailed = listing == null,
                    ),
                )
            }
        }
    }

    fun openDeleteLinked(targets: List<LinkedFileTarget>, title: SelectionTitle) {
        if (targets.isEmpty()) return
        val token = nextFileToken()
        fileBrowseJob?.cancel()
        _state.update {
            it.copy(sheet = ActionsSheet.PendingDelete(targets = targets, title = title, token = token))
        }
        viewModelScope.launch {
            onPreviewed(token, title, targets, core.linked.previewLinkedDelete(targets) ?: UNAVAILABLE)
        }
    }

    fun confirmDeleteLinked() {
        val sheet = _state.value.sheet as? ActionsSheet.ConfirmLinkedDelete ?: return
        val confirmation = sheet.preview.confirmation ?: return
        dismissSheet()
        viewModelScope.launch {
            onDeleteConfirmed(core.linked.confirmLinkedDelete(confirmation) ?: UNAVAILABLE)
        }
    }

    fun updateCollectionName(name: String) {
        val trimmed = name.take(COLLECTION_NAME_MAX_CHARS)
        _state.update { current ->
            when (val sheet = current.sheet) {
                is ActionsSheet.CreateCollection ->
                    current.copy(sheet = sheet.copy(name = trimmed, error = null))
                is ActionsSheet.RenameCollection ->
                    current.copy(sheet = sheet.copy(name = trimmed, error = null))
                else -> current
            }
        }
    }

    fun submitCreateCollection() {
        val sheet = _state.value.sheet as? ActionsSheet.CreateCollection ?: return
        if (sheet.busy) return
        val name = sheet.name.trim()
        if (name.isEmpty()) {
            _state.update { it.copy(sheet = sheet.copy(error = CollectionError.InvalidName)) }
            return
        }
        _state.update { it.copy(sheet = sheet.copy(busy = true, error = null)) }
        editCollection(CollectionAction.Create) { core.library.createCollection(name, sheet.bookIds) }
    }

    fun submitRenameCollection() {
        val sheet = _state.value.sheet as? ActionsSheet.RenameCollection ?: return
        if (sheet.busy) return
        val name = sheet.name.trim()
        if (name.isEmpty()) {
            _state.update { it.copy(sheet = sheet.copy(error = CollectionError.InvalidName)) }
            return
        }
        if (name == sheet.originalName) {
            dismissSheet()
            return
        }
        _state.update { it.copy(sheet = sheet.copy(busy = true, error = null)) }
        editCollection(CollectionAction.Rename) { core.library.renameCollection(sheet.collectionId, name) }
    }

    fun confirmDeleteCollection() {
        val sheet = _state.value.sheet as? ActionsSheet.ConfirmDeleteCollection ?: return
        dismissSheet()
        editCollection(CollectionAction.Delete) { core.library.deleteCollection(sheet.collectionId) }
    }

    fun toggleCollectionMembership(collectionId: String) {
        val sheet = _state.value.sheet as? ActionsSheet.AddToCollection ?: return
        val removing = collectionId in sheet.holdingIds
        dismissSheet()
        if (removing) {
            editCollection(CollectionAction.RemoveBooks) { core.library.removeFromCollection(collectionId, sheet.bookIds) }
        } else {
            editCollection(CollectionAction.AddBooks) { core.library.addToCollection(collectionId, sheet.bookIds) }
        }
    }

    fun removeFromCollection(collectionId: String, bookIds: List<String>) {
        if (bookIds.isEmpty()) return
        dismissSheet()
        editCollection(CollectionAction.RemoveBooks) {
            core.library.removeFromCollection(collectionId, bookIds.distinct())
        }
    }

    /**
     * Sends an edit and reports its outcome: on its own sheet while that is still open, and
     * otherwise as a notice.
     */
    private fun editCollection(action: CollectionAction, send: suspend () -> CollectionEditResult?) {
        val draft = when (action) {
            CollectionAction.Create -> _state.value.sheet as? ActionsSheet.CreateCollection
            CollectionAction.Rename -> _state.value.sheet as? ActionsSheet.RenameCollection
            else -> null
        }
        viewModelScope.launch {
            val result = send() ?: CollectionEditResult(error = CollectionError.Failed("unavailable"))
            // The user may have reopened the same form or continued typing.
            val sheet = draft?.takeIf { it === _state.value.sheet }
            draft?.let(::releaseCollectionForm)
            if (result.error != null) {
                when (sheet) {
                    is ActionsSheet.CreateCollection ->
                        _state.update { it.copy(sheet = sheet.copy(error = result.error, busy = false)) }
                    is ActionsSheet.RenameCollection ->
                        _state.update { it.copy(sheet = sheet.copy(error = result.error, busy = false)) }
                    else -> postNotice(collectionErrorMessageId(result.error))
                }
                return@launch
            }
            if (sheet != null) dismissSheet()
            onActionDone(result.change?.id?.takeIf { action == CollectionAction.Delete })
            result.undo?.let { postNotice(collectionActionMessageId(action), undo = UndoKind.Collection(it)) }
        }
    }

    /** Lets [sent]'s form send again, also after more typing; a form opened since is left alone. */
    private fun releaseCollectionForm(sent: ActionsSheet) {
        _state.update { current ->
            val sheet = current.sheet
            when {
                sheet is ActionsSheet.CreateCollection && sent is ActionsSheet.CreateCollection &&
                    sheet.token == sent.token -> current.copy(sheet = sheet.copy(busy = false))
                sheet is ActionsSheet.RenameCollection && sent is ActionsSheet.RenameCollection &&
                    sheet.token == sent.token -> current.copy(sheet = sheet.copy(busy = false))
                else -> current
            }
        }
    }

    fun applyBookAction(action: BookAction, bookIds: List<String>) {
        if (bookIds.isEmpty()) return
        dismissSheet()
        viewModelScope.launch {
            val result = core.bookActions.applyBookAction(action, bookIds.distinct())
            val undo = result?.undo?.let(UndoKind::Book)
            when {
                result?.error == BookActionError.PinLimit -> postNotice("action-pin-limit")
                result == null || (result.error != null && undo == null) -> postNotice("action-failed")
                else -> {
                    onActionDone(null)
                    when {
                        undo == null -> Unit
                        // Only the saved books are counted: the rest may also be gone or need no change.
                        result.error != null ->
                            postNotice("action-partial", count = result.changed.size.toLong(), undo = undo)
                        else -> postNotice(bookActionMessageId(action), undo = undo)
                    }
                }
            }
        }
    }

    fun undo(kind: UndoKind) {
        viewModelScope.launch {
            when (kind) {
                is UndoKind.Book -> onBooksUndone(core.bookActions.undoBookAction(kind.undo))
                is UndoKind.Finish -> onBooksUndone(core.bookActions.undoFinish(kind.undo))
                is UndoKind.Collection -> onCollectionUndone(core.library.undoCollectionEdit(kind.undo))
                is UndoKind.File -> onFileUndone(core.linked.undoLinkedFileAction(kind.requestId) ?: UNAVAILABLE)
            }
        }
    }

    fun dismissSheet() {
        scopeJob?.cancel()
        collectionsJob?.cancel()
        fileBrowseJob?.cancel()
        moveLoadSeq++
        val sheet = _state.value.sheet
        if (sheet is ActionsSheet.NewFolder && sheet.returnToMove != null) {
            val move = sheet.returnToMove
            val reload = move.loading || move.folders.isEmpty()
            _state.update {
                it.copy(
                    sheet = if (reload) {
                        move.copy(loading = true, loadFailed = false, error = null, busy = false)
                    } else {
                        move
                    },
                )
            }
            if (reload) loadMoveFolders(move.destination, move.token)
        } else {
            _state.update { it.copy(sheet = null) }
        }
    }

    fun noticeShown(id: Long) {
        _state.update { if (it.notice?.id == id) it.copy(notice = null) else it }
    }

    private fun onBooksUndone(result: BookActionResult?) {
        if (result == null || result.error != null) postNotice("action-failed") else onActionDone(null)
    }

    private fun onCollectionUndone(result: CollectionEditResult?) {
        when {
            result == null -> postNotice("action-failed")
            result.error != null -> postNotice(collectionErrorMessageId(result.error))
            else -> onActionDone(null)
        }
    }

    private fun onFileUndone(result: LinkedFileResult) {
        when {
            result.error != null -> postNotice(linkedErrorMessageId(result.error))
            result.change != null -> {
                onLinkedFilesChanged(result.change)
                val failure = result.change.failures.firstOrNull()
                postNotice(if (failure != null) linkedErrorMessageId(failure.error) else "file-undone")
            }
        }
    }

    /** Dismissing the sheet cancels the preview: its late result is dropped. */
    private fun onPreviewed(
        token: Long,
        title: SelectionTitle,
        targets: List<LinkedFileTarget>,
        result: LinkedFileResult,
    ) {
        if ((_state.value.sheet as? ActionsSheet.PendingDelete)?.token != token) return
        val preview = result.change?.preview
        if (result.error != null || preview == null) {
            _state.update { it.copy(sheet = null) }
            postNotice(linkedErrorMessageId(result.error ?: NO_REPLY))
            return
        }
        if (preview.confirmation == null || preview.folders > 0) {
            _state.update { it.copy(sheet = ActionsSheet.DeleteBlocked(preview, title)) }
        } else {
            _state.update {
                it.copy(
                    sheet = ActionsSheet.ConfirmLinkedDelete(
                        preview = preview,
                        title = title,
                        targets = targets,
                        token = token,
                    ),
                )
            }
        }
    }

    private fun onDeleteConfirmed(result: LinkedFileResult) {
        val change = result.change
        if (change != null) {
            onLinkedFilesChanged(change)
            val deleted = change.deletedIds.size
            val failed = change.failures.size
            when {
                deleted > 0 && failed > 0 -> postNotice(
                    "file-delete-partial",
                    args = mapOf("deleted" to deleted.toString(), "total" to (deleted + failed).toString()),
                )
                deleted > 0 -> postNotice("file-deleted", count = deleted.toLong())
                failed > 0 -> postNotice(linkedErrorMessageId(change.failures.first().error))
                else -> Unit
            }
        } else {
            postNotice(linkedErrorMessageId(result.error ?: NO_REPLY))
        }
    }

    /**
     * The worker finishes an edit after its sheet is dismissed, so the outcome and Undo are always
     * reported: on the sheet while it is open, and otherwise as a notice.
     */
    private fun onEdited(pending: PendingLinkedEdit, result: LinkedFileResult) {
        val current = _state.value.sheet
        val matching = when (pending.kind) {
            LinkedEditKind.Create -> (current as? ActionsSheet.NewFolder)?.takeIf { it.token == pending.token }
            LinkedEditKind.Rename -> (current as? ActionsSheet.RenameFolder)?.takeIf { it.token == pending.token }
            LinkedEditKind.Move -> (current as? ActionsSheet.MoveItems)?.takeIf { it.token == pending.token }
        }
        val change = result.change
        if (result.error != null || change == null) {
            val shown = result.error ?: NO_REPLY
            when (matching) {
                is ActionsSheet.NewFolder ->
                    _state.update { it.copy(sheet = matching.copy(busy = false, error = shown)) }
                is ActionsSheet.RenameFolder ->
                    _state.update { it.copy(sheet = matching.copy(busy = false, error = shown)) }
                is ActionsSheet.MoveItems ->
                    _state.update { it.copy(sheet = matching.copy(busy = false, error = shown)) }
                else -> postNotice(linkedErrorMessageId(shown))
            }
            return
        }
        onLinkedFilesChanged(change)
        val undo = change.undo?.let(UndoKind::File)
        when (pending.kind) {
            LinkedEditKind.Create -> onFolderCreated(pending, change, open = matching != null)
            LinkedEditKind.Rename -> {
                if (matching != null) _state.update { it.copy(sheet = null) }
                if (change.edits.any { it.target != it.result }) postNotice("file-folder-renamed", undo = undo)
            }
            LinkedEditKind.Move -> {
                if (matching != null) _state.update { it.copy(sheet = null) }
                val done = change.edits.size
                val failed = change.failures.size
                when {
                    failed > 0 && done > 0 -> postNotice(
                        "file-move-partial",
                        args = mapOf("moved" to done.toString(), "total" to (done + failed).toString()),
                        undo = undo,
                    )
                    done > 0 -> postNotice("file-moved", undo = undo)
                    failed > 0 -> postNotice(linkedErrorMessageId(change.failures.first().error))
                }
            }
        }
    }

    /** A folder created from the move chooser becomes its destination. */
    private fun onFolderCreated(pending: PendingLinkedEdit, change: LinkedFileChange, open: Boolean) {
        val move = pending.returnToMove
        val newPath = (change.edits.firstOrNull()?.result as? LinkedFileTarget.Folder)?.path
        if (open && move != null && newPath != null) {
            _state.update {
                it.copy(
                    sheet = move.copy(
                        destination = newPath,
                        folders = emptyList(),
                        loading = true,
                        loadFailed = false,
                        error = null,
                        busy = false,
                    ),
                )
            }
            loadMoveFolders(newPath, move.token)
            return
        }
        if (open) _state.update { it.copy(sheet = null) }
        postNotice("file-folder-created")
        // Back in the chooser before the folder existed: list it now.
        val chooser = _state.value.sheet as? ActionsSheet.MoveItems ?: return
        if (chooser.token == move?.token && !chooser.busy) loadMoveFolders(chooser.destination, chooser.token)
    }

    private fun postNotice(
        messageId: String,
        args: Map<String, String> = emptyMap(),
        count: Long? = null,
        undo: UndoKind? = null,
    ) {
        val id = ++noticeSeq
        _state.update {
            it.copy(notice = ActionNotice(id = id, messageId = messageId, args = args, count = count, undo = undo))
        }
    }

    private companion object {
        const val COLLECTION_NAME_MAX_CHARS = 50
        const val FILE_NAME_MAX_CHARS = 60

        /** The library couldn't be asked. */
        val UNAVAILABLE = LinkedFileResult(0, null, LinkedFileError.Failed("unavailable"))
        val NO_REPLY = LinkedFileError.Failed("no result")
    }
}

internal fun selectionTitle(
    selectedGroups: List<LibraryGroup>,
    looseBookCount: Int,
    singleBookTitle: String?,
    isFolders: Boolean,
): SelectionTitle {
    val groupCount = selectedGroups.size
    return when {
        groupCount == 1 && looseBookCount == 0 -> SelectionTitle.Single(selectedGroups[0].name)
        groupCount == 0 && looseBookCount == 1 && singleBookTitle != null -> SelectionTitle.Single(singleBookTitle)
        groupCount > 0 && looseBookCount > 0 -> SelectionTitle.Mixed(groupCount, looseBookCount, isFolders)
        groupCount > 0 -> SelectionTitle.Groups(groupCount, isFolders)
        else -> SelectionTitle.Books(looseBookCount)
    }
}

internal fun bookActionMessageId(action: BookAction): String = when (action) {
    BookAction.Pin -> "action-pinned"
    BookAction.Unpin -> "action-unpinned"
    BookAction.HideFromHome -> "action-hidden"
    BookAction.ShowOnHome -> "action-shown"
    BookAction.MarkFinished -> "action-marked-finished"
    BookAction.MarkUnfinished -> "action-marked-unfinished"
    BookAction.MarkDidNotFinish -> "action-marked-dnf"
}

internal fun collectionActionMessageId(action: CollectionAction): String = when (action) {
    CollectionAction.Create -> "action-collection-created"
    CollectionAction.Rename -> "action-collection-renamed"
    CollectionAction.Delete -> "action-collection-deleted"
    CollectionAction.AddBooks -> "action-collection-added"
    CollectionAction.RemoveBooks -> "action-collection-removed"
    CollectionAction.Undo -> "action-collection-undone"
}

internal fun collectionErrorMessageId(error: CollectionError): String = when (error) {
    CollectionError.InvalidName -> "collection-error-empty"
    CollectionError.DuplicateName -> "collection-error-duplicate"
    CollectionError.TooManyCollections -> "collection-error-too-many"
    CollectionError.TooManyBooks -> "collection-error-too-many-books"
    CollectionError.NotFound, is CollectionError.Failed -> "collection-error-failed"
}

/** Whether a Folders tab key is an original in Verso's linked display space. */
internal fun isLinkedFolderPath(path: String?): Boolean {
    if (path == null) return false
    val normalized = path.trimEnd('/')
    return normalized == LINKED_ROOT || normalized.startsWith("$LINKED_ROOT/")
}

/** The chosen folder root key (`/verso-linked/<store>/<tree>`) containing [path], if any. */
internal fun linkedRootOf(path: String?): String? {
    if (!isLinkedFolderPath(path)) return null
    val parts = path!!.trimEnd('/').split('/')
    if (parts.size < 4 || parts[0].isNotEmpty() || parts[1] != "verso-linked" ||
        parts[2].isEmpty() || parts[3].isEmpty()
    ) {
        return null
    }
    return parts.take(4).joinToString("/")
}

internal fun linkedErrorMessageId(error: LinkedFileError): String = when (error) {
    LinkedFileError.NotLinked -> "file-error-not-linked"
    LinkedFileError.InvalidName -> "file-error-invalid-name"
    LinkedFileError.RootProtected -> "file-error-root"
    LinkedFileError.AlreadyExists -> "file-error-exists"
    LinkedFileError.AlreadyHere -> "file-error-already-here"
    LinkedFileError.Unsupported -> "file-error-unsupported"
    LinkedFileError.InsideItself -> "file-error-inside-itself"
    LinkedFileError.NotFound -> "file-error-not-found"
    LinkedFileError.Access -> "file-error-access"
    LinkedFileError.Unverifiable -> "file-error-unverifiable"
    LinkedFileError.Stale -> "file-error-stale"
    is LinkedFileError.Failed -> "file-error-failed"
}

internal fun fileMoveBlockMessageId(block: FileMoveBlock): String = when (block) {
    FileMoveBlock.Copies -> "file-move-copy-note"
    FileMoveBlock.Mixed -> "file-move-mixed-note"
    FileMoveBlock.DifferentTrees -> "file-move-tree-note"
    FileMoveBlock.Root -> "file-move-root-note"
    FileMoveBlock.NotFolders -> "file-move-folders-note"
    FileMoveBlock.NoItems -> "file-move-no-items-note"
    FileMoveBlock.AudioFolder -> "file-audio-folder-selection-note"
}

internal fun fileDeleteBlockMessageId(block: FileDeleteBlock): String = when (block) {
    FileDeleteBlock.Mixed -> "file-delete-mixed-hint"
    FileDeleteBlock.Root -> "file-root-note"
    FileDeleteBlock.AudioFolder -> "file-audio-folder-selection-note"
}

private const val LINKED_ROOT = "/verso-linked"
