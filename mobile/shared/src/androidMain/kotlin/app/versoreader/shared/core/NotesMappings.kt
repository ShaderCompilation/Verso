package app.versoreader.shared.core

import uniffi.verso_mobile.NoteEntry as RustNoteEntry
import uniffi.verso_mobile.NotesBook as RustNotesBook
import uniffi.verso_mobile.NotesBookLine as RustNotesBookLine
import uniffi.verso_mobile.NotesBookSort as RustNotesBookSort
import uniffi.verso_mobile.NotesBooks as RustNotesBooks
import uniffi.verso_mobile.NotesCounts as RustNotesCounts
import uniffi.verso_mobile.NotesEditFailure as RustNotesEditFailure
import uniffi.verso_mobile.NotesEntries as RustNotesEntries
import uniffi.verso_mobile.NotesExport as RustNotesExport
import uniffi.verso_mobile.NotesExportFormat as RustNotesExportFormat
import uniffi.verso_mobile.NotesQuery as RustNotesQuery
import uniffi.verso_mobile.NotesScope as RustNotesScope
import uniffi.verso_mobile.NotesShow as RustNotesShow
import uniffi.verso_mobile.NotesSkipped as RustNotesSkipped
import uniffi.verso_mobile.NotesSort as RustNotesSort

internal fun NotesQuery.toRust() = RustNotesQuery(
    scope = scope.toRust(),
    show = show.toRust(),
    color = color?.toRust(),
    text = text,
    sort = sort.toRust(),
)

private fun NotesScope.toRust(): RustNotesScope = when (this) {
    NotesScope.All -> RustNotesScope.All
    is NotesScope.Book -> RustNotesScope.Book(key)
    is NotesScope.LibraryBook -> RustNotesScope.LibraryBook(id)
}

private fun NotesShow.toRust(): RustNotesShow = when (this) {
    NotesShow.All -> RustNotesShow.ALL
    NotesShow.Notes -> RustNotesShow.NOTES
    NotesShow.Highlights -> RustNotesShow.HIGHLIGHTS
    NotesShow.Bookmarks -> RustNotesShow.BOOKMARKS
}

private fun NotesSort.toRust(): RustNotesSort = when (this) {
    NotesSort.Newest -> RustNotesSort.NEWEST
    NotesSort.Oldest -> RustNotesSort.OLDEST
    NotesSort.ByBook -> RustNotesSort.BY_BOOK
    NotesSort.BookOrder -> RustNotesSort.BOOK_ORDER
}

internal fun NotesBookSort.toRust(): RustNotesBookSort = when (this) {
    NotesBookSort.Recent -> RustNotesBookSort.RECENT
    NotesBookSort.MostEntries -> RustNotesBookSort.MOST_ENTRIES
    NotesBookSort.Title -> RustNotesBookSort.TITLE
}

internal fun NotesExportFormat.toRust(): RustNotesExportFormat = when (this) {
    NotesExportFormat.Markdown -> RustNotesExportFormat.MARKDOWN
    NotesExportFormat.Text -> RustNotesExportFormat.TEXT
}

internal fun RustNotesExport.toModel() = NotesExport(
    fileName = fileName,
    text = text,
    total = total.toInt(),
    included = included.toInt(),
    truncated = truncated,
)

internal fun RustNotesQuery.toModel() = NotesQuery(
    scope = scope.toModel(),
    show = show.toModel(),
    color = color?.toModel(),
    text = text,
    sort = sort.toModel(),
)

private fun RustNotesScope.toModel(): NotesScope = when (this) {
    RustNotesScope.All -> NotesScope.All
    is RustNotesScope.Book -> NotesScope.Book(key)
    is RustNotesScope.LibraryBook -> NotesScope.LibraryBook(id)
}

private fun RustNotesShow.toModel(): NotesShow = when (this) {
    RustNotesShow.ALL -> NotesShow.All
    RustNotesShow.NOTES -> NotesShow.Notes
    RustNotesShow.HIGHLIGHTS -> NotesShow.Highlights
    RustNotesShow.BOOKMARKS -> NotesShow.Bookmarks
}

private fun RustNotesSort.toModel(): NotesSort = when (this) {
    RustNotesSort.NEWEST -> NotesSort.Newest
    RustNotesSort.OLDEST -> NotesSort.Oldest
    RustNotesSort.BY_BOOK -> NotesSort.ByBook
    RustNotesSort.BOOK_ORDER -> NotesSort.BookOrder
}

internal fun RustNotesExportFormat.toModel(): NotesExportFormat = when (this) {
    RustNotesExportFormat.MARKDOWN -> NotesExportFormat.Markdown
    RustNotesExportFormat.TEXT -> NotesExportFormat.Text
}

internal fun RustNotesEditFailure.toModel(): NotesEditFailure = when (this) {
    RustNotesEditFailure.Missing -> NotesEditFailure.Missing
    RustNotesEditFailure.Busy -> NotesEditFailure.Busy
    is RustNotesEditFailure.Failed -> NotesEditFailure.Failed(detail)
}

internal fun RustNotesEntries.toModel() = NotesEntries(
    list = list.toLong(),
    offset = offset.toInt(),
    total = total.toInt(),
    entries = entries.map { it.toModel() },
    counts = counts.toModel(),
    book = book?.toModel(),
    skipped = skipped.toModel(),
    limited = limited,
    outdated = outdated,
)

internal fun RustNotesBooks.toModel() = NotesBooks(
    list = list.toLong(),
    offset = offset.toInt(),
    total = total.toInt(),
    lines = lines.map { it.toModel() },
    skipped = skipped.toModel(),
    limited = limited,
    outdated = outdated,
)

private fun RustNotesBookLine.toModel() = NotesBookLine(book = book.toModel(), counts = counts.toModel(), latest = latest)

private fun RustNotesBook.toModel() = NotesBook(
    key = key,
    bookId = bookId,
    available = available,
    title = title,
    authors = authors,
)

private fun RustNotesCounts.toModel() = NotesCounts(
    highlights = highlights.toInt(),
    bookmarks = bookmarks.toInt(),
    notes = notes.toInt(),
)

private fun RustNotesSkipped.toModel() = NotesSkipped(books = books.toInt(), entries = entries.toInt())

private fun RustNoteEntry.toModel() = NoteEntry(
    id = id,
    book = book.toModel(),
    kind = kind.toModel(),
    style = style.toModel(),
    color = color.toModel(),
    quotation = quotation,
    note = note,
    chapter = chapter,
    created = created,
    startPosition = startPosition,
    endPosition = endPosition,
)
