package app.versoreader.shared.home

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HomeBook
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryListing
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.library.LibraryViewModel
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableSharedFlow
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
class HomeViewModelTest {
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
    fun continueReadingFollowsTheLastOpenedBook() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.library.homeSnapshot.value = HomeSnapshot(
            current = HomeBook(book("a", "First"), progress = 2500, lastOpened = 10),
        )
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        assertEquals("a", viewModel.state.value.current?.book?.id)

        core.library.homeSnapshot.value = HomeSnapshot(
            current = HomeBook(book("b", "Second"), progress = 6000, lastOpened = 20, started = false),
        )
        advanceUntilIdle()
        assertEquals("b", viewModel.state.value.current?.book?.id)
        assertEquals(6000, viewModel.state.value.current?.progress)
        assertEquals(false, viewModel.state.value.current?.started)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun homeShowsOthersWhileKeepingCurrentExclusive() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val pinned = HomeBook(
            book("p", "Pinned"),
            progress = 5000,
            lastOpened = 30,
            pinned = true,
            finished = true,
        )
        val recent = HomeBook(book("r", "Recent"), progress = 7500, lastOpened = 20)
        core.library.homeSnapshot.value = HomeSnapshot(
            current = HomeBook(book("a", "First"), progress = 2500, lastOpened = 10),
            others = listOf(pinned, recent),
        )
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        assertEquals("a", viewModel.state.value.current?.book?.id)
        assertEquals(listOf("p", "r"), viewModel.state.value.others.map { it.book.id })
        assertEquals(true, viewModel.state.value.others.first().pinned)
        assertEquals(true, viewModel.state.value.others.first().finished)
        assertEquals(false, viewModel.state.value.others.last().pinned)

        core.library.homeSnapshot.value = HomeSnapshot(
            current = HomeBook(book("b", "Second"), progress = 6000, lastOpened = 40),
        )
        advanceUntilIdle()
        assertEquals("b", viewModel.state.value.current?.book?.id)
        assertEquals(emptyList(), viewModel.state.value.others)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aRunningScanLeavesHomeWithoutADiscoveryNotice() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.discoveryFailed)

        core.linked.linkedScan.value = LinkedScan(running = true, total = 1, automatic = false)
        runCurrent()
        advanceTimeBy(2_000)
        runCurrent()
        assertEquals(false, viewModel.state.value.discoveryFailed)

        core.linked.linkedScan.value = LinkedScan(running = false, total = 7, automatic = false)
        runCurrent()
        assertEquals(false, viewModel.state.value.discoveryFailed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theErrorNoticeShowsOnlyAfterAskedScansUntilOpenedOrANewScan() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        fun scan(scan: LinkedScan): Boolean {
            core.linked.linkedScan.value = scan
            runCurrent()
            return viewModel.state.value.discoveryFailed
        }
        val error = ImportError.Io("disk")

        assertEquals(false, scan(LinkedScan(error = error, automatic = true)))
        // Unreadable books belong to the status line.
        assertEquals(false, scan(LinkedScan(failed = 2, automatic = false)))
        assertEquals(true, scan(LinkedScan(error = error, automatic = false)))
        assertEquals(false, scan(LinkedScan(running = true, automatic = false)))
        assertEquals(true, scan(LinkedScan(error = error, automatic = false)))

        viewModel.onDiscoveryOpened()
        // Updates to the same finished scan don't bring the dismissed notice back.
        assertEquals(false, scan(LinkedScan(failed = 3, error = error, automatic = false)))
        assertEquals(false, scan(LinkedScan(running = true, automatic = false)))
        assertEquals(true, scan(LinkedScan(error = error, automatic = false)))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun savedListeningRefreshesTheReadingCardOnce() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val saves = MutableSharedFlow<String>(extraBufferCapacity = 4)
        val viewModel = HomeViewModel(core, saves)
        saves.tryEmit("book")
        saves.tryEmit("book")
        advanceUntilIdle()
        assertEquals(1, core.stats.homes.pending.size)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readingCardLoadsFromItsOwnHomeRequestAndDropsStaleReplies() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        assertEquals(null, viewModel.state.value.reading)

        viewModel.refreshReading()
        advanceUntilIdle()
        val first = core.stats.homes.pending.single()
        val home = StatsHome(
            goal = StatsGoal(StatsGoalKind.Time, 30, 0),
            goalDone = 10,
            goalMetToday = false,
            todayIndex = 2,
            today = StatsTotals(secs = 600, minutes = 10, pages = 5, wordsPerMin = null),
            week = StatsTotals(secs = 1200, minutes = 20, pages = 8, wordsPerMin = null),
            daysRead = 2,
            days = List(7) { if (it == 2) StatsTotals(600, 10, 5, null) else StatsTotals(0, 0, 0, null) },
            hasReading = true,
        )
        first.complete(home)
        advanceUntilIdle()
        assertEquals(home, viewModel.state.value.reading)

        // A reply to an older request doesn't replace a newer one already asked for.
        viewModel.refreshReading()
        advanceUntilIdle()
        val stale = core.stats.homes.pending.last()
        core.stats.changed(null)
        advanceUntilIdle()
        assertEquals(3, core.stats.homes.pending.size, "a reset refreshes Home")
        val second = core.stats.homes.pending.last()
        val newer = home.copy(daysRead = 4)
        second.complete(newer)
        advanceUntilIdle()
        assertEquals(newer, viewModel.state.value.reading)
        stale.complete(home)
        advanceUntilIdle()
        assertEquals(newer, viewModel.state.value.reading)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun hasBooksTracksTheLibrarySnapshotForEmptyHome() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        assertEquals(null, viewModel.state.value.hasBooks)
        core.library.librarySnapshot.value = LibrarySnapshot(0, partial = true, cached = false, books = emptyList())
        advanceUntilIdle()
        assertEquals(null, viewModel.state.value.hasBooks, "a partial empty listing doesn't say the library is empty")
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book("a", "A")))
        advanceUntilIdle()
        val actions = mutableListOf<String>()
        fun tapPrimary() = emptyHomeAction(checkNotNull(viewModel.state.value.hasBooks), { actions += "folder" }, { actions += "library" })()
        tapPrimary()
        core.library.librarySnapshot.value = LibrarySnapshot(2, partial = false, cached = false, books = emptyList())
        advanceUntilIdle()
        tapPrimary()
        assertEquals(listOf("library", "folder"), actions)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun homeOffersAnotherBookOnlyWhenTheCurrentOneIsAlone() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val a = book("a", "A")
        core.library.homeSnapshot.value = HomeSnapshot(current = HomeBook(a, progress = 100, lastOpened = 10))
        val viewModel = HomeViewModel(core)
        advanceUntilIdle()
        assertFalse(viewModel.state.value.offersAnotherBook, "the library isn't known yet")
        val steps = listOf(
            LibrarySnapshot(1, partial = true, cached = false, books = listOf(a)) to false,
            LibrarySnapshot(2, partial = false, cached = false, books = listOf(a)) to true,
            LibrarySnapshot(3, partial = false, cached = false, books = listOf(a, book("b", "B"))) to false,
        )
        for ((snapshot, offered) in steps) {
            core.library.librarySnapshot.value = snapshot
            advanceUntilIdle()
            assertEquals(offered, viewModel.state.value.offersAnotherBook, "revision ${snapshot.revision}")
        }
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun homeSearchUsesHomeSourceIndependentlyOfLibrarySearch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val homeGate = CompletableDeferred<LibraryListing>()
        val libraryGate = CompletableDeferred<LibraryListing>()
        val queries = mutableListOf<Pair<LibraryQuery, LibraryQuerySource>>()
        core.library.onLibraryListing = { query, source ->
            queries += query to source
            when (source) {
                LibraryQuerySource.Home -> {
                    withContext(NonCancellable) { homeGate.await() }
                    LibraryListing(listOf(book("h", "Home match")), emptyList())
                }
                LibraryQuerySource.Library -> {
                    withContext(NonCancellable) { libraryGate.await() }
                    LibraryListing(listOf(book("l", "Library match")), emptyList())
                }
                LibraryQuerySource.Files, LibraryQuerySource.Player -> error("not Home's query")
            }
        }
        val home = HomeViewModel(core)
        val library = LibraryViewModel(core, SettingsStore(core))
        home.openSearch()
        library.openSearch()
        advanceUntilIdle()
        home.setSearchQuery("dune")
        library.setQuery("dune")
        advanceUntilIdle()

        val homeQuery = queries.last { it.second == LibraryQuerySource.Home && it.first.query == "dune" }.first
        assertEquals(LibraryBrowse.AllBooks, homeQuery.browse)
        assertNull(homeQuery.group)
        assertNull(homeQuery.folder)
        assertNull(homeQuery.series)
        assertTrue(queries.any { it.second == LibraryQuerySource.Library && it.first.query == "dune" })

        homeGate.complete(LibraryListing(listOf(book("h", "Home match")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("h"), home.state.value.search.books?.map { it.id })
        assertNull(library.state.value.books, "Home's reply never resolves a Library query")
        libraryGate.complete(LibraryListing(listOf(book("l", "Library match")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("l"), library.state.value.books?.map { it.id })

        home.closeSearch()
        library.closeSearch()
        advanceUntilIdle()
        assertFalse(home.state.value.search.active)
        assertNull(home.state.value.search.books)
        home.viewModelScope.cancel()
        library.viewModelScope.cancel()
    }

    @Test
    fun homeSearchDropsStaleRepliesAndClosesCleanly() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val oldGate = CompletableDeferred<LibraryListing>()
        core.library.onLibraryListing = { query, source ->
            assertEquals(LibraryQuerySource.Home, source)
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
        val model = HomeViewModel(core)
        model.openSearch()
        advanceUntilIdle()
        assertTrue(model.state.value.search.active)
        model.setSearchQuery("old")
        advanceTimeBy(150)
        runCurrent()
        model.setSearchQuery("new")
        advanceTimeBy(150)
        advanceUntilIdle()
        assertEquals(listOf("new"), model.state.value.search.books?.map { it.id })

        oldGate.complete(LibraryListing(listOf(book("old", "Old")), emptyList()))
        advanceUntilIdle()
        assertEquals(listOf("new"), model.state.value.search.books?.map { it.id })
        model.closeSearch()
        assertFalse(model.state.value.search.active)
        assertNull(model.state.value.search.books)
        model.viewModelScope.cancel()
    }

    @Test
    fun homeSearchRefreshesOnLibrarySnapshotAndBookActionEvents() = runTest(dispatcher) {
        val core = FakeVersoCore()
        var currentBooks = listOf(book("b1", "Dune"))
        core.library.onLibraryListing = { _, _ -> LibraryListing(currentBooks, emptyList()) }
        val model = HomeViewModel(core)
        model.openSearch()
        advanceUntilIdle()
        assertEquals(listOf("Dune"), model.state.value.search.books?.map { it.title })

        // Updating librarySnapshot (without homeSnapshot changing) refreshes active Home search.
        currentBooks = listOf(book("b1", "Dune"), book("b2", "Dune Messiah"))
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = currentBooks)
        advanceUntilIdle()
        assertEquals(listOf("b1", "b2"), model.state.value.search.books?.map { it.id })

        // A book action event refreshes active Home search even for books not in HomeSnapshot.
        currentBooks = listOf(book("b1", "Dune Updated"))
        core.library.libraryEvents.emit(LibraryEvent.BooksEdited)
        advanceUntilIdle()
        assertEquals(listOf("Dune Updated"), model.state.value.search.books?.map { it.title })

        // A deletion event refreshes active Home search.
        currentBooks = emptyList()
        core.library.libraryEvents.emit(LibraryEvent.BooksDeleted)
        advanceUntilIdle()
        assertEquals(emptyList(), model.state.value.search.books)
        model.viewModelScope.cancel()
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
