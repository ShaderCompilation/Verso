package app.versoreader.shared.notes

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.NOTES_PAGE
import app.versoreader.shared.core.NoteEntry
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesBookLine
import app.versoreader.shared.core.NotesBookSort
import app.versoreader.shared.core.NotesBooks
import app.versoreader.shared.core.NotesCounts
import app.versoreader.shared.core.NotesEntries
import app.versoreader.shared.core.NotesEditFailure
import app.versoreader.shared.core.NotesEditResult
import app.versoreader.shared.core.NotesExport
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesPage
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.NotesShow
import app.versoreader.shared.core.NotesSort
import app.versoreader.shared.core.SaveResult
import app.versoreader.shared.test.FakeFileSaver
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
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
class NotesViewModelTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private val waves = NotesBook(key = "waves", bookId = "w1", available = true, title = "The Waves", authors = "Virginia Woolf")

    private fun entry(id: String, book: NotesBook = waves) = NoteEntry(
        id = id,
        book = book,
        kind = AnnotationKind.Highlight,
        style = HighlightStyle.Highlight,
        color = HighlightColor.Yellow,
        quotation = "quote $id",
        note = null,
        chapter = "Chapter 1",
        created = "2026-12-01 10:00",
        startPosition = "/p[1]",
        endPosition = "/p[1]",
    )

    private fun entries(
        list: Long,
        offset: Int = 0,
        total: Int,
        items: List<NoteEntry>,
        book: NotesBook? = null,
    ) = NotesEntries(
        list = list,
        offset = offset,
        total = total,
        entries = items,
        counts = NotesCounts(highlights = items.size),
        book = book,
    )

    private fun books(list: Long, lines: List<NotesBookLine>) =
        NotesBooks(list = list, total = lines.size, lines = lines)

    private fun line(book: NotesBook, highlights: Int, bookmarks: Int, notes: Int) = NotesBookLine(
        book = book,
        counts = NotesCounts(highlights = highlights, bookmarks = bookmarks, notes = notes),
        latest = "2026-12-01 10:00",
    )

    private val sharing = FakeSharing()
    private val fileSaver = FakeFileSaver()

    private fun viewModel(core: FakeVersoCore) = NotesViewModel(core, sharing, fileSaver)

    @Test
    fun aChangedFilterCoalescesBehindTheReplyAndOnlyTheNewestListShows() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 2, items = listOf(entry("one"), entry("two"))))
        advanceUntilIdle()

        // A query is out when three more changes come in a row: they send one between them.
        viewModel.setShow(NotesShow.Highlights)
        advanceUntilIdle()
        viewModel.setColor(HighlightColor.Blue)
        viewModel.setSort(NotesSort.Oldest)
        viewModel.setQuery("sea")
        advanceUntilIdle()
        assertEquals(3, core.notes.entriesRequests.size)

        // The replaced query's list never shows.
        core.notes.answer(2, entries(list = 2, total = 2, items = listOf(entry("old"))))
        advanceUntilIdle()
        assertEquals(listOf("one", "two"), viewModel.state.value.entries.entries.map { it.id })
        val sent = core.notes.entriesRequests.last()
        assertEquals(NotesShow.Highlights, sent.show)
        assertEquals(HighlightColor.Blue, sent.color)
        assertEquals(NotesSort.Oldest, sent.sort)
        assertEquals("sea", sent.text)

        core.notes.answer(3, entries(list = 3, total = 1, items = listOf(entry("sea"))))
        advanceUntilIdle()
        assertEquals(listOf("sea"), viewModel.state.value.entries.entries.map { it.id })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun scrollingToTheEndAsksForTheNextPageOfTheSameList() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 5, total = 3, items = listOf(entry("a"), entry("b"))))
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.entries.hasMore)

        viewModel.loadMoreEntries()
        advanceUntilIdle()
        assertEquals(listOf(Triple(5L, 2, NOTES_PAGE)), core.notes.entriesPageRequests)

        core.notes.answer(2, NotesPage.Loaded(entries(list = 5, offset = 2, total = 3, items = listOf(entry("c")))))
        advanceUntilIdle()
        assertEquals(listOf("a", "b", "c"), viewModel.state.value.entries.entries.map { it.id })
        assertEquals(false, viewModel.state.value.entries.hasMore)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aPageOfAListThatIsGoneAsksForTheListAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 5, total = 2, items = listOf(entry("a"))))
        advanceUntilIdle()

        viewModel.loadMoreEntries()
        advanceUntilIdle()
        core.notes.answer(2, NotesPage.ListGone)
        advanceUntilIdle()
        assertEquals(2, core.notes.entriesRequests.size)
        assertEquals(listOf("a"), viewModel.state.value.entries.entries.map { it.id })

        core.notes.answer(3, entries(list = 6, total = 2, items = listOf(entry("a"))))
        advanceUntilIdle()
        viewModel.loadMoreEntries()
        advanceUntilIdle()
        assertEquals(6L, core.notes.entriesPageRequests.last().first)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theAllListsFiltersSortsAndScrollReturnAfterAScopedVisit() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 2, items = listOf(entry("one"), entry("two"))))
        advanceUntilIdle()
        viewModel.rememberPosition("notes:all", NotesPosition(7, 12))

        viewModel.setShow(NotesShow.Highlights)
        advanceUntilIdle()
        core.notes.answer(2, entries(list = 2, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()
        viewModel.setColor(HighlightColor.Blue)
        advanceUntilIdle()
        core.notes.answer(3, entries(list = 3, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()
        viewModel.setQuery("sea")
        advanceUntilIdle()
        core.notes.answer(4, entries(list = 4, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()

        // The scoped view opens unfiltered, in book order, named by the row that opened it.
        viewModel.openScoped(NotesScope.Book(waves.key), waves)
        advanceUntilIdle()
        val scopedRequest = core.notes.entriesRequests.last()
        assertEquals(NotesScope.Book(waves.key), scopedRequest.scope)
        assertEquals(NotesShow.All, scopedRequest.show)
        assertEquals(null, scopedRequest.color)
        assertEquals(NotesSort.BookOrder, scopedRequest.sort)
        core.notes.answer(5, entries(list = 5, total = 1, items = listOf(entry("scoped", waves)), book = waves))
        advanceUntilIdle()
        assertEquals(waves, viewModel.state.value.scoped?.book)

        viewModel.closeScoped()
        val state = viewModel.state.value
        assertNull(state.scoped)
        assertEquals(NotesShow.Highlights, state.show)
        assertEquals(HighlightColor.Blue, state.color)
        assertEquals("sea", state.query)
        assertEquals(listOf("one"), state.entries.entries.map { it.id })
        assertEquals(NotesPosition(7, 12), viewModel.savedPosition("notes:all"))
        viewModel.viewModelScope.cancel()
    }


    @Test
    fun aSaveAfterTheListMakesTheNextShowAskAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        core.notes.savesCount = 4
        viewModel.onShown()
        advanceUntilIdle()
        assertEquals(1, core.notes.entriesRequests.size)
        core.notes.answer(1, entries(list = 1, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()

        // Nothing was saved since the list: showing it again asks for nothing.
        viewModel.onShown()
        advanceUntilIdle()
        assertEquals(1, core.notes.entriesRequests.size)

        // A save lands after the list was made: the next show asks again.
        core.notes.savesCount = 5
        viewModel.onShown()
        advanceUntilIdle()
        assertEquals(2, core.notes.entriesRequests.size)
        viewModel.viewModelScope.cancel()
    }
    @Test
    fun theBooksTabAsksWithItsSortAndKeepsItsLines() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.setTab(NotesTab.Books)
        viewModel.onShown()
        advanceUntilIdle()
        assertEquals(listOf("" to NotesBookSort.Recent), core.notes.booksRequests)

        val dune = NotesBook(key = "dune", bookId = null, available = false, title = "Dune", authors = "Frank Herbert")
        core.notes.answer(1, books(list = 3, lines = listOf(line(waves, 2, 1, 0), line(dune, 1, 1, 1))))
        advanceUntilIdle()
        assertEquals(listOf("waves", "dune"), viewModel.state.value.books.lines.map { it.book.key })
        assertEquals(true, viewModel.state.value.books.lines[1].book.removed)

        viewModel.setTab(NotesTab.All)
        viewModel.setQuery("waves")
        advanceUntilIdle()
        viewModel.setTab(NotesTab.Books)
        viewModel.onShown()
        advanceUntilIdle()
        assertEquals("waves", core.notes.booksRequests.last().first)

        viewModel.setBooksSort(NotesBookSort.Title)
        advanceUntilIdle()
        assertEquals(NotesBookSort.Title, core.notes.booksRequests.last().second)
        viewModel.viewModelScope.cancel()
    }


    @Test
    fun aJumpKeepsTheScopedViewAndItsFiltersForWhenTheReaderComesBack() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.openScoped(NotesScope.LibraryBook("w1"))
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 2, items = listOf(entry("one"), entry("two")), book = waves))
        advanceUntilIdle()

        viewModel.scopedSetShow(NotesShow.Highlights)
        viewModel.scopedSetColor(HighlightColor.Blue)
        viewModel.scopedSetQuery("sea")
        advanceUntilIdle()
        core.notes.answer(2, entries(list = 2, total = 1, items = listOf(entry("sea")), book = waves))
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.scoped?.onTop)

        // A jump raises the reader over the scoped view.
        viewModel.readerRaised()
        assertEquals(false, viewModel.state.value.scoped?.onTop)

        // Back re-shows it: nothing was reloaded, and the filters are as they were.
        val requests = core.notes.entriesRequests.size
        viewModel.onScopedShown()
        advanceUntilIdle()
        assertEquals(requests, core.notes.entriesRequests.size, "the shown list is still current")
        val scoped = viewModel.state.value.scoped!!
        assertEquals(NotesShow.Highlights, scoped.show)
        assertEquals(HighlightColor.Blue, scoped.color)
        assertEquals("sea", scoped.query)
        assertEquals(listOf("sea"), scoped.entries.entries.map { it.id })

        // Opening the scoped view again starts fresh, as the prototype's does.
        viewModel.openScoped(NotesScope.Book(waves.key), waves)
        advanceUntilIdle()
        assertEquals(true, viewModel.state.value.scoped?.onTop)
        assertEquals(NotesShow.All, viewModel.state.value.scoped?.show)
        assertEquals("", viewModel.state.value.scoped?.query)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theNoteEditorStaysUntilTheNoteIsTaken() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()
        val entry = viewModel.state.value.entries.entries.single()

        viewModel.editNote("notes:all", entry)
        viewModel.setNote(entry, "a thought")
        viewModel.setNote(entry, "a thought")
        advanceUntilIdle()
        assertEquals(1, core.notes.noteChanges.size)
        core.notes.answer(2, NotesEditResult.Failed(NotesEditFailure.Busy))
        advanceUntilIdle()
        assertEquals("notes-edit-busy", viewModel.state.value.editing?.error)

        viewModel.setNote(entry, "a thought")
        advanceUntilIdle()
        core.notes.answer(3, NotesEditResult.Edited("one", "one-2", saved = true))
        advanceUntilIdle()
        assertNull(viewModel.state.value.editing)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anEditIsAppliedToTheShownListAndABusyAnswerIsShownWithoutRetrying() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()

        viewModel.setNote(viewModel.state.value.entries.entries.single(), "a thought")
        advanceUntilIdle()
        assertEquals(listOf<Triple<String, String, String?>>(Triple("waves", "one", "a thought")), core.notes.noteChanges)
        core.notes.answer(2, NotesEditResult.Edited("one", "one-2", saved = true))
        advanceUntilIdle()
        val edited = viewModel.state.value.entries.entries.single()
        assertEquals("one-2", edited.id)
        assertEquals(entry("one").rowKey, edited.rowKey)
        assertTrue(entry("one", waves.copy(key = "another")).rowKey != edited.rowKey)
        val full = "a".repeat(core.notes.noteLimit - 1) + "🌊"
        assertEquals(full, viewModel.capNote(full + "x"))
        assertEquals("a thought", edited.note)

        // Two quick edits from the same row each change their own field, also back to what the row
        // still shows.
        viewModel.setStyle(edited, null, HighlightColor.Blue)
        viewModel.setNote(edited, "a thought")
        advanceUntilIdle()
        assertEquals(2, core.notes.noteChanges.size)
        core.notes.answer(3, NotesEditResult.Edited("one-2", "one-3", saved = true))
        core.notes.answer(4, NotesEditResult.Edited("one-3", "one-4", saved = true))
        advanceUntilIdle()
        val recoloured = viewModel.state.value.entries.entries.single()
        assertEquals(edited.copy(id = "one-4", color = HighlightColor.Blue), recoloured)

        // A restyle answered Busy is shown once; the list keeps its style.
        viewModel.setStyle(recoloured, HighlightStyle.Underline, null)
        advanceUntilIdle()
        assertEquals(2, core.notes.styleChanges.size)
        core.notes.answer(5, NotesEditResult.Failed(NotesEditFailure.Busy))
        advanceUntilIdle()
        assertEquals("notes-edit-busy", viewModel.state.value.notice?.messageId)
        assertEquals(2, core.notes.styleChanges.size, "a Busy answer is never retried")
        assertEquals(HighlightStyle.Highlight, viewModel.state.value.entries.entries.single().style)
        viewModel.noticeShown(viewModel.state.value.notice!!.id)
        assertNull(viewModel.state.value.notice)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aListReadBeforeTheOpenReaderSavedKeepsItsEdits() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.reader.value = FakeReaderSession(bookId = "w1")
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        val asSaved = entries(list = 1, total = 2, items = listOf(entry("one"), entry("two")))
        core.notes.answer(1, asSaved)
        advanceUntilIdle()
        viewModel.setNote(viewModel.state.value.entries.entries[0], "a thought")
        viewModel.remove(viewModel.state.value.entries.entries[1])
        advanceUntilIdle()
        core.notes.answer(2, NotesEditResult.Edited("one", "one-2", saved = false))
        core.notes.answer(3, NotesEditResult.Edited("two", null, saved = false))
        advanceUntilIdle()

        viewModel.setSort(NotesSort.Oldest)
        advanceUntilIdle()
        core.notes.answer(4, asSaved)
        advanceUntilIdle()
        val shown = viewModel.state.value.entries
        assertEquals(listOf("one-2" to "a thought"), shown.entries.map { it.id to it.note })
        assertEquals(1, shown.total)

        // Once the reader has closed, the files hold whatever it could save.
        core.reader.value = null
        advanceUntilIdle()
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(5, asSaved)
        advanceUntilIdle()
        assertEquals(listOf("one", "two"), viewModel.state.value.entries.entries.map { it.id })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLostEditAndOneFromAnEarlierScreenAreReportedAndReadAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        val made = entries(list = 1, total = 1, items = listOf(entry("one")))
        core.notes.answer(1, made)
        advanceUntilIdle()

        // It may be saved all the same: only the files know.
        viewModel.setNote(viewModel.state.value.entries.entries.single(), "a thought")
        advanceUntilIdle()
        core.notes.answer(2, NotesEditResult.Failed(NotesEditFailure.Lost))
        advanceUntilIdle()
        assertEquals("notes-edit-failed", viewModel.state.value.notice?.messageId)
        assertEquals(2, core.notes.entriesRequests.size)
        core.notes.answer(3, made)
        viewModel.noticeShown(viewModel.state.value.notice!!.id)

        core.notes.lateEdits.emit(NotesEditResult.Edited("one", "one-2", saved = true))
        advanceUntilIdle()
        assertEquals(3, core.notes.entriesRequests.size)
        assertNull(viewModel.state.value.notice)
        core.notes.lateEdits.emit(NotesEditResult.Failed(NotesEditFailure.Failed("full")))
        advanceUntilIdle()
        assertEquals("notes-edit-failed", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun removingTheOpenBooksBookmarkOffersUndoAndPutsItBack() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val session = FakeReaderSession(bookId = "w1")
        core.reader.value = session
        val viewModel = viewModel(core)
        viewModel.openScoped(NotesScope.LibraryBook("w1"))
        advanceUntilIdle()
        val bookmark = entry("bm").copy(kind = AnnotationKind.Bookmark)
        val other = entry("dune-bm", book = NotesBook("dune", "d2", true, "Dune", "Frank Herbert"))
            .copy(kind = AnnotationKind.Bookmark)
        core.notes.answer(1, entries(list = 1, total = 2, items = listOf(bookmark, other), book = waves))
        advanceUntilIdle()

        viewModel.remove(viewModel.state.value.scoped!!.entries.entries.first { it.id == "bm" })
        advanceUntilIdle()
        assertEquals(listOf("waves" to "bm"), core.notes.removals)
        core.notes.answer(2, NotesEditResult.Edited("bm", null, saved = false))
        advanceUntilIdle()
        assertEquals(listOf("dune-bm"), viewModel.state.value.scoped!!.entries.entries.map { it.id })
        val notice = viewModel.state.value.notice!!
        assertEquals("notes-entry-removed", notice.messageId)
        assertEquals(NotesUndo("w1"), notice.undo)

        val requests = core.notes.entriesRequests.size
        viewModel.undo(notice)
        advanceTimeBy(100)
        assertEquals(1, session.restoreRemovedCalls)
        assertEquals(requests, core.notes.entriesRequests.size, "nothing is asked for before the save lands")
        core.notes.savesCount += 1
        advanceUntilIdle()
        assertEquals(requests + 1, core.notes.entriesRequests.size, "the restored entry is asked for again")
        // The fake's edit requests share its counter: 1 was the scoped load,
        // 2 the removal, so the list asked for after the save is 3.
        core.notes.answer(3, entries(list = 2, total = 2, items = listOf(bookmark, other), book = waves))
        advanceUntilIdle()
        assertEquals(listOf("bm", "dune-bm"), viewModel.state.value.scoped!!.entries.entries.map { it.id })

        // A closed book's entry can't be put back, so its notice has no Undo.
        viewModel.remove(viewModel.state.value.scoped!!.entries.entries.first { it.id == "dune-bm" })
        advanceUntilIdle()
        core.notes.answer(4, NotesEditResult.Edited("dune-bm", null, saved = true))
        advanceUntilIdle()
        assertNull(viewModel.state.value.notice!!.undo)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theNextPageGoesOnFromTheListAsItWasMadeAfterARemoval() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 5, items = listOf(entry("a"), entry("b"), entry("c"))))
        advanceUntilIdle()

        viewModel.remove(viewModel.state.value.entries.entries.first { it.id == "b" })
        advanceUntilIdle()
        core.notes.answer(2, NotesEditResult.Edited("b", null, saved = true))
        advanceUntilIdle()
        assertEquals(4, viewModel.state.value.entries.total)

        // That list still has the removed entry, so its fourth is the next one.
        viewModel.loadMoreEntries()
        advanceUntilIdle()
        assertEquals(listOf(Triple(1L, 3, NOTES_PAGE)), core.notes.entriesPageRequests)
        val rest = entries(list = 1, offset = 3, total = 5, items = listOf(entry("d"), entry("e")))
        core.notes.answer(3, NotesPage.Loaded(rest))
        advanceUntilIdle()
        assertEquals(listOf("a", "c", "d", "e"), viewModel.state.value.entries.entries.map { it.id })
        assertEquals(false, viewModel.state.value.entries.hasMore)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theOpenBooksPassagesTakeTheFootersPageLabels() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val session = FakeReaderSession(bookId = "w1")
        session.pageLabelsByPosition = mapOf("/p[1]" to "12")
        core.reader.value = session
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        val dune = NotesBook(key = "dune", bookId = "d2", available = true, title = "Dune", authors = "Frank Herbert")
        core.notes.answer(1, entries(list = 1, total = 2, items = listOf(entry("one"), entry("two", dune))))
        advanceUntilIdle()
        assertEquals(listOf("/p[1]"), session.pageLabelRequests.last())
        assertEquals("12", viewModel.state.value.entries.entries[0].pageLabel)
        assertNull(viewModel.state.value.entries.entries[1].pageLabel, "another book's page can't be named")

        // The reader saving or resolving again re-asks: a page it couldn't
        // name before can be named now.
        session.pageLabelsByPosition = mapOf("/p[1]" to "13")
        viewModel.onReaderAnnotations()
        advanceUntilIdle()
        assertEquals("13", viewModel.state.value.entries.entries[0].pageLabel)

        // Closing the reader drops the labels again.
        core.reader.value = null
        advanceUntilIdle()
        assertNull(viewModel.state.value.entries.entries[0].pageLabel)
        viewModel.viewModelScope.cancel()
    }

    private fun exported(
        fileName: String,
        text: String,
        total: Int = 2,
        included: Int = 2,
        truncated: Boolean = false,
    ) = NotesExport(fileName = fileName, text = text, total = total, included = included, truncated = truncated)

    @Test
    fun theExportPreviewUsesTheShownFiltersAndAFormatSwitchRebuildsIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 2, items = listOf(entry("one"), entry("two"))))
        advanceUntilIdle()
        viewModel.setShow(NotesShow.Bookmarks)
        advanceUntilIdle()
        core.notes.answer(2, entries(list = 2, total = 1, items = listOf(entry("mark"))))
        advanceUntilIdle()

        viewModel.openExport()
        advanceUntilIdle()
        val (query, format) = core.notes.exportRequests.last()
        assertEquals(NotesScope.All, query.scope)
        assertEquals(NotesShow.Bookmarks, query.show)
        assertEquals(NotesExportFormat.Markdown, format)
        assertTrue(viewModel.state.value.export.open)

        core.notes.answer(3, exported("Verso Notes.md", "# Verso Notes\n"))
        advanceUntilIdle()
        assertEquals("# Verso Notes\n", viewModel.state.value.export.export.text)
        assertEquals("Verso Notes.md", viewModel.state.value.export.export.fileName)

        viewModel.setExportFormat(NotesExportFormat.Text)
        advanceUntilIdle()
        assertEquals(NotesExportFormat.Text, core.notes.exportRequests.last().second)
        core.notes.answer(4, exported("Verso Notes.txt", "Dune · Chapter\nquote"))
        advanceUntilIdle()
        assertEquals("Dune · Chapter\nquote", viewModel.state.value.export.export.text)
        assertEquals(NotesExportFormat.Text, viewModel.state.value.export.format)

        // Closing drops it; a late reply doesn't bring it back.
        viewModel.setExportFormat(NotesExportFormat.Markdown)
        advanceUntilIdle()
        viewModel.closeExport()
        core.notes.answer(5, exported("late.md", "late"))
        advanceUntilIdle()
        assertFalse(viewModel.state.value.export.open)
        assertEquals("", viewModel.state.value.export.export.text)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anOlderFormatsExportReplyDoesNotLandOnTheSwitchedPreview() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()

        viewModel.openExport()
        advanceUntilIdle()

        // Switching the format starts a new request; the Markdown reply,
        // already on its way, arrives before the Text one.
        viewModel.setExportFormat(NotesExportFormat.Text)
        advanceUntilIdle()
        assertEquals(NotesExportFormat.Text, core.notes.exportRequests.last().second)
        core.notes.answer(2, exported("Verso Notes.md", "# Verso Notes"))
        advanceUntilIdle()
        assertEquals("", viewModel.state.value.export.export.text, "the Markdown reply stays out")
        assertTrue(viewModel.state.value.export.loading)

        // The Text reply for the same query is the one shown.
        core.notes.answer(3, exported("Verso Notes.txt", "plain"))
        advanceUntilIdle()
        assertEquals("plain", viewModel.state.value.export.export.text)
        assertEquals("Verso Notes.txt", viewModel.state.value.export.export.fileName)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedExportBuildShowsInThePreview() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.openExport()
        advanceUntilIdle()
        core.notes.answer(1, null)
        advanceUntilIdle()
        assertTrue(viewModel.state.value.export.open)
        assertTrue(viewModel.state.value.export.failed)
        assertFalse(viewModel.state.value.export.loading)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun saveShareAndCopyUseTheExportAndReportItsOutcome() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        fun openAndReply(id: Int) {
            viewModel.openExport()
            advanceUntilIdle()
            core.notes.answer(id, exported("Война и мир.md", "# Война и мир"))
        }

        openAndReply(1)
        advanceUntilIdle()
        viewModel.exportCopy()
        assertEquals(listOf("# Война и мир"), sharing.copied)
        assertEquals("reader-selection-copied", viewModel.state.value.notice?.messageId)
        assertFalse(viewModel.state.value.export.open, "the preview closes on copy")
        viewModel.noticeShown(viewModel.state.value.notice!!.id)

        openAndReply(2)
        advanceUntilIdle()
        viewModel.exportShare()
        assertEquals(listOf("# Война и мир"), sharing.shared)
        assertFalse(viewModel.state.value.export.open, "the preview closes on share")

        openAndReply(3)
        advanceUntilIdle()
        viewModel.exportSave()
        advanceUntilIdle()
        assertEquals(Triple("Война и мир.md", "text/markdown", "# Война и мир"), fileSaver.saved.single())
        assertFalse(viewModel.state.value.export.open, "the sheet closes as the picker opens")
        val saved = viewModel.state.value.notice
        assertEquals("notes-export-saved", saved?.messageId)
        assertEquals(mapOf("file" to "\u2068Война и мир.md\u2069"), saved?.args)
        viewModel.noticeShown(saved!!.id)

        // A cancelled picker says nothing.
        fileSaver.result = SaveResult.Cancelled
        openAndReply(4)
        advanceUntilIdle()
        viewModel.exportSave()
        advanceUntilIdle()
        assertNull(viewModel.state.value.notice)

        // A failed write is reported.
        fileSaver.result = SaveResult.Failed
        openAndReply(5)
        advanceUntilIdle()
        viewModel.exportSave()
        advanceUntilIdle()
        assertEquals("notes-export-failed", viewModel.state.value.notice?.messageId)

        // A file chosen after Android had stopped the app got nothing.
        fileSaver.lost.send(Unit)
        advanceUntilIdle()
        assertEquals("notes-export-lost", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theBooksTabOffersNoExport() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.onShown()
        advanceUntilIdle()
        core.notes.answer(1, entries(list = 1, total = 1, items = listOf(entry("one"))))
        advanceUntilIdle()
        assertTrue(viewModel.state.value.canExport)
        viewModel.setTab(NotesTab.Books)
        assertFalse(viewModel.state.value.canExport)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLargeExportIsSharedAsAFileAndRefusalsAreShown() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        advanceUntilIdle()
        fun openAndReply(id: Int, text: String) {
            viewModel.openExport()
            advanceUntilIdle()
            core.notes.answer(id, exported("Verso Notes.md", text))
        }

        // Over 100 KiB: the share goes as a cache file, not an Intent extra.
        val large = "x".repeat(120 * 1024)
        openAndReply(1, large)
        advanceUntilIdle()
        viewModel.exportShare()
        assertEquals(listOf("Verso Notes.md" to large), sharing.sharedTextFiles)
        assertTrue(sharing.shared.isEmpty())
        assertFalse(viewModel.state.value.export.open)

        // A platform refusal shows the export's failure notice, on share and copy.
        sharing.succeeds = false
        openAndReply(2, "small")
        advanceUntilIdle()
        viewModel.exportShare()
        assertEquals("notes-export-failed", viewModel.state.value.notice?.messageId)
        viewModel.noticeShown(viewModel.state.value.notice!!.id)

        openAndReply(3, "small")
        advanceUntilIdle()
        viewModel.exportCopy()
        assertEquals("notes-export-failed", viewModel.state.value.notice?.messageId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theExportFollowsTheScopedViewAndIsNotOfferedFromBooks() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = viewModel(core)
        viewModel.setTab(NotesTab.Books)
        viewModel.openExport()
        advanceUntilIdle()
        assertEquals(0, core.notes.exportRequests.size, "the Books tab has no list to export")

        viewModel.openScoped(NotesScope.Book("waves"), waves)
        advanceUntilIdle()
        viewModel.scopedSetShow(NotesShow.Highlights)
        advanceUntilIdle()
        viewModel.scopedSetQuery("sea")
        advanceUntilIdle()
        viewModel.openExport()
        advanceUntilIdle()
        val (query, _) = core.notes.exportRequests.last()
        assertEquals(NotesScope.Book("waves"), query.scope)
        assertEquals(NotesShow.Highlights, query.show)
        assertEquals("sea", query.text)
        assertEquals(NotesSort.BookOrder, query.sort)
        viewModel.viewModelScope.cancel()
    }
}
