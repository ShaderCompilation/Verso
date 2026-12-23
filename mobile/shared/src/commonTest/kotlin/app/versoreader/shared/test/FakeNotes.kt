package app.versoreader.shared.test

import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.Notes
import app.versoreader.shared.core.NotesBookSort
import app.versoreader.shared.core.NotesBooks
import app.versoreader.shared.core.NotesEditResult
import app.versoreader.shared.core.NotesEntries
import app.versoreader.shared.core.NotesExport
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesPage
import app.versoreader.shared.core.NotesQuery
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableSharedFlow

class FakeNotes : Notes {
    override val noteLimit = 4000
    override val lateEdits = MutableSharedFlow<NotesEditResult?>(extraBufferCapacity = 32)
    val entriesRequests = mutableListOf<NotesQuery>()
    val entriesPageRequests = mutableListOf<Triple<Long, Int, Int>>()
    val booksRequests = mutableListOf<Pair<String, NotesBookSort>>()
    val booksPageRequests = mutableListOf<Triple<Long, Int, Int>>()
    val exportRequests = mutableListOf<Pair<NotesQuery, NotesExportFormat>>()
    val noteChanges = mutableListOf<Triple<String, String, String?>>()
    val styleChanges = mutableListOf<Pair<Pair<String, String>, Pair<HighlightStyle?, HighlightColor?>>>()
    val removals = mutableListOf<Pair<String, String>>()
    var savesCount = 0L

    /** Every call but [saves] waits here, numbered from 1 in the order they came. */
    private val waiting = mutableListOf<CompletableDeferred<Any?>>()

    /** Answers call [request], whether or not its caller still waits; null refuses it. */
    fun answer(request: Int, reply: Any?) {
        waiting[request - 1].complete(reply)
    }

    @Suppress("UNCHECKED_CAST")
    private suspend fun <T> reply(): T? = CompletableDeferred<Any?>().also { waiting += it }.await() as T?

    override suspend fun entries(query: NotesQuery, limit: Int): NotesEntries? {
        entriesRequests += query
        return reply()
    }

    override suspend fun entriesPage(list: Long, offset: Int, limit: Int): NotesPage<NotesEntries>? {
        entriesPageRequests += Triple(list, offset, limit)
        return reply()
    }

    override suspend fun books(text: String, sort: NotesBookSort, limit: Int): NotesBooks? {
        booksRequests += text to sort
        return reply()
    }

    override suspend fun booksPage(list: Long, offset: Int, limit: Int): NotesPage<NotesBooks>? {
        booksPageRequests += Triple(list, offset, limit)
        return reply()
    }

    override suspend fun export(query: NotesQuery, format: NotesExportFormat): NotesExport? {
        exportRequests += query to format
        return reply()
    }

    override suspend fun setNote(key: String, id: String, note: String?): NotesEditResult? {
        noteChanges += Triple(key, id, note)
        return reply()
    }

    override suspend fun setStyle(
        key: String,
        id: String,
        style: HighlightStyle?,
        color: HighlightColor?,
    ): NotesEditResult? {
        styleChanges += (key to id) to (style to color)
        return reply()
    }

    override suspend fun remove(key: String, id: String): NotesEditResult? {
        removals += key to id
        return reply()
    }

    override suspend fun saves(): Long = savesCount
}
