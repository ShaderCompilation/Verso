package app.versoreader.shared.core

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

    /** The installed dictionaries, their groups, the packs to download and word lookup. */
    val dictionaries: Dictionaries

    val stats: Stats

    /** The saved DeepL key's plan; null until reading the saved secrets was tried. */
    val deepLKey: StateFlow<SavedDeepLKey?>

    /** Checks a typed DeepL key and saves it in place of the old one. */
    suspend fun setDeepLKey(key: String): DeepLKeyResult

    /** Removes the saved DeepL key; false when that failed and the key stays. */
    suspend fun removeDeepLKey(): Boolean

    /** The books: listings, details, covers, imports, deletes and collections. */
    val library: Library

    /** The saved highlights and bookmarks of every book. */
    val notes: Notes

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
