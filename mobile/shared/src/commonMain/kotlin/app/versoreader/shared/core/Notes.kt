package app.versoreader.shared.core

import kotlinx.coroutines.flow.SharedFlow

/** The most entries or books one Notes reply holds. */
const val NOTES_PAGE = 100

/** How many replaced ids are remembered: more than a screen that is behind could still name. */
internal const val REPLACED_IDS = 256

/** Which entries a Notes list holds. */
sealed interface NotesScope {
    /** Every book's. */
    data object All : NotesScope

    /** One book's, by its [NotesBook.key]; a deleted book's too. */
    data class Book(val key: String) : NotesScope

    /** One library book's, by its library id (from the reader or Book details). */
    data class LibraryBook(val id: String) : NotesScope
}

/** Which entries a list shows. */
enum class NotesShow { All, Notes, Highlights, Bookmarks }

/** How one book's entries, or every book's, are sorted. */
enum class NotesSort {
    Newest,
    Oldest,

    /** By title, then each book in reading order. */
    ByBook,

    /** Reading order (for one book). */
    BookOrder,
}

/** How the books with entries are sorted. */
enum class NotesBookSort {
    /** The book with the newest entry first. */
    Recent,

    /** The most highlights and bookmarks first. */
    MostEntries,
    Title,
}

/** How a Notes export writes its entries. */
enum class NotesExportFormat {
    /** Chapter-grouped Markdown, like the reader's annotations export. */
    Markdown,

    /** The same entries as plain text. */
    Text,
}

/** One export of a Notes query: the text to show, copy, save or share, and the file name to suggest. */
data class NotesExport(
    /** The file name to suggest, without a directory. */
    val fileName: String = "",
    /** The formatted entries, whole ones within the core's cap. */
    val text: String = "",
    /** The entries the query found. */
    val total: Int = 0,
    /** The entries [text] holds; fewer than [total] when the cap cut it short. */
    val included: Int = 0,
    val truncated: Boolean = false,
)

/** A Notes query: scope, filter, words and sort. */
data class NotesQuery(
    val scope: NotesScope,
    val show: NotesShow = NotesShow.All,
    /** Highlights of one colour; ignored when showing bookmarks. */
    val color: HighlightColor? = null,
    /** Words to find in the quotation, note, chapter, title or authors. */
    val text: String = "",
    val sort: NotesSort = NotesSort.Newest,
)

/** A scope's highlights, bookmarks and entries with a note. */
data class NotesCounts(val highlights: Int = 0, val bookmarks: Int = 0, val notes: Int = 0) {
    val entries: Int get() = highlights + bookmarks
}

/** A book with saved entries. */
data class NotesBook(
    /** Its entries' book identity: scopes a list and names it in edits. */
    val key: String,
    /** Its library entry; null once the book was deleted (Removed). */
    val bookId: String?,
    /** Whether the library entry's file is there to open. */
    val available: Boolean,
    /** Empty when nothing names it any more. */
    val title: String,
    val authors: String,
) {
    /** Deleted from the library; its entries stay, named by what the manifest kept. */
    val removed: Boolean get() = bookId == null
}

/** One saved highlight or bookmark as the Notes lists show it. */
data class NoteEntry(
    val id: String,
    val book: NotesBook,
    val kind: AnnotationKind,
    val style: HighlightStyle,
    val color: HighlightColor,
    val quotation: String,
    val note: String?,
    val chapter: String,
    /** Local time to the minute, as the reader's list shows it. */
    val created: String,
    val startPosition: String,
    val endPosition: String,
    /**
     * The start page's number as the reader's footer shows it (screen pages,
     * publisher pages or generated book pages). Filled from the open book's
     * session when its page can be named; null for another book or before the
     * page is known.
     */
    val pageLabel: String? = null,
    /** Stays with this row when an edit replaces its record. */
    val rowKey: String = "${book.key.length}:${book.key}$id",
)

/** What tapping a Notes entry does: jump to its passage, or why it can't. */
sealed interface NotesJump {
    /** Open [bookId] at [position]; a reader already holding it jumps there. */
    data class Passage(val bookId: String, val position: String) : NotesJump

    /** The book was deleted from the library. */
    data object Removed : NotesJump

    /** The book's file isn't there to open. */
    data object Unavailable : NotesJump

    /** The entry has no saved place to jump to. */
    data object NoPlace : NotesJump
}

/** [entry]'s jump, decided by its book's library state and its saved place. */
fun notesJump(entry: NoteEntry): NotesJump = when {
    entry.book.bookId == null -> NotesJump.Removed
    !entry.book.available -> NotesJump.Unavailable
    entry.startPosition.isEmpty() -> NotesJump.NoPlace
    else -> NotesJump.Passage(entry.book.bookId, entry.startPosition)
}

/** Records Notes couldn't read and left out. */
data class NotesSkipped(val books: Int = 0, val entries: Int = 0)

/** Part of a list of entries: [entries] start at [offset] of [total]. */
data class NotesEntries(
    /** Names the list for the next page. */
    val list: Long = 0,
    val offset: Int = 0,
    val total: Int = 0,
    val entries: List<NoteEntry> = emptyList(),
    /** The scope and words' entries before [NotesQuery.show] and colour narrow them. */
    val counts: NotesCounts = NotesCounts(),
    /** The scoped book, when the list is one book's and it has entries. */
    val book: NotesBook? = null,
    val skipped: NotesSkipped = NotesSkipped(),
    /** More was saved than Notes reads; the list holds only part of it. */
    val limited: Boolean = false,
    /** Something was saved since the list was made: ask again to see it. */
    val outdated: Boolean = false,
)

/** One book of the books list with its counts and newest entry. */
data class NotesBookLine(val book: NotesBook, val counts: NotesCounts, val latest: String)

/** Part of the list of books: [lines] start at [offset] of [total]. */
data class NotesBooks(
    val list: Long = 0,
    val offset: Int = 0,
    val total: Int = 0,
    val lines: List<NotesBookLine> = emptyList(),
    val skipped: NotesSkipped = NotesSkipped(),
    val limited: Boolean = false,
    val outdated: Boolean = false,
)

/** Why an entry edit didn't apply. */
sealed interface NotesEditFailure {
    /** The entry isn't saved any more (changed or removed since the list). */
    data object Missing : NotesEditFailure

    /** The book is open and can't take the edit yet; try again. */
    data object Busy : NotesEditFailure

    /** Saving failed. */
    data class Failed(val detail: String) : NotesEditFailure

    /** Notes stopped before it answered; the edit may be saved all the same. */
    data object Lost : NotesEditFailure
}

/** How an edit of an entry ended. */
sealed interface NotesEditResult {
    /**
     * The edit was made. [id] is the entry's id it found, which an earlier edit may have given it,
     * and [replacement] its id now (the same when nothing changed), or null when it was removed.
     * Lists made before are outdated. When not [saved], only the open reader has the edit yet: its
     * save follows, and lists read before that still hold the old entry.
     */
    data class Edited(val id: String, val replacement: String?, val saved: Boolean) : NotesEditResult

    data class Failed(val failure: NotesEditFailure) : NotesEditResult
}

/** The answer to a further page of a list. */
sealed interface NotesPage<out T> {
    data class Loaded<T>(val page: T) : NotesPage<T>

    /** The list isn't kept any more: query again. */
    data object ListGone : NotesPage<Nothing>
}

/**
 * The saved highlights and bookmarks of every book: lists, exports and edits.
 *
 * Every book's entries, one book's and the books are separate lists. A query returns its own list,
 * or null when Notes isn't available, was lost or a newer query of that list took its place.
 *
 * Edits of one entry are made one at a time, in the order they were asked for. An edit gives the
 * entry a new id, so the next goes to that one, even when it names an older one. An edit asked for
 * is made even if its caller leaves. Null means it was refused and changed nothing.
 */
interface Notes {
    /** Maximum Unicode scalar count for a note. */
    val noteLimit: Int

    /** How edits ended whose caller had left, for whatever shows the lists now. */
    val lateEdits: SharedFlow<NotesEditResult?>

    /** The entries [query] asks for, sorted: the first [limit] (at most [NOTES_PAGE]). */
    suspend fun entries(query: NotesQuery, limit: Int = NOTES_PAGE): NotesEntries?

    /** Entries [offset]… of list [list]; null when Notes isn't available. */
    suspend fun entriesPage(list: Long, offset: Int, limit: Int = NOTES_PAGE): NotesPage<NotesEntries>?

    /** The books with entries matching [text], with their counts. */
    suspend fun books(text: String, sort: NotesBookSort, limit: Int = NOTES_PAGE): NotesBooks?

    /** Books [offset]… of list [list], like [entriesPage]. */
    suspend fun booksPage(list: Long, offset: Int, limit: Int = NOTES_PAGE): NotesPage<NotesBooks>?

    /** The entries [query] asks for as an export. Null as for a list; a newer export replaces it. */
    suspend fun export(query: NotesQuery, format: NotesExportFormat): NotesExport?

    /** Replaces entry [id]'s note in book [key] (null or blank removes it). */
    suspend fun setNote(key: String, id: String, note: String?): NotesEditResult?

    /** Restyles highlight [id] in book [key]; null keeps the style or colour it has by then. */
    suspend fun setStyle(key: String, id: String, style: HighlightStyle?, color: HighlightColor?): NotesEditResult?

    /** Removes entry [id] from book [key]. */
    suspend fun remove(key: String, id: String): NotesEditResult?

    /** Counts saves of highlights and bookmarks in any book; null when Notes isn't available. */
    suspend fun saves(): Long?
}
