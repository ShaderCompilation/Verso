package app.versoreader.shared.core

import java.util.concurrent.CountDownLatch
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.App
import uniffi.verso_mobile.HighlightColor as RustHighlightColor
import uniffi.verso_mobile.HighlightStyle as RustHighlightStyle
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.Notes as RustNotes
import uniffi.verso_mobile.NotesCounts as RustNotesCounts
import uniffi.verso_mobile.NotesEditFailure as RustNotesEditFailure
import uniffi.verso_mobile.NotesEntries as RustNotesEntries
import uniffi.verso_mobile.NotesEvent as RustNotesEvent
import uniffi.verso_mobile.NotesExport as RustNotesExport
import uniffi.verso_mobile.NotesExportFormat as RustNotesExportFormat
import uniffi.verso_mobile.NotesQuery as RustNotesQuery
import uniffi.verso_mobile.NotesSkipped as RustNotesSkipped

class AndroidNotesTest {
    /** Numbers its requests from 1, as every new Rust object does. */
    private class FakeNotes : RustNotes(NoHandle) {
        /** The calls in order; call `n` has request id `n`. */
        val calls = mutableListOf<String>()
        var panics = false
        var ready = emptyList<RustNotesEvent>()

        private fun call(what: String): ULong {
            if (panics) throw MobileException.Panicked("test")
            calls += what
            return calls.size.toULong()
        }

        override fun entries(query: RustNotesQuery, limit: UInt): ULong = call("entries")
        override fun entriesPage(list: ULong, offset: UInt, limit: UInt): ULong = call("page of $list from $offset")
        override fun export(query: RustNotesQuery, format: RustNotesExportFormat): ULong = call("export $format")
        override fun setNote(key: String, id: String, note: String?): ULong = call("note $id $note")
        override fun setStyle(key: String, id: String, style: RustHighlightStyle?, color: RustHighlightColor?): ULong =
            call("style $id $style $color")
        override fun remove(key: String, id: String): ULong = call("remove $id")
        override fun drain(): List<RustNotesEvent> = ready.also { ready = emptyList() }
    }

    private val opened = mutableListOf<FakeNotes>()
    private val app = object : App(NoHandle) {
        override fun notes(): RustNotes = FakeNotes().also { opened += it }
    }
    private val rust get() = opened.last()
    private val dispatcher = BridgeDispatcher {}
    private val notes = AndroidNotes(dispatcher) { app }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private fun test(block: suspend CoroutineScope.() -> Unit) = runBlocking {
        withTimeout(5_000) {
            block()
            coroutineContext.cancelChildren()
        }
    }

    private fun onDispatcher(block: () -> Unit) {
        val done = CountDownLatch(1)
        dispatcher.post { block().also { done.countDown() } }
        done.await()
    }

    /** Starts [call]; its request is out when this returns, unless it waits for another. */
    private fun <T> CoroutineScope.ask(call: suspend () -> T): Deferred<T> =
        async(start = CoroutineStart.UNDISPATCHED) { call() }.also { onDispatcher {} }

    /** Delivers [events]; an edit they let go is out when this returns. */
    private fun answer(vararg events: RustNotesEvent) {
        onDispatcher {
            rust.ready = events.toList()
            notes.drain()
        }
        onDispatcher {}
    }

    private fun edited(request: Int, id: String, replacement: String?) =
        RustNotesEvent.Edited(request.toULong(), "waves", id, replacement, saved = true)

    private fun failed(request: Int, id: String, failure: RustNotesEditFailure) =
        RustNotesEvent.EditFailed(request.toULong(), "waves", id, failure)

    private fun made(list: Int) = RustNotesEntries(
        list.toULong(), 0u, 0u, emptyList(), RustNotesCounts(0u, 0u, 0u), null, RustNotesSkipped(0u, 0u),
        limited = false, outdated = false,
    )

    private val everyBook = NotesQuery(NotesScope.All)
    private val oneBook = NotesQuery(NotesScope.Book("waves"))

    @Test
    fun editsOfOneEntryGoOneAtATimeToItsReplacementAndOthersDoNotWait() = test {
        val recoloured = ask { notes.setStyle("waves", "a", null, HighlightColor.Blue) }
        val noted = ask { notes.setNote("waves", "a", "x") }
        val other = ask { notes.remove("waves", "b") }
        assertEquals(listOf("style a null BLUE", "remove b"), rust.calls)

        answer(edited(2, "b", null))
        assertEquals(NotesEditResult.Edited("b", null, saved = true), other.await())
        answer(edited(1, "a", "a2"))
        assertEquals(NotesEditResult.Edited("a", "a2", saved = true), recoloured.await())
        assertEquals("note a2 x", rust.calls.last())
        answer(edited(3, "a2", "a3"))
        assertEquals(NotesEditResult.Edited("a2", "a3", saved = true), noted.await())

        // A screen that is behind still names the first id.
        ask { notes.remove("waves", "a") }
        assertEquals("remove a3", rust.calls.last())
    }

    @Test
    fun anEditAfterAFailedOneGoesToTheEntryThatIsThere() = test {
        val first = ask { notes.setNote("waves", "a", "x") }
        val second = ask { notes.setNote("waves", "a", "y") }
        answer(failed(1, "a", RustNotesEditFailure.Failed("full")))
        assertEquals(NotesEditResult.Failed(NotesEditFailure.Failed("full")), first.await())
        assertEquals("note a y", rust.calls.last())
        answer(edited(2, "a", "a2"))
        second.await()

        // The reader closed without being able to save the replacement: the first entry is back.
        val third = ask { notes.setNote("waves", "a", "z") }
        answer(failed(3, "a2", RustNotesEditFailure.Missing))
        assertEquals(NotesEditResult.Failed(NotesEditFailure.Missing), third.await())
        ask { notes.setNote("waves", "a", "z") }
        assertEquals("note a z", rust.calls.last())
    }

    @Test
    fun editsWhoseScreenLeftAreStillMadeAndReported() = test {
        ask { notes.setNote("waves", "a", "x") }.cancelAndJoin()
        ask { notes.remove("waves", "a") }.cancelAndJoin()
        val late = ask { notes.lateEdits.first() }
        answer(edited(1, "a", "a2"))
        assertEquals(NotesEditResult.Edited("a", "a2", saved = true), late.await())
        assertEquals("remove a2", rust.calls.last())

        // The dispatcher answered, but the screen left before its coroutine resumed.
        val pending = ask { notes.remove("waves", "b") }
        val lost = ask { notes.lateEdits.first() }
        answer(edited(3, "b", null))
        pending.cancelAndJoin()
        assertEquals(NotesEditResult.Edited("b", null, saved = true), lost.await())
    }

    @Test
    fun aLostObjectsRequestsEndAndItsReusedIdsMatchNothingOld() = test {
        val made = ask { notes.entries(everyBook) }
        answer(RustNotesEvent.Entries(1u, made(list = 1)))
        val old = made.await()!!
        val list = ask { notes.entries(everyBook) }
        val export = ask { notes.export(everyBook, NotesExportFormat.Markdown) }
        val edit = ask { notes.setNote("waves", "a", "x") }
        val queued = ask { notes.setNote("waves", "a", "y") }

        // The call that panics loses the object, and with it every other request.
        rust.panics = true
        assertNull(notes.remove("waves", "b"))
        assertNull(list.await())
        assertNull(export.await())
        assertEquals(NotesEditResult.Failed(NotesEditFailure.Lost), edit.await())
        onDispatcher {}
        assertEquals(2, opened.size)
        assertEquals(listOf("note a y"), rust.calls, "the waiting edit is made by the next object")
        answer(edited(1, "a", "a2"))
        assertEquals(NotesEditResult.Edited("a", "a2", saved = true), queued.await())

        // Both objects have a list 1; the old one's next page is no page of the new one's.
        val again = ask { notes.entries(oneBook) }
        answer(RustNotesEvent.Entries(2u, made(list = 1)))
        val new = again.await()!!
        val oldPage = ask { notes.entriesPage(old.list, 100) }
        val newPage = ask { notes.entriesPage(new.list, 100) }
        assertEquals(listOf("page of 0 from 100", "page of 1 from 100"), rust.calls.takeLast(2))
        answer(RustNotesEvent.ListGone(3u), RustNotesEvent.Entries(4u, made(list = 1)))
        assertEquals(NotesPage.ListGone, oldPage.await())
        assertEquals(NotesPage.Loaded(new), newPage.await())
    }

    @Test
    fun aNewerQueryReplacesOnlyTheOneOfItsKind() = test {
        val every = ask { notes.entries(everyBook) }
        val one = ask { notes.entries(oneBook) }
        val markdown = ask { notes.export(oneBook, NotesExportFormat.Markdown) }
        val text = ask { notes.export(oneBook, NotesExportFormat.Text) }
        assertNull(markdown.await())
        answer(
            RustNotesEvent.Exported(3u, RustNotesExport("old.md", "old", 1u, 1u, false)),
            RustNotesEvent.Exported(4u, RustNotesExport("new.txt", "new", 1u, 1u, false)),
            RustNotesEvent.Entries(2u, made(list = 2)),
            RustNotesEvent.Entries(1u, made(list = 1)),
        )
        assertEquals("new.txt", text.await()?.fileName)
        assertEquals(1, every.await()?.list)
        assertEquals(2, one.await()?.list)
    }
}
