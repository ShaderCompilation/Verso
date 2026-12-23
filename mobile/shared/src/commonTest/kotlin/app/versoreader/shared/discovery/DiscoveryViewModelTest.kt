package app.versoreader.shared.discovery

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.LinkedFailure
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedFolderScan
import app.versoreader.shared.core.LinkedProblem
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.LinkedStep
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportStatus
import app.versoreader.shared.test.FakeImporter
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class DiscoveryViewModelTest {
    private val dispatcher = StandardTestDispatcher()
    private val folder = LinkedFolder("content://books/tree/novels", "books", "Novels")

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun book(id: String, linked: Boolean) = BookItem(
        id = id,
        title = id,
        authors = "",
        series = "",
        seriesIndex = "",
        seriesNumber = "",
        format = "EPUB",
        coverKey = null,
        available = true,
        linked = linked,
    )

    @Test
    fun aFolderLinkedByFirstLaunchIsKnownOnceItsScanStarts() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        core.linked.linkedFoldersList += folder
        core.linked.linkedScan.value = LinkedScan(running = true)
        advanceUntilIdle()
        assertEquals(listOf(folder), viewModel.state.value.roots.values.toList())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun foldersAndOriginalAndCopyCountsFollowTheCore() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            linked.linkedFoldersList += folder
            library.librarySnapshot.value = LibrarySnapshot(
                revision = 1,
                partial = false,
                cached = false,
                books = listOf(book("original", linked = true), book("copy", linked = false)),
            )
        }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        val settings = viewModel.state.value.settings
        assertEquals(listOf(folder), settings.folders)
        assertEquals(2, settings.bookCount)
        assertEquals(1, settings.linkedBooks)
        assertEquals(1, settings.managedBooks)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun addingAFolderScansItAndTemporaryAccessExplainsWhyNoFolderWasLinked() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val importer = FakeImporter().apply {
            folderPickQueue.add(FolderPick.Linked(folder))
            folderPickQueue.add(FolderPick.Temporary("Downloads"))
        }
        val viewModel = DiscoveryViewModel(core, importer)
        advanceUntilIdle()
        viewModel.addFolder()
        advanceUntilIdle()
        assertEquals(listOf<List<LinkedFolder>?>(listOf(folder)), core.linked.linkedScans)
        assertEquals(listOf(false), core.linked.linkedScanAutomatic)

        viewModel.addFolder()
        advanceUntilIdle()
        assertEquals(2, importer.folderPicksRequested)
        assertEquals(DiscoveryNotice.TemporaryFolder("Downloads"), viewModel.state.value.notice)
        viewModel.dismissNotice()
        assertNull(viewModel.state.value.notice)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aPickedFolderIsSavedAtOnceAndStaysListedWhileAnotherScanRuns() = runTest(dispatcher) {
        val other = LinkedFolder("content://books/tree/other", "books", "Other")
        val core = FakeVersoCore().apply {
            linked.linkedFoldersList += other
            linked.linkedScan.value = LinkedScan(
                running = true,
                folders = listOf(LinkedFolderScan(other, LinkedStep.Listing, files = 2)),
            )
            linked.saveFolderGate = CompletableDeferred()
        }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        viewModel.onFolderPicked(FolderPick.Linked(folder))
        runCurrent()
        assertTrue(viewModel.state.value.settings.folders.any { it.uri == folder.uri })

        // Another scan completes and refreshes the list before the save reply comes back.
        core.linked.linkedScan.value = LinkedScan(
            running = false,
            folders = listOf(LinkedFolderScan(other, LinkedStep.Done)),
        )
        runCurrent()
        assertTrue(viewModel.state.value.settings.folders.any { it.uri == folder.uri })

        core.linked.saveFolderGate!!.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(folder), core.linked.savedFolders)
        assertTrue(core.linked.linkedFoldersList.any { it.uri == folder.uri })
        assertEquals(listOf<List<LinkedFolder>?>(listOf(folder)), core.linked.linkedScans)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLateFolderPickIsLinkedLikeOneFromTheOpenPage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        viewModel.onFolderPicked(FolderPick.Linked(folder))
        advanceUntilIdle()
        assertEquals(listOf<List<LinkedFolder>?>(listOf(folder)), core.linked.linkedScans)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun reconnectingAFolderPicksAndScansItAgain() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            linked.linkedFoldersList += folder
            linked.linkedScan.value = LinkedScan(
                folders = listOf(
                    LinkedFolderScan(folder, LinkedStep.Done, problem = LinkedProblem.Access),
                ),
                failed = 0,
            )
        }
        val importer = FakeImporter().apply { folderPickQueue.add(FolderPick.Linked(folder)) }
        val viewModel = DiscoveryViewModel(core, importer)
        advanceUntilIdle()
        assertEquals(LinkedProblem.Access, viewModel.state.value.settings.scan.folders.single().problem)
        viewModel.reconnectFolder(folder)
        advanceUntilIdle()
        assertEquals(1, importer.folderPicksRequested)
        assertEquals(listOf<List<LinkedFolder>?>(listOf(folder)), core.linked.linkedScans)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun unlinkReleasesTheGrantOnlyAfterTheCoreSavedTheUnlink() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val importer = FakeImporter()
        val gate = CompletableDeferred<Unit>()
        core.linked.unlinkGate = gate
        val unlinked = mutableListOf<String>()
        val viewModel = DiscoveryViewModel(core, importer) { unlinked += it }
        advanceUntilIdle()
        val root = checkNotNull(core.linked.linkedFolderRoot(folder.uri))
        assertEquals(mapOf(root to folder), viewModel.state.value.roots)
        viewModel.askUnlink(folder)
        viewModel.confirmUnlink()
        advanceUntilIdle()
        assertEquals(listOf(folder.uri), core.linked.unlinkCalls)
        assertEquals(emptyList(), importer.releasedFolders, "the grant stays while the core hasn't saved")
        assertEquals(emptyList<String>(), unlinked)
        assertEquals(folder.uri, viewModel.state.value.unlinking)

        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(folder), importer.releasedFolders)
        assertEquals(listOf(root), unlinked)
        assertNull(viewModel.state.value.unlinking)
        assertTrue(viewModel.state.value.settings.folders.isEmpty())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aConfirmedUnlinkAndGrantReleaseSurviveTheViewModelBeingCancelled() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val importer = FakeImporter()
        val gate = CompletableDeferred<Unit>()
        core.linked.unlinkGate = gate
        val viewModel = DiscoveryViewModel(core, importer)
        advanceUntilIdle()
        viewModel.askUnlink(folder)
        viewModel.confirmUnlink()
        runCurrent()
        assertEquals(listOf(folder.uri), core.linked.unlinkCalls)
        viewModel.viewModelScope.cancel()
        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(folder), importer.releasedFolders)
    }

    @Test
    fun aFailedUnlinkKeepsTheGrantAndTellsTheUser() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            linked.linkedFoldersList += folder
            linked.unlinkResult = false
        }
        val importer = FakeImporter()
        val viewModel = DiscoveryViewModel(core, importer)
        advanceUntilIdle()
        viewModel.askUnlink(folder)
        viewModel.confirmUnlink()
        advanceUntilIdle()
        assertEquals(emptyList(), importer.releasedFolders)
        assertEquals(DiscoveryNotice.UnlinkFailed, viewModel.state.value.notice)
        assertEquals(listOf(folder), viewModel.state.value.settings.folders)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun scanProgressUpdatesWhileAReaderIsOpen() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            linked.linkedFoldersList += folder
            reader.value = FakeReaderSession("open-book")
            linked.linkedScan.value = LinkedScan(
                running = true,
                total = 1,
                folders = listOf(LinkedFolderScan(folder, LinkedStep.Listing, files = 10)),
            )
        }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.settings.scan.running)
        assertEquals(1, viewModel.state.value.settings.scan.total)

        core.linked.linkedScan.value = LinkedScan(
            running = false,
            total = 7,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Done)),
            failed = 1,
        )
        advanceUntilIdle()
        assertEquals(7, viewModel.state.value.settings.scan.total)
        assertEquals(1, viewModel.state.value.settings.scan.failed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anAskedScanShowsListingReadingAndDoneStatus() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        assertNull(viewModel.state.value.importStatus)

        core.linked.linkedScan.value = LinkedScan(
            running = true,
            automatic = false,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Listing)),
        )
        runCurrent()
        assertEquals(ImportStatus.Listing, viewModel.state.value.importStatus)

        core.linked.linkedScan.value = LinkedScan(
            running = false,
            automatic = false,
            total = 800,
            read = 120,
            unread = 680,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Done)),
        )
        runCurrent()
        assertEquals(ImportStatus.Reading(read = 120, total = 800), viewModel.state.value.importStatus)

        core.linked.linkedScan.value = LinkedScan(
            running = false,
            automatic = false,
            total = 800,
            read = 800,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Done)),
        )
        runCurrent()
        assertEquals(ImportStatus.Done(ready = 800, failed = 0), viewModel.state.value.importStatus)

        core.linked.linkedScan.value = LinkedScan(
            running = false,
            automatic = false,
            total = 797,
            read = 797,
            failed = 3,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Done)),
        )
        runCurrent()
        assertEquals(ImportStatus.Done(ready = 797, failed = 3), viewModel.state.value.importStatus)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readyShowsForAMomentAfterAnAskedScanOnly() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        fun scan(scan: LinkedScan): ImportStatus? {
            core.linked.linkedScan.value = scan.copy(folders = listOf(LinkedFolderScan(folder)))
            runCurrent()
            return viewModel.state.value.importStatus
        }

        scan(LinkedScan(running = true, automatic = false))
        assertEquals(ImportStatus.Done(339, 0), scan(LinkedScan(automatic = false, total = 339, read = 339)))
        advanceTimeBy(4_001)
        assertNull(viewModel.state.value.importStatus)
        // A later update to the same scan doesn't announce it again.
        assertNull(scan(LinkedScan(automatic = false, total = 338, read = 338)))

        // An automatic scan slow enough to show its progress ends without a result.
        scan(LinkedScan(running = true, automatic = true))
        advanceTimeBy(1_501)
        assertEquals(ImportStatus.Listing, viewModel.state.value.importStatus)
        assertNull(scan(LinkedScan(automatic = true, total = 340, read = 340)))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun unreadableBooksStayUntilDismissedOrAskedForAgain() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        fun scan(scan: LinkedScan): ImportStatus? {
            core.linked.linkedScan.value = scan.copy(folders = listOf(LinkedFolderScan(folder)))
            runCurrent()
            return viewModel.state.value.importStatus
        }
        val unreadable = ImportStatus.Done(ready = 7, failed = 3)
        val failed = LinkedScan(automatic = false, total = 7, read = 7, failed = 3)

        scan(LinkedScan(running = true, automatic = false))
        assertEquals(unreadable, scan(failed))
        advanceTimeBy(60_000)
        assertEquals(unreadable, viewModel.state.value.importStatus)
        // An automatic scan skips refused files, so its clean result doesn't clear them.
        assertEquals(unreadable, scan(LinkedScan(running = true, automatic = true)))
        assertEquals(unreadable, scan(LinkedScan(automatic = true, total = 7, read = 7)))

        assertEquals(ImportStatus.Listing, scan(LinkedScan(running = true, automatic = false)))
        assertEquals(unreadable, scan(failed))
        viewModel.dismissUnreadable()
        assertNull(viewModel.state.value.importStatus)
        assertNull(scan(failed.copy(failed = 4)))
        scan(LinkedScan(running = true, automatic = false))
        val listed = failed.copy(failed = 1, failures = listOf(failure("a")))
        assertEquals(ImportStatus.Done(ready = 7, failed = 1), scan(listed))
        viewModel.dismissUnreadable()
        viewModel.viewModelScope.cancel()

        // A new model, as after the activity is recreated, keeps it dismissed.
        val next = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        assertNull(next.state.value.importStatus)
        fun rescan(failures: List<LinkedFailure>): ImportStatus? {
            core.linked.linkedScan.value = LinkedScan(running = true, folders = listOf(LinkedFolderScan(folder)))
            runCurrent()
            core.linked.linkedScan.value = listed.copy(
                automatic = true,
                failed = failures.size,
                failures = failures,
                folders = listOf(LinkedFolderScan(folder)),
            )
            runCurrent()
            return next.state.value.importStatus
        }
        // A quick automatic scan shows only a book not dismissed before.
        assertNull(rescan(listOf(failure("a"))))
        assertEquals(ImportStatus.Done(ready = 7, failed = 2), rescan(listOf(failure("a"), failure("b"))))
        next.viewModelScope.cancel()
    }

    private fun failure(id: String) = LinkedFailure("books", id, "$id.epub", ImportError.Io("unreadable"))

    @Test
    fun aQuickAutomaticRescanShowsNoStatusLine() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()

        core.linked.linkedScan.value = LinkedScan(
            running = true,
            automatic = true,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Listing)),
        )
        runCurrent()
        assertNull(viewModel.state.value.importStatus)

        core.linked.linkedScan.value = LinkedScan(
            running = false,
            automatic = true,
            total = 12,
            read = 12,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Done)),
        )
        runCurrent()
        advanceTimeBy(2_000)
        runCurrent()
        assertNull(viewModel.state.value.importStatus)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSlowAutomaticRescanShowsItsStatusAndStopClearsIt() = runTest(dispatcher) {
        val core = FakeVersoCore().apply { linked.linkedFoldersList += folder }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()

        core.linked.linkedScan.value = LinkedScan(
            running = true,
            automatic = true,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Listing)),
        )
        runCurrent()
        advanceTimeBy(1_499)
        runCurrent()
        assertNull(viewModel.state.value.importStatus)
        advanceTimeBy(1)
        runCurrent()
        assertEquals(ImportStatus.Listing, viewModel.state.value.importStatus)

        core.linked.linkedScan.value = LinkedScan(
            running = false,
            automatic = true,
            stopped = true,
            unread = 3,
            total = 10,
            read = 7,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Stopped)),
        )
        runCurrent()
        assertNull(viewModel.state.value.importStatus)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun snapshotsWithUnchangedBookCountsDoNotEmit() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            linked.linkedFoldersList += folder
            library.librarySnapshot.value = LibrarySnapshot(
                revision = 1,
                partial = false,
                cached = false,
                books = listOf(book("a", linked = true)),
            )
        }
        val viewModel = DiscoveryViewModel(core, FakeImporter())
        advanceUntilIdle()
        var emissions = 0
        val job = launch { viewModel.state.collect { emissions++ } }
        runCurrent()
        val before = emissions

        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 2,
            partial = false,
            cached = false,
            books = listOf(book("a", linked = true)),
        )
        runCurrent()
        assertEquals(before, emissions)

        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 3,
            partial = false,
            cached = false,
            books = listOf(
                book("a", linked = true),
                book("b", linked = false),
            ),
        )
        runCurrent()
        assertEquals(before + 1, emissions)
        assertEquals(2, viewModel.state.value.settings.bookCount)
        assertEquals(1, viewModel.state.value.settings.linkedBooks)
        assertEquals(1, viewModel.state.value.settings.managedBooks)
        job.cancel()
        viewModel.viewModelScope.cancel()
    }
}
