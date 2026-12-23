package app.versoreader.shared.test

import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LocaleInfo
import app.versoreader.shared.core.LanguageResolution
import app.versoreader.shared.core.OpenReaderResult
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.VersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow

/** In-memory [VersoCore] for common view-model tests. */
class FakeVersoCore : VersoCore {
    override val strings = MutableStateFlow<Strings?>(null)
    override val openError = MutableStateFlow<String?>(null)

    var fonts: List<BookFont> = listOf(BookFont("Literata"), BookFont("Noto Serif"))

    override suspend fun availableFonts(language: String?): List<BookFont> = fonts

    /** Interface languages this fake build ships; tests can add fixture ones. */
    var locales: List<LocaleInfo> = listOf(LocaleInfo("en", "English"))
    val appliedLanguages = mutableListOf<String>()

    private fun resolveIn(choice: String, phoneLocales: List<String>): LanguageResolution {
        fun find(tag: String): LocaleInfo? {
            val trimmed = tag.trim()
            if (trimmed.isEmpty()) return null
            val base = trimmed.split('-', '_').first()
            return locales.firstOrNull { it.code.equals(trimmed, ignoreCase = true) }
                ?: locales.firstOrNull { it.code.equals(base, ignoreCase = true) }
        }
        fun matched(locale: LocaleInfo) = LanguageResolution(locale.code, locale.name, matched = true)
        val english = locales.firstOrNull { it.code == "en" } ?: LocaleInfo("en", "English")
        val trimmed = choice.trim()
        if (trimmed.isEmpty() || trimmed.equals("phone", ignoreCase = true)) {
            for (tag in phoneLocales) find(tag)?.let { return matched(it) }
            return LanguageResolution(english.code, english.name, matched = false)
        }
        return find(trimmed)?.let(::matched)
            ?: LanguageResolution(english.code, english.name, matched = false)
    }

    override suspend fun interfaceLocales(): List<LocaleInfo> = locales

    override suspend fun resolveLanguage(choice: String, phoneLocales: List<String>): LanguageResolution =
        resolveIn(choice, phoneLocales)

    override suspend fun applyAppLanguage(choice: String, phoneLocales: List<String>): LanguageResolution {
        val resolution = resolveIn(choice, phoneLocales)
        appliedLanguages += resolution.code
        return resolution
    }

    override val settings = FakeSettings()
    override val credentials = FakeCredentials()
    override val dictionaries = FakeDictionaries()
    override val stats = FakeStats()
    override val library = FakeLibrary()
    override val notes = FakeNotes()
    override val linked = FakeLinkedFolders()
    override val bookActions = FakeBookActions { library.libraryEvents.tryEmit(LibraryEvent.BooksEdited) }
    override val online = FakeOnlineLookups()
    override val sync = FakeProgressSync()

    /** The session [openReader] opened last; null once it ended. */
    override val reader = MutableStateFlow<ReaderSession?>(null)

    /** While set, [openReader] waits for it before creating the session. */
    var openGate: CompletableDeferred<Unit>? = null

    /** When set, [openReader] answers this instead of opening a session. */
    var openReaderResult: OpenReaderResult? = null

    override suspend fun openReader(bookId: String, screen: ReaderScreen, appDark: Boolean): OpenReaderResult {
        openGate?.await()
        openReaderResult?.let { return it }
        (reader.value as? FakeReaderSession)?.takeIf { !it.closed }?.let {
            return OpenReaderResult.AlreadyOpen(it.bookId)
        }
        var opened: FakeReaderSession? = null
        val session = FakeReaderSession(bookId) {
            if (reader.value === opened) reader.value = null
        }.apply {
            openedAppDark = appDark
        }
        opened = session
        reader.value = session
        return OpenReaderResult.Opened(session)
    }
}
