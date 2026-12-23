package app.versoreader.shared.test

import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BarItem
import app.versoreader.shared.core.BarSettings
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.DeepLKeyResult
import app.versoreader.shared.core.DeepLTier
import app.versoreader.shared.core.SavedDeepLKey
import app.versoreader.shared.core.FixedPageLimits
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LocaleInfo
import app.versoreader.shared.core.LanguageResolution
import app.versoreader.shared.core.OpenReaderResult
import app.versoreader.shared.core.PageLayoutSettings
import app.versoreader.shared.core.PageNumberSource
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ProgressLineMode
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.ReadingReset
import app.versoreader.shared.core.ReadingSettings
import app.versoreader.shared.core.SettingLimits
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextAlignment
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.TypographySettings
import app.versoreader.shared.core.VersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow

/** In-memory [VersoCore] for common view-model tests. */
class FakeVersoCore : VersoCore {
    override val strings = MutableStateFlow<Strings?>(null)
    override val openError = MutableStateFlow<String?>(null)

    /** The current settings returned by [settings] and replaced by [updateSettings]. */
    var phoneSettings: PhoneSettings = defaultPhoneSettings()
    val settingsUpdates = mutableListOf<PhoneSettings>()
    /** Counts resets, so an older Undo does nothing (as in Rust). */
    private var resetSequence = 0L
    /** Holds settings saves open until completed, for in-flight edit tests. */
    var settingsUpdateGate: CompletableDeferred<Unit>? = null
    var fonts: List<BookFont> = listOf(BookFont("Literata"), BookFont("Noto Serif"))

    var settingsUnreadable = false

    override suspend fun settings(): PhoneSettings? = phoneSettings.takeUnless { settingsUnreadable }

    override suspend fun updateSettings(settings: PhoneSettings): PhoneSettings? {
        settingsUpdates += settings
        phoneSettings = settings
        settingsUpdateGate?.await()
        return settings
    }

    /** The engine's ranges, steps and defaults; tests can replace them. */
    var textLimits: TextSettingsLimits = TextSettingsLimits(
        size = SettingLimits(min = 6, max = 48, step = 1, coarseFrom = 24, coarseStep = 2, default = 10),
        weight = SettingLimits(min = 300, max = 700, step = 25, coarseFrom = 700, coarseStep = 25, default = 400),
        lineSpacing = SettingLimits(min = 90, max = 200, step = 5, coarseFrom = 200, coarseStep = 5, default = 120),
        wordSpacing = SettingLimits(min = 50, max = 200, step = 10, coarseFrom = 200, coarseStep = 10, default = 100),
        paragraphSpacing = SettingLimits(min = 20, max = 200, step = 10, coarseFrom = 200, coarseStep = 10, default = 60),
        brightness = SettingLimits(min = 25, max = 100, step = 1, coarseFrom = 100, coarseStep = 1, default = 100),
        defaultFont = "Literata",
    )

    override suspend fun textSettingsLimits(): TextSettingsLimits? = textLimits

    override suspend fun fixedPageLimits(): FixedPageLimits = FixedPageLimits(
        trim = SettingLimits(min = 0, max = 24, step = 1, coarseFrom = 0, coarseStep = 1, default = 4),
        contrast = SettingLimits(min = 60, max = 180, step = 1, coarseFrom = 0, coarseStep = 1, default = 100),
        zoom = SettingLimits(min = 100, max = 500, step = 1, coarseFrom = 100, coarseStep = 1, default = 180),
    )

    /** Resets like Rust: everything the reset covers goes back to the fresh install's. */
    override suspend fun resetReadingSettings(): ReadingReset? {
        val before = phoneSettings
        val defaults = defaultPhoneSettings()
        resetSequence += 1
        val reset = ReadingReset(id = resetSequence, before = before.readingSettings())
        phoneSettings = before.copy(
            typography = defaults.typography,
            pageLayout = defaults.pageLayout,
            theme = defaults.theme,
            themeDark = defaults.themeDark,
            brightness = defaults.brightness,
            tapZones = defaults.tapZones,
            bookmarkCorner = defaults.bookmarkCorner,
            pageAnimation = defaults.pageAnimation,
            rotation = defaults.rotation,
            keepScreenOn = defaults.keepScreenOn,
            volumeButtons = defaults.volumeButtons,
            hideNotes = defaults.hideNotes,
            skipHidden = defaults.skipHidden,
            progressScope = defaults.progressScope,
            pageNumbers = defaults.pageNumbers,
            fixedView = defaults.fixedView,
            highlight = defaults.highlight,
        )
        return reset
    }

    /** Undoes like Rust: only fields the reset changed that nothing has changed since. */
    override suspend fun undoReadingReset(reset: ReadingReset): Boolean {
        if (reset.id != resetSequence) return false
        val current = phoneSettings
        val defaults = defaultPhoneSettings()
        var undone = false
        fun <T> restore(current: T, before: T, after: T, apply: (T) -> Unit) {
            if (before != after && current == after) {
                apply(before)
                undone = true
            }
        }
        restore(current.typography, reset.before.typography, defaults.typography) { phoneSettings = phoneSettings.copy(typography = it) }
        restore(current.pageLayout, reset.before.pageLayout, defaults.pageLayout) { phoneSettings = phoneSettings.copy(pageLayout = it) }
        restore(current.theme, reset.before.theme, defaults.theme) { phoneSettings = phoneSettings.copy(theme = it) }
        restore(current.themeDark, reset.before.themeDark, defaults.themeDark) { phoneSettings = phoneSettings.copy(themeDark = it) }
        restore(current.brightness, reset.before.brightness, defaults.brightness) { phoneSettings = phoneSettings.copy(brightness = it) }
        restore(current.tapZones, reset.before.tapZones, defaults.tapZones) { phoneSettings = phoneSettings.copy(tapZones = it) }
        restore(current.bookmarkCorner, reset.before.bookmarkCorner, defaults.bookmarkCorner) { phoneSettings = phoneSettings.copy(bookmarkCorner = it) }
        restore(current.pageAnimation, reset.before.pageAnimation, defaults.pageAnimation) { phoneSettings = phoneSettings.copy(pageAnimation = it) }
        restore(current.rotation, reset.before.rotation, defaults.rotation) { phoneSettings = phoneSettings.copy(rotation = it) }
        restore(current.keepScreenOn, reset.before.keepScreenOn, defaults.keepScreenOn) { phoneSettings = phoneSettings.copy(keepScreenOn = it) }
        restore(current.volumeButtons, reset.before.volumeButtons, defaults.volumeButtons) { phoneSettings = phoneSettings.copy(volumeButtons = it) }
        restore(current.hideNotes, reset.before.hideNotes, defaults.hideNotes) { phoneSettings = phoneSettings.copy(hideNotes = it) }
        restore(current.skipHidden, reset.before.skipHidden, defaults.skipHidden) { phoneSettings = phoneSettings.copy(skipHidden = it) }
        restore(current.progressScope, reset.before.progressScope, defaults.progressScope) { phoneSettings = phoneSettings.copy(progressScope = it) }
        restore(current.pageNumbers, reset.before.pageNumbers, defaults.pageNumbers) { phoneSettings = phoneSettings.copy(pageNumbers = it) }
        restore(current.fixedView, reset.before.fixedView, defaults.fixedView) { phoneSettings = phoneSettings.copy(fixedView = it) }
        restore(current.highlight, reset.before.highlight, defaults.highlight) { phoneSettings = phoneSettings.copy(highlight = it) }
        return undone
    }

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

    override val dictionaries = FakeDictionaries()
    override val stats = FakeStats()
    override val library = FakeLibrary()
    override val notes = FakeNotes()
    override val linked = FakeLinkedFolders()
    override val bookActions = FakeBookActions { library.libraryEvents.tryEmit(LibraryEvent.BooksEdited) }
    override val online = FakeOnlineLookups()
    override val sync = FakeProgressSync()
    override val deepLKey = MutableStateFlow<SavedDeepLKey?>(SavedDeepLKey(null))

    /** What [setDeepLKey] and [removeDeepLKey] answer; anything but Saved keeps the old key. */
    var deepLKeyResult = DeepLKeyResult.Saved
    val typedDeepLKeys = mutableListOf<String>()

    override suspend fun setDeepLKey(key: String): DeepLKeyResult {
        typedDeepLKeys += key
        if (deepLKeyResult == DeepLKeyResult.Saved) {
            deepLKey.value = SavedDeepLKey(if (key.trim().endsWith(":fx")) DeepLTier.Free else DeepLTier.Pro)
        }
        return deepLKeyResult
    }

    override suspend fun removeDeepLKey(): Boolean {
        if (deepLKeyResult == DeepLKeyResult.Saved) deepLKey.value = SavedDeepLKey(null)
        return deepLKeyResult == DeepLKeyResult.Saved
    }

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

private fun PhoneSettings.readingSettings() = ReadingSettings(
    typography = typography,
    pageLayout = pageLayout,
    theme = theme,
    themeDark = themeDark,
    brightness = brightness,
    tapZones = tapZones,
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation,
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope,
    pageNumbers = pageNumbers,
    fixedView = fixedView,
    highlight = highlight,
)

/** A new install's settings, as in Rust. */
private fun defaultPhoneSettings() = PhoneSettings(
    typography = TypographySettings(
        font = "Literata",
        sizePt = 10f,
        weight = 400,
        contrast = 0,
        lineSpacing = 120,
        wordSpacing = 100,
        paragraphs = ParagraphsMode.Book,
        spacedIndent = false,
        paragraphSpacing = 60,
        alignment = TextAlignment.Book,
        hyphenate = true,
        bookStyles = true,
        bookMargins = false,
    ),
    pageLayout = PageLayoutSettings(
        top = BarSettings(on = false, left = null, center = null, right = null),
        bottom = BarSettings(on = true, left = BarItem.ChapterTitle, center = null, right = BarItem.TimeLeftChapter),
        progress = ProgressLineMode.Bottom,
        chapterMarks = false,
        twoPages = false,
        marginsSides = 5,
        marginsTop = 3,
        marginsBottom = 7,
    ),
    tapZones = TapZone.Standard,
    theme = Theme.Light,
    themeDark = Theme.Dark,
    appPalette = AppearancePalette.Modern,
    appMode = AppearanceMode.System,
    language = "phone",
    showReadingStats = true,
    progressScope = ProgressScope.Book,
    pageNumbers = PageNumberSource.Book,
    volumeButtons = true,
    hideNotes = true,
    brightness = 100,
)
