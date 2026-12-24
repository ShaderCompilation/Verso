package app.versoreader.shared.firstlaunch

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportSummary
import app.versoreader.shared.imports.ImportUiState
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.test.FakeImporter
import app.versoreader.shared.test.FakeVersoCore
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
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class FirstLaunchViewModelTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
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

    private fun newInstall(step: FirstLaunchStep = FirstLaunchStep.Welcome) = FakeVersoCore().apply {
        settings.phoneSettings = settings.phoneSettings.copy(firstLaunchStep = step)
        library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
    }

    @Test
    fun aRestartContinuesFromTheSavedStepWithoutLookingAtBooks() = runTest(dispatcher) {
        for (step in FirstLaunchStep.entries) {
            // What the chosen folder left behind, still loading.
            val core = newInstall(step).apply {
                linked.savedFolders += LinkedFolder("content://books/tree/root", "books", "Books")
                library.librarySnapshot.value = LibrarySnapshot(revision = 1, partial = true, cached = false, books = emptyList())
            }
            val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
            advanceUntilIdle()
            assertEquals(true, viewModel.state.value.show, "$step")
            assertEquals(step, viewModel.state.value.step)
            viewModel.viewModelScope.cancel()
        }
    }

    @Test
    fun aNewInstallGoesFromTheFolderThroughEveryPage() = runTest(dispatcher) {
        val core = newInstall()
        val folder = LinkedFolder("content://books/tree/root", "books", "Books")
        val importer = FakeImporter().apply { folderPick = FolderPick.Linked(folder) }
        val viewModel = FirstLaunchViewModel(core, importer, SettingsStore(core))
        advanceUntilIdle()
        viewModel.chooseFolder()
        advanceUntilIdle()
        for (step in FirstLaunchStep.entries.drop(1)) {
            assertEquals(true, viewModel.state.value.show)
            assertEquals(step, viewModel.state.value.step)
            assertEquals(step, core.settings.phoneSettings.firstLaunchStep)
            assertFalse(core.settings.phoneSettings.firstLaunchDone)
            viewModel.next()
            advanceUntilIdle()
        }
        assertEquals(false, viewModel.state.value.show)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
        assertNull(core.settings.phoneSettings.firstLaunchStep)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun backGoesToThePageBeforeAndStopsAtTheFirst() = runTest(dispatcher) {
        val core = newInstall(FirstLaunchStep.Guide)
        val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        for (step in listOf(FirstLaunchStep.Reading, FirstLaunchStep.Look, FirstLaunchStep.Look)) {
            viewModel.back()
            advanceUntilIdle()
            assertEquals(step, viewModel.state.value.step)
            assertEquals(step, core.settings.phoneSettings.firstLaunchStep)
        }
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun onlyAnImportThatBroughtABookCountsAsOne() {
        assertFalse(ImportUiState(summary = ImportSummary(imported = 0, total = 1, failures = emptyList())).broughtBook)
        assertEquals(true, ImportUiState(summary = ImportSummary(imported = 1, total = 2, failures = emptyList())).broughtBook)
    }

    @Test
    fun skipOrABookFromAnotherAppEndsItOnAnyStep() = runTest(dispatcher) {
        for (leave in listOf(FirstLaunchViewModel::skip, FirstLaunchViewModel::bookImported)) {
            for (step in FirstLaunchStep.entries) {
                val core = newInstall(step)
                val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
                advanceUntilIdle()
                leave(viewModel)
                advanceUntilIdle()
                assertEquals(false, viewModel.state.value.show, "$step")
                assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
                assertNull(core.settings.phoneSettings.firstLaunchStep)
                viewModel.viewModelScope.cancel()
            }
        }
    }

    @Test
    fun aFolderPickedAcrossARestartGoesToTheNextPageOnce() = runTest(dispatcher) {
        for ((saved, shown) in listOf(
            FirstLaunchStep.Welcome to FirstLaunchStep.Look,
            FirstLaunchStep.Reading to FirstLaunchStep.Reading,
        )) {
            val core = newInstall(saved)
            val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
            viewModel.folderLinked()
            advanceUntilIdle()
            assertEquals(shown, viewModel.state.value.step)
            assertEquals(shown, core.settings.phoneSettings.firstLaunchStep)
            viewModel.viewModelScope.cancel()
        }
    }

    @Test
    fun freshInstallShowsWelcomeAndSkipIsKept() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        }
        val importer = FakeImporter()
        val store = SettingsStore(core)
        val viewModel = FirstLaunchViewModel(core, importer, store)
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.show)

        viewModel.skip()
        advanceUntilIdle()
        assertFalse(viewModel.state.value.show == true)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)

        val next = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        assertEquals(false, next.state.value.show)
        viewModel.viewModelScope.cancel()
        next.viewModelScope.cancel()
    }

    @Test
    fun unreadableSettingsAreNotAFreshInstall() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            settings.unreadable = true
            library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        }
        val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.show)
        assertTrue(core.settings.updates.isEmpty())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun existingManagedBooksAreNotShownAsFirstLaunch() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(
                revision = 1,
                partial = false,
                cached = false,
                books = listOf(book("old", "Old Book")),
            )
        }
        val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.show)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun choosingAFolderLinksItAndStartsTheScan() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        }
        val folder = LinkedFolder("content://books/tree/root", "books", "Books")
        val importer = FakeImporter().apply { folderPick = FolderPick.Linked(folder) }
        val viewModel = FirstLaunchViewModel(core, importer, SettingsStore(core))
        advanceUntilIdle()
        var linked = false
        viewModel.chooseFolder { linked = true }
        advanceUntilIdle()
        assertEquals(listOf<List<LinkedFolder>?>(listOf(folder)), core.linked.linkedScans)
        assertEquals(listOf(folder), core.linked.savedFolders)
        assertEquals(false, viewModel.state.value.show)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
        assertTrue(linked)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun completingWhileTheLibraryIsStillLoadingKeepsTheWelcomeScreenGone() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(
                revision = 0,
                partial = true,
                cached = false,
                books = emptyList(),
            )
        }
        val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        assertNull(viewModel.state.value.show)
        viewModel.folderLinked()
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.show)
        core.library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.show)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTemporaryFolderGrantExplainsWhyABookCopyWouldBeNeeded() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        }
        val importer = FakeImporter().apply { folderPick = FolderPick.Temporary("Downloads") }
        val viewModel = FirstLaunchViewModel(core, importer, SettingsStore(core))
        advanceUntilIdle()
        viewModel.chooseFolder()
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.show)
        assertEquals("Downloads", viewModel.state.value.temporaryFolder)
        assertTrue(core.linked.linkedScans.isEmpty())
        assertFalse(core.settings.phoneSettings.firstLaunchDone)

        viewModel.dismissTemporary()
        assertNull(viewModel.state.value.temporaryFolder)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLateFolderResultCompletesWelcomeOrExplainsTemporaryAccess() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        }
        val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.show)
        viewModel.folderTemporary("Downloads")
        assertEquals("Downloads", viewModel.state.value.temporaryFolder)
        viewModel.folderLinked()
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.show)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
        assertNull(viewModel.state.value.temporaryFolder)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun openingFilesOrAnIncomingFileCompletesWelcome() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            library.librarySnapshot.value = LibrarySnapshot(revision = 0, partial = false, cached = false, books = emptyList())
        }
        val viewModel = FirstLaunchViewModel(core, FakeImporter(), SettingsStore(core))
        advanceUntilIdle()
        viewModel.booksPicked()
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.show)
        assertEquals(true, core.settings.phoneSettings.firstLaunchDone)
        viewModel.viewModelScope.cancel()
    }
}
