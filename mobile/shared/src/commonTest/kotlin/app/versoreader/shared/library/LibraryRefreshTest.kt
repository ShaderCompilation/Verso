package app.versoreader.shared.library

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HomeBook
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.home.HomeViewModel
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain

/** Library, Home's search and the book actions wired as in the app, counting listing requests. */
@OptIn(ExperimentalCoroutinesApi::class)
class LibraryRefreshTest {
    private val dispatcher = StandardTestDispatcher()
    private val core = FakeVersoCore()
    private var homes = 0

    @BeforeTest
    fun setUp() = Dispatchers.setMain(dispatcher)

    @AfterTest
    fun tearDown() = Dispatchers.resetMain()

    private fun test(block: TestScope.(BookActionsViewModel) -> Unit) = runTest(dispatcher) {
        snapshot(1)
        val library = LibraryViewModel(core)
        val home = HomeViewModel(core)
        val actions = BookActionsViewModel(core, onActionDone = library::onActionDone)
        home.openSearch()
        advanceUntilIdle()
        refreshes()
        block(actions)
        listOf(library, home, actions).forEach { it.viewModelScope.cancel() }
    }

    private fun snapshot(revision: Long) {
        core.library.librarySnapshot.value = LibrarySnapshot(revision, partial = false, cached = false, books = listOf(book))
    }

    /** Home was built again. */
    private fun home() {
        val home = HomeSnapshot(HomeBook(book, progress = ++homes, lastOpened = 1))
        core.library.homeSnapshot.value = home
        core.library.libraryEvents.tryEmit(LibraryEvent.Home(home))
    }

    /** The refreshes of Library's open tab, without its neighbours' preloads, and of Home's search since the last call. */
    private fun TestScope.refreshes(): Pair<Int, Int> {
        advanceUntilIdle()
        val asked = core.library.listingQueries.zip(core.library.listingSources)
            .filter { (query, _) -> query.browse == LibraryBrowse.AllBooks }
            .map { (_, source) -> source }
        core.library.listingQueries.clear()
        core.library.listingSources.clear()
        return asked.count { it == LibraryQuerySource.Library } to asked.count { it == LibraryQuerySource.Home }
    }

    private fun TestScope.pin(actions: BookActionsViewModel) {
        actions.applyBookAction(BookAction.Pin, listOf("a"))
        advanceUntilIdle()
    }

    @Test
    fun anActionRefreshesOnceAndOnceMoreForTheLateHomeRebuildInEitherOrder() = test { actions ->
        pin(actions)
        home()
        advanceTimeBy(5) // The quick Home and the answer can come in two drains.
        core.bookActions.answer("a")
        assertEquals(1 to 1, refreshes(), "the action")
        home()
        assertEquals(1 to 1, refreshes(), "its late rebuild")

        actions.undo(actions.state.value.notice!!.undo!!)
        advanceUntilIdle()
        home()
        assertEquals(1 to 1, refreshes(), "a rebuild before the answer")
        core.bookActions.answer("a")
        assertEquals(1 to 1, refreshes(), "the Undo")
    }

    @Test
    fun independentChangesEachRefresh() = test { actions ->
        pin(actions)
        core.bookActions.answer("a")
        assertEquals(1 to 1, refreshes())
        snapshot(2)
        assertEquals(1 to 1, refreshes(), "a scan")
        pin(actions)
        core.bookActions.answer("a")
        assertEquals(1 to 1, refreshes(), "the same action again")
    }

    @Test
    fun changesThatKeepComingDoNotHoldBackTheRefresh() = test {
        repeat(10) {
            home()
            advanceTimeBy(MergedRefresh.WINDOW_MS / 2)
        }
        val asked = core.library.listingSources.count { it == LibraryQuerySource.Home }
        assertEquals(true, asked in 3..5, "$asked refreshes")
    }

    private val book = BookItem(
        id = "a",
        title = "First",
        authors = "An Author",
        series = "",
        seriesIndex = "",
        seriesNumber = "",
        format = "EPUB",
        coverKey = null,
        available = true,
    )
}
