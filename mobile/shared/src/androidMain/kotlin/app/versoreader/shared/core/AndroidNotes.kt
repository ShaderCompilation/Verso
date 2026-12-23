package app.versoreader.shared.core

import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.Notes as RustNotes
import uniffi.verso_mobile.NotesEvent as RustNotesEvent

/**
 * [Notes] over the UniFFI object, which is made on first use and only touched
 * on the bridge dispatcher. [AndroidVersoCore] drains and closes it.
 */
internal class AndroidNotes(
    private val dispatcher: BridgeDispatcher,
    app: () -> App?,
) : Notes {
    private val handle: BridgeObject<RustNotes> =
        BridgeObject("notes", { app()?.notes() }) { publish(NotesEvent.WorkerGone) }
    private val flow = MutableSharedFlow<NotesEvent>(extraBufferCapacity = 32)
    override val events: SharedFlow<NotesEvent> = flow.asSharedFlow()

    override suspend fun requestEntries(query: NotesQuery, limit: Int): Long? = dispatcher.call {
        try {
            handle.use { it.entries(query.toRust(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes entries failed: $e")
            null
        }
    }

    override suspend fun requestEntriesPage(list: Long, offset: Int, limit: Int): Long? = dispatcher.call {
        try {
            handle.use { it.entriesPage(list.toULong(), offset.coerceAtLeast(0).toUInt(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes entries page failed: $e")
            null
        }
    }

    override suspend fun requestBooks(text: String, sort: NotesBookSort, limit: Int): Long? = dispatcher.call {
        try {
            handle.use { it.books(text, sort.toRust(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes books failed: $e")
            null
        }
    }

    override suspend fun requestBooksPage(list: Long, offset: Int, limit: Int): Long? = dispatcher.call {
        try {
            handle.use { it.booksPage(list.toULong(), offset.coerceAtLeast(0).toUInt(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes books page failed: $e")
            null
        }
    }

    override suspend fun requestExport(query: NotesQuery, format: NotesExportFormat): Long? = dispatcher.call {
        try {
            handle.use { it.export(query.toRust(), format.toRust()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes export failed: $e")
            null
        }
    }

    override suspend fun setNote(key: String, id: String, note: String?): Long? = dispatcher.call {
        try {
            handle.use { it.setNote(key, id, note).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes set_note failed: $e")
            null
        }
    }

    override suspend fun setStyle(
        key: String,
        id: String,
        style: HighlightStyle,
        color: HighlightColor,
    ): Long? = dispatcher.call {
        try {
            handle.use { it.setStyle(key, id, style.toRust(), color.toRust()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes set_style failed: $e")
            null
        }
    }

    override suspend fun remove(key: String, id: String): Long? = dispatcher.call {
        try {
            handle.use { it.remove(key, id).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes remove failed: $e")
            null
        }
    }

    override suspend fun saves(): Long? = dispatcher.call {
        try {
            handle.use { it.saves().toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes saves failed: $e")
            null
        }
    }

    /** Publishes the answers that are ready; on the dispatcher. */
    fun drain() = handle.drain({ it.drain() }) { event ->
        when (event) {
            is RustNotesEvent.Entries -> publish(NotesEvent.Entries(event.requestId.toLong(), event.entries.toModel()))
            is RustNotesEvent.Books -> publish(NotesEvent.Books(event.requestId.toLong(), event.books.toModel()))
            is RustNotesEvent.ListGone -> publish(NotesEvent.ListGone(event.requestId.toLong()))
            is RustNotesEvent.Exported -> publish(
                NotesEvent.Exported(
                    event.requestId.toLong(),
                    event.query.toModel(),
                    event.format.toModel(),
                    event.export.toModel(),
                ),
            )
            is RustNotesEvent.Edited ->
                publish(NotesEvent.Edited(event.requestId.toLong(), event.key, event.id, event.replacement))
            is RustNotesEvent.EditFailed ->
                publish(NotesEvent.EditFailed(event.requestId.toLong(), event.key, event.id, event.failure.toModel()))
            RustNotesEvent.WorkerGone -> handle.lose()
        }
    }

    private fun publish(event: NotesEvent) {
        if (!flow.tryEmit(event)) VersoLog.w("VersoCore", "notes result dropped: a collector is behind")
    }

    /** Lets go of the object; on the dispatcher. */
    fun close() = handle.close()
}
