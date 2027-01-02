package app.versoreader.shared.notes

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.NoteEntry
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesBookLine
import app.versoreader.shared.core.NotesBookSort
import app.versoreader.shared.core.NotesBooks
import app.versoreader.shared.core.NotesCounts
import app.versoreader.shared.core.NotesEntries
import app.versoreader.shared.core.FileSaver
import app.versoreader.shared.core.NotesEditFailure
import app.versoreader.shared.core.NotesEditResult
import app.versoreader.shared.core.NotesExport
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesPage
import app.versoreader.shared.core.NotesQuery
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.NotesShow
import app.versoreader.shared.core.NotesSkipped
import app.versoreader.shared.core.NotesSort
import app.versoreader.shared.core.REPLACED_IDS
import app.versoreader.shared.core.SaveResult
import app.versoreader.shared.core.Sharing
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.i18n.isolateBidi
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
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
    /** Where the list as it was made goes on; past [entries] once a shown one was removed. */
    val next: Int = 0,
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
    /** The note editor, when its sheet is up. */
    val editing: NotesEditing? = null,
    /** The latest library snapshot's books by id, for the rows' covers. */
    val covers: Map<String, BookItem> = emptyMap(),
    /** A short message to show once; the app's notice host takes it. */
    val notice: NotesNotice? = null,
) {
    /** Only the All list can be exported from the Notes tab; Books has no one list. */
    val canExport: Boolean get() = tab == NotesTab.All && entries.entries.isNotEmpty()
}

/** The note being written in the list [view], kept here so that rotation doesn't close it. */
data class NotesEditing(
    val view: String,
    val entry: NoteEntry,
    /** Why the last save didn't apply, to show in the sheet. */
    val error: String? = null,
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

/** How long Undo waits for the reader's save to commit before asking again. */
private const val SAVE_WAIT_MS = 25L
private const val SAVE_WAIT_TRIES = 40

/**
 * Above this many bytes, Share hands the export over as a cache file: an
 * Intent's extras go through Binder, which refuses text this large.
 */
private const val EXPORT_FILE_BYTES = 100 * 1024

/** What an edit asked for: the one field the user changed. */
private sealed interface NotesEdit {
    data class Note(val note: String?) : NotesEdit
    data class Style(val style: HighlightStyle?, val color: HighlightColor?) : NotesEdit
    data object Remove : NotesEdit
}

/** An edit as it was made, to apply to the lists. */
private class MadeEdit(
    val key: String,
    val id: String,
    /** The entry's new id; null when it was removed. */
    val replacement: String?,
    val change: NotesEdit,
    /** A removal of this library book's bookmark can be put back by its open session. */
    val undoBookId: String?,
)

/**
 * The Notes tab's state: the All and Books lists, the scoped book view, and
 * their filters, sorts and paging. Each list has one load at a time: a query
 * takes the place of the one before it, or of the page being loaded.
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

    private val loads = mutableMapOf<NotesView, Job>()

    /** The saves counter when each list was last read, to refresh only when it changed. */
    private var entriesText: String? = null
    private var booksText: String? = null
    private var entriesSaves = -1L
    private var booksSaves = -1L
    private var scopedSaves = -1L

    /**
     * The edits the open reader applied, in order. It saves them a little later, or again later
     * still when that fails; a list read before that holds the old entries, so it takes these.
     */
    private val readerEdits = ArrayDeque<MadeEdit>()

    /** The reader's open book the labels belong to, and its labels by start position. */
    private var labelsBookId: String? = null
    private var labelsByPosition: Map<String, String> = emptyMap()
    private var labelsToken = 0L

    private var exportJob: Job? = null
    private var noting: Job? = null

    private var nextNotice = 0L

    init {
        viewModelScope.launch {
            // An edit made from an earlier screen: its entry may be in these lists.
            core.notes.lateEdits.collect { result ->
                reloadShown()
                if (result !is NotesEditResult.Edited) showNotice("notes-edit-failed")
            }
        }
        viewModelScope.launch {
            fileSaver.lostSaves.collect { showNotice("notes-export-lost") }
        }
        viewModelScope.launch {
            core.reader.collect {
                if (readerEdits.isNotEmpty()) {
                    // A failed final flush leaves the save count unchanged. Read what survived.
                    readerEdits.clear()
                    entriesSaves = -1
                    scopedSaves = -1
                }
                refreshLabels()
            }
        }
        viewModelScope.launch {
            core.library.librarySnapshot.collect { snapshot ->
                val covers = snapshot?.books.orEmpty().associateBy { it.id }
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
                NotesTab.All -> if (saves == null || entriesText != state.query || state.entries.outdated || saves != entriesSaves) {
                    requestEntries()
                }
                NotesTab.Books -> if (saves == null || booksText != state.query || state.books.outdated || saves != booksSaves) {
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
        scopedSaves = -1
        _state.update { it.copy(scoped = ScopedNotes(scope = scope, book = book), editing = null) }
        requestScoped()
    }

    fun closeScoped() {
        loads.remove(NotesView.Scoped)?.cancel()
        _state.update { it.copy(scoped = null, editing = null) }
    }

    /** The reader was raised over the scoped view by a jump to one of its entries. */
    fun readerRaised() {
        updateScoped { it.copy(onTop = false) }
    }

    /** Rust counts Unicode scalars. A supplementary character occupies two Kotlin chars. */
    fun capNote(text: String): String {
        val limit = core.notes.noteLimit
        if (text.length <= limit) return text
        var end = 0
        repeat(limit) {
            if (end == text.length) return text
            if (text[end++].isHighSurrogate() && text.getOrNull(end)?.isLowSurrogate() == true) end++
        }
        return text.take(end)
    }

    fun editNote(view: String, entry: NoteEntry) = _state.update { it.copy(editing = NotesEditing(view, entry)) }

    fun closeNote() = _state.update { it.copy(editing = null) }

    /**
     * Replaces [entry]'s note (blank removes it); the open reader saves it when it has the book.
     * Sent even when it equals [entry]'s: an edit still under way may be changing that.
     * The editor of this entry closes only once the note is taken, so a refused one isn't lost.
     */
    fun setNote(entry: NoteEntry, note: String?) {
        val cleaned = note?.trim()?.let(::capNote)?.trimEnd()?.takeIf { it.isNotEmpty() }
        val editor = _state.value.editing?.takeIf { it.entry.rowKey == entry.rowKey }
        // A second tap would ask for the record the first one replaces.
        if (editor != null && noting?.isActive == true) return
        fun updateEditor(change: (NotesEditing) -> NotesEditing?) = _state.update { state ->
            val open = state.editing
            if (open?.entry?.rowKey == entry.rowKey) state.copy(editing = change(open)) else state
        }
        updateEditor { it.copy(error = null) }
        val job = edit(
            entry,
            NotesEdit.Note(cleaned),
            onFailed = { message ->
                if (editor == null) showNotice(message) else updateEditor { it.copy(error = message) }
            },
            onEdited = { updateEditor { null } },
        ) { core.notes.setNote(entry.book.key, entry.id, cleaned) }
        if (editor != null) noting = job
    }

    /**
     * Restyles highlight [entry]; null keeps its style or colour. The open reader repaints its
     * pages when it has the book.
     */
    fun setStyle(entry: NoteEntry, style: HighlightStyle?, color: HighlightColor?) {
        if (entry.kind != AnnotationKind.Highlight) return
        edit(entry, NotesEdit.Style(style, color)) { core.notes.setStyle(entry.book.key, entry.id, style, color) }
    }

    /** Removes [entry]; a bookmark of the open book can be put back from the notice. */
    fun remove(entry: NoteEntry) {
        val undoBookId = entry.book.bookId
            ?.takeIf { it == core.reader.value?.bookId && entry.kind == AnnotationKind.Bookmark }
        edit(entry, NotesEdit.Remove, undoBookId) { core.notes.remove(entry.book.key, entry.id) }
    }

    private fun edit(
        entry: NoteEntry,
        change: NotesEdit,
        undoBookId: String? = null,
        onFailed: (String) -> Unit = ::showNotice,
        onEdited: () -> Unit = {},
        send: suspend () -> NotesEditResult?,
    ): Job =
        viewModelScope.launch {
            when (val result = send()) {
                null -> onFailed("notes-edit-failed")
                is NotesEditResult.Edited -> {
                    val made = MadeEdit(entry.book.key, result.id, result.replacement, change, undoBookId)
                    if (!result.saved && core.reader.value?.bookId == entry.book.bookId) {
                        // Mirror the adapter's window for resolving old record ids.
                        if (readerEdits.size == REPLACED_IDS) readerEdits.removeFirst()
                        readerEdits += made
                    }
                    applyEdit(made)
                    onEdited()
                    if (made.replacement == null) {
                        showNotice(NotesNotice(++nextNotice, "notes-entry-removed", undo = undoBookId?.let(::NotesUndo)))
                    }
                }
                is NotesEditResult.Failed -> onFailed(onEditFailed(result.failure))
            }
        }

    /** An edit didn't apply; a Busy book is shown as such and never retried in a loop. Returns the message. */
    private fun onEditFailed(failure: NotesEditFailure): String =
        when (failure) {
            NotesEditFailure.Busy -> "notes-edit-busy"
            NotesEditFailure.Missing -> {
                reloadShown()
                "notes-edit-missing"
            }
            is NotesEditFailure.Failed -> "notes-edit-failed"
            NotesEditFailure.Lost -> {
                // It may be saved all the same.
                reloadShown()
                "notes-edit-failed"
            }
        }

    /** Asks again for the lists of entries that are loaded. */
    private fun reloadShown() {
        if (_state.value.entries.loaded) load(NotesView.All)
        if (_state.value.scoped != null) load(NotesView.Scoped)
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
            readerEdits.removeAll { it.undoBookId != null }
            awaitNoteSave(saves)
            reloadShown()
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
        exportJob?.cancel()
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
            scoped != null -> scoped.notesQuery()
            state.tab == NotesTab.All -> state.allQuery()
            else -> null
        }
    }

    /** Builds the preview for its current selection, in place of the one being built. */
    private fun requestExport(query: NotesQuery, format: NotesExportFormat) {
        exportJob?.cancel()
        exportJob = viewModelScope.launch {
            val export = core.notes.export(query, format)
            _state.update { state ->
                val sheet = state.export.copy(loading = false, failed = export == null)
                state.copy(export = if (export == null) sheet else sheet.copy(export = export))
            }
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
        if (_state.value.entries.hasMore) loadPage(NotesView.All)
    }

    fun loadMoreBooks() {
        if (_state.value.books.hasMore) loadPage(NotesView.Books)
    }

    fun loadMoreScoped() {
        if (_state.value.scoped?.entries?.hasMore == true) loadPage(NotesView.Scoped)
    }

    private fun refreshShown() {
        when (_state.value.tab) {
            NotesTab.All -> requestEntries()
            NotesTab.Books -> requestBooks()
        }
    }

    private fun updateScoped(change: (ScopedNotes) -> ScopedNotes) {
        _state.update { state -> state.scoped?.let { state.copy(scoped = change(it)) } ?: state }
    }

    private fun requestEntries() = load(NotesView.All)

    private fun requestBooks() = load(NotesView.Books)

    private fun requestScoped() = load(NotesView.Scoped)

    /** Asks for [view]'s list as it is filtered and sorted now, in place of what it is loading. */
    private fun load(view: NotesView) {
        loads[view]?.cancel()
        // Another tab can change the shared search while this request is in flight.
        if (view == NotesView.All) entriesText = null
        if (view == NotesView.Books) booksText = null
        loads[view] = viewModelScope.launch {
            setLoading(view, true)
            // Before the query: a save landing after this still marks the list
            // outdated, while one landing before it is in the list itself.
            val saves = core.notes.saves()
            val state = _state.value
            val loaded = when (view) {
                NotesView.All -> core.notes.entries(state.allQuery())?.also { applyEntries(view, it) }
                NotesView.Books -> core.notes.books(state.query, state.booksSort)?.also(::applyBooks)
                NotesView.Scoped -> state.scoped?.let { core.notes.entries(it.notesQuery()) }?.also { applyEntries(view, it) }
            }
            if (loaded == null) {
                fail(view)
            } else {
                if (view == NotesView.All) entriesText = state.query
                if (view == NotesView.Books) booksText = state.query
                recordSaves(view, saves)
            }
        }
    }

    /** Loads the next page of [view]'s list, unless it is loading: what lands then shows whether to go on. */
    private fun loadPage(view: NotesView) {
        if (loads[view]?.isActive == true) return
        loads[view] = viewModelScope.launch {
            setLoading(view, true)
            val state = _state.value
            val page = when (view) {
                NotesView.All -> core.notes.entriesPage(state.entries.list, state.entries.next)
                NotesView.Books -> core.notes.booksPage(state.books.list, state.books.lines.size)
                NotesView.Scoped -> state.scoped?.entries?.let { core.notes.entriesPage(it.list, it.next) }
            }
            when (page) {
                null -> fail(view)
                is NotesPage.Loaded -> when (val reply = page.page) {
                    is NotesEntries -> applyEntries(view, reply)
                    is NotesBooks -> applyBooks(reply)
                }
                // Its rows stay until the new list lands.
                NotesPage.ListGone -> load(view)
            }
        }
    }

    private fun NotesUiState.allQuery() =
        NotesQuery(scope = NotesScope.All, show = show, color = color, text = query, sort = sort)

    private fun ScopedNotes.notesQuery() =
        NotesQuery(scope = scope, show = show, color = color, text = query, sort = sort)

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

    /** Writes an edit onto the entries the lists show; those that have it already stay as they are. */
    private fun applyEdit(edit: MadeEdit) {
        _state.update { state ->
            state.copy(
                entries = state.entries.withEdit(edit),
                scoped = state.scoped?.let { it.copy(entries = it.entries.withEdit(edit)) },
            )
        }
    }

    private fun NotesEntriesState.withEdit(edit: MadeEdit): NotesEntriesState {
        val at = entries.indexOfFirst { it.id == edit.id && it.book.key == edit.key }
        if (at < 0) return this
        // The total drops with a removed entry; [NotesEntriesState.next] doesn't, as a page comes
        // from the list as it was made, with the removed record in it.
        if (edit.replacement == null) {
            return copy(entries = entries.toMutableList().apply { removeAt(at) }, total = (total - 1).coerceAtLeast(0))
        }
        val entry = entries[at].copy(id = edit.replacement)
        val edited = when (val change = edit.change) {
            is NotesEdit.Note -> entry.copy(note = change.note)
            is NotesEdit.Style -> entry.copy(style = change.style ?: entry.style, color = change.color ?: entry.color)
            NotesEdit.Remove -> entry
        }
        return copy(entries = entries.toMutableList().apply { set(at, edited) })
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
        // Apply pending changes only to the incoming page. Earlier pages already have them.
        var page = NotesEntriesState(entries = reply.entries, total = reply.total)
        for (edit in readerEdits) page = page.withEdit(edit)
        val removed = if (reply.offset == 0) 0 else next - entries.size
        return copy(
            list = reply.list,
            entries = if (reply.offset == 0) page.entries else entries + page.entries,
            next = reply.offset + reply.entries.size,
            total = page.total - removed,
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
