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

    /** The books: listings, details, covers, imports, deletes and collections. */
    val library: Library

    /** The chosen folders whose books are read in place. */
    val linked: LinkedFolders

    /** Status, pin and Home actions on books, with their Undo. */
    val bookActions: BookActions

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
