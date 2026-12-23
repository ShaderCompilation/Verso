package app.versoreader.shared.test

import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.Notes
import app.versoreader.shared.core.NotesBookSort
import app.versoreader.shared.core.NotesEvent
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesQuery
import kotlinx.coroutines.flow.MutableSharedFlow

class FakeNotes : Notes {
    override val events = MutableSharedFlow<NotesEvent>(extraBufferCapacity = 32)
    val entriesRequests = mutableListOf<NotesQuery>()
    val entriesPageRequests = mutableListOf<Triple<Long, Int, Int>>()
    val booksRequests = mutableListOf<Pair<String, NotesBookSort>>()
    val booksPageRequests = mutableListOf<Triple<Long, Int, Int>>()
    val exportRequests = mutableListOf<Pair<NotesQuery, NotesExportFormat>>()
    val noteChanges = mutableListOf<Triple<String, String, String?>>()
    val styleChanges = mutableListOf<Pair<Pair<String, String>, Pair<HighlightStyle, HighlightColor>>>()
    val removals = mutableListOf<Pair<String, String>>()
    var savesCount = 0L
    private var nextRequest = 0L

    override suspend fun requestEntries(query: NotesQuery, limit: Int): Long {
        entriesRequests += query
        return ++nextRequest
    }

    override suspend fun requestEntriesPage(list: Long, offset: Int, limit: Int): Long {
        entriesPageRequests += Triple(list, offset, limit)
        return ++nextRequest
    }

    override suspend fun requestBooks(text: String, sort: NotesBookSort, limit: Int): Long {
        booksRequests += text to sort
        return ++nextRequest
    }

    override suspend fun requestBooksPage(list: Long, offset: Int, limit: Int): Long {
        booksPageRequests += Triple(list, offset, limit)
        return ++nextRequest
    }

    /** When true, [requestExport] answers null like an unavailable Notes object. */
    var exportFails = false

    override suspend fun requestExport(query: NotesQuery, format: NotesExportFormat): Long? {
        if (exportFails) return null
        exportRequests += query to format
        return ++nextRequest
    }

    override suspend fun setNote(key: String, id: String, note: String?): Long {
        noteChanges += Triple(key, id, note)
        return ++nextRequest
    }

    override suspend fun setStyle(key: String, id: String, style: HighlightStyle, color: HighlightColor): Long {
        styleChanges += (key to id) to (style to color)
        return ++nextRequest
    }

    override suspend fun remove(key: String, id: String): Long {
        removals += key to id
        return ++nextRequest
    }

    override suspend fun saves(): Long = savesCount
}
