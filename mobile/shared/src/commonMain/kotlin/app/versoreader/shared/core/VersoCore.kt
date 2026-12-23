package app.versoreader.shared.core

import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow

/** Interface text in one language, backed by Rust's Fluent Strings object. */
interface Strings {
    val code: String
    val name: String
    fun t(id: String): String
    fun fmt(id: String, args: Map<String, String>): String
    fun count(id: String, count: Long): String
}

/**
 * The app's view of the shared Rust core. commonMain sees these Kotlin types
 * only; androidMain maps the UniFFI objects onto them.
 */
interface VersoCore {
    /** Interface strings in the saved language; null until the app has opened. */
    val strings: StateFlow<Strings?>

    /** A short diagnostic when opening the core failed; null while loading or after it opened. */
    val openError: StateFlow<String?>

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

    /** The running or last scan of the chosen folders. */
    val linkedScan: StateFlow<LinkedScan>

    val dismissedUnreadable: DismissedUnreadable

    /** The folders books were linked from; empty until the library is ready. */
    suspend fun linkedFolders(): List<LinkedFolder>

    /** Saves a newly picked folder in the core at once, before its first scan batch. */
    suspend fun saveLinkedFolder(folder: LinkedFolder): Boolean

    /** The available linked book that shows the provider document, if any. */
    suspend fun linkedBook(authority: String, documentId: String): BookItem?

    /** Checks off the bridge dispatcher whether a matched linked book can open now. */
    suspend fun checkLinkedBook(bookId: String): LinkedBookCheck

    /** Lists the folders again and waits until the scan has finished. */
    suspend fun rescanLinkedFolders(folders: List<LinkedFolder>)

    /**
     * Scans [folders] for books, or every known one for null; a folder not known yet is added.
     * Its platform permission must be held already. Scans also start by themselves with the app,
     * and for the folder of a book that changed since it was listed; those pass [automatic].
     * With [retry], files refused before are read again.
     */
    fun scanLinkedFolders(
        folders: List<LinkedFolder>? = null,
        retry: Boolean = false,
        automatic: Boolean = false,
    )

    /** Stops scanning and reading what was found. The next scan or app start goes on. */
    fun stopLinkedScan()

    /**
     * Unlinks the chosen folder [uri] without touching its files. Its books leave the library;
     * their reading state, annotations and history stay and come back if it is linked again.
     * True once the core has saved the unlink.
     */
    suspend fun unlinkLinkedFolder(uri: String): Boolean

    /**
     * Creates an empty folder in a chosen folder. This and the operations below wait for the
     * library worker, which finishes even when the caller leaves; null when it wasn't asked.
     */
    suspend fun createLinkedFolder(parent: String, name: String): LinkedFileResult?

    /** Renames an original folder in a chosen folder. */
    suspend fun renameLinkedFolder(folder: String, name: String): LinkedFileResult?

    /** Moves original folders and linked books within one chosen folder. */
    suspend fun moveLinkedItems(items: List<LinkedFileTarget>, destination: String): LinkedFileResult?

    suspend fun previewLinkedDelete(items: List<LinkedFileTarget>): LinkedFileResult?
    suspend fun confirmLinkedDelete(confirmation: Long): LinkedFileResult?

    /** Undoes the last linked rename or move if still latest. */
    suspend fun undoLinkedFileAction(actionRequestId: Long): LinkedFileResult?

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

    /** Applies a shared status, pin or hide action to [ids]; returns the request id. */
    suspend fun applyBookAction(action: BookAction, ids: List<String>): Long?

    /** Undoes the action request, doing nothing if a newer action is latest; returns the request id. */
    suspend fun undoBookAction(actionRequestId: Long): Long?

    /**
     * Takes back a finish made in the reader, once its book is closed ([ReaderSession.undoFinish]
     * while it is open). Does nothing if the book's status changed since; returns the request id.
     */
    suspend fun undoFinish(undo: FinishUndo): Long?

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

    /** The saved phone settings, resolved and normalized; null if unavailable. */
    suspend fun settings(): PhoneSettings?

    /** Saves phone settings and returns the normalized result; null when it failed. */
    suspend fun updateSettings(settings: PhoneSettings): PhoneSettings?

    /** The engine's ranges, steps and fresh-install defaults for the phone's text settings. */
    suspend fun textSettingsLimits(): TextSettingsLimits?

    /** Ranges, steps and defaults for fixed-page (PDF and comic) controls. */
    suspend fun fixedPageLimits(): FixedPageLimits? = null

    /**
     * Resets the reading settings to the fresh-install defaults in one save:
     * Text, both reading papers, brightness, Page layout and the reader's turn
     * and screen choices. App appearance, language, library, sync and goal
     * settings stay, and so do a book's own choices. Null when it failed.
     */
    suspend fun resetReadingSettings(): ReadingReset?

    /** Undoes a reset: true when anything was restored. */
    suspend fun undoReadingReset(reset: ReadingReset): Boolean

    /** Every interface language compiled into the app, English first. */
    suspend fun interfaceLocales(): List<LocaleInfo>

    /** Resolves a language choice against the phone's languages without switching strings. */
    suspend fun resolveLanguage(choice: String, phoneLocales: List<String>): LanguageResolution

    /** Resolves a language choice and switches the app's strings live; returns the resolution. */
    suspend fun applyAppLanguage(choice: String, phoneLocales: List<String>): LanguageResolution

    /**
     * The registered book fonts for a book in [language] (null: no book open),
     * sorted, with each face's file and index; asks the book thread to load
     * fonts when needed.
     */
    suspend fun availableFonts(language: String? = null): List<BookFont>

    /** Lookup results as they are drained: progressive replies, then the complete one. */
    val lookupResults: SharedFlow<LookupResult>

    /**
     * Starts a lookup of [text] in the dictionaries for the open book's
     * language (Rust passes the language the reader resolved, detection
     * included, when it prepared the book); a newer lookup replaces the older. Returns its request id, or
     * null when the dictionaries aren't available. With [selected], the text is
     * the word held in the open book, and a longer phrase around it wins.
     */
    suspend fun lookupWord(text: String, selected: Boolean = false): Long?

    /** Shows another matching dictionary's definition for the latest lookup. */
    suspend fun showLookupDictionary(dictionaryId: String)

    /** The lookup card closed: the core forgets the lookup and frees its memory. */
    suspend fun cancelLookup()

    /** Notes events as they are drained; a newer query of a kind supersedes an older one. */
    val notesEvents: SharedFlow<NotesEvent>

    /**
     * Starts listing the entries [query] asks for, sorted; the first [limit] (at most
     * [NOTES_PAGE]) arrive as [NotesEvent.Entries]. Returns the request id, or null when
     * Notes isn't available. A newer entries query replaces the older one and its pages.
     */
    suspend fun requestNotesEntries(query: NotesQuery, limit: Int = NOTES_PAGE): Long?

    /**
     * Starts loading entries [offset]… of list [list]; null when Notes isn't available.
     * [NotesEvent.ListGone] arrives when the list isn't kept any more.
     */
    suspend fun requestNotesEntriesPage(list: Long, offset: Int, limit: Int = NOTES_PAGE): Long?

    /** Starts listing the books with entries matching [text], with their counts. */
    suspend fun requestNotesBooks(text: String, sort: NotesBookSort, limit: Int = NOTES_PAGE): Long?

    /** Starts loading books [offset]… of list [list], like [requestNotesEntriesPage]. */
    suspend fun requestNotesBooksPage(list: Long, offset: Int, limit: Int = NOTES_PAGE): Long?

    /**
     * Starts formatting the entries [query] asks for as an export; the reply arrives as
     * [NotesEvent.Exported]. Null when Notes isn't available. A newer export replaces the older
     * one and its reply.
     */
    suspend fun requestNotesExport(query: NotesQuery, format: NotesExportFormat): Long?

    /** Replaces entry [id]'s note in book [key] (null or blank removes it); null when unavailable. */
    suspend fun setNoteNote(key: String, id: String, note: String?): Long?

    /** Restyles highlight [id] in book [key]; null when unavailable. */
    suspend fun setNoteStyle(key: String, id: String, style: HighlightStyle, color: HighlightColor): Long?

    /** Removes entry [id] from book [key]; null when unavailable. */
    suspend fun removeNote(key: String, id: String): Long?

    /** Counts saves of highlights and bookmarks in any book; null when Notes isn't available. */
    suspend fun noteSaves(): Long?

    /** The latest pack catalog, installed packs, dictionaries and jobs; null until the dictionaries start. */
    val packs: StateFlow<PacksSnapshot?>

    /** Why changing a dictionary's setting failed, as drained. */
    val dictionaryFailures: SharedFlow<DictionaryManageError>

    /**
     * Starts the dictionary object if needed and loads the pack catalog (the saved one first,
     * then a fresh one) and the installed dictionaries.
     */
    suspend fun refreshPacks()

    /** Downloads and installs (or updates) pack [id]; the core refuses it on a low [battery]. */
    suspend fun installPack(id: String, battery: BatteryReading)

    /** Stops pack [id]'s queued or running job. */
    suspend fun cancelPack(id: String)

    /**
     * Removes installed pack [id], keeping its files for an Undo until the next removal or a
     * restart; its dictionaries keep their places in the groups. Undo with [undoRemovePack].
     */
    suspend fun removePack(id: String)

    /** Puts a removed pack [id] back, files, record and place in the order included. */
    suspend fun undoRemovePack(id: String)

    /** Deletes a removed pack [id]'s kept files now; its Undo offer has gone. */
    suspend fun discardRemovedPack(id: String)

    /** Turns one installed dictionary on or off. */
    suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean)

    /** Moves one installed dictionary to [position] in the main list. */
    suspend fun moveDictionary(dictionaryId: String, position: Int)

    /** Creates a group named [name]; it follows the main list until customized. Returns its id. */
    suspend fun createDictionarySet(name: String): String?

    /** Renames group [id]. */
    suspend fun renameDictionarySet(id: String, name: String)

    /** Deletes group [id]; the main list can't be deleted. */
    suspend fun deleteDictionarySet(id: String)

    /** Every language a group can be for, by name. */
    suspend fun dictionaryLanguages(): List<DictionaryLanguage>

    /** Adds or removes one of group [id]'s languages; adding takes it from any group that had it. */
    suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean)

    /** Includes or excludes one dictionary in a group; excluding keeps its place. */
    suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean)

    /** Moves one dictionary inside a group; the group keeps its own order from then on. */
    suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int)

    /** The group follows the main list's order again. */
    suspend fun resetDictionarySetOrder(setId: String)

    /** Stats results as they are drained; a newer request of a kind supersedes an older one. */
    val statsEvents: SharedFlow<StatsEvent>

    /**
     * Starts loading the overview of the period `periodsBack` before the current one of [span]
     * (0 is the current one). Returns the request id, or null when stats aren't available.
     */
    suspend fun requestStatsOverview(span: StatsSpan, periodsBack: Int): Long?

    /**
     * Starts loading the overview of the period of [span] holding [day] ("YYYY-MM-DD"),
     * for stepping and for drilling into a chart bar. Returns the request id, or null.
     */
    suspend fun requestStatsOverviewOf(span: StatsSpan, day: String): Long?

    /** Starts loading every book's statistics line; returns the request id, or null when stats aren't available. */
    suspend fun requestStatsBooks(): Long?

    /** Starts loading one book's reading and its reads; returns the request id, or null when stats aren't available. */
    suspend fun requestStatsBook(bookId: String): Long?

    /**
     * Starts loading the month or year of [day] ("YYYY-MM-DD"), one book's reading when [bookId]
     * is set; returns the request id, or null when stats aren't available.
     */
    suspend fun requestStatsCalendar(kind: StatsCalendarKind, day: String, bookId: String?): Long?

    /**
     * Starts loading what [day] ("YYYY-MM-DD") read, one book's when [bookId] is set;
     * returns the request id, or null when stats aren't available.
     */
    suspend fun requestStatsDay(day: String, bookId: String?): Long?

    /** Starts loading the book's current read (or its last finished one); returns the request id, or null. */
    suspend fun requestStatsThisRead(bookId: String): Long?

    /** Resets the reading statistics of one book, or of every book when [bookId] is null; returns the request id, or null. */
    suspend fun resetStats(bookId: String?): Long?

    /** Starts loading Home's weekly statistics card; returns the request id, or null when stats aren't available. */
    suspend fun requestStatsHome(): Long?

    /** The saved daily goal; null when reading it failed. */
    suspend fun statsGoal(): StatsGoal?

    /** Saves the daily goal (the core caps it) and returns it as saved; null when saving failed. */
    suspend fun setStatsGoal(goal: StatsGoal): StatsGoal?

    /** The saved DeepL key's plan; null until reading the saved secrets was tried. */
    val deepLKey: StateFlow<SavedDeepLKey?>

    /** Checks a typed DeepL key and saves it in place of the old one. */
    suspend fun setDeepLKey(key: String): DeepLKeyResult

    /** Removes the saved DeepL key; false when that failed and the key stays. */
    suspend fun removeDeepLKey(): Boolean

    /** Wikipedia and translation. */
    val online: OnlineLookups

    /** Progress sync's setup and requests. */
    val sync: ProgressSync

    /** The one open reader session; null until a book opens and once it ended. */
    val reader: StateFlow<ReaderSession?>

    /**
     * Opens a book for reading. One book is open at a time; the next can open
     * once [ReaderSession.close] has answered or the session ended.
     */
    suspend fun openReader(bookId: String, screen: ReaderScreen, appDark: Boolean = false): OpenReaderResult
}

/** A registered book font: its family name and the face to load for it. */
data class BookFont(
    val name: String,
    /** The font file, or null when the engine reports a face without a file. */
    val file: String? = null,
    /** Face index in a .ttc collection; 0 for a single-face file. */
    val index: Int = 0,
)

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

/** A shared book menu action, applied by the same rules on Home, Library and search. */
enum class BookAction {
    MarkFinished, MarkUnfinished, MarkDidNotFinish, Pin, Unpin, HideFromHome, ShowOnHome,
}

/** Why a shared book action or its Undo didn't apply. */
sealed interface BookActionError {
    /** All three pins are already used. */
    data object PinLimit : BookActionError
    data class Failed(val message: String) : BookActionError
}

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

/** One original folder or linked book selected for a linked file operation. */
sealed interface LinkedFileTarget {
    /** A folder's library path below its chosen folder, never the root itself. */
    data class Folder(val path: String) : LinkedFileTarget
    /** A linked book's library id. */
    data class Book(val id: String) : LinkedFileTarget
}

/** Why a linked file operation, an item in it or its Undo didn't apply. */
sealed interface LinkedFileError {
    data object NotLinked : LinkedFileError
    data object InvalidName : LinkedFileError
    data object RootProtected : LinkedFileError
    data object AlreadyExists : LinkedFileError
    data object AlreadyHere : LinkedFileError
    data object Unsupported : LinkedFileError
    data object InsideItself : LinkedFileError
    data object NotFound : LinkedFileError
    data object Access : LinkedFileError
    data object Unverifiable : LinkedFileError
    data object Stale : LinkedFileError
    data class Failed(val message: String) : LinkedFileError
}

/** One item that failed in a batch. */
data class LinkedFileFailure(val target: LinkedFileTarget, val error: LinkedFileError)

/** The reply to one operation on originals, or to its Undo. */
data class LinkedFileResult(val requestId: Long, val change: LinkedFileChange?, val error: LinkedFileError?)

/** Where one item started and where it actually ended up. */
data class LinkedFileEdit(val target: LinkedFileTarget, val result: LinkedFileTarget)

/** A null confirmation means the selection cannot be deleted safely. */
data class LinkedDeletePreview(val books: Int, val folders: Int, val confirmation: Long?)

/** What a linked file operation actually changed. */
data class LinkedFileChange(
    val preview: LinkedDeletePreview?,
    val deletedIds: List<String>,
    val edits: List<LinkedFileEdit>,
    val failures: List<LinkedFileFailure>,
    /** The operation's request id while Undo is available for it. */
    val undo: Long?,
)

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
    data class Action(
        val requestId: Long,
        val action: BookAction,
        val changed: List<String>,
        val error: BookActionError?,
    ) : LibraryEvent
    data class Undo(
        val requestId: Long,
        val changed: List<String>,
        val error: BookActionError?,
    ) : LibraryEvent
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
