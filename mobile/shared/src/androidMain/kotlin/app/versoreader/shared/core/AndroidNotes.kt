package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.App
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
    override val noteLimit: Int by lazy { uniffi.verso_mobile.noteLimit().toInt() }

    /** An entry by its book and id. */
    private data class Entry(val key: String, val id: String)

    private class Edit(
        val name: String,
        /** Sends it for the entry's id by then. */
        val call: (RustNotes, id: String) -> ULong,
        val onResult: (NotesEditResult?) -> Unit,
    )

    private val handle: BridgeObject<RustNotes> = BridgeObject("notes", { app()?.notes() }) { settle() }

    /** By whether the list holds every book's entries or one book's. */
    private val entries = Slots<Boolean, NotesEntries>(dispatcher)
    private val books = Slots<Unit, NotesBooks>(dispatcher)
    private val exports = Slots<Unit, NotesExport>(dispatcher)

    /** By their list. */
    private val entryPages = Slots<Long, NotesPage<NotesEntries>>(dispatcher)
    private val bookPages = Slots<Long, NotesPage<NotesBooks>>(dispatcher)

    /**
     * A new object numbers its lists from 1 again, so callers get an id counted on from
     * [lostLists], the newest id given out before the last loss.
     */
    private var lostLists = 0L
    private var newestList = 0L

    private val operations = Operations<RustNotes, NotesEditResult>(
        dispatcher,
        { call -> handle.use(call) },
        NotesEditResult.Failed(NotesEditFailure.Lost),
    )

    /** The entries with an edit under way, and the edits that wait for it. */
    private val editing = HashMap<Entry, ArrayDeque<Edit>>()

    /** The entries' next ids, for edits that still name an older one. */
    private val replaced = object : LinkedHashMap<Entry, Entry>() {
        override fun removeEldestEntry(eldest: Map.Entry<Entry, Entry>) = size > REPLACED_IDS
    }

    private val late = MutableSharedFlow<NotesEditResult?>(extraBufferCapacity = 32)
    override val lateEdits: SharedFlow<NotesEditResult?> = late.asSharedFlow()

    override suspend fun entries(query: NotesQuery, limit: Int): NotesEntries? =
        entries.latest(query.scope == NotesScope.All, "notes entries") {
            handle.use { it.entries(query.toRust(), pageSize(limit)) }
        }

    override suspend fun entriesPage(list: Long, offset: Int, limit: Int): NotesPage<NotesEntries>? =
        entryPages.latest(list, "notes entries page") {
            handle.use { it.entriesPage(rustList(list), offset.coerceAtLeast(0).toUInt(), pageSize(limit)) }
        }

    override suspend fun books(text: String, sort: NotesBookSort, limit: Int): NotesBooks? =
        books.latest(Unit, "notes books") {
            handle.use { it.books(text, sort.toRust(), pageSize(limit)) }
        }

    override suspend fun booksPage(list: Long, offset: Int, limit: Int): NotesPage<NotesBooks>? =
        bookPages.latest(list, "notes books page") {
            handle.use { it.booksPage(rustList(list), offset.coerceAtLeast(0).toUInt(), pageSize(limit)) }
        }

    private fun pageSize(limit: Int) = limit.coerceIn(1, NOTES_PAGE).toUInt()

    /** The object's own id of [list]; 0, which it never gives out, for one of a lost object. */
    private fun rustList(list: Long): ULong = (list - lostLists).coerceAtLeast(0L).toULong()

    private fun list(rust: Long): Long = (lostLists + rust).also { newestList = maxOf(newestList, it) }

    override suspend fun export(query: NotesQuery, format: NotesExportFormat): NotesExport? =
        exports.latest(Unit, "notes export") {
            handle.use { it.export(query.toRust(), format.toRust()) }
        }

    override suspend fun setNote(key: String, id: String, note: String?): NotesEditResult? =
        edit(key, id, "notes set_note") { notes, now -> notes.setNote(key, now, note) }

    override suspend fun setStyle(
        key: String,
        id: String,
        style: HighlightStyle?,
        color: HighlightColor?,
    ): NotesEditResult? = edit(key, id, "notes set_style") { notes, now ->
        notes.setStyle(key, now, style?.toRust(), color?.toRust())
    }

    override suspend fun remove(key: String, id: String): NotesEditResult? =
        edit(key, id, "notes remove") { notes, now -> notes.remove(key, now) }

    override suspend fun saves(): Long? = dispatcher.call { handle.use { it.saves().toLong() } }

    /** Makes an edit after those of the same entry before it, whether or not its caller stays. */
    private suspend fun edit(
        key: String,
        id: String,
        name: String,
        call: (RustNotes, id: String) -> ULong,
    ): NotesEditResult? = suspendCancellableCoroutine { continuation ->
        val edit = Edit(name, call) { result ->
            // Cancellation can win even after resume, while the answer waits for the UI thread.
            continuation.resume(result) { _, value, _ ->
                if (value !is NotesEditResult.Edited) VersoLog.w("VersoCore", "$name failed after its screen left: $value")
                late.tryEmit(value)
            }
        }
        val posted = dispatcher.post {
            val entry = current(Entry(key, id))
            val waiting = editing[entry]
            if (waiting != null) {
                waiting += edit
            } else {
                editing[entry] = ArrayDeque()
                send(entry, edit)
            }
        }
        if (!posted && continuation.isActive) continuation.resume(null)
    }

    /** The id [entry] has by now. */
    private fun current(entry: Entry): Entry {
        var now = entry
        while (true) now = replaced[now] ?: return now
    }

    private fun send(entry: Entry, edit: Edit) = operations.send(edit.name, { edit.call(it, entry.id) }) { result ->
        edit.onResult(result)
        ended(entry, result)
    }

    /** Lets the next edit of [entry] go, to its replacement if it has one. */
    private fun ended(entry: Entry, result: NotesEditResult?) {
        val waiting = editing.remove(entry) ?: return
        val now = (result as? NotesEditResult.Edited)?.replacement?.let { entry.copy(id = it) } ?: entry
        if (now != entry) {
            replaced.remove(now)
            replaced[entry] = now
        }
        if (result == NotesEditResult.Failed(NotesEditFailure.Missing)) {
            // Such as when the reader couldn't save the replacement: the old entry is the one there.
            replaced.keys.filter { current(it) == entry }.forEach(replaced::remove)
        }
        val next = waiting.removeFirstOrNull() ?: return
        editing[now] = waiting
        // In a turn of its own: this one may be inside the call that lost the object.
        if (!dispatcher.post { send(now, next) }) {
            editing.remove(now)
            next.onResult(null)
            waiting.forEach { it.onResult(null) }
        }
    }

    /** Hands out the answers that are ready; on the dispatcher. */
    fun drain() = handle.drain({ it.drain() }) { event ->
        when (event) {
            is RustNotesEvent.Entries -> {
                val reply = event.entries.toModel().let { it.copy(list = list(it.list)) }
                entries.answer(event.requestId.toLong(), reply)
                entryPages.answer(event.requestId.toLong(), NotesPage.Loaded(reply))
            }
            is RustNotesEvent.Books -> {
                val reply = event.books.toModel().let { it.copy(list = list(it.list)) }
                books.answer(event.requestId.toLong(), reply)
                bookPages.answer(event.requestId.toLong(), NotesPage.Loaded(reply))
            }
            is RustNotesEvent.ListGone -> {
                entryPages.answer(event.requestId.toLong(), NotesPage.ListGone)
                bookPages.answer(event.requestId.toLong(), NotesPage.ListGone)
            }
            is RustNotesEvent.Exported -> exports.answer(event.requestId.toLong(), event.export.toModel())
            is RustNotesEvent.Edited -> operations.answer(
                event.requestId.toLong(),
                NotesEditResult.Edited(event.id, event.replacement, event.saved),
            )
            is RustNotesEvent.EditFailed ->
                operations.answer(event.requestId.toLong(), NotesEditResult.Failed(event.failure.toModel()))
            RustNotesEvent.WorkerGone -> handle.lose()
        }
    }

    /** Ends the requests of a lost object, and its lists. Edits still waiting go to the next one. */
    private fun settle() {
        lostLists = newestList
        entries.settle()
        entryPages.settle()
        books.settle()
        bookPages.settle()
        exports.settle()
        operations.lose()
    }

    /** Lets go of the object at the app's end; on the dispatcher. */
    fun close() {
        handle.close()
        settle()
    }
}
