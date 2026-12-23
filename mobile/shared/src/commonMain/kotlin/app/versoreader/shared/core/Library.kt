package app.versoreader.shared.core

import kotlinx.coroutines.flow.SharedFlow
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
)

/** How the library orders books, matching the core's sort orders. */
enum class LibrarySort { Title, Author, Series, RecentlyRead, RecentlyAdded }

/** How a view orders its top-level groups; Status is fixed and Folders follow the book sort. */
enum class LibraryGroupSort { Name, RecentlyRead, RecentlyAdded, MostBooks }

/** Which library tab is shown. */
enum class LibraryBrowse { AllBooks, Folders, Authors, Series, Genres, Status, Collections }

/** Which caller a listing belongs to, so Home, Library and file manager queries don't cancel each other. */
enum class LibraryQuerySource { Library, Home, Files }

/** One sample book for a group's mosaic or stack preview. */
data class LibraryGroupCover(
    /** The book's cover key when its art is ready; null shows the shared placeholder. */
    val coverKey: String?,
    val title: String,
)

/** One folder, author, series, genre, status or collection group. */
data class LibraryGroup(
    val key: String,
    /** Empty for Unknown author and Standalones, which the UI words. */
    val name: String,
    val bookCount: Int,
    /** Up to four sample books for mosaic and stack previews, those whose file has cover art first. */
    val covers: List<LibraryGroupCover> = emptyList(),
    /** Folders: true for an original folder in a chosen folder; false for a copy or other group. */
    val linked: Boolean = false,
)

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

/** One edit of a user collection, for the event that reports it. */
enum class CollectionAction { Create, Rename, Delete, AddBooks, RemoveBooks, MoveBooks, Undo }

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
    /** The created, changed or deleted collection; for a move, the source. */
    val id: String,
    /** The destination collection of a move. */
    val otherId: String?,
    /** The resulting name of a create or rename. */
    val name: String?,
    /** Book ids whose membership actually changed. */
    val books: List<String>,
    /** The touched collections that still exist, with fresh counts and covers. */
    val collections: List<CollectionSummary>,
)

/** Scan/cover progress and errors. */
data class LibraryStatus(
    val scanning: Boolean,
    val working: Boolean,
    val errors: List<String>,
    val missing: List<String>,
    val rescan: Long,
)

/** Which size cap an import hit. */
enum class SizeLimit {
    Markdown,
    Fb2OrText,
    Book,
}

/** Why a book import didn't land in the library. */
sealed interface ImportError {
    data object InvalidName : ImportError
    data object UnsupportedFormat : ImportError
    data object NameTooLong : ImportError
    data class InvalidBook(val detail: String) : ImportError
    data class TooLarge(val limit: SizeLimit) : ImportError
    data object HiddenText : ImportError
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
    data class Status(val status: LibraryStatus) : LibraryEvent
    data class Home(val home: HomeSnapshot) : LibraryEvent
    data class Listing(val requestId: Long, val listing: LibraryListing) : LibraryEvent
    data class ScopeBooks(val requestId: Long, val books: List<BookItem>) : LibraryEvent
    data class Details(val requestId: Long, val details: BookDetails) : LibraryEvent
    data class Deleted(
        val requestId: Long,
        val deleted: Long,
        val removedBooks: List<String>,
        val errors: List<String>,
    ) : LibraryEvent
    /** A book action or its Undo ended: some of its books may show an old status, pin or place on Home. */
    data object BooksEdited : LibraryEvent
    /** A collection list reply; [error] when the file couldn't be read. */
    data class Collections(
        val requestId: Long,
        val collections: List<CollectionSummary>,
        val error: CollectionError?,
    ) : LibraryEvent
    /** Collections containing every requested book id. */
    data class CollectionsHolding(
        val requestId: Long,
        val ids: List<String>,
        val error: CollectionError?,
    ) : LibraryEvent
    /** One collection edit finished. */
    data class CollectionEdited(
        val requestId: Long,
        val change: CollectionChange?,
        val error: CollectionError?,
    ) : LibraryEvent
    /** The latest collection edit was undone. */
    data class CollectionUndo(
        val requestId: Long,
        val change: CollectionChange?,
        val error: CollectionError?,
    ) : LibraryEvent
    data class Contents(
        val requestId: Long,
        val books: Long,
        val folders: Long,
        val otherFiles: Long,
        val error: String?,
    ) : LibraryEvent
    /** A worker died with its unanswered requests; the others' go on. The next request starts it again. */
    data class WorkerGone(val worker: LibraryWorker) : LibraryEvent
}

/** The library's threads. */
enum class LibraryWorker {
    /** Listings, details, covers, Home, book actions, collections and Undo. */
    Job,

    /** Imports, linked folders and changes to original files. */
    Import,

    /** Scans and deletes. */
    Core,
}

/**
 * The library: what it holds, its listings and details, covers, imports, deletes and collections.
 * Chosen folders are [LinkedFolders]; status, pin and Home actions are [BookActions].
 */
interface Library {
    /** The latest library snapshot, updated by drained events. */
    val librarySnapshot: StateFlow<LibrarySnapshot?>

    /** The latest scan/cover status, updated by drained events. */
    val libraryStatus: StateFlow<LibraryStatus?>

    /** The latest Home summary (Continue reading), updated by drained events. */
    val homeSnapshot: StateFlow<HomeSnapshot?>

    /** Library events as they are drained (deletes, finished writes and worker loss). */
    val libraryEvents: SharedFlow<LibraryEvent>

    /** Asks the library worker to scan the library roots again. */
    fun rescan()

    /** Reads a cached cover PNG off the bridge thread; null when unavailable. */
    suspend fun requestCover(key: String, small: Boolean): ByteArray?

    /**
     * Filters, sorts and groups the library on the bridge; null if not ready.
     * A newer request with the same [source] supersedes an older one, while Home
     * and Library queries stay independent.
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

    /** Reads a book's reading state for the details screen; null if it failed. */
    suspend fun bookDetails(id: String): BookDetails?

    /** Deletes books by id through the library worker; returns the request id. */
    suspend fun deleteBooks(ids: List<String>): Long?

    /** Lists user collections with current available counts and ready cover keys, or why it failed. */
    suspend fun collections(): CollectionResult<List<CollectionSummary>>

    /** The collections that contain every one of [bookIds], in saved order, or why it failed. */
    suspend fun collectionsHolding(bookIds: List<String>): CollectionResult<List<String>>

    /** Creates a collection with [bookIds] as one durable edit; returns the request id. */
    suspend fun createCollection(name: String, bookIds: List<String>): Long?

    /** Renames the collection [id]; returns the request id. */
    suspend fun renameCollection(id: String, name: String): Long?

    /** Deletes the collection [id]; its books stay on disk; returns the request id. */
    suspend fun deleteCollection(id: String): Long?

    /** Adds [bookIds] to the collection [id]; returns the request id. */
    suspend fun addToCollection(id: String, bookIds: List<String>): Long?

    /** Removes [bookIds] from the collection [id]; returns the request id. */
    suspend fun removeFromCollection(id: String, bookIds: List<String>): Long?

    /** Moves [bookIds] from collection [fromId] to [toId]; returns the request id. */
    suspend fun moveToCollection(fromId: String, toId: String, bookIds: List<String>): Long?

    /** Undoes the collection edit request if still latest; returns the request id. */
    suspend fun undoCollectionAction(actionRequestId: Long): Long?

    /**
     * Imports a file descriptor opened by the platform importer, suspending
     * until the core answers. The descriptor belongs to the core once this is
     * called, even on failure.
     */
    suspend fun importBook(fd: Int, displayName: String, mimeType: String?): ImportResult
}
