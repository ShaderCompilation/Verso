package app.versoreader.shared.notes

import androidx.lifecycle.ViewModel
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
import app.versoreader.shared.core.FileSaver
import app.versoreader.shared.core.NotesEditFailure
import app.versoreader.shared.core.NotesEvent
import app.versoreader.shared.core.NotesExport
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesQuery
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.NotesShow
import app.versoreader.shared.core.NotesSkipped
import app.versoreader.shared.core.NotesSort
import app.versoreader.shared.core.SaveResult
import app.versoreader.shared.core.Sharing
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.i18n.isolateBidi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlin.coroutines.cancellation.CancellationException

/** Which of the Notes tab's lists is shown. */
enum class NotesTab { All, Books }

/** One list of entries: the All tab's or the scoped book's. */
data class NotesEntriesState(
    /** The list's id for its next page. */
    val list: Long = 0,
    val entries: List<NoteEntry> = emptyList(),
    val total: Int = 0,
    /** The scope and words' entries before the filters narrow them. */
    val counts: NotesCounts = NotesCounts(),
    /** The scoped book, when the list is one book's and it has entries. */
    val book: NotesBook? = null,
    val skipped: NotesSkipped = NotesSkipped(),
    val limited: Boolean = false,
    /** Something was saved since the list was made. */
    val outdated: Boolean = false,
    val loading: Boolean = false,
    val loaded: Boolean = false,
    val failed: Boolean = false,
) {
    val hasMore: Boolean get() = loaded && entries.size < total
}

/** The books list of the Books tab. */
data class NotesBooksState(
    val list: Long = 0,
    val lines: List<NotesBookLine> = emptyList(),
    val total: Int = 0,
    val skipped: NotesSkipped = NotesSkipped(),
    val limited: Boolean = false,
    val outdated: Boolean = false,
    val loading: Boolean = false,
    val loaded: Boolean = false,
    val failed: Boolean = false,
) {
    val hasMore: Boolean get() = loaded && lines.size < total
}

/** One book's Notes view, with its own filters while it is open. */
data class ScopedNotes(
    val scope: NotesScope,
    /** The book being scoped: the row that opened it, or the replies. */
    val book: NotesBook? = null,
    val searchOpen: Boolean = false,
    val query: String = "",
    val show: NotesShow = NotesShow.All,
    val color: HighlightColor? = null,
    val sort: NotesSort = NotesSort.BookOrder,
    val entries: NotesEntriesState = NotesEntriesState(),
    /**
     * The scoped view is the surface shown. False while a jump opened the
     * reader over it; Back then returns to the scoped view with its filters.
     */
    val onTop: Boolean = true,
)

/** The export preview: the query it was opened for, its format and the reply. */
data class NotesExportState(
    val open: Boolean = false,
    /** The filters the export was opened with; fixed while the sheet is up. */
    val query: NotesQuery? = null,
    val format: NotesExportFormat = NotesExportFormat.Markdown,
    val export: NotesExport = NotesExport(),
    val loading: Boolean = false,
    val failed: Boolean = false,
)

/** What the Notes tab and the scoped book view show. */
data class NotesUiState(
    val tab: NotesTab = NotesTab.All,
    val searchOpen: Boolean = false,
    val query: String = "",
    val show: NotesShow = NotesShow.All,
    val color: HighlightColor? = null,
    val sort: NotesSort = NotesSort.Newest,
    val booksSort: NotesBookSort = NotesBookSort.Recent,
    val entries: NotesEntriesState = NotesEntriesState(),
    val books: NotesBooksState = NotesBooksState(),
    val scoped: ScopedNotes? = null,
    /** The export preview, when its sheet is up. */
    val export: NotesExportState = NotesExportState(),
    /** Cover keys by library id, from the latest library snapshot. */
    val covers: Map<String, String?> = emptyMap(),
    /** A short message to show once; the app's notice host takes it. */
    val notice: NotesNotice? = null,
)

/** A short Notes message for the app to show. */
data class NotesNotice(
    val id: Long,
    val messageId: String,
    val args: Map<String, String> = emptyMap(),
    /** A removal the open reader session can put back; null when it can't. */
    val undo: NotesUndo? = null,
)

/** A removal of one of the book's bookmarks the reader can restore. */
data class NotesUndo(val bookId: String)

/** A list's remembered first visible row, for when its screen returns. */
data class NotesPosition(val index: Int = 0, val offset: Int = 0)

private enum class NotesView { All, Books, Scoped }

/**
 * One request of the queue. Rust's Notes lanes are shared by the All tab and
 * the scoped view (a newer entries query drops the older's waiting replies),
 * so only one request is in flight at a time; the rest wait in the queue.
 */
private class NotesJob(
    val view: NotesView,
    /** A query that replaces the view's list, rather than a page that adds to it. */
    val replaces: Boolean,
    /** A newer query of the same view makes this one's reply useless. */
    var superseded: Boolean = false,
    /** The saves counter read before the query was sent, before the list is made. */
    var savesBefore: Long? = null,
    val run: suspend () -> Long?,
)

/** How long Undo waits for the reader's save to commit before asking again. */
private const val SAVE_WAIT_MS = 25L
private const val SAVE_WAIT_TRIES = 40

/**
 * Above this many bytes, Share hands the export over as a cache file: an
 * Intent's extras go through Binder, which refuses text this large.
 */
private const val EXPORT_FILE_BYTES = 100 * 1024

/** One edit sent to Notes, kept so its answer can be applied to the lists. */
private class PendingEdit(
    val key: String,
    val id: String,
    val change: NotesEdit,
    /** A removal of this library book's bookmark can be put back by its open session. */
    val undoBookId: String? = null,
)

/** What an edit asked for, for when its answer says it was saved. */
private sealed interface NotesEdit {
    data class Note(val note: String?) : NotesEdit
    data class Style(val style: HighlightStyle, val color: HighlightColor) : NotesEdit
    data object Remove : NotesEdit
}

/**
 * The Notes tab's state: the All and Books lists, the scoped book view, and
 * their filters, sorts and paging. Replies are matched to the one request in
 * flight; an older reply is dropped, as is a superseded one.
 */
class NotesViewModel(
    private val core: VersoCore,
    private val sharing: Sharing,
    private val fileSaver: FileSaver,
) : ViewModel() {
    private val _state = MutableStateFlow(NotesUiState())
    val state: StateFlow<NotesUiState> = _state.asStateFlow()

    /** Scroll positions by view key; kept out of state so scrolling doesn't recompose. */
    private val scrollPositions = mutableMapOf<String, NotesPosition>()

    private val queue = ArrayDeque<NotesJob>()
    private var inFlight: NotesJob? = null
    private var inFlightId = 0L
    private var lastAccepted = 0L

    /** The saves counter when each list was last read, to refresh only when it changed. */
    private var entriesSaves = -1L
    private var booksSaves = -1L
    private var scopedSaves = -1L

    /** Edits sent and not yet answered; matched by the entry they name. */
    private val pendingEdits = ArrayDeque<PendingEdit>()

    /** The reader's open book the labels belong to, and its labels by start position. */
    private var labelsBookId: String? = null
    private var labelsByPosition: Map<String, String> = emptyMap()
    private var labelsToken = 0L

    /** The newest export reply accepted, so an older one never lands after it. */
    private var lastExportAccepted = 0L

    private var nextNotice = 0L

    init {
        viewModelScope.launch {
            core.notes.events.collect(::onEvent)
        }
        viewModelScope.launch {
            core.reader.collect { refreshLabels() }
        }
        viewModelScope.launch {
            core.library.librarySnapshot.collect { snapshot ->
                val covers = snapshot?.books.orEmpty().associate { it.id to it.coverKey }
                _state.update { if (it.covers == covers) it else it.copy(covers = covers) }
            }
        }
    }

    /** The remembered first visible row of [key]. */
    fun savedPosition(key: String): NotesPosition = scrollPositions[key] ?: NotesPosition()

    /** Remembers [key]'s first visible row for when the screen returns to it. */
    fun rememberPosition(key: String, position: NotesPosition) {
        scrollPositions[key] = position
    }

    /** The Notes tab was shown: loads what has no list yet or changed since. */
    fun onShown() {
        refreshLabels()
        viewModelScope.launch {
            // No saves count yet (the core isn't ready): ask anyway, and show its failure.
            val saves = core.notes.saves()
            val state = _state.value
            when (state.tab) {
                NotesTab.All -> if (saves == null || !state.entries.loaded || state.entries.outdated || saves != entriesSaves) {
                    requestEntries()
                }
                NotesTab.Books -> if (saves == null || !state.books.loaded || state.books.outdated || saves != booksSaves) {
                    requestBooks()
                }
            }
        }
    }

    /** The scoped view was shown: loads it if it has no list yet or changed since. */
    fun onScopedShown() {
        refreshLabels()
        viewModelScope.launch {
            val saves = core.notes.saves()
            val scoped = _state.value.scoped ?: return@launch
            if (saves == null || !scoped.entries.loaded || scoped.entries.outdated || saves != scopedSaves) {
                requestScoped()
            }
        }
    }

    /** The reader's saved entries changed (a save, a removal or a resolution
     *  finishing): the pages it can name for them may be different now. */
    fun onReaderAnnotations() {
        refreshLabels()
    }

    fun setTab(tab: NotesTab) {
        if (tab == _state.value.tab) return
        _state.update { it.copy(tab = tab) }
    }

    fun toggleSearch() {
        val state = _state.value
        if (state.searchOpen) {
            val hadQuery = state.query.isNotEmpty()
            _state.update { it.copy(searchOpen = false, query = "") }
            if (hadQuery) refreshShown()
        } else {
            _state.update { it.copy(searchOpen = true) }
        }
    }

    fun setQuery(text: String) {
        if (text == _state.value.query) return
        _state.update { it.copy(query = text) }
        refreshShown()
    }

    fun setShow(show: NotesShow) {
        if (show == _state.value.show) return
        _state.update { it.copy(show = show) }
        requestEntries()
    }

    fun setColor(color: HighlightColor?) {
        if (color == _state.value.color) return
        _state.update { it.copy(color = color) }
        requestEntries()
    }

    fun setSort(sort: NotesSort) {
        if (sort == _state.value.sort) return
        _state.update { it.copy(sort = sort) }
        requestEntries()
    }

    /** Back to every entry of the shown list. */
    fun clearFilters() {
        _state.update { it.copy(show = NotesShow.All, color = null, query = "") }
        requestEntries()
    }

    fun setBooksSort(sort: NotesBookSort) {
        if (sort == _state.value.booksSort) return
        _state.update { it.copy(booksSort = sort) }
        requestBooks()
    }

    /** Opens one book's Notes; [book] names it until the replies do. */
    fun openScoped(scope: NotesScope, book: NotesBook? = null) {
        supersedeQueued(NotesView.Scoped)
        scopedSaves = -1
        _state.update { it.copy(scoped = ScopedNotes(scope = scope, book = book)) }
        requestScoped()
    }

    fun closeScoped() {
        supersedeQueued(NotesView.Scoped)
        _state.update { it.copy(scoped = null) }
    }

    /** The reader was raised over the scoped view by a jump to one of its entries. */
    fun readerRaised() {
        updateScoped { it.copy(onTop = false) }
    }

    /** Replaces [entry]'s note (blank removes it); the open reader saves it when it has the book. */
    fun setNote(entry: NoteEntry, note: String?) {
        val cleaned = note?.trim()?.takeIf { it.isNotEmpty() }
        if (cleaned == entry.note) return
        sendEdit(entry, NotesEdit.Note(cleaned)) { core.notes.setNote(entry.book.key, entry.id, cleaned) }
    }

    /** Restyles highlight [entry]; the open reader repaints its pages when it has the book. */
    fun setStyle(entry: NoteEntry, style: HighlightStyle, color: HighlightColor) {
        if (entry.kind != AnnotationKind.Highlight) return
        if (entry.style == style && entry.color == color) return
        sendEdit(entry, NotesEdit.Style(style, color)) { core.notes.setStyle(entry.book.key, entry.id, style, color) }
    }

    /** Removes [entry]; a bookmark of the open book can be put back from the notice. */
    fun remove(entry: NoteEntry) {
        val undo = entry.book.bookId
            ?.takeIf { it == core.reader.value?.bookId && entry.kind == AnnotationKind.Bookmark }
            ?.let(::NotesUndo)
        sendEdit(entry, NotesEdit.Remove, undo) { core.notes.remove(entry.book.key, entry.id) }
    }

    private fun sendEdit(
        entry: NoteEntry,
        change: NotesEdit,
        undo: NotesUndo? = null,
        send: suspend () -> Long?,
    ) {
        // Registered before the call: the open reader answers in the same
        // dispatcher turn, so the reply can arrive before the call returns.
        val pending = PendingEdit(entry.book.key, entry.id, change, undo?.bookId)
        pendingEdits.addLast(pending)
        viewModelScope.launch {
            val request = try {
                send()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                null
            }
            if (request == null) {
                pendingEdits.remove(pending)
                showNotice("notes-edit-failed")
            }
        }
    }

    /** Takes the pending edit the answered event names, if it is still waiting. */
    private fun takePending(key: String, id: String): PendingEdit? {
        val index = pendingEdits.indexOfFirst { it.key == key && it.id == id }
        return if (index < 0) null else pendingEdits.removeAt(index)
    }

    /** Puts back the last removal the open reader session took, then asks for the list again. */
    fun undo(notice: NotesNotice) {
        val undo = notice.undo ?: return
        val session = core.reader.value?.takeIf { it.bookId == undo.bookId } ?: return
        viewModelScope.launch {
            // The reader saves on its own worker: the committed count read
            // here moves only when the restored record is in the files the
            // lists are read from, so wait for it before asking again.
            val saves = core.notes.saves()
            try {
                session.restoreRemovedBookmark()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                // Nothing to put back; the lists stay as they are.
                return@launch
            }
            awaitNoteSave(saves)
            if (_state.value.entries.loaded) requestEntries()
            if (_state.value.scoped != null) requestScoped()
        }
    }

    /** Waits briefly for the committed annotations count to move past [before]. */
    private suspend fun awaitNoteSave(before: Long?) {
        if (before == null) return
        repeat(SAVE_WAIT_TRIES) {
            val saves = core.notes.saves()
            if (saves == null || saves != before) return
            delay(SAVE_WAIT_MS)
        }
    }

    /** The notice with this id was shown; drop it so it isn't shown again. */
    fun noticeShown(id: Long) {
        _state.update { if (it.notice?.id == id) it.copy(notice = null) else it }
    }

    /** Shows a short message through the app's notice host. */
    fun showNotice(messageId: String, args: Map<String, String> = emptyMap()) {
        _state.update { it.copy(notice = NotesNotice(++nextNotice, messageId, args)) }
    }

    private fun showNotice(notice: NotesNotice) {
        _state.update { it.copy(notice = notice) }
    }

    /** The export preview opened from the shown list (the All tab or a scoped book). */
    fun openExport() {
        val query = exportQuery() ?: return
        _state.update { it.copy(export = NotesExportState(open = true, query = query, loading = true)) }
        requestExport(query, NotesExportFormat.Markdown)
    }

    /** The export preview's format was switched; the same filters are reformatted. */
    fun setExportFormat(format: NotesExportFormat) {
        val export = _state.value.export
        if (!export.open || export.format == format) return
        _state.update { it.copy(export = it.export.copy(format = format, loading = true, failed = false)) }
        export.query?.let { requestExport(it, format) }
    }

    /** The export preview was closed. */
    fun closeExport() {
        _state.update { it.copy(export = NotesExportState()) }
    }

    /** Copies the export text to the clipboard; the preview closes as the reader's copy does. */
    fun exportCopy() {
        val text = _state.value.export.export.text
        if (text.isEmpty()) return
        closeExport()
        val copied = sharing.copyText(text)
        showNotice(if (copied) "reader-selection-copied" else "notes-export-failed")
    }

    /**
     * Shares the export through the platform's share sheet; the preview
     * closes as it opens. A large export goes as a cache file, which Binder
     * can carry, where an Intent's text could be refused.
     */
    fun exportShare() {
        val export = _state.value.export
        val text = export.export.text
        if (text.isEmpty()) return
        closeExport()
        val shared = if (text.encodeToByteArray().size > EXPORT_FILE_BYTES) {
            sharing.shareTextFile(export.export.fileName, text)
        } else {
            sharing.shareText(text)
        }
        if (!shared) showNotice("notes-export-failed")
    }

    /** Saves the export through the platform's document picker; the sheet closes as it opens. */
    fun exportSave() {
        val export = _state.value.export
        if (export.export.text.isEmpty()) return
        closeExport()
        viewModelScope.launch {
            val result = try {
                fileSaver.saveText(export.export.fileName, exportMimeType(export.format), export.export.text)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                SaveResult.Failed
            }
            when (result) {
                SaveResult.Saved ->
                    showNotice("notes-export-saved", mapOf("file" to isolateBidi(export.export.fileName)))
                SaveResult.Cancelled -> Unit
                SaveResult.Failed -> showNotice("notes-export-failed")
            }
        }
    }

    /** The filters the shown list has, for an export; null when there is no list to export. */
    private fun exportQuery(): NotesQuery? {
        val state = _state.value
        val scoped = state.scoped
        return when {
            scoped != null -> NotesQuery(
                scope = scoped.scope,
                show = scoped.show,
                color = scoped.color,
                text = scoped.query,
                sort = scoped.sort,
            )
            state.tab == NotesTab.All -> NotesQuery(
                scope = NotesScope.All,
                show = state.show,
                color = state.color,
                text = state.query,
                sort = state.sort,
            )
            else -> null
        }
    }

    private fun requestExport(query: NotesQuery, format: NotesExportFormat) {
        viewModelScope.launch {
            val id = try {
                core.notes.requestExport(query, format)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                null
            }
            if (id == null) failExport()
        }
    }

    /**
     * The export reply arrived: show it only when it was built for the
     * selection the preview shows. A reply for an older format or scope
     * (a switch can race its answer) must not land on the new one, and an
     * older id must not replace a newer reply's text.
     */
    private fun onExported(event: NotesEvent.Exported) {
        val sheet = _state.value.export
        if (!sheet.open || event.format != sheet.format || event.query != sheet.query) return
        if (event.requestId <= lastExportAccepted) return
        lastExportAccepted = event.requestId
        _state.update { state ->
            if (!state.export.open) {
                state
            } else {
                state.copy(export = state.export.copy(export = event.export, loading = false, failed = false))
            }
        }
    }

    private fun failExport() {
        _state.update { state ->
            if (!state.export.open) state else state.copy(export = state.export.copy(loading = false, failed = true))
        }
    }

    /** Fetches the footer's page labels for the shown entries of the reader's book. */
    private fun refreshLabels() {
        val session = core.reader.value
        val positions = if (session == null) {
            emptyList()
        } else {
            buildList {
                _state.value.entries.entries.forEach { entry ->
                    if (entry.book.bookId == session.bookId) add(entry.startPosition)
                }
                _state.value.scoped?.entries?.entries?.forEach { entry ->
                    if (entry.book.bookId == session.bookId) add(entry.startPosition)
                }
            }.distinct()
        }
        if (session == null || positions.isEmpty()) {
            labelsToken += 1
            if (labelsByPosition.isNotEmpty()) {
                labelsBookId = null
                labelsByPosition = emptyMap()
                applyLabels()
            }
            return
        }
        val token = ++labelsToken
        viewModelScope.launch {
            val labels = try {
                session.pageLabels(positions)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                null
            }
            if (labels == null || token != labelsToken || core.reader.value !== session) return@launch
            val fresh = positions.zip(labels).mapNotNull { (position, label) -> label?.let { position to it } }.toMap()
            if (fresh == labelsByPosition && labelsBookId == session.bookId) return@launch
            labelsBookId = session.bookId
            labelsByPosition = fresh
            applyLabels()
        }
    }

    /** Writes the fetched page labels onto the entries of the reader's book. */
    private fun applyLabels() {
        _state.update { state ->
            state.copy(
                entries = state.entries.withLabels(labelsBookId, labelsByPosition),
                scoped = state.scoped?.let { it.copy(entries = it.entries.withLabels(labelsBookId, labelsByPosition)) },
            )
        }
    }

    private fun NotesEntriesState.withLabels(bookId: String?, labels: Map<String, String>): NotesEntriesState {
        if (entries.isEmpty()) return this
        val updated = entries.map { entry ->
            val label = if (entry.book.bookId == bookId) labels[entry.startPosition] else null
            if (entry.pageLabel == label) entry else entry.copy(pageLabel = label)
        }
        return if (updated == entries) this else copy(entries = updated)
    }

    fun scopedToggleSearch() {
        val scoped = _state.value.scoped ?: return
        if (scoped.searchOpen) {
            val hadQuery = scoped.query.isNotEmpty()
            updateScoped { it.copy(searchOpen = false, query = "") }
            if (hadQuery) requestScoped()
        } else {
            updateScoped { it.copy(searchOpen = true) }
        }
    }

    fun scopedSetQuery(text: String) {
        val scoped = _state.value.scoped ?: return
        if (text == scoped.query) return
        updateScoped { it.copy(query = text) }
        requestScoped()
    }

    fun scopedSetShow(show: NotesShow) {
        val scoped = _state.value.scoped ?: return
        if (show == scoped.show) return
        updateScoped { it.copy(show = show) }
        requestScoped()
    }

    fun scopedSetColor(color: HighlightColor?) {
        val scoped = _state.value.scoped ?: return
        if (color == scoped.color) return
        updateScoped { it.copy(color = color) }
        requestScoped()
    }

    fun scopedSetSort(sort: NotesSort) {
        val scoped = _state.value.scoped ?: return
        if (sort == scoped.sort) return
        updateScoped { it.copy(sort = sort) }
        requestScoped()
    }

    /** Back to every entry of the scoped book. */
    fun scopedClearFilters() {
        if (_state.value.scoped == null) return
        updateScoped { it.copy(show = NotesShow.All, color = null, query = "") }
        requestScoped()
    }

    /** Re-asks for whatever list the screen shows after a failure. */
    fun retry() {
        if (_state.value.scoped != null) requestScoped() else refreshShown()
    }

    fun loadMoreEntries() {
        if (!_state.value.entries.hasMore) return
        enqueue(NotesJob(NotesView.All, replaces = false) {
            // Read when it runs: the list may have been replaced meanwhile.
            val list = _state.value.entries
            core.notes.requestEntriesPage(list.list, list.entries.size, NOTES_PAGE)
        })
    }

    fun loadMoreBooks() {
        if (!_state.value.books.hasMore) return
        enqueue(NotesJob(NotesView.Books, replaces = false) {
            val list = _state.value.books
            core.notes.requestBooksPage(list.list, list.lines.size, NOTES_PAGE)
        })
    }

    fun loadMoreScoped() {
        val scoped = _state.value.scoped ?: return
        if (!scoped.entries.hasMore) return
        enqueue(NotesJob(NotesView.Scoped, replaces = false) {
            val list = _state.value.scoped?.entries
            if (list == null) null else core.notes.requestEntriesPage(list.list, list.entries.size, NOTES_PAGE)
        })
    }

    private fun refreshShown() {
        when (_state.value.tab) {
            NotesTab.All -> requestEntries()
            NotesTab.Books -> requestBooks()
        }
    }

    private fun requestList(view: NotesView) = when (view) {
        NotesView.All -> requestEntries()
        NotesView.Books -> requestBooks()
        NotesView.Scoped -> requestScoped()
    }

    private fun updateScoped(change: (ScopedNotes) -> ScopedNotes) {
        _state.update { state -> state.scoped?.let { state.copy(scoped = change(it)) } ?: state }
    }

    private fun requestEntries() {
        enqueue(NotesJob(NotesView.All, replaces = true) {
            val state = _state.value
            core.notes.requestEntries(
                NotesQuery(
                    scope = NotesScope.All,
                    show = state.show,
                    color = state.color,
                    text = state.query,
                    sort = state.sort,
                ),
                NOTES_PAGE,
            )
        })
    }

    private fun requestBooks() {
        enqueue(NotesJob(NotesView.Books, replaces = true) {
            val state = _state.value
            core.notes.requestBooks(state.query, state.booksSort, NOTES_PAGE)
        })
    }

    private fun requestScoped() {
        val scope = _state.value.scoped?.scope ?: return
        enqueue(NotesJob(NotesView.Scoped, replaces = true) {
            val scoped = _state.value.scoped
            if (scoped == null || scoped.scope != scope) {
                null
            } else {
                core.notes.requestEntries(
                    NotesQuery(
                        scope = scoped.scope,
                        show = scoped.show,
                        color = scoped.color,
                        text = scoped.query,
                        sort = scoped.sort,
                    ),
                    NOTES_PAGE,
                )
            }
        })
    }

    private fun enqueue(job: NotesJob) {
        // A new query of a view replaces its queued requests and makes the one
        // in flight (already sent, so still answered) useless when it lands.
        if (job.replaces) supersedeQueued(job.view)
        queue.addLast(job)
        pump()
    }

    private fun supersedeQueued(view: NotesView) {
        queue.removeAll { it.view == view }
        inFlight?.takeIf { it.view == view }?.let { it.superseded = true }
    }

    /** Runs the next queued request; only one is in flight, so replies can be matched. */
    private fun pump() {
        if (inFlight != null) return
        val next = queue.removeFirstOrNull() ?: return
        inFlight = next
        inFlightId = 0
        setLoading(next.view, true)
        viewModelScope.launch {
            // Before the query: a save landing after this still marks the list
            // outdated, while one landing before it is in the list itself.
            if (next.replaces) next.savesBefore = core.notes.saves()
            val id = next.run()
            if (inFlight !== next) return@launch
            if (id == null) {
                inFlight = null
                fail(next.view)
                pump()
            } else {
                inFlightId = id
            }
        }
    }

    private fun onEvent(event: NotesEvent) {
        when (event) {
            is NotesEvent.Entries -> accept(event.requestId) { view -> applyEntries(view, event.entries) }
            is NotesEvent.Books -> accept(event.requestId) { view ->
                if (view == NotesView.Books) applyBooks(event.books)
            }
            // Its rows stay until the new list lands.
            is NotesEvent.ListGone -> accept(event.requestId, ::requestList)
            is NotesEvent.Edited -> onEdited(event)
            is NotesEvent.EditFailed -> onEditFailed(event)
            is NotesEvent.Exported -> onExported(event)
            NotesEvent.WorkerGone -> onWorkerGone()
        }
    }

    /** Accepts [requestId] when it is the one request in flight, then runs the next. */
    private fun accept(requestId: Long, apply: (NotesView) -> Unit) {
        val job = inFlight ?: return
        // A reply can come before its own id is noted here; ids only grow, so
        // anything newer than the last accepted one is this request's.
        val fresh = if (inFlightId != 0L) requestId == inFlightId else requestId > lastAccepted
        if (!fresh) return
        inFlight = null
        inFlightId = requestId
        lastAccepted = maxOf(lastAccepted, requestId)
        if (!job.superseded) {
            apply(job.view)
            if (job.replaces) recordSaves(job.view, job.savesBefore)
        }
        pump()
    }

    private fun fail(view: NotesView) {
        _state.update { state ->
            when (view) {
                NotesView.All -> state.copy(entries = state.entries.copy(loading = false, failed = true))
                NotesView.Books -> state.copy(books = state.books.copy(loading = false, failed = true))
                NotesView.Scoped -> state.scoped?.let {
                    state.copy(scoped = it.copy(entries = it.entries.copy(loading = false, failed = true)))
                } ?: state
            }
        }
    }

    private fun onWorkerGone() {
        val job = inFlight
        inFlight = null
        queue.clear()
        pendingEdits.clear()
        job?.let { fail(it.view) }
        failExport()
    }

    private fun setLoading(view: NotesView, loading: Boolean) {
        _state.update { state ->
            when (view) {
                NotesView.All -> state.copy(entries = state.entries.copy(loading = loading))
                NotesView.Books -> state.copy(books = state.books.copy(loading = loading))
                NotesView.Scoped -> state.scoped?.let {
                    state.copy(scoped = it.copy(entries = it.entries.copy(loading = loading)))
                } ?: state
            }
        }
    }

    private fun applyEntries(view: NotesView, reply: NotesEntries) {
        when (view) {
            NotesView.All -> _state.update { it.copy(entries = it.entries.merge(reply)) }
            NotesView.Scoped -> _state.update { state ->
                val scoped = state.scoped ?: return@update state
                state.copy(
                    scoped = scoped.copy(
                        book = reply.book ?: scoped.book,
                        entries = scoped.entries.merge(reply),
                    ),
                )
            }
            NotesView.Books -> Unit
        }
        refreshLabels()
    }

    private fun applyBooks(reply: NotesBooks) {
        _state.update { it.copy(books = it.books.merge(reply)) }
    }

    /** An edit was saved: the shown lists take its replacement (or drop a removal). */
    private fun onEdited(event: NotesEvent.Edited) {
        val pending = takePending(event.key, event.id) ?: return
        val replacement = event.replacement
        if (replacement == null) {
            dropEntry(pending)
            showNotice(NotesNotice(++nextNotice, "notes-entry-removed", undo = pending.undoBookId?.let(::NotesUndo)))
        } else {
            replaceEntry(pending, replacement)
        }
    }

    /** An edit didn't apply; a Busy book is shown as such and never retried in a loop. */
    private fun onEditFailed(event: NotesEvent.EditFailed) {
        val pending = takePending(event.key, event.id) ?: return
        when (event.failure) {
            NotesEditFailure.Busy -> showNotice("notes-edit-busy")
            NotesEditFailure.Missing -> {
                dropEntry(pending)
                if (_state.value.entries.loaded) requestEntries()
                if (_state.value.scoped != null) requestScoped()
                showNotice("notes-edit-missing")
            }
            is NotesEditFailure.Failed -> showNotice("notes-edit-failed")
        }
    }

    /** Writes a saved edit onto the entries the lists already show. */
    private fun replaceEntry(pending: PendingEdit, replacement: String) {
        _state.update { state ->
            state.copy(
                entries = state.entries.withEdit(pending, replacement),
                scoped = state.scoped?.let { it.copy(entries = it.entries.withEdit(pending, replacement)) },
            )
        }
    }

    /** Takes a removed entry out of the entries the lists already show. */
    private fun dropEntry(pending: PendingEdit) {
        _state.update { state ->
            state.copy(
                entries = state.entries.withRemoved(pending),
                scoped = state.scoped?.let { it.copy(entries = it.entries.withRemoved(pending)) },
            )
        }
    }

    private fun NotesEntriesState.withEdit(pending: PendingEdit, replacement: String): NotesEntriesState {
        val updated = entries.map { entry ->
            if (entry.id != pending.id || entry.book.key != pending.key) {
                entry
            } else {
                when (val change = pending.change) {
                    is NotesEdit.Note -> entry.copy(id = replacement, note = change.note)
                    is NotesEdit.Style -> entry.copy(id = replacement, style = change.style, color = change.color)
                    NotesEdit.Remove -> entry
                }
            }
        }
        return if (updated == entries) this else copy(entries = updated)
    }

    private fun NotesEntriesState.withRemoved(pending: PendingEdit): NotesEntriesState {
        val updated = entries.filterNot { it.id == pending.id && it.book.key == pending.key }
        // The total drops with it: a list that lost an entry it showed has no
        // gap to page for, and a page would come from the list as it was made,
        // with the removed record in it.
        return if (updated == entries) this else copy(entries = updated, total = (total - 1).coerceAtLeast(0))
    }

    /** The saves counter read before the list was made; a later save makes it stale. */
    private fun recordSaves(view: NotesView, saves: Long?) {
        if (saves == null) return
        when (view) {
            NotesView.All -> entriesSaves = saves
            NotesView.Books -> booksSaves = saves
            NotesView.Scoped -> scopedSaves = saves
        }
    }

    private fun NotesEntriesState.merge(reply: NotesEntries): NotesEntriesState {
        val merged = if (reply.offset <= entries.size) entries.take(reply.offset) + reply.entries else entries
        return copy(
            list = reply.list,
            entries = merged,
            total = reply.total,
            counts = reply.counts,
            book = reply.book ?: book,
            skipped = reply.skipped,
            limited = reply.limited,
            outdated = reply.outdated,
            loading = false,
            loaded = true,
            failed = false,
        )
    }

    private fun NotesBooksState.merge(reply: NotesBooks): NotesBooksState {
        val merged = if (reply.offset <= lines.size) lines.take(reply.offset) + reply.lines else lines
        return copy(
            list = reply.list,
            lines = merged,
            total = reply.total,
            skipped = reply.skipped,
            limited = reply.limited,
            outdated = reply.outdated,
            loading = false,
            loaded = true,
            failed = false,
        )
    }
}

/** The MIME type the document picker offers for an export. */
private fun exportMimeType(format: NotesExportFormat): String = when (format) {
    NotesExportFormat.Markdown -> "text/markdown"
    NotesExportFormat.Text -> "text/plain"
}
