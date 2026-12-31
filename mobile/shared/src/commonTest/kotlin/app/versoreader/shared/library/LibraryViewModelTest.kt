package app.versoreader.shared.library

import app.versoreader.shared.core.LibraryMediaFilter
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.core.BookDetails
import app.versoreader.shared.core.BookFolder
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookLink
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.CollectionSummary
import app.versoreader.shared.core.DeleteResult
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryGroupSort
import app.versoreader.shared.core.LibraryListing
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.core.LinkedFileChange
import app.versoreader.shared.core.LinkedFileEdit
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withContext
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class LibraryViewModelTest {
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
    fun theMediaFilterNarrowsEveryQueryAndIsSaved() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(libraryMedia = LibraryMediaFilter.Audiobooks)
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("a", "A")),
        )
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        // The saved choice is in force from the start, also in the other tabs' preloads.
        assertEquals(LibraryMediaFilter.Audiobooks, model.state.value.media)
        assertEquals(setOf(LibraryMediaFilter.Audiobooks), core.library.listingQueries.map { it.media }.toSet())

        model.startSelection()
        model.toggleSelectBook("a")
        core.library.listingQueries.clear()
        model.setMedia(LibraryMediaFilter.Books)
        // Nothing listed or selected under the old filter is left.
        assertNull(model.state.value.books)
        assertTrue(model.state.value.tabListings.isEmpty())
        assertFalse(model.state.value.selectionActive)
        assertTrue(model.state.value.selectedBookIds.isEmpty())
        advanceUntilIdle()
        assertEquals(setOf(LibraryMediaFilter.Books), core.library.listingQueries.map { it.media }.toSet())
        assertEquals(LibraryMediaFilter.Books, core.settings.phoneSettings.libraryMedia)

        core.library.listingQueries.clear()
        model.openSearch()
        model.setSearchAll(true)
        advanceUntilIdle()
        assertEquals(LibraryMediaFilter.Books, core.library.listingQueries.last().media)

        model.setMedia(LibraryMediaFilter.All)
        advanceUntilIdle()
        assertTrue(model.state.value.searchActive)
        assertEquals(LibraryMediaFilter.All, core.library.listingQueries.last().media)
        assertEquals(LibraryMediaFilter.All, core.settings.phoneSettings.libraryMedia)
        model.viewModelScope.cancel()
    }

    @Test
    fun deleteRemovesTheBookFromTheVisibleListAtOnce() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("a", "First"), book("b", "Second")),
        )
        val viewModel = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(listOf("a", "b"), viewModel.state.value.books?.map { it.id })

        viewModel.deleteBook("a")
        assertEquals(listOf("b"), viewModel.state.value.books?.map { it.id })

        advanceUntilIdle()
        assertEquals(listOf("b"), viewModel.state.value.books?.map { it.id })
        assertEquals(listOf(listOf("a")), core.library.deletedBatches)

        core.library.answerDelete(DeleteResult(errors = listOf("permission denied")))
        advanceUntilIdle()
        assertEquals(listOf("a", "b"), viewModel.state.value.books?.map { it.id })
        assertEquals("First", viewModel.state.value.deleteFailedTitle)
        viewModel.deleteFailureShown()
        assertNull(viewModel.state.value.deleteFailedTitle)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aBookActionReloadsTheOpenDetails() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val first = book("a", "First")
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(first),
        )
        val viewModel = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        viewModel.openBook(first)
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.details?.finished)

        core.library.detailsById["a"] =
            BookDetails(first, BookStatus.Finished, progress = 10_000, lastOpened = 0, finished = true)
        core.library.libraryEvents.tryEmit(LibraryEvent.BooksEdited)
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.details?.finished)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun queryChangesAreDebouncedWhileSortIsImmediate() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("a", "First")),
        )
        val viewModel = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        viewModel.openSearch()
        advanceUntilIdle()
        val immediate = core.library.listingQueries.size

        viewModel.setQuery("f")
        viewModel.setQuery("fi")
        advanceTimeBy(100)
        assertEquals(immediate, core.library.listingQueries.size)
        advanceUntilIdle()
        assertEquals(immediate + 1, core.library.listingQueries.size)
        assertEquals("fi", core.library.listingQueries.last().query)

        viewModel.setSort(LibrarySort.Author)
        advanceUntilIdle()
        assertEquals(immediate + 2, core.library.listingQueries.size)
        assertEquals(LibrarySort.Author, core.library.listingQueries.last().sort)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun groupSortIsPerViewWhileBookSortIsShared() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("a", "First")),
        )
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(LibraryQuerySource.Library, core.library.listingSources.last())

        model.setBrowse(LibraryBrowse.Authors)
        model.setGroupSort(LibraryGroupSort.MostBooks)
        advanceUntilIdle()
        assertEquals(LibraryGroupSort.MostBooks, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.groupSort)

        model.setBrowse(LibraryBrowse.Series)
        advanceUntilIdle()
        assertEquals(LibraryGroupSort.Name, model.state.value.groupSort)
        assertEquals(LibraryGroupSort.Name, core.library.listingQueries.last { it.browse == LibraryBrowse.Series }.groupSort)
        model.setGroupSort(LibraryGroupSort.RecentlyAdded)
        model.setSort(LibrarySort.Author)
        advanceUntilIdle()

        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertEquals(LibraryGroupSort.MostBooks, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.groupSort)
        assertEquals(LibrarySort.Author, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.sort, "one book sort is shared by every view")
        model.setBrowse(LibraryBrowse.Series)
        advanceUntilIdle()
        assertEquals(LibraryGroupSort.RecentlyAdded, core.library.listingQueries.last { it.browse == LibraryBrowse.Series }.groupSort)
        assertEquals(LibrarySort.Author, core.library.listingQueries.last { it.browse == LibraryBrowse.Series }.sort)
        model.viewModelScope.cancel()
    }

    @Test
    fun detailsUnderTheReaderFollowItsProgress() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val item = book("a", "First")
        val before = BookDetails(item, BookStatus.Unread, progress = 0, lastOpened = 0, finished = false)
        core.library.detailsById["a"] = before
        val model = LibraryViewModel(core, SettingsStore(core))
        model.openBook(item)
        advanceUntilIdle()
        core.library.detailsById["a"] = before.copy(status = BookStatus.Reading, progress = 4200)
        core.library.libraryEvents.tryEmit(LibraryEvent.Home(HomeSnapshot()))
        advanceUntilIdle()
        assertEquals(4200, model.state.value.details?.progress)
        model.viewModelScope.cancel()
    }

    @Test
    fun noTabListsUnderAnOpenBookLoadedOrNot() = runTest(dispatcher) {
        val core = FakeVersoCore()
        fun library(vararg ids: String) = LibrarySnapshot(1, partial = false, cached = false, books = ids.map { book(it, it) })
        // Unloaded: nothing may list while a book is already open.
        core.reader.value = FakeReaderSession("a")
        core.library.librarySnapshot.value = library("a")
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertNull(model.state.value.books)
        assertTrue(core.library.listingQueries.isEmpty(), "no tab lists under an open book before first load")

        core.library.librarySnapshot.value = library("a", "b")
        repeat(3) { core.library.libraryEvents.tryEmit(LibraryEvent.Home(HomeSnapshot())) }
        advanceUntilIdle()
        assertTrue(core.library.listingQueries.isEmpty())

        // Closing the book lists the active tab and then preloads its neighbour.
        core.reader.value = null
        advanceUntilIdle()
        assertEquals(listOf("a", "b"), model.state.value.books?.map { it.id })
        assertTrue(core.library.listingQueries.any { it.browse == LibraryBrowse.AllBooks })

        // Loaded: opening a book again stops both refreshes and preloads until it closes.
        val listed = core.library.listingQueries.size
        core.reader.value = FakeReaderSession("a")
        core.library.librarySnapshot.value = library("a", "b", "c")
        repeat(3) { core.library.libraryEvents.tryEmit(LibraryEvent.Home(HomeSnapshot())) }
        advanceUntilIdle()
        assertEquals(listed, core.library.listingQueries.size, "no tab lists under an open book after loading")

        core.reader.value = null
        advanceUntilIdle()
        assertEquals(listOf("a", "b", "c"), model.state.value.books?.map { it.id })
        assertTrue(core.library.listingQueries.size > listed)
        model.viewModelScope.cancel()
    }

    @Test
    fun allBookSearchDoesNotDiscardTheGroupUnderIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val group = LibraryGroup("author", "An Author", 1)
        core.library.groups = listOf(group)
        val model = LibraryViewModel(core, SettingsStore(core))
        model.setBrowse(LibraryBrowse.Authors)
        model.openGroup(group)
        advanceUntilIdle()
        core.library.groups = emptyList()
        model.openSearch()
        advanceUntilIdle()
        core.library.groups = listOf(group)
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book("a", "First")))
        advanceUntilIdle()
        model.closeSearch()
        assertNull(model.state.value.books, "search results would clamp the restored scroll")
        advanceUntilIdle()
        assertEquals(group.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.group)
        model.viewModelScope.cancel()
    }

    @Test
    fun closingSearchAtATabsTopShowsItsListingAndRefreshesIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        var top = listOf(book("a", "First"), book("b", "Second"))
        core.library.onLibraryListing = { query, _ ->
            LibraryListing(if (query.query.isEmpty()) top else top.take(1), emptyList(), seriesOrder = false)
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = top)
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.openSearch()
        model.setQuery("first")
        advanceUntilIdle()
        assertEquals(listOf("a"), model.state.value.books?.map { it.id })

        val known = top
        top = top + book("c", "Third")
        model.closeSearch()
        assertEquals(known, model.state.value.books)
        advanceUntilIdle()
        assertEquals(top, model.state.value.books)
        model.viewModelScope.cancel()
    }

    @Test
    fun layoutsAreIndependentForViewsWithGroupsAndBooksOnlyViews() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val group = LibraryGroup("author", "An Author", 1)
        val item = book("a", "First")
        core.library.onLibraryListing = { query, _ ->
            if (query.browse == LibraryBrowse.Authors && query.group == null) {
                LibraryListing(emptyList(), listOf(group))
            } else {
                LibraryListing(listOf(item), emptyList())
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertEquals(listOf(group), model.state.value.groups)
        assertEquals(LibraryViewMode.Grid, model.state.value.groupLayout)
        assertEquals(LibraryViewMode.Grid, model.state.value.bookLayout)

        model.setViewMode(LibraryViewMode.List)
        assertEquals(LibraryViewMode.List, model.state.value.groupLayout)
        assertEquals(LibraryViewMode.Grid, model.state.value.bookLayout, "books-only views keep their layout")
        assertEquals(LibraryViewMode.List, model.state.value.viewMode)

        model.openGroup(group)
        advanceUntilIdle()
        assertTrue(model.state.value.groups.isEmpty())
        assertEquals(listOf("a"), model.state.value.books?.map { it.id })
        assertEquals(LibraryViewMode.Grid, model.state.value.viewMode, "book layout is still grid")

        model.setViewMode(LibraryViewMode.List)
        assertEquals(LibraryViewMode.List, model.state.value.bookLayout)
        assertEquals(LibraryViewMode.List, model.state.value.groupLayout)
        model.closeGroup()
        advanceUntilIdle()
        assertEquals(listOf(group), model.state.value.groups)
        assertEquals(LibraryViewMode.List, model.state.value.groupLayout)
        assertEquals(LibraryViewMode.List, model.state.value.bookLayout)
        model.viewModelScope.cancel()
    }

    @Test
    fun deepBackClimbsFoldersAndNestedSeriesAndBreadcrumbsJump() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val dune = book("dune", "Dune")
        val fiction = LibraryGroup("/books/Fiction", "Fiction", 2)
        val scifi = LibraryGroup("/books/Fiction/Science fiction", "Science fiction", 1)
        val author = LibraryGroup("frank", "Frank Herbert", 2)
        val series = LibraryGroup("dune-series", "Dune", 2)
        core.library.onLibraryListing = { query, _ ->
            when (query.browse) {
                LibraryBrowse.Folders -> when (query.folder) {
                    null -> LibraryListing(emptyList(), listOf(fiction))
                    fiction.key -> LibraryListing(emptyList(), listOf(scifi))
                    scifi.key -> LibraryListing(listOf(dune), emptyList())
                    else -> LibraryListing(emptyList(), emptyList())
                }
                LibraryBrowse.Authors -> when {
                    query.group == null -> LibraryListing(emptyList(), listOf(author))
                    query.series == null -> LibraryListing(listOf(book("solo", "Solo")), listOf(series))
                    else -> LibraryListing(listOf(dune), emptyList(), seriesOrder = true)
                }
                else -> LibraryListing(emptyList(), emptyList())
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        assertEquals(null, core.library.listingQueries.last { it.browse == LibraryBrowse.Folders }.folder)

        model.openGroup(fiction)
        advanceUntilIdle()
        assertEquals(fiction.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Folders }.folder)
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })

        model.openGroup(scifi)
        advanceUntilIdle()
        assertEquals(scifi.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Folders }.folder)
        assertEquals(listOf(fiction.key, scifi.key), model.state.value.path.map { it.key })
        assertEquals(listOf("dune"), model.state.value.books?.map { it.id })

        model.closeGroup()
        advanceUntilIdle()
        assertEquals(fiction.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Folders }.folder)
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })

        model.openGroup(scifi)
        advanceUntilIdle()
        model.goToPath(1)
        advanceUntilIdle()
        assertEquals(fiction.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Folders }.folder)
        model.goToPath(0)
        advanceUntilIdle()
        assertEquals(null, core.library.listingQueries.last { it.browse == LibraryBrowse.Folders }.folder)
        assertTrue(model.state.value.path.isEmpty())
        model.openGroup(fiction)
        advanceUntilIdle()

        // Authors keep their own path while switching tabs, and nest series one level deeper.
        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertTrue(model.state.value.path.isEmpty())
        model.openGroup(author)
        advanceUntilIdle()
        assertEquals(author.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.group)
        assertNull(core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.series)
        model.openGroup(series)
        advanceUntilIdle()
        assertEquals(author.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.group)
        assertEquals(series.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.series)
        assertEquals(2, model.state.value.path.size)
        model.closeGroup()
        advanceUntilIdle()
        assertEquals(author.key, core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.group)
        assertNull(core.library.listingQueries.last { it.browse == LibraryBrowse.Authors }.series)
        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })
        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertEquals(listOf(author.key), model.state.value.path.map { it.key })
        model.viewModelScope.cancel()
    }

    @Test
    fun sortingKeepsTheViewIdentityAndStartsAtTheTop() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val group = LibraryGroup("author", "An Author", 1)
        core.library.onLibraryListing = { query, _ ->
            if (query.browse == LibraryBrowse.Authors && query.group == null) {
                LibraryListing(emptyList(), listOf(group))
            } else {
                LibraryListing(listOf(book("a", "First")), emptyList())
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        val bookKey = model.state.value.viewKey()
        model.rememberPosition(LibraryPosition(4, 12))
        model.setSort(LibrarySort.Author)
        assertEquals(bookKey, model.state.value.viewKey(), "book sort leaves the view's identity")
        assertEquals(LibraryPosition(), model.savedPosition(), "changing sort starts at the top")
        advanceUntilIdle()
        assertEquals(LibraryPosition(), model.savedPosition(), "the old sort's row is not restored")

        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        val groupKey = model.state.value.viewKey()
        model.rememberPosition(LibraryPosition(4, 12))
        model.setGroupSort(LibraryGroupSort.MostBooks)
        assertEquals(groupKey, model.state.value.viewKey(), "group sort leaves the view's identity")
        assertEquals(LibraryPosition(), model.savedPosition(), "changing group sort starts at the top")
        advanceUntilIdle()
        model.viewModelScope.cancel()
    }

    @Test
    fun aSecondSortDuringTheFirstAppliesOnlyTheLatestAndStartsAtTheTop() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val authorGate = CompletableDeferred<LibraryListing>()
        val titleGate = CompletableDeferred<LibraryListing>()
        var allBookTitleQueries = 0
        core.library.onLibraryListing = { query, _ ->
            if (query.browse != LibraryBrowse.AllBooks) {
                LibraryListing(emptyList(), emptyList())
            } else {
                when (query.sort) {
                    LibrarySort.Author -> authorGate.await()
                    LibrarySort.Title -> {
                        allBookTitleQueries++
                        if (allBookTitleQueries == 1) {
                            LibraryListing(listOf(book("old", "Old")), emptyList())
                        } else {
                            titleGate.await()
                        }
                    }
                    else -> LibraryListing(emptyList(), emptyList())
                }
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("old", "Old")),
        )
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(listOf("old"), model.state.value.books?.map { it.id })
        val initialRevision = model.state.value.listingRevision
        model.rememberPosition(LibraryPosition(5, 10))

        model.setSort(LibrarySort.Author)
        runCurrent()
        assertEquals(LibraryPosition(), model.savedPosition(), "a sort drops the old order's row")
        assertEquals(listOf("old"), model.state.value.books?.map { it.id }, "old rows stay until a reply")
        assertEquals(initialRevision, model.state.value.listingRevision)

        model.rememberPosition(LibraryPosition(3, 4))
        model.setSort(LibrarySort.Title)
        runCurrent()
        assertEquals(LibraryPosition(), model.savedPosition(), "the second sort also starts at the top")
        authorGate.complete(LibraryListing(listOf(book("author", "Author")), emptyList()))
        runCurrent()
        assertEquals(listOf("old"), model.state.value.books?.map { it.id }, "the first sort's late reply is ignored")
        assertEquals(initialRevision, model.state.value.listingRevision)

        titleGate.complete(LibraryListing(listOf(book("latest", "Latest")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("latest"), model.state.value.books?.map { it.id })
        assertEquals(initialRevision + 1, model.state.value.listingRevision)
        assertEquals(LibraryPosition(), model.savedPosition())
        model.viewModelScope.cancel()
    }

    @Test
    fun aTabsListingRevisionOnlyCountsItsOwnListings() = runTest(dispatcher) {
        val core = FakeVersoCore()
        var gate: CompletableDeferred<LibraryListing>? = null
        var folders: CompletableDeferred<LibraryListing>? = null
        core.library.onLibraryListing = { query, _ ->
            val held = if (query.browse == LibraryBrowse.Folders && query.folder == null) folders else gate
            held?.await() ?: LibraryListing(listOf(book("old", "Old")), emptyList())
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        fun revision(tab: LibraryBrowse) = model.state.value.pageState(tab).listingRevision
        val all = revision(LibraryBrowse.AllBooks)
        val beside = revision(LibraryBrowse.Folders)

        val current = CompletableDeferred<LibraryListing>().also { gate = it }
        val preload = CompletableDeferred<LibraryListing>().also { folders = it }
        model.setSort(LibrarySort.Author)
        runCurrent()
        current.complete(LibraryListing(emptyList(), emptyList()))
        runCurrent()
        assertEquals(all + 1, revision(LibraryBrowse.AllBooks))
        assertEquals(beside, revision(LibraryBrowse.Folders), "another tab's reply isn't this tab's new order")
        preload.complete(LibraryListing(emptyList(), emptyList()))
        advanceUntilIdle()
        assertEquals(beside + 1, revision(LibraryBrowse.Folders))

        // Inside a group, the reply is the group's and not the tab's.
        gate = null
        model.openGroup(LibraryGroup("g", "Group", 1))
        advanceUntilIdle()
        val inGroup = model.state.value.contentState().listingRevision
        model.setSort(LibrarySort.Title)
        advanceUntilIdle()
        assertEquals(inGroup + 1, model.state.value.contentState().listingRevision)
        assertEquals(all + 1, revision(LibraryBrowse.AllBooks))

        // What no list draws doesn't change a page, so its tiles can skip.
        val page = model.state.value.contentState()
        model.openBook(book("old", "Old"))
        advanceUntilIdle()
        assertEquals(page, model.state.value.contentState())
        model.viewModelScope.cancel()
    }

    @Test
    fun returningToAViewRestoresItsRememberedRowAndPosition() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val item = book("a", "First")
        val group = LibraryGroup("/books/Fiction", "Fiction", 1)
        core.library.onLibraryListing = { query, _ ->
            if (query.browse == LibraryBrowse.Folders && query.folder == null) {
                LibraryListing(emptyList(), listOf(group))
            } else {
                LibraryListing(listOf(item), emptyList())
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(LibraryPosition(), model.savedPosition())
        model.rememberPosition(LibraryPosition(4, 12))
        assertEquals(LibraryPosition(4, 12), model.savedPosition())

        model.openBook(item)
        advanceUntilIdle()
        model.closeDetails()
        assertEquals(LibraryPosition(4, 12), model.savedPosition(), "returning from details keeps the row")

        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        assertEquals(LibraryPosition(), model.savedPosition(), "each view starts at the top")
        model.rememberPosition(LibraryPosition(2, 8))
        model.openGroup(group)
        advanceUntilIdle()
        model.rememberPosition(LibraryPosition(7, 5))
        model.closeGroup()
        advanceUntilIdle()
        assertEquals(LibraryPosition(2, 8), model.savedPosition(), "Back restores the parent view's row")
        model.openGroup(group)
        advanceUntilIdle()
        assertEquals(LibraryPosition(7, 5), model.savedPosition())

        model.setBrowse(LibraryBrowse.AllBooks)
        advanceUntilIdle()
        assertEquals(LibraryPosition(4, 12), model.savedPosition(), "each tab keeps its row")
        model.setViewMode(LibraryViewMode.List)
        assertEquals(LibraryPosition(), model.savedPosition(), "the other layout starts at the top")
        model.rememberPosition(LibraryPosition(1, 1))
        model.setViewMode(LibraryViewMode.Grid)
        assertEquals(LibraryPosition(4, 12), model.savedPosition(), "each layout keeps its row")
        model.viewModelScope.cancel()
    }

    @Test
    fun largeLibraryListingIsLatestOnlyAndLoadsNoCoversEagerly() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val huge = (0 until 5_000).map { book("id$it", "Title $it") }
        val gate = CompletableDeferred<Unit>()
        core.library.onLibraryListing = { query, _ ->
            when (query.browse) {
                LibraryBrowse.Folders -> {
                    if (query.folder == null) {
                        gate.await()
                        LibraryListing(listOf(book("old", "Old")), emptyList())
                    } else {
                        LibraryListing(emptyList(), listOf(LibraryGroup("/books/Fiction", "Fiction", 1)))
                    }
                }
                LibraryBrowse.Authors -> LibraryListing(emptyList(), listOf(LibraryGroup("a", "Author", 1)))
                else -> LibraryListing(huge, emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = emptyList())
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(5_000, model.state.value.books?.size)
        assertEquals(0, core.library.nextCoverRequest, "listing never fetches covers eagerly")

        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        // The stalled listing is superseded by switching tabs; its late answer must not win.
        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertEquals(listOf("a"), model.state.value.groups.map { it.key })
        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf("a"), model.state.value.groups.map { it.key })
        assertEquals(LibraryBrowse.Authors, model.state.value.browse)
        assertNull(model.state.value.books?.firstOrNull { it.id == "old" })
        assertEquals(0, core.library.nextCoverRequest)
        model.viewModelScope.cancel()
    }

    @Test
    fun librarySearchKeepsItsScopeAndCanBroadenToAllBooks() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val author = LibraryGroup("frank", "Frank Herbert", 2)
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("dune", "Dune")),
        )
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.setBrowse(LibraryBrowse.Authors)
        model.openGroup(author)
        advanceUntilIdle()
        model.openSearch()
        advanceUntilIdle()
        assertEquals(LibraryBrowse.Authors, core.library.listingQueries.last().browse)
        assertEquals(author.key, core.library.listingQueries.last().group)
        assertNull(core.library.listingQueries.last().series)
        assertEquals(LibraryQuerySource.Library, core.library.listingSources.last())

        model.setQuery("dune")
        advanceUntilIdle()
        assertEquals("dune", core.library.listingQueries.last().query)
        assertEquals(LibraryBrowse.Authors, core.library.listingQueries.last().browse)
        assertEquals(author.key, core.library.listingQueries.last().group)

        model.setSearchAll(true)
        advanceUntilIdle()
        assertTrue(model.state.value.searchAll)
        assertEquals("dune", core.library.listingQueries.last().query)
        assertEquals(LibraryBrowse.AllBooks, core.library.listingQueries.last().browse)
        assertNull(core.library.listingQueries.last().group)
        assertNull(core.library.listingQueries.last().folder)

        model.setSearchAll(false)
        advanceUntilIdle()
        assertFalse(model.state.value.searchAll)
        assertEquals(LibraryBrowse.Authors, core.library.listingQueries.last().browse)
        assertEquals(author.key, core.library.listingQueries.last().group)

        // Folders and nested series keep their own scope too.
        val fiction = LibraryGroup("/books/Fiction", "Fiction", 1)
        model.closeSearch()
        advanceUntilIdle()
        model.setBrowse(LibraryBrowse.Folders)
        model.openGroup(fiction)
        model.openSearch()
        model.setQuery("dune")
        advanceUntilIdle()
        assertEquals(fiction.key, core.library.listingQueries.last().folder)
        assertEquals("dune", core.library.listingQueries.last().query)
        model.viewModelScope.cancel()
    }

    @Test
    fun selectingWorksInsideAGroupAndInSearch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val author = LibraryGroup("frank", "Frank Herbert", 3)
        val series = LibraryGroup("dune", "Dune", 2)
        val books = listOf(book("dune", "Dune"), book("dosadi", "Dosadi"))
        core.library.onLibraryListing = { query, _ ->
            when {
                query.query.isNotEmpty() -> LibraryListing(books.filter { it.title.startsWith(query.query) }, listOf(series))
                query.group != null -> LibraryListing(books, listOf(series))
                else -> LibraryListing(emptyList(), listOf(author))
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.setBrowse(LibraryBrowse.Authors)
        model.openGroup(author)
        advanceUntilIdle()
        model.startSelection()
        model.selectAll()
        assertEquals(3, model.state.value.selectedCount)
        assertEquals(listOf(series), model.selectedGroups())
        model.cancelSelection()
        assertEquals(listOf("frank"), model.state.value.path.map { it.key }, "ending the selection stays in the group")

        model.openSearch()
        model.setQuery("D")
        advanceUntilIdle()
        model.startSelection()
        model.selectAll()
        // Search shows no groups, so none may be selected unseen.
        assertEquals(books, model.selectedBooks())
        assertTrue(model.selectedGroups().isEmpty())
        model.setQuery("Dune")
        advanceUntilIdle()
        assertEquals(listOf("dune"), model.selectedBooks().map { it.id }, "only what is still shown stays selected")
        model.cancelSelection()
        assertTrue(model.state.value.searchActive)
        assertEquals("Dune", model.state.value.query)
        model.viewModelScope.cancel()
    }

    @Test
    fun staleSearchRepliesAreDropped() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val oldGate = CompletableDeferred<LibraryListing>()
        core.library.librarySnapshot.value = LibrarySnapshot(
            revision = 1,
            partial = false,
            cached = false,
            books = listOf(book("new", "New")),
        )
        core.library.onLibraryListing = { query, _ ->
            if (query.query == "old") {
                withContext(NonCancellable) { oldGate.await() }
                LibraryListing(listOf(book("old", "Old")), emptyList())
            } else {
                LibraryListing(
                    if (query.query == "new") listOf(book("new", "New")) else emptyList(),
                    emptyList(),
                )
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.openSearch()
        advanceUntilIdle()
        model.setQuery("old")
        advanceTimeBy(150)
        runCurrent()
        model.setQuery("new")
        advanceTimeBy(150)
        advanceUntilIdle()
        assertEquals(listOf("new"), model.state.value.books?.map { it.id })

        oldGate.complete(LibraryListing(listOf(book("old", "Old")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("new"), model.state.value.books?.map { it.id }, "the stale reply is dropped")
        model.viewModelScope.cancel()
    }

    @Test
    fun detailsLinksRestoreOriginAfterDrillingIntoAGroup() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val item = book("dune", "Dune").copy(authors = "Frank Herbert", series = "Dune", seriesNumber = "1")
        val author = BookLink("frank", "Frank Herbert")
        val genre = BookLink("sf", "Science fiction")
        val folder = BookFolder(
            name = "Fiction › Science fiction",
            segments = listOf(
                BookLink("/books/Fiction", "Fiction"),
                BookLink("/books/Fiction/Science fiction", "Science fiction"),
            ),
        )
        core.library.detailsById["dune"] = BookDetails(
            book = item,
            status = BookStatus.Reading,
            progress = 4200,
            lastOpened = 10,
            finished = false,
            synopsis = "A desert planet.",
            authors = listOf(author),
            series = BookLink("dune-series", "Dune"),
            genres = listOf(genre),
            folder = folder,
        )
        core.library.onLibraryListing = { query, _ ->
            if (query.query.isNotEmpty()) {
                LibraryListing(listOf(item), emptyList())
            } else if (query.browse == LibraryBrowse.Folders && query.folder == null) {
                LibraryListing(emptyList(), listOf(LibraryGroup("/books/Fiction", "Fiction", 1)))
            } else {
                LibraryListing(listOf(item), emptyList())
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.setBrowse(LibraryBrowse.Folders)
        val fiction = LibraryGroup("/books/Fiction", "Fiction", 1)
        model.openGroup(fiction)
        advanceUntilIdle()

        // Open from Home, drill into an author, Back returns to Details and then Home.
        model.openBook(item, fromHome = true)
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Authors, listOf(LibrarySegment(author.key, author.name)))
        advanceUntilIdle()
        assertNull(model.state.value.detailsBook)
        assertEquals(LibraryBrowse.Authors, model.state.value.browse)
        assertEquals(listOf(author.key), model.state.value.path.map { it.key })
        assertTrue(model.state.value.fromDetails)
        assertEquals(LibraryQuerySource.Library, core.library.listingSources.last())

        model.closeGroup()
        advanceUntilIdle()
        assertEquals("dune", model.state.value.detailsBook?.id)
        assertEquals("A desert planet.", model.state.value.details?.synopsis)
        assertFalse(model.state.value.fromDetails)
        assertEquals(LibraryBrowse.Folders, model.state.value.browse, "the prior Library view sits behind Details")
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })
        assertTrue(model.closeDetails(), "closing returns to Home")
        assertNull(model.state.value.detailsBook)

        // Open from a scoped Library search, drill into a genre, and restore search.
        model.openSearch()
        model.setQuery("dune")
        advanceUntilIdle()
        model.openBook(item, fromHome = false)
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Genres, listOf(LibrarySegment(genre.key, genre.name)))
        advanceUntilIdle()
        assertEquals(LibraryBrowse.Genres, model.state.value.browse)
        assertFalse(model.state.value.searchActive)
        model.closeGroup()
        advanceUntilIdle()
        assertTrue(model.state.value.searchActive)
        assertEquals("dune", model.state.value.query)
        assertEquals(LibraryBrowse.Folders, model.state.value.browse)
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })
        assertEquals("dune", core.library.listingQueries.last().query)
        assertEquals(LibraryBrowse.Folders, core.library.listingQueries.last().browse)
        assertEquals(fiction.key, core.library.listingQueries.last().folder)
        assertFalse(model.closeDetails())
        model.viewModelScope.cancel()
    }

    @Test
    fun backFromATopLevelFolderLinkReturnsToDetails() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val item = book("a", "Top book")
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(item))
        val model = LibraryViewModel(core, SettingsStore(core))
        core.library.detailsById["a"] = BookDetails(
            item,
            BookStatus.Unread,
            progress = 0,
            lastOpened = 0,
            finished = false,
            folder = BookFolder("", emptyList()),
        )
        advanceUntilIdle()
        model.openBook(item)
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Folders, emptyList())
        advanceUntilIdle()
        assertTrue(model.state.value.path.isEmpty())
        assertTrue(model.state.value.fromDetails)
        assertTrue(model.leaveLibrary())
        assertEquals("a", model.state.value.detailsBook?.id)
        assertFalse(model.state.value.fromDetails)
        assertFalse(model.closeDetails())
        model.viewModelScope.cancel()
    }

    @Test
    fun switchingTabsAfterOpeningAGroupFromDetailsClearsTheDrill() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val item = book("a", "Top book")
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(item))
        val model = LibraryViewModel(core, SettingsStore(core))
        core.library.detailsById["a"] = BookDetails(
            item,
            BookStatus.Unread,
            progress = 0,
            lastOpened = 0,
            finished = false,
            folder = BookFolder("", emptyList()),
        )
        advanceUntilIdle()
        model.openBook(item)
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Authors, listOf(LibrarySegment("auth-1", "Frank Herbert")))
        advanceUntilIdle()
        assertTrue(model.state.value.fromDetails)
        model.goToPath(0)
        advanceUntilIdle()
        assertTrue(model.state.value.path.isEmpty())
        assertTrue(model.state.value.fromDetails)
        model.dismissDrill()
        assertFalse(model.state.value.fromDetails)
        assertFalse(model.leaveLibrary())
        model.viewModelScope.cancel()
    }

    @Test
    fun setPathPersistsNewPathPrunesStaleSelectionClosesVanishedDetailsAndUpdatesRenamedCollection() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val a = book("a", "Alpha")
        val b = book("b", "Beta")
        val col = LibraryGroup("c1", "Favorites", bookCount = 2)
        var visibleBooks = listOf(a, b)
        val visibleGroups = listOf(col)
        var beforeListing: suspend () -> Unit = {}
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(a, b))
        core.library.detailsById["a"] = BookDetails(a, BookStatus.Unread, progress = 0, lastOpened = 0, finished = false)
        core.library.onLibraryListing = { query, _ ->
            beforeListing()
            if (query.browse == LibraryBrowse.Collections && query.group == null) {
                LibraryListing(emptyList(), visibleGroups)
            } else {
                LibraryListing(visibleBooks, emptyList())
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        // setPath stores the new path in paths[browse] immediately.
        model.setBrowse(LibraryBrowse.Collections)
        advanceUntilIdle()
        model.openGroup(col)
        advanceUntilIdle()
        assertEquals(listOf(LibrarySegment("c1", "Favorites")), model.state.value.paths[LibraryBrowse.Collections])

        // Renaming the open collection updates path and paths; Undo restores the old name.
        val names = CompletableDeferred<Unit>()
        val listing = CompletableDeferred<Unit>()
        val revision = model.state.value.listingRevision
        beforeListing = { listing.await() }
        core.library.beforeCollections = { names.await() }
        core.library.collectionList = listOf(CollectionSummary("c1", "Best Books", 2, emptyList()))
        core.library.libraryEvents.emit(LibraryEvent.CollectionsEdited)
        advanceUntilIdle()
        names.complete(Unit)
        advanceUntilIdle()
        assertEquals("Best Books", model.state.value.path.single().name)
        assertEquals("Best Books", model.state.value.paths[LibraryBrowse.Collections]?.single()?.name)
        listing.complete(Unit)
        advanceUntilIdle()
        assertEquals(revision + 1, model.state.value.listingRevision, "the query still names the same collection")

        core.library.collectionList = listOf(CollectionSummary("c1", "Favorites", 2, emptyList()))
        core.library.libraryEvents.emit(LibraryEvent.CollectionsEdited)
        advanceUntilIdle()
        assertEquals("Favorites", model.state.value.path.single().name)

        // Selection prunes vanished books on listing refresh.
        model.startSelection()
        model.toggleSelectBook("a")
        model.toggleSelectBook("b")
        assertEquals(setOf("a", "b"), model.state.value.selectedBookIds)
        visibleBooks = listOf(a)
        core.library.librarySnapshot.value = LibrarySnapshot(2, partial = false, cached = false, books = listOf(a))
        advanceUntilIdle()
        assertEquals(setOf("a"), model.state.value.selectedBookIds)

        // Closing Book Details when detailsBook disappears from librarySnapshot.
        model.openBook(a)
        advanceUntilIdle()
        assertEquals("a", model.state.value.detailsBook?.id)
        visibleBooks = emptyList()
        core.library.librarySnapshot.value = LibrarySnapshot(3, partial = false, cached = false, books = emptyList())
        advanceUntilIdle()
        assertNull(model.state.value.detailsBook)
        assertNull(model.state.value.details)

        // Delete failure preserves caller-supplied title even when book is not in current listing.
        model.deleteBooks(listOf("ghost"), mapOf("ghost" to "Home Book"))
        advanceUntilIdle()
        core.library.answerDelete(null)
        advanceUntilIdle()
        assertEquals("Home Book", model.state.value.deleteFailedTitle)

        // Explicit viewKey scroll position storage does not bleed into a different viewKey.
        model.rememberPosition("key-a", LibraryPosition(index = 7, offset = 40))
        assertEquals(LibraryPosition(7, 40), model.savedPosition("key-a"))
        assertEquals(LibraryPosition(0, 0), model.savedPosition("key-b"))
        model.viewModelScope.cancel()
    }

    @Test
    fun folderEditsAndDeletionFollowTheWayBackToDetails() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val root = "/verso-linked/store/tree"
        val a = LibrarySegment("$root/A", "A")
        val renamed = "$root/Renamed"
        val item = book("a", "Linked").copy(linked = true)
        fun details(synopsis: String) =
            BookDetails(item, BookStatus.Unread, progress = 0, lastOpened = 0, finished = false, synopsis = synopsis)
        fun change(deleted: List<String> = emptyList(), edits: List<LinkedFileEdit> = emptyList()) =
            LinkedFileChange(preview = null, deletedIds = deleted, edits = edits, failures = emptyList(), undo = null)
        core.library.detailsById["a"] = details("before")
        val model = LibraryViewModel(core, SettingsStore(core))
        model.setBrowse(LibraryBrowse.Folders)
        model.openGroup(LibraryGroup(a.key, a.name, bookCount = 1, linked = true))
        advanceUntilIdle()
        model.openBook(item)
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Folders, listOf(a))
        advanceUntilIdle()

        val rename = LinkedFileEdit(LinkedFileTarget.Folder(a.key), LinkedFileTarget.Folder(renamed))
        core.library.detailsById["a"] = details("after")
        model.onLinkedFileChange(change(edits = listOf(rename)))
        advanceUntilIdle()
        model.closeGroup()
        advanceUntilIdle()
        assertEquals("a", model.state.value.detailsBook?.id, "one Back returns to Details")
        assertEquals("after", model.state.value.details?.synopsis)
        assertEquals(listOf(renamed), model.state.value.path.map { it.key }, "the view behind Details moved too")

        model.openFromDetails(LibraryBrowse.Folders, listOf(LibrarySegment(renamed, "Renamed")))
        advanceUntilIdle()
        model.onLinkedFileChange(change(deleted = listOf("a")))
        advanceUntilIdle()
        assertFalse(model.state.value.fromDetails)
        model.closeGroup()
        advanceUntilIdle()
        assertNull(model.state.value.detailsBook)
        assertTrue(model.state.value.path.isEmpty())
        assertFalse(model.leaveLibrary())
        model.viewModelScope.cancel()
    }

    @Test
    fun unlinkingTheOpenFolderGoesBackToTheFoldersTop() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val root = "/verso-linked/store/tree"
        val a = "$root/A"
        var linked = true
        core.library.onLibraryListing = { query, _ ->
            when {
                !linked -> LibraryListing(emptyList(), emptyList())
                query.folder == null -> LibraryListing(
                    emptyList(),
                    listOf(LibraryGroup(a, "A", bookCount = 1, linked = true)),
                    folder = root,
                )
                else -> LibraryListing(emptyList(), emptyList(), folder = query.folder)
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        model.openGroup(LibraryGroup(a, "A", bookCount = 1, linked = true))
        advanceUntilIdle()

        model.onFolderUnlinked("/verso-linked/store/other")
        assertEquals(listOf(a), model.state.value.path.map { it.key })

        // Unlinked from the folder link of a book's Details, which was itself opened from the folder.
        model.openBook(book("a", "Linked").copy(linked = true))
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Folders, listOf(LibrarySegment(a, "A")))
        advanceUntilIdle()
        linked = false
        model.onFolderUnlinked(root)
        advanceUntilIdle()
        assertFalse(model.leaveLibrary(), "Back doesn't return into the folder")
        assertTrue(model.state.value.path.isEmpty())
        assertNull(model.state.value.currentFolder)
        assertTrue(model.state.value.groups.isEmpty())
        model.viewModelScope.cancel()
    }

    @Test
    fun linkedFileChangesRewriteTheVisibleFolderPathAndRefreshListing() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val root = "/verso-linked/store/tree"
        val a = "$root/A"
        val b = "$a/B"
        val moved = "$root/Moved/B2"
        val queries = mutableListOf<LibraryQuery>()
        core.library.onLibraryListing = { query, _ ->
            queries += query
            if (query.browse != LibraryBrowse.Folders) {
                LibraryListing(emptyList(), emptyList())
            } else {
                when (query.folder) {
                    null -> LibraryListing(
                        emptyList(),
                        listOf(LibraryGroup(a, "A", bookCount = 1, linked = true)),
                        folder = root,
                    )
                    a -> LibraryListing(
                        emptyList(),
                        listOf(LibraryGroup(b, "B", bookCount = 1, linked = true)),
                        folder = a,
                    )
                    else -> LibraryListing(emptyList(), emptyList(), folder = query.folder)
                }
            }
        }
        val model = LibraryViewModel(core, SettingsStore(core))
        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        assertEquals(root, model.state.value.currentFolder)

        // Creating a folder at the root keeps the single chosen root visible before the reply.
        val created = LinkedFileEdit(
            LinkedFileTarget.Folder("$root/New"),
            LinkedFileTarget.Folder("$root/New"),
        )
        model.onLinkedFileChange(
            LinkedFileChange(preview = null, deletedIds = emptyList(), edits = listOf(created), failures = emptyList(), undo = null),
        )
        assertEquals(root, model.state.value.currentFolder)
        advanceUntilIdle()
        assertEquals(root, model.state.value.currentFolder)

        model.openGroup(LibraryGroup(a, "A", bookCount = 1, linked = true))
        advanceUntilIdle()
        model.openGroup(LibraryGroup(b, "B", bookCount = 1, linked = true))
        advanceUntilIdle()
        assertEquals(listOf(a, b), model.state.value.path.map { it.key })
        assertEquals(b, model.state.value.currentFolder)
        model.startSelection()
        model.toggleSelectBook("x")
        assertTrue(model.state.value.selectedBookIds.isNotEmpty())

        model.onLinkedFileChange(
            LinkedFileChange(
                preview = null,
                deletedIds = emptyList(),
                edits = listOf(LinkedFileEdit(LinkedFileTarget.Folder(b), LinkedFileTarget.Folder(moved))),
                failures = emptyList(),
                undo = 1L,
            ),
        )
        advanceUntilIdle()
        assertEquals(listOf("$root/Moved", moved), model.state.value.path.map { it.key })
        assertEquals(listOf("Moved", "B2"), model.state.value.path.map { it.name })
        assertEquals(model.state.value.path, model.state.value.paths[LibraryBrowse.Folders])
        assertEquals(moved, model.state.value.currentFolder)
        assertFalse(model.state.value.selectionActive)
        assertTrue(model.state.value.selectedBookIds.isEmpty())
        assertEquals(moved, queries.last { it.browse == LibraryBrowse.Folders }.folder)

        // With multi-root breadcrumbs the chosen root stays in place while an ancestor moves.
        val explicit = listOf(
            LibrarySegment(root, "Store"),
            LibrarySegment(a, "A"),
            LibrarySegment(b, "B"),
            LibrarySegment("$b/C", "C"),
        )
        val rewritten = rewriteFolderPath(
            explicit,
            listOf(LinkedFileEdit(LinkedFileTarget.Folder(a), LinkedFileTarget.Folder("$root/X/A"))),
        )
        assertEquals(
            listOf(
                LibrarySegment(root, "Store"),
                LibrarySegment("$root/X", "X"),
                LibrarySegment("$root/X/A", "A"),
                LibrarySegment("$root/X/A/B", "B"),
                LibrarySegment("$root/X/A/B/C", "C"),
            ),
            rewritten,
        )
        model.viewModelScope.cancel()
    }

    @Test
    fun repliesReachOnlyTheirOwnTabAndOldContentStaysAcrossRefreshAndSort() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val allBook = book("all-1", "All")
        val folderGroup = LibraryGroup("/books/F", "F", 1)
        val authorGroup = LibraryGroup("auth-1", "Author", 1)
        val authorGate = CompletableDeferred<LibraryListing>()
        var allRefreshGate: CompletableDeferred<LibraryListing>? = null
        core.library.onLibraryListing = { query, _ ->
            when (query.browse) {
                LibraryBrowse.AllBooks -> allRefreshGate?.await() ?: LibraryListing(listOf(allBook), emptyList())
                LibraryBrowse.Folders -> LibraryListing(emptyList(), listOf(folderGroup))
                LibraryBrowse.Authors -> authorGate.await()
                else -> LibraryListing(emptyList(), emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(allBook))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(listOf("all-1"), model.state.value.books?.map { it.id })
        assertEquals(listOf("all-1"), model.state.value.tabListing(LibraryBrowse.AllBooks).books?.map { it.id })
        assertEquals(listOf("F"), model.state.value.tabListing(LibraryBrowse.Folders).groups.map { it.name })

        // Switching to a preloaded tab shows its content right away (no spinner) and starts Authors preload.
        model.setBrowse(LibraryBrowse.Folders)
        assertEquals(listOf("F"), model.state.value.groups.map { it.name })
        runCurrent()

        // While Authors preload is still waiting, switching back to AllBooks must not receive Authors' reply.
        model.setBrowse(LibraryBrowse.AllBooks)
        assertEquals(listOf("all-1"), model.state.value.books?.map { it.id })
        authorGate.complete(LibraryListing(listOf(book("wrong", "Wrong")), listOf(authorGroup)))
        advanceUntilIdle()
        assertEquals(listOf("all-1"), model.state.value.books?.map { it.id })
        assertEquals(listOf("all-1"), model.state.value.tabListing(LibraryBrowse.AllBooks).books?.map { it.id })
        assertNull(model.state.value.tabListing(LibraryBrowse.Authors).books, "cancelled preload must not populate Authors")

        // Sorting keeps old content visible until the new reply arrives.
        allRefreshGate = CompletableDeferred()
        model.setSort(LibrarySort.Author)
        assertEquals(listOf("all-1"), model.state.value.books?.map { it.id }, "old content stays while sorting")
        runCurrent()
        assertEquals(listOf("all-1"), model.state.value.books?.map { it.id })
        allRefreshGate.complete(LibraryListing(listOf(book("all-2", "Sorted")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("all-2"), model.state.value.books?.map { it.id })

        // Library change refreshes current tab (keeping old content) and marks others stale.
        allRefreshGate = CompletableDeferred()
        core.library.librarySnapshot.value = LibrarySnapshot(2, partial = false, cached = false, books = listOf(allBook))
        assertEquals(listOf("all-2"), model.state.value.books?.map { it.id }, "old content stays while refreshing")
        assertEquals(listOf("F"), model.state.value.tabListing(LibraryBrowse.Folders).groups.map { it.name })
        allRefreshGate.complete(LibraryListing(listOf(book("all-3", "Refreshed")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("all-3"), model.state.value.books?.map { it.id })
        // Neighbour Folders was refreshed after AllBooks replied, and switching to a fresh tab stays instant.
        assertEquals(LibraryBrowse.Folders, core.library.listingQueries.last().browse)

        // New path starts empty.
        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        allRefreshGate = null
        core.library.onLibraryListing = { query, _ ->
            if (query.browse == LibraryBrowse.Folders && query.folder != null) {
                CompletableDeferred<LibraryListing>().await()
            } else {
                LibraryListing(listOf(allBook), emptyList())
            }
        }
        model.openGroup(folderGroup)
        assertNull(model.state.value.books, "new path starts empty")
        model.viewModelScope.cancel()
    }

    @Test
    fun preloadsRunOneAtATimeAndCancelledPreloadIsRetried() = runTest(dispatcher) {
        val core = FakeVersoCore()
        var inFlight = 0
        var maxInFlight = 0
        var folderCalls = 0
        val firstFolderGate = CompletableDeferred<LibraryListing?>()
        val refreshGate = CompletableDeferred<LibraryListing>()
        var allCalls = 0
        core.library.onLibraryListing = { query, _ ->
            inFlight++
            if (inFlight > maxInFlight) maxInFlight = inFlight
            try {
                when (query.browse) {
                    LibraryBrowse.AllBooks -> {
                        allCalls++
                        if (allCalls == 2) refreshGate.await() else LibraryListing(listOf(book("a", "A")), emptyList())
                    }
                    LibraryBrowse.Folders -> {
                        folderCalls++
                        if (folderCalls == 1) {
                            withContext(NonCancellable) { firstFolderGate.await() }
                        } else {
                            LibraryListing(listOf(book("f", "F")), emptyList())
                        }
                    }
                    else -> LibraryListing(emptyList(), emptyList())
                }
            } finally {
                inFlight--
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book("a", "A")))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceTimeBy(MergedRefresh.WINDOW_MS + 1)
        // First AllBooks finished; Folders preload is now stalled in flight.
        assertEquals(listOf("a"), model.state.value.books?.map { it.id })
        assertEquals(1, folderCalls)
        assertEquals(1, maxInFlight)

        // A newer request (refresh) cancels the Folders preload; once refresh replies, Folders is retried.
        core.library.librarySnapshot.value = LibrarySnapshot(2, partial = false, cached = false, books = listOf(book("a", "A")))
        firstFolderGate.complete(null)
        advanceTimeBy(MergedRefresh.WINDOW_MS + 1)
        assertEquals(1, folderCalls, "retry waits for the newer request to reply")

        refreshGate.complete(LibraryListing(listOf(book("a2", "A2")), emptyList()))
        advanceUntilIdle()
        assertEquals(2, folderCalls, "cancelled preload is retried after the newer reply")
        assertEquals(listOf("f"), model.state.value.tabListing(LibraryBrowse.Folders).books?.map { it.id })
        assertEquals(1, maxInFlight, "preloads run one at a time after the current reply")
        model.viewModelScope.cancel()
    }

    @Test
    fun pendingDeletesStayHiddenInEveryTabList() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val a = book("a", "Alpha")
        val b = book("b", "Beta")
        val preloadGate = CompletableDeferred<LibraryListing>()
        core.library.onLibraryListing = { query, _ ->
            when (query.browse) {
                LibraryBrowse.Folders -> preloadGate.await()
                else -> LibraryListing(listOf(a, b), emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(a, b))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceTimeBy(MergedRefresh.WINDOW_MS + 1)
        // Folders preload is in flight with stale data containing "a"; delete "a" now.
        model.deleteBook("a")
        assertEquals(listOf("b"), model.state.value.books?.map { it.id })
        assertEquals(listOf("b"), model.state.value.tabListing(LibraryBrowse.AllBooks).books?.map { it.id })

        preloadGate.complete(LibraryListing(listOf(a, b), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("b"), model.state.value.tabListing(LibraryBrowse.Folders).books?.map { it.id }, "pending delete hidden in preload reply")

        // Delete another book while both AllBooks and Folders are cached; both hide it immediately.
        model.deleteBook("b")
        assertTrue(model.state.value.books!!.isEmpty())
        assertTrue(model.state.value.tabListing(LibraryBrowse.AllBooks).books!!.isEmpty())
        assertTrue(model.state.value.tabListing(LibraryBrowse.Folders).books!!.isEmpty())
        model.viewModelScope.cancel()
    }

    @Test
    fun onlyTheBooksADeleteDidNotRemoveComeBack() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val books = listOf(book("a", "Alpha"), book("b", "Beta"), book("c", "Gamma"))
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = books)
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        fun shown() = model.state.value.books?.map { it.id }
        model.deleteBooks(listOf("a", "b"))
        advanceUntilIdle()
        core.library.answerDelete(DeleteResult(removed = listOf("a"), errors = listOf("permission denied")))
        advanceUntilIdle()
        assertEquals(listOf("b", "c"), shown())
        assertEquals("Beta", model.state.value.deleteFailedTitle)
        model.deleteFailureShown()

        // A lost delete whose book a snapshot already left out did succeed.
        model.deleteBook("c")
        core.library.librarySnapshot.value = LibrarySnapshot(2, partial = false, cached = false, books = listOf(books[1]))
        advanceUntilIdle()
        core.library.answerDelete(DeleteResult(errors = listOf("lost")))
        advanceUntilIdle()
        assertEquals(listOf("b"), shown())
        assertNull(model.state.value.deleteFailedTitle)
        model.viewModelScope.cancel()
    }

    @Test
    fun closingReaderWhileActiveListingIsInFlightDoesNotStartPreloadOverIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sortGate = CompletableDeferred<LibraryListing>()
        var folderQueries = 0
        core.library.onLibraryListing = { query, _ ->
            when {
                query.browse == LibraryBrowse.AllBooks && query.sort == LibrarySort.Author -> sortGate.await()
                query.browse == LibraryBrowse.Folders -> {
                    folderQueries++
                    LibraryListing(listOf(book("f", "F")), emptyList())
                }
                else -> LibraryListing(listOf(book("a", "A")), emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book("a", "A")))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        assertEquals(1, folderQueries)

        // Start a sort (old books stay visible) and open/close a book while it is still in flight.
        model.setSort(LibrarySort.Author)
        runCurrent()
        core.reader.value = FakeReaderSession("a")
        runCurrent()
        core.reader.value = null
        runCurrent()
        assertEquals(1, folderQueries, "preload must wait for the in-flight active listing")

        sortGate.complete(LibraryListing(listOf(book("a2", "Sorted")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("a2"), model.state.value.books?.map { it.id })
        assertEquals(2, folderQueries, "preload runs after the active listing finishes")
        model.viewModelScope.cancel()
    }

    @Test
    fun exitingDetailsDrillDropsDrilledTabCacheWhenPathRestores() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val a = book("a", "Alpha")
        val authorGroup = LibraryGroup("auth-1", "An Author", 1)
        core.library.onLibraryListing = { query, _ ->
            when {
                query.browse == LibraryBrowse.Authors && query.group == null ->
                    LibraryListing(emptyList(), listOf(authorGroup))
                query.browse == LibraryBrowse.Authors && query.group == "auth-1" ->
                    LibraryListing(listOf(a), emptyList())
                else -> LibraryListing(listOf(a), emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(a))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        model.openBook(a)
        advanceUntilIdle()
        model.openFromDetails(LibraryBrowse.Authors, listOf(LibrarySegment("auth-1", "An Author")))
        advanceUntilIdle()
        assertEquals(listOf("a"), model.state.value.books?.map { it.id })
        assertNull(model.state.value.tabListing(LibraryBrowse.Authors).books, "nested drill never pollutes top-level cache")

        // Returning to Details restores paths (Authors back to top level).
        model.closeGroup()
        advanceUntilIdle()
        assertNull(model.state.value.tabListing(LibraryBrowse.Authors).books)

        model.closeDetails()
        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertEquals(listOf("auth-1"), model.state.value.groups.map { it.key })
        assertTrue(model.state.value.books!!.isEmpty())
        model.viewModelScope.cancel()
    }

    @Test
    fun swipingToTabWithSavedPathOpensTopLevelWhileTappingRestoresPath() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val dune = book("dune", "Dune")
        val authorBook = book("auth-book", "Author Book")
        val fiction = LibraryGroup("/books/Fiction", "Fiction", 1)
        val author = LibraryGroup("auth-1", "Frank Herbert", 1)
        var nestedGate: CompletableDeferred<LibraryListing>? = null
        core.library.onLibraryListing = { query, _ ->
            when {
                query.browse == LibraryBrowse.Folders && query.folder == null ->
                    LibraryListing(emptyList(), listOf(fiction), folder = "/books")
                query.browse == LibraryBrowse.Folders && query.folder == fiction.key ->
                    nestedGate?.await() ?: LibraryListing(listOf(dune), emptyList(), folder = fiction.key)
                query.browse == LibraryBrowse.Authors && query.group == null ->
                    LibraryListing(listOf(authorBook), listOf(author))
                else -> LibraryListing(emptyList(), emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(dune, authorBook))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        // Navigate into Folders -> Fiction, then tap Authors.
        model.setBrowse(LibraryBrowse.Folders)
        advanceUntilIdle()
        model.openGroup(fiction)
        advanceUntilIdle()
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })
        assertEquals(listOf("dune"), model.state.value.books?.map { it.id })

        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        // Preload fetched Folders at top level (not Fiction's books), so a swipe never flashes Dune.
        assertEquals(listOf(fiction.key), model.state.value.tabListing(LibraryBrowse.Folders).groups.map { it.key })
        assertTrue(model.state.value.tabListing(LibraryBrowse.Folders).books!!.isEmpty())
        val folderPage = model.state.value.pageState(LibraryBrowse.Folders)
        assertTrue(folderPage.path.isEmpty())
        assertEquals(listOf(fiction.key), folderPage.groups.map { it.key })
        assertFalse(folderPage.selectionActive)
        assertEquals(listOf(fiction.key), model.state.value.paths[LibraryBrowse.Folders]?.map { it.key })

        // Tapping Folders restores its saved nested path and loads it without overwriting top-level cache.
        nestedGate = CompletableDeferred()
        model.setBrowse(LibraryBrowse.Folders, restorePath = true)
        assertEquals(listOf(fiction.key), model.state.value.path.map { it.key })
        assertNull(model.state.value.books, "saved nested path starts empty instead of flashing top-level")
        nestedGate.complete(LibraryListing(listOf(dune), emptyList(), folder = fiction.key))
        advanceUntilIdle()
        assertEquals(listOf("dune"), model.state.value.books?.map { it.id })
        assertEquals(listOf(fiction.key), model.state.value.tabListing(LibraryBrowse.Folders).groups.map { it.key })
        assertTrue(model.state.value.tabListing(LibraryBrowse.Folders).books!!.isEmpty())

        // Swiping back to Folders from Authors opens top level immediately and clears the saved path.
        nestedGate = null
        model.setBrowse(LibraryBrowse.Authors)
        advanceUntilIdle()
        assertEquals(listOf(fiction.key), model.state.value.paths[LibraryBrowse.Folders]?.map { it.key })

        model.swipeBrowse(from = LibraryBrowse.AllBooks, to = LibraryBrowse.Series)
        assertEquals(LibraryBrowse.Authors, model.state.value.browse, "a late swipe doesn't undo a tap")
        model.swipeBrowse(from = LibraryBrowse.Authors, to = LibraryBrowse.Folders)
        assertTrue(model.state.value.path.isEmpty())
        assertTrue(model.state.value.paths[LibraryBrowse.Folders].orEmpty().isEmpty())
        assertEquals(listOf(fiction.key), model.state.value.groups.map { it.key })
        assertTrue(model.state.value.books!!.isEmpty(), "swipe opens cached top level with no flash of Dune")
        model.viewModelScope.cancel()
    }

    @Test
    fun allSevenTabsPreloadSequentiallyInDistanceOrderAfterLibraryVisited() = runTest(dispatcher) {
        assertEquals(
            listOf(
                LibraryBrowse.Genres, LibraryBrowse.Authors,
                LibraryBrowse.Status, LibraryBrowse.Folders,
                LibraryBrowse.Collections, LibraryBrowse.AllBooks,
            ),
            preloadTabs(LibraryBrowse.Series),
        )
        assertEquals(listOf(LibraryBrowse.Genres, LibraryBrowse.Authors), preloadTabs(LibraryBrowse.Series, maxDistance = 1))

        val core = FakeVersoCore()
        var inFlight = 0
        var maxInFlight = 0
        val order = mutableListOf<LibraryBrowse>()
        core.library.onLibraryListing = { query, _ ->
            inFlight++
            if (inFlight > maxInFlight) maxInFlight = inFlight
            order += query.browse
            try {
                LibraryListing(listOf(book(query.browse.name, query.browse.name)), emptyList())
            } finally {
                inFlight--
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book("a", "A")))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        // Before Library is visited, only the active tab and its distance-1 neighbour preload.
        assertEquals(listOf(LibraryBrowse.AllBooks, LibraryBrowse.Folders), order)
        assertNull(model.state.value.tabListing(LibraryBrowse.Authors).books)

        // Switching to Series before visit preloads only Series's immediate neighbours.
        order.clear()
        model.setBrowse(LibraryBrowse.Series)
        advanceUntilIdle()
        assertEquals(listOf(LibraryBrowse.Series, LibraryBrowse.Genres, LibraryBrowse.Authors), order)
        assertNull(model.state.value.tabListing(LibraryBrowse.Status).books)
        assertNull(model.state.value.tabListing(LibraryBrowse.Collections).books)

        // Visiting Library preloads the remaining distant tabs sequentially in distance order.
        order.clear()
        model.onLibraryVisited()
        advanceUntilIdle()
        assertEquals(listOf(LibraryBrowse.Status, LibraryBrowse.Collections), order)
        assertEquals(1, maxInFlight)
        for (tab in LibraryBrowse.entries) {
            assertEquals(listOf(tab.name), model.state.value.tabListing(tab).books?.map { it.id }, "tab $tab preloaded")
        }
        model.viewModelScope.cancel()
    }

    @Test
    fun visitingLibraryMidNeighbourPreloadContinuesToDistantTabs() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val foldersGate = CompletableDeferred<LibraryListing>()
        var inFlight = 0
        var maxInFlight = 0
        val order = mutableListOf<LibraryBrowse>()
        core.library.onLibraryListing = { query, _ ->
            inFlight++
            if (inFlight > maxInFlight) maxInFlight = inFlight
            order += query.browse
            try {
                if (query.browse == LibraryBrowse.Folders) {
                    foldersGate.await()
                } else {
                    LibraryListing(listOf(book(query.browse.name, query.browse.name)), emptyList())
                }
            } finally {
                inFlight--
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book("a", "A")))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        // AllBooks loaded; Folders (distance 1) is in flight when the user visits Library.
        assertEquals(listOf(LibraryBrowse.AllBooks, LibraryBrowse.Folders), order)
        model.onLibraryVisited()
        runCurrent()
        assertEquals(listOf(LibraryBrowse.AllBooks, LibraryBrowse.Folders), order)

        // Finishing Folders continues seamlessly through all distant tabs without re-querying Folders.
        foldersGate.complete(LibraryListing(listOf(book("Folders", "Folders")), emptyList()))
        advanceUntilIdle()
        assertEquals(LibraryBrowse.entries.toList(), order)
        assertEquals(1, maxInFlight)
        for (tab in LibraryBrowse.entries) {
            assertEquals(listOf(tab.name), model.state.value.tabListing(tab).books?.map { it.id }, "tab $tab preloaded")
        }
        model.viewModelScope.cancel()
    }

    @Test
    fun distantPreloadCancelsOnOpenBookAndUserAction() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sample = book("a", "Alpha")
        var authorsGate = CompletableDeferred<LibraryListing>()
        var seriesCalls = 0
        core.library.onLibraryListing = { query, _ ->
            when (query.browse) {
                LibraryBrowse.Authors -> authorsGate.await()
                LibraryBrowse.Series -> {
                    seriesCalls++
                    LibraryListing(listOf(sample), emptyList())
                }
                else -> LibraryListing(listOf(sample), emptyList())
            }
        }
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(sample))
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()

        // Visit Library -> Authors (distance 2) starts and stalls on authorsGate.
        model.onLibraryVisited()
        runCurrent()

        // Opening a book cancels the distant preload; stale reply is ignored and Series never starts.
        core.reader.value = FakeReaderSession("a")
        authorsGate.complete(LibraryListing(listOf(book("stale", "Stale")), emptyList()))
        advanceUntilIdle()
        assertNull(model.state.value.tabListing(LibraryBrowse.Authors).books)
        assertEquals(0, seriesCalls)

        // Closing the book resumes distant preloading; opening search cancels it again.
        authorsGate = CompletableDeferred()
        core.reader.value = null
        runCurrent()
        model.openSearch()
        authorsGate.complete(LibraryListing(listOf(book("stale-2", "Stale 2")), emptyList()))
        advanceUntilIdle()
        assertNull(model.state.value.tabListing(LibraryBrowse.Authors).books)
        assertEquals(0, seriesCalls)
        model.viewModelScope.cancel()
    }

    @Test
    fun openDetailsShowsTheFreshBookNotTheListingsPlaceholder() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val listed = book("a", "Working title").copy(authors = "", coverKey = null)
        val fresh = listed.copy(title = "Real Title", authors = "Real Author", coverKey = "cover-a")
        core.library.detailsById["a"] = BookDetails(fresh, BookStatus.Unread, progress = 0, lastOpened = 0, finished = false)
        val model = LibraryViewModel(core, SettingsStore(core))
        advanceUntilIdle()
        model.openBook(listed)
        advanceUntilIdle()
        assertEquals(fresh, model.state.value.detailsBook)
        model.viewModelScope.cancel()
    }

    private fun book(
        id: String,
        title: String,
        series: String = "",
        seriesNumber: String = "",
        format: String = "EPUB",
    ) = BookItem(
        id = id,
        title = title,
        authors = "An Author",
        series = series,
        seriesIndex = "",
        seriesNumber = seriesNumber,
        format = format,
        coverKey = null,
        available = true,
    )
}
