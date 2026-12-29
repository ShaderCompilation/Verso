package app.versoreader.shared.core

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

/** A book in a library snapshot. */
data class BookItem(
    val id: String,
    val title: String,
    val authors: String,
    val series: String,
    val seriesIndex: String,
    val seriesNumber: String,
    val format: String,
    val coverKey: String?,
    val available: Boolean,
    /** Reading state from the core's rules; listings carry the book's saved state. */
    val status: BookStatus = BookStatus.Unread,
    /** Progress in basis points (0..10000), from the book's saved state in listings. */
    val progress: Int = 0,
    /** True for an original read in place from a chosen folder; false for Verso's own copy. */
    val linked: Boolean = false,
    /** True when pinned to Home, from the book's saved state in listings and details. */
    val pinned: Boolean = false,
    /** True when hidden from Home, from the book's saved state in listings and details. */
    val hidden: Boolean = false,
    /** What an audiobook or a readaloud has on top; null for other books. */
    val audio: BookAudio? = null,
    /** The Storyteller book and edition this file came from; null for other books. */
    val storyteller: BookStoryteller? = null,
)

/** Which Storyteller server book and edition a library book came from. */
data class BookStoryteller(
    val serverId: String,
    val bookUuid: String,
    val edition: StorytellerEdition,
)

/** Which kind of book has audio: an audiobook, or an EPUB that narrates its text. */
enum class AudioKind { Audiobook, Readaloud }

/** Two colors of a cover (`0xRRGGBB`), for a player themed by it. */
data class CoverColors(val dominant: Int, val muted: Int)

/** The audio facts of a book in a list. */
data class BookAudio(
    val kind: AudioKind,
    /** A name from the file, shown as authors are; empty when unknown. */
    val narrator: String = "",
    /** 0 when unknown. */
    val durationMs: Long = 0,
    /** The cover's thumbnails are square. */
    val squareCover: Boolean = false,
    /** Null until the cover was drawn in color, and without art. */
    val colors: CoverColors? = null,
    /** The time still to play from the saved audio place; null when the core can't tell. */
    val timeLeftMs: Long? = null,
    /** A folder of audio files as one book; a linked one can't be moved or deleted, nor can its folders. */
    val folder: Boolean = false,
)

/** How the library orders books, matching the core's sort orders. */
enum class LibrarySort { Title, Author, Series, RecentlyRead, RecentlyAdded }

/** How a view orders its top-level groups; Status is fixed and Folders follow the book sort. */
enum class LibraryGroupSort { Name, RecentlyRead, RecentlyAdded, MostBooks }

/** Which library tab is shown. */
enum class LibraryBrowse { AllBooks, Folders, Authors, Series, Genres, Status, Collections }

/** Which caller a listing belongs to, so the queries of one don't cancel another's. */
enum class LibraryQuerySource { Library, Home, Files, Player }

/** One sample book for a group's mosaic or stack preview. */
data class LibraryGroupCover(
    /** The book's cover key when its art is ready; null shows the shared placeholder. */
    val coverKey: String?,
    val title: String,
    /** The cover's thumbnails are square. */
    val square: Boolean = false,
)

/** One folder, author, series, genre, status or collection group. */
data class LibraryGroup(
    val key: String,
    /** Empty for Unknown author and Standalones, which the UI words. */
    val name: String,
    val bookCount: Int,
    /** Up to three sample books for mosaic and stack previews, those whose file has cover art first. */
    val covers: List<LibraryGroupCover> = emptyList(),
    /** Folders: true for an original folder in a chosen folder; false for a copy or other group. */
    val linked: Boolean = false,
)

/** Which kind of book the Library shows. A readaloud is both, so every filter shows it. */
enum class LibraryMediaFilter { All, Books, Audiobooks }

/** A library query: search text, sort orders, tab and current path. */
data class LibraryQuery(
    val query: String = "",
    val sort: LibrarySort = LibrarySort.Title,
    val groupSort: LibraryGroupSort = LibraryGroupSort.Name,
    val browse: LibraryBrowse = LibraryBrowse.AllBooks,
    /** Folders: the open folder path, or null at the top. */
    val folder: String? = null,
    /** Group tabs: the open group key, or null at the top. */
    val group: String? = null,
    /** Authors and Genres: the open series sub-folder key. */
    val series: String? = null,
    /** The kind of book shown; Home and the file manager keep all. */
    val media: LibraryMediaFilter = LibraryMediaFilter.All,
)

/** The ordered books and groups returned for one [LibraryQuery]. */
data class LibraryListing(
    val books: List<BookItem>,
    val groups: List<LibraryGroup>,
    /** Books stay in series order rather than the chosen book sort. */
    val seriesOrder: Boolean = false,
    /** Folders: the open folder key, including a single chosen root shown at the top. */
    val folder: String? = null,
)

/** A book's reading status, from the core's rules. */
enum class BookStatus { Reading, Unread, Finished, DidNotFinish }

/** One Library group that holds a book, with its group key and display name. */
data class BookLink(
    val key: String,
    val name: String,
)

/** A book's folder in the Folders tab: its display route and the tab's path segments. */
data class BookFolder(
    /** Empty for a book at the top level of a single library root. */
    val name: String,
    val segments: List<BookLink> = emptyList(),
)

/** A book's details and reading state for the details screen. */
data class BookDetails(
    val book: BookItem,
    val status: BookStatus,
    /** Progress in basis points (0..10000). */
    val progress: Int,
    val lastOpened: Long,
    val finished: Boolean,
    val pinned: Boolean = false,
    val hidden: Boolean = false,
    /** The synopsis read from the book file, when it has one. */
    val synopsis: String? = null,
    /** Saved highlights and bookmarks in the book's manifest; 0 when it has none. */
    val annotations: Int = 0,
    /** Author groups that hold the book; empty for Unknown author. */
    val authors: List<BookLink> = emptyList(),
    /** The series group that holds the book, when it has a series. */
    val series: BookLink? = null,
    /** Genre groups that hold the book. */
    val genres: List<BookLink> = emptyList(),
    /** The book's folder in the Folders tab. */
    val folder: BookFolder? = null,
    val fileName: String = "",
    val fileSize: Long = 0,
    /** The language tag from the book's metadata, empty when absent. */
    val language: String = "",
    /** The local day the book was added (YYYY-MM-DD), empty when unknown. */
    val addedDay: String = "",
)

/** Which rule chose the next book the finish screen offers. */
enum class NextBookKind {
    /** A higher series number of the same author, anywhere in the library. */
    Series,

    /** An unread book in the finished book's folder. */
    Folder,
}

/** What follows a finished book, for the finish screen. */
data class NextBook(
    /** The book to offer, with its saved reading state; null when nothing is left. */
    val book: BookItem?,
    /** Which rule chose [book]; null when there is no book. */
    val kind: NextBookKind?,
    /** The finished book was the last numbered volume of its series in the library. */
    val ended: Boolean,
    /** The finished book's series name, for the "last book" line; empty when it has none. */
    val series: String,
    /** The display name of the folder the offer came from; empty at a single root. */
    val folder: String,
)

/** The library's current index content. */
data class LibrarySnapshot(
    val revision: Long,
    val partial: Boolean,
    val cached: Boolean,
    val books: List<BookItem>,
)

/** A book on Home with its reading progress and shared menu state. */
data class HomeBook(
    val book: BookItem,
    /** Progress in basis points (0..10000). */
    val progress: Int,
    val lastOpened: Long,
    val pinned: Boolean = false,
    /** Finished and not being re-read. */
    val finished: Boolean = false,
    /** Opened or has a reading place; false for an unopened book offered to start. */
    val started: Boolean = true,
)

/** The parts of Home the phone shows. */
data class HomeSnapshot(
    /** The most recently read book, or an unopened book to start, if any. */
    val current: HomeBook? = null,
    /** Books under the current one, pins first then recent, at most three, never repeating it. */
    val others: List<HomeBook> = emptyList(),
)

/** One edit of a user collection. */
enum class CollectionAction { Create, Rename, Delete, AddBooks, RemoveBooks, Undo }

/** Why a collection edit or query didn't happen. */
sealed interface CollectionError {
    data object InvalidName : CollectionError
    data object DuplicateName : CollectionError
    data object NotFound : CollectionError
    data object TooManyCollections : CollectionError
    data object TooManyBooks : CollectionError
    data class Failed(val message: String) : CollectionError
}

/** The result of a collection list query; [Failed] carries why it couldn't be read. */
sealed interface CollectionResult<out T> {
    data class Loaded<T>(val value: T) : CollectionResult<T>
    data class Failed(val error: CollectionError) : CollectionResult<Nothing>
}

/** A collection as the phone lists it. */
data class CollectionSummary(
    val id: String,
    val name: String,
    val availableCount: Int,
    /** Up to four ready cover keys, in collection order. */
    val coverKeys: List<String>,
)

/** What one collection edit or its Undo changed. */
data class CollectionChange(
    val action: CollectionAction,
    /** The created, changed or deleted collection. */
    val id: String,
    /** The resulting name of a create or rename. */
    val name: String?,
    /** Book ids whose membership actually changed. */
    val books: List<String>,
    /** The touched collections that still exist, with fresh counts and covers. */
    val collections: List<CollectionSummary>,
)

/** How an accepted collection edit or its Undo ended. */
data class CollectionEditResult(
    /** What it saved; null when it failed, or when an Undo wasn't for the latest edit any more. */
    val change: CollectionChange? = null,
    /** Without an answer, as when the library's thread died, the edit may be saved all the same. */
    val error: CollectionError? = null,
    /** Takes [change] back through [Library.undoCollectionEdit]; null when there is nothing to. */
    val undo: Long? = null,
)

/** How an accepted delete ended. */
data class DeleteResult(
    /** The deleted books, also when others failed. */
    val removed: List<String> = emptyList(),
    /** What went wrong. Without an answer, more than [removed] may be deleted. */
    val errors: List<String> = emptyList(),
)

/** Which size cap an import hit. */
enum class SizeLimit {
    Markdown,
    Fb2OrText,
    EpubOrAudio,
    Comic,
    Book,
}

/** Which limit of the audio files in chosen folders left some out. */
enum class AudioLimit {
    Files,
    Names,
}

/** Why a book import didn't land in the library. */
sealed interface ImportError {
    data object InvalidName : ImportError
    data object UnsupportedFormat : ImportError
    data object NameTooLong : ImportError
    data class InvalidBook(val detail: String) : ImportError
    data class TooLarge(val limit: SizeLimit) : ImportError
    data object HiddenText : ImportError

    /** DRM-protected audio. */
    data object Drm : ImportError

    /** A video where audio was expected. */
    data object Video : ImportError

    /** Told once for all that a limit left out, with the first one's name and no document. */
    data class AudioLeftOut(val limit: AudioLimit) : ImportError
    data class Duplicate(val bookId: String) : ImportError
    data object NoSpace : ImportError
    data class Io(val detail: String) : ImportError
    data object WorkerGone : ImportError
}

/** The result of importing one file through the core. */
sealed interface ImportResult {
    data class Imported(val book: BookItem) : ImportResult
    data class Failed(val error: ImportError) : ImportResult
}

/** Events returned by the library's drain on the bridge dispatcher. */
sealed interface LibraryEvent {
    data class Snapshot(val snapshot: LibrarySnapshot) : LibraryEvent
    data class Home(val home: HomeSnapshot) : LibraryEvent
    /** A book action or its Undo ended: some of its books may show an old status, pin or place on Home. */
    data object BooksEdited : LibraryEvent
    /** A delete ended: some of its books may be gone. */
    data object BooksDeleted : LibraryEvent
    /** A collection edit or its Undo ended: names and contents may be old. */
    data object CollectionsEdited : LibraryEvent
}

/** Who asks for a book's details. */
enum class DetailsConsumer {
    Library,
    Import,
    Reader,
}

/** Gets the file of a pressed book ready, in case the press becomes a tap that opens it. */
interface BookPresses {
    /**
     * A finger went down on [bookId]: starts opening its file if that is safe to do early. Never
     * waits. Returns the press's number. The file closes by itself unless the reader soon opens it.
     */
    fun openEarly(bookId: String): Long

    /** [press] became something else than a tap. Changes nothing once the reader has the file. */
    fun cancelEarly(press: Long)
}

/**
 * The library: what it holds, its listings and details, covers, imports, deletes and collections.
 * Chosen folders are [LinkedFolders]; status, pin and Home actions are [BookActions].
 */
interface Library : BookPresses {
    /** The latest library snapshot, updated by drained events. */
    val librarySnapshot: StateFlow<LibrarySnapshot?>

    /** The latest Home summary (Continue reading), updated by drained events. */
    val homeSnapshot: StateFlow<HomeSnapshot?>

    /** Home and finished changes. Repeated invalidations of one kind can coalesce. */
    val libraryEvents: Flow<LibraryEvent>

    /** Asks the library worker to scan the library roots again. */
    fun rescan()

    /** Reads a cached cover PNG off the bridge thread; null when unavailable. */
    suspend fun requestCover(key: String, small: Boolean): ByteArray?

    /**
     * The player's cover of [bookId] as a PNG, made on first use: `576 × 576`
     * for a square one, else `576 × 864`. Null for a book without art.
     */
    suspend fun requestPlayerCover(bookId: String): ByteArray?

    /**
     * Filters, sorts and groups the library on the bridge; null if not ready.
     * A newer request with the same [source] supersedes an older one, while Home
     * and Library queries stay independent. One lost with the library's thread is asked once more.
     */
    suspend fun libraryListing(
        query: LibraryQuery,
        source: LibraryQuerySource = LibraryQuerySource.Library,
    ): LibraryListing?

    /** Resolves every available book in a tab/folder/group/series scope, recursively. */
    suspend fun scopeBooks(query: LibraryQuery): List<BookItem>?

    /**
     * The next book to offer after [bookId] was finished, answered by the library worker
     * with the books' current reading states; null when the library isn't ready. A newer
     * request supersedes an older one.
     */
    suspend fun nextBook(bookId: String): NextBook?

    /**
     * Reads a book's details and reading state; null if it failed. A newer request
     * supersedes an older one of the same [consumer] only, which gets null.
     */
    suspend fun bookDetails(id: String, consumer: DetailsConsumer): BookDetails?

    /**
     * Deletes books by id and returns once they are gone or it failed; null means it was refused
     * and changes nothing. A caller that leaves after the request went out doesn't stop it. Other
     * screens hear [LibraryEvent.BooksDeleted].
     */
    suspend fun deleteBooks(ids: List<String>): DeleteResult?

    /** Lists user collections with current available counts and ready cover keys, or why it failed. */
    suspend fun collections(): CollectionResult<List<CollectionSummary>>

    /** The collections that contain every one of [bookIds], in saved order, or why it failed. */
    suspend fun collectionsHolding(bookIds: List<String>): CollectionResult<List<String>>

    /**
     * Creates a collection with [bookIds] as one durable edit. This and the edits below return once
     * the edit is saved or failed; null means it was refused and changes nothing. A caller that
     * leaves after the request went out doesn't stop it. Other screens hear
     * [LibraryEvent.CollectionsEdited].
     */
    suspend fun createCollection(name: String, bookIds: List<String>): CollectionEditResult?

    /** Renames the collection [id]. */
    suspend fun renameCollection(id: String, name: String): CollectionEditResult?

    /** Deletes the collection [id]; its books stay on disk. */
    suspend fun deleteCollection(id: String): CollectionEditResult?

    /** Adds [bookIds] to the collection [id]. */
    suspend fun addToCollection(id: String, bookIds: List<String>): CollectionEditResult?

    /** Removes [bookIds] from the collection [id]. */
    suspend fun removeFromCollection(id: String, bookIds: List<String>): CollectionEditResult?

    /** Takes back the edit with this [CollectionEditResult.undo]; does nothing when a newer one is latest. */
    suspend fun undoCollectionEdit(undo: Long): CollectionEditResult?

    /**
     * Imports a file descriptor opened by the platform importer, suspending
     * until the core answers. The descriptor belongs to the core once this is
     * called, even on failure.
     */
    suspend fun importBook(fd: Int, displayName: String, mimeType: String?): ImportResult
}
