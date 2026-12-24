package app.versoreader.shared.notes

import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.NoteEntry
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesJump
import app.versoreader.shared.core.notesJump
import kotlin.test.Test
import kotlin.test.assertEquals

class NotesJumpTest {
    private fun entry(book: NotesBook, position: String = "/p[1]") = NoteEntry(
        id = "one",
        book = book,
        kind = AnnotationKind.Highlight,
        style = HighlightStyle.Highlight,
        color = HighlightColor.Yellow,
        quotation = "quote",
        note = null,
        chapter = "Chapter 1",
        created = "2026-12-01 10:00",
        startPosition = position,
        endPosition = position,
    )

    @Test
    fun aRemovedOrUnavailableBookIsNamedInsteadOfOpened() {
        val removed = NotesBook(key = "gone", bookId = null, available = false, title = "Gone", authors = "")
        assertEquals(NotesJump.Removed, notesJump(entry(removed)))
        val missing = NotesBook(key = "w1", bookId = "w1", available = false, title = "The Waves", authors = "")
        assertEquals(NotesJump.Unavailable, notesJump(entry(missing)))
    }

    @Test
    fun anAvailableEntryJumpsToItsSavedPlace() {
        val waves = NotesBook(key = "w1", bookId = "w1", available = true, title = "The Waves", authors = "")
        assertEquals(NotesJump.Passage("w1", "/p[1]"), notesJump(entry(waves)))
        assertEquals(NotesJump.NoPlace, notesJump(entry(waves, position = "")))
    }
}
