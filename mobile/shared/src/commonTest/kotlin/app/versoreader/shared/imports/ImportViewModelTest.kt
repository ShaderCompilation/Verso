package app.versoreader.shared.imports

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.core.AudioLimit
import app.versoreader.shared.core.BookAudio
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.ImportResult
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LinkedBookCheck
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.SizeLimit
import app.versoreader.shared.test.FakeImportSource
import app.versoreader.shared.test.FakeImporter
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class ImportViewModelTest {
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
    fun aFailedFileInABatchReportsItsReasonAndTheRestImport() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        val broken = FakeImportSource("broken.epub")
        val duplicate = FakeImportSource("duplicate.epub")
        val good = FakeImportSource("good.epub")
        importer.unreadable += broken.displayName
        importer.picked = listOf(broken, duplicate, good)
        val viewModel = ImportViewModel(core, importer)

        viewModel.importFromPicker()
        advanceUntilIdle()
        assertEquals(1, core.library.importCalls.size)
        assertEquals("duplicate.epub", core.library.importCalls[0].displayName)
        assertEquals(ImportProgress(done = 1, total = 3, currentFile = "duplicate.epub"), viewModel.state.value.progress)

        core.library.completeImport(
            core.library.importCalls[0].requestId,
            ImportResult.Failed(ImportError.Duplicate("existing")),
        )
        advanceUntilIdle()
        assertEquals(2, core.library.importCalls.size)
        assertEquals("good.epub", core.library.importCalls[1].displayName)
        assertEquals(ImportProgress(done = 2, total = 3, currentFile = "good.epub"), viewModel.state.value.progress)

        core.library.completeImport(
            core.library.importCalls[1].requestId,
            ImportResult.Imported(book("good", "Good Book")),
        )
        advanceUntilIdle()

        val state = viewModel.state.value
        assertNull(state.progress)
        assertNull(state.openBook)
        val summary = state.summary
        assertEquals(1, summary?.imported)
        assertEquals(3, summary?.total)
        assertEquals(
            listOf(
                ImportFailureItem("broken.epub", ImportFailure.Unreadable),
                ImportFailureItem("duplicate.epub", ImportFailure.Refused(ImportError.Duplicate("existing"))),
            ),
            summary?.failures,
        )
        assertEquals(listOf<ImportSource>(broken, duplicate, good), importer.released)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSingleImportedBookOpensItsDetails() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        importer.picked = listOf(FakeImportSource("one.epub", "application/epub+zip"))
        val viewModel = ImportViewModel(core, importer)

        viewModel.importFromPicker()
        advanceUntilIdle()
        assertEquals("application/epub+zip", core.library.importCalls.single().mimeType)
        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Imported(book("one", "One")),
        )
        advanceUntilIdle()

        val state = viewModel.state.value
        assertEquals(1, state.summary?.imported)
        assertEquals(emptyList<ImportFailureItem>(), state.summary?.failures)
        assertEquals("one", state.openBook?.id)
        assertEquals(false, state.externalEntry)
        viewModel.openBookHandled()
        assertNull(viewModel.state.value.openBook)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSingleImportedAudiobookOpensLikeAnyOtherBook() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        importer.picked = listOf(FakeImportSource("one.m4b"))
        val viewModel = ImportViewModel(core, importer)

        viewModel.importFromPicker()
        advanceUntilIdle()
        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Imported(book("one", "One").copy(audio = BookAudio(AudioKind.Audiobook))),
        )
        advanceUntilIdle()

        assertEquals(1, viewModel.state.value.summary?.imported)
        assertEquals("one", viewModel.state.value.openBook?.id)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anImportReplyReachesTheWaitingCaller() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        importer.picked = listOf(FakeImportSource("waiting.epub"))
        val viewModel = ImportViewModel(core, importer)

        viewModel.importFromPicker()
        advanceUntilIdle()
        assertEquals(1, core.library.importCalls.size)
        assertNull(viewModel.state.value.summary)

        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Failed(ImportError.WorkerGone),
        )
        advanceUntilIdle()

        val state = viewModel.state.value
        assertNull(state.progress)
        assertEquals(
            listOf(ImportFailureItem("waiting.epub", ImportFailure.Refused(ImportError.WorkerGone))),
            state.summary?.failures,
        )
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun cancelStopsTheBatchAfterTheCurrentFile() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        val first = FakeImportSource("first.epub")
        val second = FakeImportSource("second.epub")
        val third = FakeImportSource("third.epub")
        importer.picked = listOf(first, second, third)
        val viewModel = ImportViewModel(core, importer)

        viewModel.importFromPicker()
        advanceUntilIdle()
        assertEquals(listOf("first.epub"), core.library.importCalls.map { it.displayName })
        viewModel.cancelBatch()
        assertEquals(true, viewModel.state.value.progress?.cancelling)

        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Imported(book("first", "First")),
        )
        advanceUntilIdle()

        assertEquals(1, core.library.importCalls.size)
        val state = viewModel.state.value
        assertNull(state.progress)
        assertEquals(1, state.summary?.imported)
        assertEquals(3, state.summary?.total)
        assertEquals(2, state.summary?.skipped)
        assertEquals(emptyList<ImportFailureItem>(), state.summary?.failures)
        assertEquals(listOf<ImportSource>(first), importer.released)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSingleDuplicateOpensTheExistingBook() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val existing = book("existing", "Existing")
        core.library.librarySnapshot.value = LibrarySnapshot(revision = 1, partial = false, cached = false, books = listOf(existing))
        val importer = FakeImporter()
        importer.picked = listOf(FakeImportSource("existing.epub"))
        val viewModel = ImportViewModel(core, importer)

        viewModel.importFromPicker()
        advanceUntilIdle()
        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Failed(ImportError.Duplicate("existing")),
        )
        advanceUntilIdle()

        val state = viewModel.state.value
        assertEquals("existing", state.openBook?.id)
        assertEquals(
            listOf(ImportFailureItem("existing.epub", ImportFailure.Refused(ImportError.Duplicate("existing")))),
            state.summary?.failures,
        )
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSecondBatchWaitsForTheSummaryToBeDismissed() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        val viewModel = ImportViewModel(core, importer)

        importer.incoming.tryEmit(listOf(FakeImportSource("one.epub")))
        advanceUntilIdle()
        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Imported(book("one", "One")),
        )
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.summary?.imported)

        importer.incoming.tryEmit(listOf(FakeImportSource("two.epub")))
        advanceUntilIdle()
        assertEquals(1, core.library.importCalls.size)
        assertEquals(1, viewModel.state.value.summary?.imported)

        viewModel.dismissSummary()
        advanceUntilIdle()
        assertEquals(listOf("one.epub", "two.epub"), core.library.importCalls.map { it.displayName })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSharedFileStartsAnImportBatch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        val viewModel = ImportViewModel(core, importer)

        importer.incoming.tryEmit(listOf(FakeImportSource("shared.epub")))
        advanceUntilIdle()
        assertEquals("shared.epub", core.library.importCalls.single().displayName)
        core.library.completeImport(core.library.importCalls.single().requestId, ImportResult.Imported(book("shared", "Shared")))
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.externalEntry)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSharedFileAlreadyLinkedOpensThatBookWithoutImporting() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val existing = book("linked", "Linked Book")
        core.linked.linkedBooks["books" to "doc-1"] = existing
        val importer = FakeImporter()
        val linked = FakeImportSource(
            displayName = "Linked Book.epub",
            document = ImportDocument("books", "doc-1"),
            temporary = true,
        )
        val viewModel = ImportViewModel(core, importer)

        importer.incoming.tryEmit(listOf(linked))
        advanceUntilIdle()
        assertEquals(listOf("books" to "doc-1"), core.linked.linkedBookQueries)
        assertEquals(emptyList(), core.library.importCalls)
        assertEquals(emptyList(), importer.opened)
        assertEquals(emptyList(), importer.released)
        val state = viewModel.state.value
        assertEquals("linked", state.openBook?.id)
        assertEquals(true, state.externalEntry)
        assertEquals(false, state.summary?.copiedFromTemporary)
        assertEquals(
            listOf(ImportFailureItem("Linked Book.epub", ImportFailure.Refused(ImportError.Duplicate("linked")))),
            state.summary?.failures,
        )
        viewModel.openBookHandled()
        advanceUntilIdle()
        assertNull(viewModel.state.value.openBook)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLinkedBookWhoseFolderLostAccessAsksToReconnectThenOpensIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val folder = LinkedFolder("content://books/tree/books", "books", "Books")
        val existing = book("linked", "Linked Book").copy(linked = true)
        core.linked.linkedBooks["books" to "doc-1"] = existing
        core.linked.linkedChecks[existing.id] = LinkedBookCheck.LostAccess(folder)
        val importer = FakeImporter().apply { folderPick = FolderPick.Linked(folder) }
        val shared = FakeImportSource(
            displayName = "Linked Book.epub",
            document = ImportDocument("books", "doc-1"),
            temporary = true,
        )
        val viewModel = ImportViewModel(core, importer)
        importer.incoming.tryEmit(listOf(shared))
        advanceUntilIdle()
        var state = viewModel.state.value
        assertEquals(ImportReconnect(existing, folder), state.reconnect)
        assertNull(state.openBook)
        assertEquals(emptyList(), core.library.importCalls)
        assertEquals(listOf(existing.id), core.linked.linkedCheckCalls)

        core.linked.linkedChecks[existing.id] = LinkedBookCheck.Open
        viewModel.reconnect()
        advanceUntilIdle()
        state = viewModel.state.value
        assertNull(state.reconnect)
        assertEquals(existing.id, state.openBook?.id)
        assertNull(state.summary)
        assertEquals(listOf(folder), core.linked.savedFolders)
        assertEquals(listOf<List<LinkedFolder>?>(listOf(folder)), core.linked.linkedScans)
        assertEquals(1, importer.folderPicksRequested)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun reconnectingThroughAnotherFolderWaitsForItsScanAndCanBeCancelled() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val folder = LinkedFolder("content://books/tree/books", "books", "Books")
        val parent = LinkedFolder("content://books/tree/parent", "books", "Parent")
        val existing = book("linked", "Linked Book").copy(linked = true)
        core.linked.linkedBooks["books" to "doc-1"] = existing
        core.linked.linkedChecks[existing.id] = LinkedBookCheck.LostAccess(folder)
        val scanned = CompletableDeferred<Unit>()
        core.linked.onLinkedRescan = {
            scanned.await()
            core.linked.linkedChecks[existing.id] = LinkedBookCheck.Open
        }
        val importer = FakeImporter().apply { folderPick = FolderPick.Linked(parent) }
        val shared = FakeImportSource("Linked Book.epub", document = ImportDocument("books", "doc-1"))
        val viewModel = ImportViewModel(core, importer)
        importer.incoming.tryEmit(listOf(shared))
        advanceUntilIdle()
        viewModel.reconnect()
        advanceUntilIdle()
        assertTrue(viewModel.state.value.reconnecting)
        assertEquals(listOf(listOf(parent)), core.linked.linkedRescans)

        viewModel.cancelReconnect()
        advanceUntilIdle()
        assertEquals(ImportUiState(externalEntry = true), viewModel.state.value)

        importer.incoming.tryEmit(listOf(shared))
        advanceUntilIdle()
        viewModel.reconnect()
        advanceUntilIdle()
        assertNull(viewModel.state.value.openBook)
        scanned.complete(Unit)
        advanceUntilIdle()
        assertNull(viewModel.state.value.reconnect)
        assertEquals(existing.id, viewModel.state.value.openBook?.id)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun cancellingWhileAChangedLinkedBookIsScannedStopsWaitingForIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val folder = LinkedFolder("content://books/tree/books", "books", "Books")
        val existing = book("linked", "Linked Book").copy(linked = true)
        core.linked.linkedBooks["books" to "doc-1"] = existing
        core.linked.linkedChecks[existing.id] = LinkedBookCheck.Changed(listOf(folder))
        core.linked.onLinkedRescan = { CompletableDeferred<Unit>().await() }
        val importer = FakeImporter()
        val viewModel = ImportViewModel(core, importer)
        importer.incoming.tryEmit(listOf(FakeImportSource("Linked Book.epub", document = ImportDocument("books", "doc-1"))))
        advanceUntilIdle()
        assertTrue(viewModel.state.value.progress != null)
        viewModel.cancelBatch()
        advanceUntilIdle()
        assertNull(viewModel.state.value.progress)
        assertNull(viewModel.state.value.openBook)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aContentDuplicateOfALinkedBookWhoseFolderLostAccessAsksToReconnect() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val folder = LinkedFolder("content://books/tree/books", "books", "Books")
        val existing = book("linked", "Linked Book").copy(linked = true)
        core.library.librarySnapshot.value = LibrarySnapshot(1, false, false, listOf(existing))
        core.linked.linkedChecks[existing.id] = LinkedBookCheck.LostAccess(folder)
        val importer = FakeImporter().apply {
            picked = listOf(FakeImportSource("copy.epub"))
            folderPick = FolderPick.Linked(folder)
        }
        val viewModel = ImportViewModel(core, importer)
        viewModel.importFromPicker()
        advanceUntilIdle()
        core.library.completeImport(
            core.library.importCalls.single().requestId,
            ImportResult.Failed(ImportError.Duplicate(existing.id)),
        )
        advanceUntilIdle()
        var state = viewModel.state.value
        assertEquals(ImportReconnect(existing, folder), state.reconnect)
        assertNull(state.openBook)
        assertEquals(listOf(existing.id), core.linked.linkedCheckCalls)

        core.linked.linkedChecks[existing.id] = LinkedBookCheck.Open
        viewModel.reconnect()
        advanceUntilIdle()
        state = viewModel.state.value
        assertNull(state.reconnect)
        assertEquals(existing.id, state.openBook?.id)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aChangedLinkedBookIsScannedAgainAndOpensWithoutTheReconnectDialog() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val folder = LinkedFolder("content://books/tree/books", "books", "Books")
        val existing = book("linked", "Linked Book").copy(linked = true)
        core.linked.linkedBooks["books" to "doc-1"] = existing
        core.linked.linkedChecks[existing.id] = LinkedBookCheck.Changed(listOf(folder))
        val importer = FakeImporter()
        val shared = FakeImportSource(
            displayName = "Linked Book.epub",
            document = ImportDocument("books", "doc-1"),
        )
        val viewModel = ImportViewModel(core, importer)
        importer.incoming.tryEmit(listOf(shared))
        advanceUntilIdle()
        val state = viewModel.state.value
        assertNull(state.reconnect)
        assertEquals(existing.id, state.openBook?.id)
        assertEquals(listOf(listOf(folder)), core.linked.linkedRescans)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTemporaryGrantIsCopiedAndTheSummaryExplainsWhy() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        val shared = FakeImportSource("shared.epub", temporary = true)
        val viewModel = ImportViewModel(core, importer)
        importer.incoming.tryEmit(listOf(shared))
        advanceUntilIdle()
        core.library.completeImport(core.library.importCalls.single().requestId, ImportResult.Imported(book("shared", "Shared")))
        advanceUntilIdle()
        val state = viewModel.state.value
        assertEquals(1, state.summary?.imported)
        assertEquals(true, state.summary?.copiedFromTemporary)
        assertEquals("shared", state.openBook?.id)
        assertEquals(true, state.externalEntry)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun multipleIntentsAreEachImportedAndASharedBookOpensOnce() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter()
        val viewModel = ImportViewModel(core, importer)

        importer.incoming.tryEmit(listOf(FakeImportSource("first.epub"), FakeImportSource("second.epub")))
        advanceUntilIdle()
        core.library.completeImport(core.library.importCalls[0].requestId, ImportResult.Imported(book("first", "First")))
        advanceUntilIdle()
        core.library.completeImport(core.library.importCalls[1].requestId, ImportResult.Imported(book("second", "Second")))
        advanceUntilIdle()
        val first = viewModel.state.value
        assertEquals(2, first.summary?.imported)
        assertNull(first.openBook)
        viewModel.dismissSummary()
        advanceUntilIdle()
        assertEquals(2, core.library.importCalls.size)

        importer.incoming.tryEmit(listOf(FakeImportSource("one.epub")))
        advanceUntilIdle()
        core.library.completeImport(core.library.importCalls[2].requestId, ImportResult.Imported(book("one", "One")))
        advanceUntilIdle()
        assertEquals("one", viewModel.state.value.openBook?.id)
        assertEquals(1, viewModel.state.value.summary?.imported)
        viewModel.openBookHandled()
        advanceUntilIdle()
        assertNull(viewModel.state.value.openBook)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun everyImportErrorHasItsOwnMessage() {
        val errors = listOf(
            ImportError.InvalidName,
            ImportError.UnsupportedFormat,
            ImportError.NameTooLong,
            ImportError.InvalidBook("not a valid EPUB"),
            ImportError.TooLarge(SizeLimit.Markdown),
            ImportError.TooLarge(SizeLimit.Fb2OrText),
            ImportError.TooLarge(SizeLimit.EpubOrAudio),
            ImportError.TooLarge(SizeLimit.Comic),
            ImportError.TooLarge(SizeLimit.Book),
            ImportError.HiddenText,
            ImportError.Drm,
            ImportError.Video,
            ImportError.AudioLeftOut(AudioLimit.Files),
            ImportError.AudioLeftOut(AudioLimit.Names),
            ImportError.Duplicate("book-1"),
            ImportError.NoSpace,
            ImportError.Io("disk full"),
            ImportError.WorkerGone,
        )
        val specs = errors.map { importErrorSpec(it) } + importFailureSpec(ImportFailure.Unreadable)
        assertEquals(specs.size, specs.toSet().size)
        assertEquals(
            setOf("markdown", "fb2-or-text", "epub-or-audio", "comic", "book"),
            errors.filterIsInstance<ImportError.TooLarge>().map { importErrorSpec(it).args["limit"] }.toSet(),
        )
    }

    private fun book(id: String, title: String) = BookItem(
        id = id,
        title = title,
        authors = "An Author",
        series = "",
        seriesIndex = "",
        seriesNumber = "",
        format = "EPUB",
        coverKey = null,
        available = true,
    )
}
