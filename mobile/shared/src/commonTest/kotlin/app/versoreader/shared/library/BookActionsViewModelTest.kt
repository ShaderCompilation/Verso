package app.versoreader.shared.library

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.core.BookActionError
import app.versoreader.shared.core.BookAudio
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.CollectionAction
import app.versoreader.shared.core.CollectionChange
import app.versoreader.shared.core.CollectionError
import app.versoreader.shared.core.CollectionSummary
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.HomeBook
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryListing
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LinkedDeletePreview
import app.versoreader.shared.core.LinkedFileChange
import app.versoreader.shared.core.LinkedFileEdit
import app.versoreader.shared.core.LinkedFileError
import app.versoreader.shared.core.LinkedFileFailure
import app.versoreader.shared.core.LinkedFileResult
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancel
import kotlinx.coroutines.withContext
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class BookActionsViewModelTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun tileMenusActOnTheStateAsItIsWhenPressed() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val library = LibraryViewModel(core, SettingsStore(core))
        val actions = BookActionsViewModel(core)
        // Made before the reader moves, as the tiles keep theirs.
        val tiles = LibraryTileActions(library, actions)
        val book = book("l1", "Local Book", linked = false)

        library.setBrowse(LibraryBrowse.Collections)
        library.openGroup(LibraryGroup(key = "c1", name = "Favorites", bookCount = 1))
        advanceUntilIdle()
        tiles.book(book)
        assertEquals("c1", assertIs<ActionsSheet.BookMenu>(actions.state.value.sheet).collectionId)
        tiles.group(LibraryGroup(key = "c2", name = "Inner", bookCount = 1))
        assertEquals(listOf("c1"), assertIs<ActionsSheet.GroupMenu>(actions.state.value.sheet).path.map { it.key })

        library.setBrowse(LibraryBrowse.Folders)
        library.openGroup(LibraryGroup(key = "/books/SciFi", name = "SciFi", bookCount = 1))
        advanceUntilIdle()
        tiles.book(book)
        val menu = assertIs<ActionsSheet.BookMenu>(actions.state.value.sheet)
        assertNull(menu.collectionId)
        assertEquals(library.state.value.currentFolder, menu.folderPath)
        library.viewModelScope.cancel()
        actions.viewModelScope.cancel()
    }

    @Test
    fun deleteProtectionBlocksNonFolderGroupsAndLinkedBooks() = runTest(dispatcher) {
        val local = book("l1", "Local Book", linked = false)
        val linked = book("k1", "Linked Book", linked = true)

        assertTrue(canDeleteBooks(listOf(local)))
        assertFalse(canDeleteBooks(listOf(linked)))
        assertFalse(canDeleteBooks(listOf(local, linked)))
        assertTrue(canDeleteBooks(listOf(local), selectedGroupsCount = 1, browse = LibraryBrowse.Folders))
        assertFalse(canDeleteBooks(listOf(linked), selectedGroupsCount = 1, browse = LibraryBrowse.Folders))
        assertFalse(canDeleteBooks(listOf(local), selectedGroupsCount = 1, browse = LibraryBrowse.Collections))
        assertFalse(canDeleteBooks(listOf(local), selectedGroupsCount = 1, browse = LibraryBrowse.Authors))
        assertFalse(canDeleteBooks(listOf(local), selectedGroupsCount = 1, browse = LibraryBrowse.Series))
        assertFalse(canDeleteBooks(listOf(local), selectedGroupsCount = 1, browse = LibraryBrowse.Genres))
        assertFalse(canDeleteBooks(listOf(local), selectedGroupsCount = 1, browse = LibraryBrowse.Status))

        val core = FakeVersoCore()
        core.library.onScopeBooks = { listOf(local) }
        val viewModel = BookActionsViewModel(core)

        // Single selected Collection omits file deletion and offers collection deletion instead.
        val col = LibraryGroup(key = "c1", name = "Favorites", bookCount = 1)
        viewModel.openSelectionActions(
            browse = LibraryBrowse.Collections,
            path = emptyList(),
            selectedBooks = emptyList(),
            selectedGroups = listOf(col),
            media = LibraryMediaFilter.All,
        )
        advanceUntilIdle()
        val colSheet = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertFalse(colSheet.allowFileDelete)
        assertEquals(col, colSheet.deleteCollection)

        // Selected Folder with only local books allows file deletion; adding a linked book disables it.
        val folder = LibraryGroup(key = "/books/SciFi", name = "SciFi", bookCount = 1)
        viewModel.openSelectionActions(
            browse = LibraryBrowse.Folders,
            path = emptyList(),
            selectedBooks = emptyList(),
            selectedGroups = listOf(folder),
            media = LibraryMediaFilter.All,
        )
        advanceUntilIdle()
        val folderSheet = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertTrue(folderSheet.allowFileDelete)
        assertNull(folderSheet.deleteCollection)

        core.library.onScopeBooks = { listOf(local, linked) }
        viewModel.openSelectionActions(
            browse = LibraryBrowse.Folders,
            path = emptyList(),
            selectedBooks = emptyList(),
            selectedGroups = listOf(folder),
            media = LibraryMediaFilter.All,
        )
        advanceUntilIdle()
        val linkedFolderSheet = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertFalse(linkedFolderSheet.allowFileDelete)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun menuOptionsUpdateForPinHideFinishedAndDidNotFinish() {
        val reading = book("r", "The Waves", status = BookStatus.Reading, progress = 4200)
        val pinned = book("p", "The Odyssey", status = BookStatus.Reading, progress = 1500, pinned = true)
        val hidden = book("h", "Dune", status = BookStatus.Reading, progress = 2000, hidden = true)
        val unread = book("u", "Kidnapped", status = BookStatus.Unread)
        val finished = book("f", "Alice", status = BookStatus.Finished, progress = 10_000, pinned = true)
        val dnf = book("d", "Middlemarch", status = BookStatus.DidNotFinish, progress = 1200)
        val home = HomeSnapshot(
            current = HomeBook(reading, progress = 4200, lastOpened = 100),
            others = listOf(HomeBook(pinned, progress = 1500, lastOpened = 90, pinned = true)),
        )

        val readingHome = homeMenuOptions(reading, home)
        assertTrue(readingHome.showPin && !readingHome.pinned)
        assertTrue(readingHome.showHide && !readingHome.hidden)

        val pinnedHome = homeMenuOptions(pinned, home)
        assertTrue(pinnedHome.showPin && pinnedHome.pinned)
        assertTrue(pinnedHome.showHide && !pinnedHome.hidden)

        val hiddenHome = homeMenuOptions(hidden, home)
        assertTrue(hiddenHome.showPin && !hiddenHome.pinned)
        assertTrue(hiddenHome.showHide && hiddenHome.hidden)

        val unreadHome = homeMenuOptions(unread, home)
        assertTrue(unreadHome.showPin && !unreadHome.pinned)
        assertFalse(unreadHome.showHide)

        val dnfHome = homeMenuOptions(dnf, home)
        assertFalse(dnfHome.showPin)
        assertFalse(dnfHome.showHide)

        // Status toggles reflect single and mixed selections.
        val allFinished = statusMenuOptions(listOf(finished))
        assertTrue(allFinished.allFinished)
        assertFalse(allFinished.showDnf)

        val allDnf = statusMenuOptions(listOf(dnf))
        assertFalse(allDnf.allFinished)
        assertTrue(allDnf.showDnf && allDnf.allDnf)

        val mixed = statusMenuOptions(listOf(finished, reading, dnf))
        assertFalse(mixed.allFinished)
        assertTrue(mixed.showDnf && !mixed.allDnf)
    }

    @Test
    fun mixedSelectionDeduplicatesGroupAndLooseBooks() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val dune1 = book("d1", "Dune", status = BookStatus.Reading, progress = 5000)
        val dune2 = book("d2", "Dune Messiah", status = BookStatus.Unread)
        val standalone = book("s1", "The Waves", status = BookStatus.Finished)
        val folder = LibraryGroup(key = "/books/SciFi", name = "SciFi", bookCount = 2)
        core.library.onScopeBooks = { query ->
            if (query.browse == LibraryBrowse.Folders && query.folder == "/books/SciFi") {
                listOf(dune1, dune2)
            } else {
                emptyList()
            }
        }
        val viewModel = BookActionsViewModel(core)

        // Select the folder plus one book already inside it and one loose book outside it.
        viewModel.openSelectionActions(
            browse = LibraryBrowse.Folders,
            path = emptyList(),
            selectedBooks = listOf(dune1, standalone),
            selectedGroups = listOf(folder),
            media = LibraryMediaFilter.All,
        )
        advanceUntilIdle()

        val sheet = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertFalse(sheet.loading)
        assertEquals(listOf("d1", "d2", "s1"), sheet.books.map { it.id })
        assertEquals(SelectionTitle.Mixed(groupCount = 1, bookCount = 1, isFolders = true), sheet.title)

        // Applying batch MarkFinished sends the deduplicated ids and exposes Undo.
        viewModel.applyBookAction(BookAction.MarkFinished, sheet.books.map { it.id })
        advanceUntilIdle()
        assertEquals(listOf(BookAction.MarkFinished to listOf("d1", "d2", "s1")), core.bookActions.applied)
        core.bookActions.answer("d1", "d2")
        advanceUntilIdle()

        val notice = viewModel.state.value.notice!!
        assertEquals("action-marked-finished", notice.messageId)
        viewModel.undo(notice.undo!!)
        advanceUntilIdle()
        assertEquals(listOf(notice.undo), core.bookActions.undone.map(UndoKind::Book))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedOrRefusedActionSaysWhyWithoutUndo() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = BookActionsViewModel(core)
        fun expect(messageId: String) {
            val notice = viewModel.state.value.notice!!
            assertEquals(messageId, notice.messageId)
            assertNull(notice.undo)
            viewModel.noticeShown(notice.id)
        }

        viewModel.applyBookAction(BookAction.Pin, listOf("b4"))
        advanceUntilIdle()
        core.bookActions.answer(error = BookActionError.PinLimit)
        advanceUntilIdle()
        expect("action-pin-limit")

        viewModel.applyBookAction(BookAction.MarkFinished, listOf("b4", "b5"))
        advanceUntilIdle()
        core.bookActions.answer(error = BookActionError.Failed("disk full"))
        advanceUntilIdle()
        expect("action-failed")

        core.bookActions.available = false
        viewModel.applyBookAction(BookAction.MarkFinished, listOf("b4"))
        advanceUntilIdle()
        expect("action-failed")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aBatchThatStoppedPartwayCountsAndUndoesWhatItSaved() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = BookActionsViewModel(core)
        viewModel.applyBookAction(BookAction.MarkFinished, listOf("b4", "b5", "b6"))
        advanceUntilIdle()
        core.bookActions.answer("b4", "b5", error = BookActionError.Failed("disk full"))
        advanceUntilIdle()

        val notice = viewModel.state.value.notice!!
        assertEquals("action-partial", notice.messageId)
        assertEquals(2, notice.count)
        viewModel.undo(notice.undo!!)
        advanceUntilIdle()
        assertEquals(listOf(notice.undo), core.bookActions.undone.map(UndoKind::Book))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun undoOfAFinishLeftByTheReaderRefreshesOrSaysItFailed() = runTest(dispatcher) {
        val core = FakeVersoCore()
        var refreshes = 0
        val viewModel = BookActionsViewModel(core, onActionDone = { refreshes++ })
        val finish = FinishUndo("b1", finishedAt = 200)

        viewModel.undo(UndoKind.Finish(finish))
        advanceUntilIdle()
        core.bookActions.answer("b1")
        advanceUntilIdle()
        assertEquals(listOf(finish), core.bookActions.undoneFinishes)
        assertEquals(1, refreshes)
        assertNull(viewModel.state.value.notice)

        viewModel.undo(UndoKind.Finish(finish))
        advanceUntilIdle()
        core.bookActions.answer(error = BookActionError.Failed("disk full"))
        advanceUntilIdle()
        assertEquals(1, refreshes)
        assertEquals("action-failed", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun collectionsCreateMembershipRenameDeleteAndUndo() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.library.collectionList = listOf(
            CollectionSummary("c1", "Favorites", availableCount = 2, coverKeys = emptyList()),
            CollectionSummary("c2", "To read", availableCount = 1, coverKeys = emptyList()),
        )
        core.library.collectionsHoldingResult = listOf("c1")
        var deletedOpenCollection: String? = null
        val viewModel = BookActionsViewModel(core, onActionDone = { deletedOpenCollection = it })
        fun change(action: CollectionAction, id: String, name: String? = null) =
            CollectionChange(action, id, name, books = listOf("b1"), collections = emptyList())

        // Open membership sheet and verify current membership is reflected.
        viewModel.openAddToCollection(listOf("b1"))
        advanceUntilIdle()
        val addSheet = assertIs<ActionsSheet.AddToCollection>(viewModel.state.value.sheet)
        assertEquals(setOf("c1"), addSheet.holdingIds)
        assertEquals(listOf("Favorites", "To read"), addSheet.collections.map { it.name })

        // Tapping a held collection removes from it; tapping an unheld one adds to it.
        viewModel.toggleCollectionMembership("c1")
        advanceUntilIdle()
        assertEquals(listOf("c1" to listOf("b1")), core.library.collectionRemoves)
        core.library.answerCollectionEdit(change(CollectionAction.RemoveBooks, "c1"))
        advanceUntilIdle()
        assertEquals("action-collection-removed", viewModel.state.value.notice?.messageId)

        viewModel.openAddToCollection(listOf("b1"))
        advanceUntilIdle()
        viewModel.toggleCollectionMembership("c2")
        advanceUntilIdle()
        assertEquals(listOf("c2" to listOf("b1")), core.library.collectionAdds)
        core.library.answerCollectionEdit(error = CollectionError.TooManyBooks)
        advanceUntilIdle()
        assertEquals("collection-error-too-many-books", viewModel.state.value.notice?.messageId)
        assertNull(viewModel.state.value.notice?.undo)

        // Creating a collection validates empty name and surfaces duplicate-name error inline.
        viewModel.openCreateCollection(listOf("b1"))
        viewModel.submitCreateCollection()
        assertEquals(
            CollectionError.InvalidName,
            assertIs<ActionsSheet.CreateCollection>(viewModel.state.value.sheet).error,
        )
        viewModel.updateCollectionName("Favorites")
        viewModel.submitCreateCollection()
        advanceUntilIdle()
        assertEquals(listOf("Favorites" to listOf("b1")), core.library.collectionCreates)
        core.library.answerCollectionEdit(error = CollectionError.DuplicateName)
        advanceUntilIdle()
        assertEquals(
            CollectionError.DuplicateName,
            assertIs<ActionsSheet.CreateCollection>(viewModel.state.value.sheet).error,
        )

        // An answer that is there before the call returns closes the sheet and offers Undo too.
        viewModel.updateCollectionName("Classics")
        core.library.answerCollectionEdit(change(CollectionAction.Create, "c3", "Classics"))
        viewModel.submitCreateCollection()
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("action-collection-created", viewModel.state.value.notice?.messageId)
        assertIs<UndoKind.Collection>(viewModel.state.value.notice?.undo)

        // An answer leaves a sheet opened since alone; deleting reports the collection.
        viewModel.openRenameCollection("c1", "Favorites")
        viewModel.updateCollectionName("Best")
        viewModel.submitRenameCollection()
        advanceUntilIdle()
        assertEquals(listOf("c1" to "Best"), core.library.collectionRenames)
        viewModel.dismissSheet()
        viewModel.openRenameCollection("c2", "To read")
        viewModel.updateCollectionName("Later")
        core.library.answerCollectionEdit(change(CollectionAction.Rename, "c1", "Best"))
        advanceUntilIdle()
        assertEquals("Later", assertIs<ActionsSheet.RenameCollection>(viewModel.state.value.sheet).name)
        assertEquals("action-collection-renamed", viewModel.state.value.notice?.messageId)

        viewModel.submitRenameCollection()
        viewModel.updateCollectionName("This month")
        core.library.answerCollectionEdit(error = CollectionError.DuplicateName)
        advanceUntilIdle()
        assertNull(assertIs<ActionsSheet.RenameCollection>(viewModel.state.value.sheet).error)
        assertEquals("collection-error-duplicate", viewModel.state.value.notice?.messageId)

        viewModel.openDeleteCollection("c1", "Best")
        viewModel.confirmDeleteCollection()
        advanceUntilIdle()
        assertEquals(listOf("c1"), core.library.collectionDeletes)
        core.library.answerCollectionEdit(change(CollectionAction.Delete, "c1", "Best"))
        advanceUntilIdle()
        assertEquals("c1", deletedOpenCollection)
        val deleteNotice = viewModel.state.value.notice!!
        assertEquals("action-collection-deleted", deleteNotice.messageId)
        val undo = assertIs<UndoKind.Collection>(deleteNotice.undo)
        viewModel.undo(undo)
        advanceUntilIdle()
        assertEquals(listOf(undo.undo), core.library.collectionUndos)
        core.library.answerCollectionEdit(error = CollectionError.TooManyCollections)
        advanceUntilIdle()
        assertEquals("collection-error-too-many", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aCollectionNameFormSendsOneRequestUntilItIsAnswered() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = BookActionsViewModel(core)
        fun change(action: CollectionAction, name: String) =
            CollectionChange(action, "c1", name, books = emptyList(), collections = emptyList())

        viewModel.openCreateCollection()
        viewModel.updateCollectionName("Favorites")
        viewModel.submitCreateCollection()
        viewModel.submitCreateCollection()
        advanceUntilIdle()
        assertEquals(1, core.library.collectionCreates.size)

        // A failed request can be sent again, and so can a reopened form's.
        core.library.answerCollectionEdit(error = CollectionError.Failed("unavailable"))
        advanceUntilIdle()
        viewModel.submitCreateCollection()
        advanceUntilIdle()
        assertEquals(2, core.library.collectionCreates.size)
        viewModel.dismissSheet()
        viewModel.openCreateCollection()
        viewModel.updateCollectionName("Classics")
        viewModel.submitCreateCollection()
        advanceUntilIdle()
        assertEquals(3, core.library.collectionCreates.size)

        // The old form's answer does not release the reopened one.
        core.library.answerCollectionEdit(change(CollectionAction.Create, "Favorites"))
        advanceUntilIdle()
        viewModel.submitCreateCollection()
        advanceUntilIdle()
        assertEquals(3, core.library.collectionCreates.size)
        core.library.answerCollectionEdit(change(CollectionAction.Create, "Classics"))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)

        // Typing while a rename is unanswered does not release it either.
        viewModel.openRenameCollection("c1", "Classics")
        viewModel.updateCollectionName("Best")
        viewModel.submitRenameCollection()
        viewModel.submitRenameCollection()
        viewModel.updateCollectionName("Later")
        viewModel.submitRenameCollection()
        advanceUntilIdle()
        assertEquals(listOf("c1" to "Best"), core.library.collectionRenames)
        core.library.answerCollectionEdit(change(CollectionAction.Rename, "Best"))
        advanceUntilIdle()
        viewModel.submitRenameCollection()
        advanceUntilIdle()
        assertEquals(listOf("c1" to "Best", "c1" to "Later"), core.library.collectionRenames)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun librarySelectionAndDeletedOpenCollectionExit() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val bookA = book("a", "First")
        val groupF = LibraryGroup("col-1", "Favorites", bookCount = 1)
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(bookA))
        core.library.onLibraryListing = { query, _ ->
            if (query.browse == LibraryBrowse.Collections && query.group == null) {
                LibraryListing(books = emptyList(), groups = listOf(groupF))
            } else {
                LibraryListing(books = listOf(bookA), groups = emptyList())
            }
        }
        val library = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        library.setBrowse(LibraryBrowse.Collections)
        advanceUntilIdle()
        library.startSelection()
        library.selectAll()
        assertEquals(setOf("col-1"), library.state.value.selectedGroupKeys)
        assertEquals(1, library.state.value.selectedCount)
        library.cancelSelection()
        assertFalse(library.state.value.selectionActive)
        assertEquals(0, library.state.value.selectedCount)

        // Deleting the open collection leads back to the top of Collections, listed once.
        library.openGroup(groupF)
        advanceUntilIdle()
        assertEquals("col-1", library.state.value.currentCollectionId)
        val actions = BookActionsViewModel(core, onActionDone = library::onActionDone)
        core.library.listingQueries.clear()
        actions.openDeleteCollection("col-1", "Favorites")
        actions.confirmDeleteCollection()
        val change = CollectionChange(CollectionAction.Delete, "col-1", null, books = emptyList(), collections = emptyList())
        core.library.answerCollectionEdit(change)
        advanceUntilIdle()
        assertTrue(library.state.value.path.isEmpty())
        assertEquals(
            listOf(null),
            core.library.listingQueries.filter { it.browse == LibraryBrowse.Collections }.map { it.group },
        )
        actions.viewModelScope.cancel()
        library.viewModelScope.cancel()
    }

    @Test
    fun fileSelectionsIdentifyOriginalsCopiesRootsAndMixedBlocks() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val local = book("l1", "Local Copy", linked = false)
        val linked = book("k1", "Original", linked = true)
        val rootKey = "/verso-linked/store/tree"
        val copyFolder = LibraryGroup("/books/Copy", "Copy", bookCount = 1)
        val linkedFolder = LibraryGroup("$rootKey/Alpha", "Alpha", bookCount = 1, linked = true)
        val root = LibraryGroup(rootKey, "Store", bookCount = 1, linked = true)
        core.library.onScopeBooks = { query ->
            when (query.folder) {
                "/books/Copy" -> listOf(local)
                "$rootKey/Alpha", rootKey -> listOf(linked)
                else -> emptyList()
            }
        }
        val viewModel = BookActionsViewModel(core)

        viewModel.openSelectionActions(LibraryBrowse.Folders, emptyList(), emptyList(), listOf(copyFolder), LibraryMediaFilter.All)
        advanceUntilIdle()
        val copy = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileSelectionSummary(copyFolders = 1), copy.files.summary)
        assertEquals(FileMoveBlock.Copies, copy.files.moveBlock)
        assertNull(copy.files.deleteBlock)
        assertTrue(copy.files.hasFileActions)
        assertFalse(copy.files.canDeleteOriginals)
        assertEquals(emptyList(), copy.files.linkedTargets)
        assertTrue(copy.allowFileDelete)
        assertEquals(listOf("l1"), copy.books.map { it.id })

        viewModel.openSelectionActions(LibraryBrowse.Folders, emptyList(), emptyList(), listOf(root), LibraryMediaFilter.All)
        advanceUntilIdle()
        val rootSheet = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileSelectionSummary(originalFolders = 1), rootSheet.files.summary)
        assertEquals(FileMoveBlock.Root, rootSheet.files.moveBlock)
        assertEquals(FileDeleteBlock.Root, rootSheet.files.deleteBlock)
        assertFalse(rootSheet.files.canDeleteOriginals)

        viewModel.openSelectionActions(LibraryBrowse.Folders, emptyList(), emptyList(), listOf(linkedFolder), LibraryMediaFilter.All)
        advanceUntilIdle()
        val original = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileSelectionSummary(originalFolders = 1), original.files.summary)
        assertNull(original.files.moveBlock)
        assertNull(original.files.deleteBlock)
        assertTrue(original.files.canDeleteOriginals)
        assertEquals(listOf(LinkedFileTarget.Folder(linkedFolder.key)), original.files.linkedTargets)

        viewModel.openSelectionActions(
            LibraryBrowse.Folders,
            emptyList(),
            emptyList(),
            listOf(linkedFolder, copyFolder),
            LibraryMediaFilter.All,
        )
        advanceUntilIdle()
        val mixedGroups = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileMoveBlock.Mixed, mixedGroups.files.moveBlock)
        assertEquals(FileDeleteBlock.Mixed, mixedGroups.files.deleteBlock)
        assertFalse(mixedGroups.files.canDeleteOriginals)

        viewModel.openSelectionActions(
            LibraryBrowse.AllBooks,
            emptyList(),
            listOf(linked, local),
            emptyList(),
            LibraryMediaFilter.All,
        )
        advanceUntilIdle()
        val mixedBooks = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileSelectionSummary(originalBooks = 1, copyBooks = 1), mixedBooks.files.summary)
        assertEquals(FileMoveBlock.Mixed, mixedBooks.files.moveBlock)
        assertEquals(FileDeleteBlock.Mixed, mixedBooks.files.deleteBlock)
        assertFalse(mixedBooks.files.canDeleteOriginals)
        assertFalse(mixedBooks.allowFileDelete)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun linkedFolderAudiobooksBlockMoveAndDeleteAlsoOfTheFoldersAroundThem() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = BookActionsViewModel(core)
        val audio = BookAudio(AudioKind.Audiobook, folder = true)
        val inFolder = book("sound", "Sound", linked = true).copy(audio = audio)
        val group = LibraryGroup("/verso-linked/store/tree/Alpha", "Alpha", 1, linked = true)
        core.library.onScopeBooks = { listOf(inFolder) }

        viewModel.openSelectionActions(LibraryBrowse.Folders, emptyList(), emptyList(), listOf(group), LibraryMediaFilter.All)
        advanceUntilIdle()
        val folders = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileMoveBlock.AudioFolder, folders.files.moveBlock)
        assertEquals(FileDeleteBlock.AudioFolder, folders.files.deleteBlock)

        viewModel.openSelectionActions(LibraryBrowse.AllBooks, emptyList(), listOf(inFolder), emptyList(), LibraryMediaFilter.All)
        advanceUntilIdle()
        val books = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(FileDeleteBlock.AudioFolder, books.files.deleteBlock)

        // A copy, or one file read in place, can be changed as any book.
        assertFalse(inFolder.copy(linked = false).isLinkedAudioFolder)
        assertFalse(inFolder.copy(audio = audio.copy(folder = false)).isLinkedAudioFolder)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFilteredGroupActsOnTheShownBooksButAFoldersFilesOnAll() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = BookActionsViewModel(core)
        val ebook = book("text", "Text", linked = true)
        val sound = book("sound", "Sound", linked = true).copy(audio = BookAudio(AudioKind.Audiobook, folder = true))
        // The core's answer for a filtered scope leaves the audiobook out.
        core.library.onScopeBooks = { query ->
            if (query.media == LibraryMediaFilter.Books) listOf(ebook) else listOf(ebook, sound)
        }
        val books = LibraryMediaFilter.Books
        val linked = LibraryGroup("/verso-linked/store/tree/Alpha", "Alpha", 1, linked = true)

        val author = LibraryGroup("ann", "Ann", 1)
        viewModel.openGroupMenu(author, LibraryBrowse.Authors, emptyList(), books)
        advanceUntilIdle()
        val authorMenu = assertIs<ActionsSheet.GroupMenu>(viewModel.state.value.sheet)
        assertEquals(listOf("text"), authorMenu.books?.map { it.id })
        assertEquals(listOf(books), core.library.scopeBookQueries.map { it.media })

        // The folder's menu still knows that moving it would take an audiobook along.
        viewModel.openGroupMenu(linked, LibraryBrowse.Folders, emptyList(), books)
        advanceUntilIdle()
        val folderMenu = assertIs<ActionsSheet.GroupMenu>(viewModel.state.value.sheet)
        assertEquals(listOf("text"), folderMenu.books?.map { it.id })
        assertTrue(folderMenu.holdsAudioFolder)

        viewModel.openSelectionActions(LibraryBrowse.Folders, emptyList(), emptyList(), listOf(linked), books)
        advanceUntilIdle()
        val selection = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(listOf("text"), selection.books.map { it.id })
        assertEquals(FileMoveBlock.AudioFolder, selection.files.moveBlock)
        assertEquals(FileDeleteBlock.AudioFolder, selection.files.deleteBlock)

        // Deleting a folder of copies removes all of it, and says so.
        core.library.onScopeBooks = { query ->
            val all = listOf(ebook.copy(linked = false), sound.copy(linked = false))
            if (query.media == books) all.take(1) else all
        }
        val copy = LibraryGroup("/books/Copy", "Copy", 1)
        viewModel.openSelectionActions(LibraryBrowse.Folders, emptyList(), emptyList(), listOf(copy), books)
        advanceUntilIdle()
        val copies = assertIs<ActionsSheet.BatchMenu>(viewModel.state.value.sheet)
        assertEquals(listOf("text"), copies.books.map { it.id })
        assertEquals(listOf("text", "sound"), copies.deleteBooks.map { it.id })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun linkedDeletePreviewBlocksFoldersCancelsSafelyAndHandlesConfirmErrors() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val changes = mutableListOf<LinkedFileChange>()
        val viewModel = BookActionsViewModel(core, onLinkedFilesChanged = { changes += it })
        val folder = LinkedFileTarget.Folder("/verso-linked/store/tree/Alpha")

        // Dismissing while the preview is in flight ignores its later result.
        viewModel.openDeleteLinked(listOf(folder), SelectionTitle.Single("Alpha"))
        advanceUntilIdle()
        val cancelledPreview = core.linked.lastLinkedPreviewRequest!!
        assertEquals(listOf(listOf<LinkedFileTarget>(folder)), core.linked.linkedDeletePreviews)
        assertIs<ActionsSheet.PendingDelete>(viewModel.state.value.sheet)
        viewModel.dismissSheet()
        core.linked.answerFile(
            LinkedFileResult(
                requestId = cancelledPreview,
                change = linkedChange(preview = LinkedDeletePreview(books = 1, folders = 1, confirmation = null)),
                error = null,
            ),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertNull(viewModel.state.value.notice)
        assertTrue(changes.isEmpty())

        // A preview with no confirmation explains why folders cannot be deleted.
        viewModel.openDeleteLinked(listOf(folder), SelectionTitle.Single("Alpha"))
        advanceUntilIdle()
        val blockedPreview = core.linked.lastLinkedPreviewRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                requestId = blockedPreview,
                change = linkedChange(preview = LinkedDeletePreview(books = 1, folders = 1, confirmation = null)),
                error = null,
            ),
        )
        advanceUntilIdle()
        val blocked = assertIs<ActionsSheet.DeleteBlocked>(viewModel.state.value.sheet)
        assertEquals(1, blocked.preview.folders)
        assertEquals(1, blocked.preview.books)
        viewModel.confirmDeleteLinked()
        assertTrue(core.linked.linkedDeleteConfirms.isEmpty())
        viewModel.dismissSheet()

        // Preview errors surface a readable notice and close the pending sheet.
        viewModel.openDeleteLinked(
            listOf(LinkedFileTarget.Folder("/verso-linked/store/tree")),
            SelectionTitle.Single("Store"),
        )
        advanceUntilIdle()
        val failedPreview = core.linked.lastLinkedPreviewRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                requestId = failedPreview,
                change = null,
                error = LinkedFileError.RootProtected,
            ),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("file-error-root", viewModel.state.value.notice?.messageId)

        // Dismissing a confirmation posts nothing.
        val target = LinkedFileTarget.Book("k1")
        viewModel.openDeleteLinked(listOf(target), SelectionTitle.Single("Original"))
        advanceUntilIdle()
        val previewReq = core.linked.lastLinkedPreviewRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                requestId = previewReq,
                change = linkedChange(preview = LinkedDeletePreview(books = 1, folders = 0, confirmation = 77L)),
                error = null,
            ),
        )
        advanceUntilIdle()
        assertEquals(77L, assertIs<ActionsSheet.ConfirmLinkedDelete>(viewModel.state.value.sheet).preview.confirmation)
        viewModel.dismissSheet()
        assertTrue(core.linked.linkedDeleteConfirms.isEmpty())

        // Confirming deletes one original book and reports its count.
        viewModel.openDeleteLinked(listOf(target), SelectionTitle.Single("Original"))
        advanceUntilIdle()
        val previewReq2 = core.linked.lastLinkedPreviewRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                requestId = previewReq2,
                change = linkedChange(preview = LinkedDeletePreview(books = 1, folders = 0, confirmation = 78L)),
                error = null,
            ),
        )
        advanceUntilIdle()
        viewModel.confirmDeleteLinked()
        advanceUntilIdle()
        assertEquals(listOf(78L), core.linked.linkedDeleteConfirms)
        assertNull(viewModel.state.value.sheet)
        val confirmReq = core.linked.lastLinkedConfirmRequest!!
        val deleted = linkedChange(deletedIds = listOf("k1"))
        core.linked.answerFile(LinkedFileResult(confirmReq, deleted, null))
        advanceUntilIdle()
        assertEquals(listOf(deleted), changes)
        assertEquals("file-deleted", viewModel.state.value.notice?.messageId)
        assertEquals(1L, viewModel.state.value.notice?.count)
        assertNull(viewModel.state.value.notice?.undo)

        // A confirm that cannot start or fails reports it without pretending success.
        viewModel.openDeleteLinked(listOf(target), SelectionTitle.Single("Original"))
        advanceUntilIdle()
        val previewReq3 = core.linked.lastLinkedPreviewRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                requestId = previewReq3,
                change = linkedChange(preview = LinkedDeletePreview(books = 1, folders = 0, confirmation = 79L)),
                error = null,
            ),
        )
        advanceUntilIdle()
        core.linked.linkedFileRequestsAvailable = false
        viewModel.confirmDeleteLinked()
        advanceUntilIdle()
        assertEquals("file-error-failed", viewModel.state.value.notice?.messageId)
        core.linked.linkedFileRequestsAvailable = true

        viewModel.openDeleteLinked(listOf(target), SelectionTitle.Single("Original"))
        advanceUntilIdle()
        val previewReq4 = core.linked.lastLinkedPreviewRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                requestId = previewReq4,
                change = linkedChange(preview = LinkedDeletePreview(books = 1, folders = 0, confirmation = 80L)),
                error = null,
            ),
        )
        advanceUntilIdle()
        viewModel.confirmDeleteLinked()
        advanceUntilIdle()
        val failedConfirm = core.linked.lastLinkedConfirmRequest!!
        core.linked.answerFile(
            LinkedFileResult(failedConfirm, null, LinkedFileError.Access),
        )
        advanceUntilIdle()
        assertEquals("file-error-access", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun newFolderAndRenameShowInlineErrorsAndReportEvenAfterDismissal() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val changes = mutableListOf<LinkedFileChange>()
        val viewModel = BookActionsViewModel(core, onLinkedFilesChanged = { changes += it })
        val root = "/verso-linked/store/tree"
        val alpha = "$root/Alpha"

        viewModel.openNewFolder(root, "Store")
        viewModel.updateNewFolderName("   ")
        viewModel.submitNewFolder()
        assertTrue(core.linked.linkedFolderCreates.isEmpty())
        assertEquals(
            LinkedFileError.InvalidName,
            assertIs<ActionsSheet.NewFolder>(viewModel.state.value.sheet).error,
        )
        viewModel.updateNewFolderName("Fresh")
        assertNull(assertIs<ActionsSheet.NewFolder>(viewModel.state.value.sheet).error)
        viewModel.submitNewFolder()
        advanceUntilIdle()
        assertEquals(listOf(root to "Fresh"), core.linked.linkedFolderCreates)
        val createReq = core.linked.lastLinkedCreateRequest!!

        // A dismissed create still finishes: the listing refreshes and a notice reports it.
        viewModel.dismissSheet()
        val created = linkedChange(
            edits = listOf(
                LinkedFileEdit(
                    LinkedFileTarget.Folder("$root/Fresh"),
                    LinkedFileTarget.Folder("$root/Fresh"),
                ),
            ),
        )
        core.linked.answerFile(LinkedFileResult(createReq, created, null))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals(listOf(created), changes)
        assertEquals("file-folder-created", viewModel.state.value.notice?.messageId)

        // Backend conflicts stay inline until the name changes.
        viewModel.openNewFolder(root, "Store")
        viewModel.updateNewFolderName("Fresh")
        viewModel.submitNewFolder()
        advanceUntilIdle()
        val duplicateReq = core.linked.lastLinkedCreateRequest!!
        core.linked.answerFile(LinkedFileResult(duplicateReq, null, LinkedFileError.AlreadyExists))
        advanceUntilIdle()
        val duplicateSheet = assertIs<ActionsSheet.NewFolder>(viewModel.state.value.sheet)
        assertFalse(duplicateSheet.busy)
        assertEquals(LinkedFileError.AlreadyExists, duplicateSheet.error)
        viewModel.dismissSheet()

        // Unchanged rename closes without a request; root rename is unavailable.
        viewModel.openRenameFolder(alpha, "Alpha")
        viewModel.submitRenameFolder()
        assertNull(viewModel.state.value.sheet)
        assertTrue(core.linked.linkedFolderRenames.isEmpty())
        viewModel.openRenameFolder(root, "Store")
        assertNull(viewModel.state.value.sheet)

        viewModel.openRenameFolder(alpha, "Alpha")
        viewModel.updateRenameFolderName("Beta")
        viewModel.submitRenameFolder()
        advanceUntilIdle()
        assertEquals(listOf(alpha to "Beta"), core.linked.linkedFolderRenames)
        val renameReq = core.linked.lastLinkedRenameRequest!!
        core.linked.answerFile(LinkedFileResult(renameReq, null, LinkedFileError.AlreadyExists))
        advanceUntilIdle()
        assertEquals(
            LinkedFileError.AlreadyExists,
            assertIs<ActionsSheet.RenameFolder>(viewModel.state.value.sheet).error,
        )
        viewModel.updateRenameFolderName("Gamma")
        viewModel.submitRenameFolder()
        advanceUntilIdle()
        val renameReq2 = core.linked.lastLinkedRenameRequest!!
        val renamed = linkedChange(
            edits = listOf(
                LinkedFileEdit(LinkedFileTarget.Folder(alpha), LinkedFileTarget.Folder("$root/Gamma")),
            ),
            undo = renameReq2,
        )
        core.linked.answerFile(LinkedFileResult(renameReq2, renamed, null))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals(renamed, changes.last())
        assertEquals("file-folder-renamed", viewModel.state.value.notice?.messageId)
        assertEquals(UndoKind.File(renameReq2), viewModel.state.value.notice?.undo)

        // A dismissed rename that fails says so without reopening the sheet.
        viewModel.openRenameFolder(alpha, "Alpha")
        viewModel.updateRenameFolderName("Delta")
        viewModel.submitRenameFolder()
        advanceUntilIdle()
        viewModel.dismissSheet()
        core.linked.answerFile(LinkedFileResult(core.linked.lastLinkedRenameRequest!!, null, LinkedFileError.Access))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("file-error-access", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun moveChooserCancelsStaleListingsMovesAndUndoes() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val changes = mutableListOf<LinkedFileChange>()
        val root = "/verso-linked/store/tree"
        val alpha = "$root/Alpha"
        val target = "$root/Target"
        val gate = CompletableDeferred<LibraryListing>()
        var holdListing = false
        core.library.onLibraryListing = { query, source ->
            assertEquals(LibraryQuerySource.Files, source)
            if (holdListing) {
                holdListing = false
                withContext(NonCancellable) { gate.await() }
            }
            when (query.folder) {
                root -> LibraryListing(
                    books = emptyList(),
                    groups = listOf(
                        LibraryGroup(alpha, "Alpha", bookCount = 0, linked = true),
                        LibraryGroup(target, "Target", bookCount = 0, linked = true),
                    ),
                )
                target -> LibraryListing(
                    books = emptyList(),
                    groups = listOf(LibraryGroup("$target/Child", "Child", bookCount = 0, linked = true)),
                )
                else -> LibraryListing(emptyList(), emptyList())
            }
        }
        val viewModel = BookActionsViewModel(core, onLinkedFilesChanged = { changes += it })

        holdListing = true
        viewModel.openMoveFolder(alpha, "Alpha")
        runCurrent()
        val loadingSheet = assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet)
        assertEquals(root, loadingSheet.destination)
        assertTrue(loadingSheet.loading)
        viewModel.dismissSheet()
        gate.complete(LibraryListing(emptyList(), emptyList()))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)

        viewModel.openMoveFolder(alpha, "Alpha")
        advanceUntilIdle()
        val atRoot = assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet)
        assertFalse(atRoot.loading)
        assertEquals(listOf(target), atRoot.folders.map { it.key })
        viewModel.submitMove()
        assertTrue(core.linked.linkedItemMoves.isEmpty())

        viewModel.navigateMoveTo(target)
        advanceUntilIdle()
        val atTarget = assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet)
        assertEquals(target, atTarget.destination)
        assertEquals(listOf("$target/Child"), atTarget.folders.map { it.key })
        viewModel.submitMove()
        advanceUntilIdle()
        assertEquals(
            listOf<Pair<List<LinkedFileTarget>, String>>(listOf(LinkedFileTarget.Folder(alpha)) to target),
            core.linked.linkedItemMoves,
        )
        assertTrue(assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet).busy)
        viewModel.submitMove()
        advanceUntilIdle()
        assertEquals(1, core.linked.linkedItemMoves.size)
        val moveReq = core.linked.lastLinkedMoveRequest!!
        val moved = linkedChange(
            edits = listOf(
                LinkedFileEdit(LinkedFileTarget.Folder(alpha), LinkedFileTarget.Folder("$target/Alpha")),
            ),
            undo = moveReq,
        )
        core.linked.answerFile(LinkedFileResult(moveReq, moved, null))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals(listOf(moved), changes)
        assertEquals("file-moved", viewModel.state.value.notice?.messageId)
        assertEquals(UndoKind.File(moveReq), viewModel.state.value.notice?.undo)

        viewModel.undo(UndoKind.File(moveReq))
        advanceUntilIdle()
        assertEquals(listOf(moveReq), core.linked.linkedFileUndos)
        val undoReq = core.linked.lastLinkedUndoRequest!!
        val undone = linkedChange(
            edits = listOf(
                LinkedFileEdit(LinkedFileTarget.Folder("$target/Alpha"), LinkedFileTarget.Folder(alpha)),
            ),
        )
        core.linked.answerFile(LinkedFileResult(undoReq, undone, null))
        advanceUntilIdle()
        assertEquals(undone, changes.last())
        assertEquals("file-undone", viewModel.state.value.notice?.messageId)
        assertNull(viewModel.state.value.notice?.undo)

        viewModel.undo(UndoKind.File(moveReq))
        advanceUntilIdle()
        val staleUndo = core.linked.lastLinkedUndoRequest!!
        val changesBeforeStale = changes.size
        core.linked.answerFile(LinkedFileResult(staleUndo, null, null))
        advanceUntilIdle()
        assertEquals("file-undone", viewModel.state.value.notice?.messageId)
        assertEquals(changesBeforeStale, changes.size)

        // A move that reports only a conflict failure surfaces that error and offers no Undo.
        viewModel.openMoveFolder(alpha, "Alpha")
        advanceUntilIdle()
        viewModel.navigateMoveTo(target)
        advanceUntilIdle()
        viewModel.submitMove()
        advanceUntilIdle()
        val conflictReq = core.linked.lastLinkedMoveRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                conflictReq,
                linkedChange(
                    failures = listOf(
                        LinkedFileFailure(LinkedFileTarget.Folder(alpha), LinkedFileError.AlreadyExists),
                    ),
                ),
                null,
            ),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("file-error-exists", viewModel.state.value.notice?.messageId)
        assertNull(viewModel.state.value.notice?.undo)

        // New folder inside the chooser returns there, and creating one defers to the new destination.
        viewModel.openMoveFolder(alpha, "Alpha")
        advanceUntilIdle()
        viewModel.openNewFolderFromMove()
        assertEquals(root, assertIs<ActionsSheet.NewFolder>(viewModel.state.value.sheet).parent)
        viewModel.dismissSheet()
        assertEquals(root, assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet).destination)
        viewModel.openNewFolderFromMove()
        viewModel.updateNewFolderName("Created")
        viewModel.submitNewFolder()
        advanceUntilIdle()
        val createReq = core.linked.lastLinkedCreateRequest!!
        core.linked.answerFile(
            LinkedFileResult(
                createReq,
                linkedChange(
                    edits = listOf(
                        LinkedFileEdit(
                            LinkedFileTarget.Folder("$root/Created"),
                            LinkedFileTarget.Folder("$root/Created"),
                        ),
                    ),
                ),
                null,
            ),
        )
        advanceUntilIdle()
        val movedDestination = assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet)
        assertEquals("$root/Created", movedDestination.destination)
        assertFalse(movedDestination.loading)

        // Leaving New folder while it is being created lists the chooser again once it exists.
        viewModel.openNewFolderFromMove()
        viewModel.updateNewFolderName("Late")
        viewModel.submitNewFolder()
        advanceUntilIdle()
        viewModel.dismissSheet()
        advanceUntilIdle()
        val late = LibraryGroup("$root/Created/Late", "Late", bookCount = 0, linked = true)
        core.library.onLibraryListing = { _, _ -> LibraryListing(emptyList(), listOf(late)) }
        val lateFolder = LinkedFileTarget.Folder(late.key)
        core.linked.answerFile(
            LinkedFileResult(
                core.linked.lastLinkedCreateRequest!!,
                linkedChange(edits = listOf(LinkedFileEdit(lateFolder, lateFolder))),
                null,
            ),
        )
        advanceUntilIdle()
        val chooser = assertIs<ActionsSheet.MoveItems>(viewModel.state.value.sheet)
        assertEquals("$root/Created", chooser.destination)
        assertEquals(listOf(late), chooser.folders)

        // Dismissing a running move keeps its result and Undo.
        viewModel.submitMove()
        advanceUntilIdle()
        viewModel.dismissSheet()
        val dismissedMove = core.linked.lastLinkedMoveRequest!!
        core.linked.answerFile(LinkedFileResult(dismissedMove, moved.copy(undo = dismissedMove), null))
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("file-moved", viewModel.state.value.notice?.messageId)
        assertEquals(UndoKind.File(dismissedMove), viewModel.state.value.notice?.undo)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun linkedFileErrorsAndUnavailableRequestsAreExplained() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = BookActionsViewModel(core)
        val root = "/verso-linked/store/tree"

        core.linked.linkedFileRequestsAvailable = false
        viewModel.openNewFolder(root, null)
        viewModel.updateNewFolderName("X")
        viewModel.submitNewFolder()
        advanceUntilIdle()
        val failedNew = assertIs<ActionsSheet.NewFolder>(viewModel.state.value.sheet)
        assertFalse(failedNew.busy)
        assertEquals(LinkedFileError.Failed("unavailable"), failedNew.error)
        viewModel.dismissSheet()

        viewModel.openDeleteLinked(
            listOf(LinkedFileTarget.Book("k1")),
            SelectionTitle.Single("Book"),
        )
        viewModel.dismissSheet()
        advanceUntilIdle()
        assertNull(viewModel.state.value.notice)

        viewModel.openDeleteLinked(
            listOf(LinkedFileTarget.Book("k1")),
            SelectionTitle.Single("Book"),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("file-error-failed", viewModel.state.value.notice?.messageId)

        assertEquals("file-error-not-linked", linkedErrorMessageId(LinkedFileError.NotLinked))
        assertEquals("file-error-invalid-name", linkedErrorMessageId(LinkedFileError.InvalidName))
        assertEquals("file-error-root", linkedErrorMessageId(LinkedFileError.RootProtected))
        assertEquals("file-error-exists", linkedErrorMessageId(LinkedFileError.AlreadyExists))
        assertEquals("file-error-already-here", linkedErrorMessageId(LinkedFileError.AlreadyHere))
        assertEquals("file-error-unsupported", linkedErrorMessageId(LinkedFileError.Unsupported))
        assertEquals("file-error-inside-itself", linkedErrorMessageId(LinkedFileError.InsideItself))
        assertEquals("file-error-not-found", linkedErrorMessageId(LinkedFileError.NotFound))
        assertEquals("file-error-access", linkedErrorMessageId(LinkedFileError.Access))
        assertEquals("file-error-unverifiable", linkedErrorMessageId(LinkedFileError.Unverifiable))
        assertEquals("file-error-stale", linkedErrorMessageId(LinkedFileError.Stale))
        assertEquals("file-error-failed", linkedErrorMessageId(LinkedFileError.Failed("x")))
        assertEquals("file-move-copy-note", fileMoveBlockMessageId(FileMoveBlock.Copies))
        assertEquals("file-move-mixed-note", fileMoveBlockMessageId(FileMoveBlock.Mixed))
        assertEquals("file-move-tree-note", fileMoveBlockMessageId(FileMoveBlock.DifferentTrees))
        assertEquals("file-move-root-note", fileMoveBlockMessageId(FileMoveBlock.Root))
        assertEquals("file-move-folders-note", fileMoveBlockMessageId(FileMoveBlock.NotFolders))
        assertEquals("file-move-no-items-note", fileMoveBlockMessageId(FileMoveBlock.NoItems))
        assertEquals("file-delete-mixed-hint", fileDeleteBlockMessageId(FileDeleteBlock.Mixed))
        assertEquals("file-root-note", fileDeleteBlockMessageId(FileDeleteBlock.Root))
        viewModel.viewModelScope.cancel()
    }

    private fun linkedChange(
        preview: LinkedDeletePreview? = null,
        deletedIds: List<String> = emptyList(),
        edits: List<LinkedFileEdit> = emptyList(),
        failures: List<LinkedFileFailure> = emptyList(),
        undo: Long? = null,
    ) = LinkedFileChange(
        preview = preview,
        deletedIds = deletedIds,
        edits = edits,
        failures = failures,
        undo = undo,
    )

    private fun book(
        id: String,
        title: String,
        status: BookStatus = BookStatus.Unread,
        progress: Int = 0,
        pinned: Boolean = false,
        hidden: Boolean = false,
        linked: Boolean = false,
    ) = BookItem(
        id = id,
        title = title,
        authors = "Author",
        series = "",
        seriesIndex = "",
        seriesNumber = "",
        format = "EPUB",
        coverKey = null,
        available = true,
        status = status,
        progress = progress,
        linked = linked,
        pinned = pinned,
        hidden = hidden,
    )
}
