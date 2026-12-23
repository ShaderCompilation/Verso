package app.versoreader.shared.settings

import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReadingReset
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextAlignment
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.VersoCore
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * The one owner of the saved phone settings and the registered book fonts.
 * The reader's quick sheet and the Settings pages share it, so a change in either
 * shows in both and rapid edits serialize instead of overwriting one another.
 */
class SettingsStore(private val core: VersoCore) {
    private val _settings = MutableStateFlow<PhoneSettings?>(null)
    val settings: StateFlow<PhoneSettings?> = _settings.asStateFlow()

    private val _fonts = MutableStateFlow<List<BookFont>>(emptyList())
    val fonts: StateFlow<List<BookFont>> = _fonts.asStateFlow()

    /** The language of the book open in the reader, or null when no book is open. */
    @Volatile
    private var bookLanguage: String? = null

    /** Grows after each saved change; the live reader uses it to relayout once per save. */
    private val _saves = MutableStateFlow(0L)
    val saves: StateFlow<Long> = _saves.asStateFlow()

    private val lock = Mutex()

    /** Reads the saved settings once, unless they are already loaded. */
    suspend fun load(): PhoneSettings? = lock.withLock {
        _settings.value?.let { return@withLock it }
        val loaded = core.settings.load() ?: return@withLock null
        _settings.value = loaded
        loaded
    }

    /** Sets the language of the open book; the reader refreshes fonts when it changes. */
    fun setBookLanguage(language: String?) {
        bookLanguage = language
    }

    suspend fun refreshFonts() {
        val language = bookLanguage
        val loaded = try {
            core.availableFonts(language)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Throwable) {
            emptyList()
        }
        // A stale reply for the previous book must not replace the new book's list.
        if (language == bookLanguage) _fonts.value = loaded
    }

    /** Applies [transform] to the latest settings and saves it unless nothing changed. */
    suspend fun edit(transform: (PhoneSettings) -> PhoneSettings): PhoneSettings? = lock.withLock {
        val current = _settings.value ?: core.settings.load() ?: return@withLock null
        if (_settings.value == null) _settings.value = current
        val updated = transform(current)
        if (updated == current) return@withLock current
        val saved = core.settings.update(updated) ?: return@withLock null
        _settings.value = saved
        _saves.value += 1
        saved
    }

    /**
     * Resets the reading settings (Text, both reading papers, brightness, Page
     * layout and the reader's turn and screen choices) to the fresh install's
     * in one save; null when it failed.
     */
    suspend fun resetReading(): ReadingReset? = lock.withLock {
        val reset = core.settings.resetReading() ?: return@withLock null
        reload()
        reset
    }

    /** Undoes [reset]: restores only the fields it changed whose value nothing has changed since. */
    suspend fun undoReadingReset(reset: ReadingReset): Boolean = lock.withLock {
        val undone = core.settings.undoReadingReset(reset)
        if (undone) reload()
        undone
    }

    /** Reads the settings Rust wrote and tells the live reader to lay the book out again. */
    private suspend fun reload() {
        val loaded = core.settings.load() ?: return
        if (_settings.value == loaded) return
        _settings.value = loaded
        _saves.value += 1
    }
}

internal fun PhoneSettings.readingTheme(appDark: Boolean): Theme = if (appDark) themeDark else theme

internal fun PhoneSettings.withTheme(theme: Theme) = copy(theme = theme)

internal fun PhoneSettings.withThemeDark(theme: Theme) = copy(themeDark = theme)

internal fun PhoneSettings.withReadingTheme(theme: Theme, appDark: Boolean) =
    if (appDark) copy(themeDark = theme) else copy(theme = theme)

internal fun PhoneSettings.withAppPalette(palette: AppearancePalette) = copy(appPalette = palette)

internal fun PhoneSettings.withAppMode(mode: AppearanceMode) = copy(appMode = mode)

internal fun PhoneSettings.withAnimations(animations: Animations) = copy(animations = animations)

internal fun PhoneSettings.withLanguage(language: String) = copy(language = language)

internal fun PhoneSettings.withTapZones(zone: TapZone) = copy(tapZones = zone)

internal fun PhoneSettings.withBookmarkCorner(enabled: Boolean) = copy(bookmarkCorner = enabled)

internal fun PhoneSettings.withPageAnimation(enabled: Boolean) = copy(pageAnimation = enabled)

internal fun PhoneSettings.withRotation(rotation: Rotation) = copy(rotation = rotation)

internal fun PhoneSettings.withKeepScreenOn(enabled: Boolean) = copy(keepScreenOn = enabled)

internal fun PhoneSettings.withVolumeButtons(enabled: Boolean) = copy(volumeButtons = enabled)

internal fun PhoneSettings.withFont(font: String) = copy(typography = typography.copy(font = font))

internal fun PhoneSettings.withFontSize(sizePt: Float) = copy(typography = typography.copy(sizePt = sizePt))

internal fun PhoneSettings.withWeight(weight: Int) = copy(typography = typography.copy(weight = weight))

internal fun PhoneSettings.withLineSpacing(lineSpacing: Int) = copy(typography = typography.copy(lineSpacing = lineSpacing))

internal fun PhoneSettings.withWordSpacing(wordSpacing: Int) = copy(typography = typography.copy(wordSpacing = wordSpacing))

internal fun PhoneSettings.withParagraphSpacing(paragraphSpacing: Int) =
    copy(typography = typography.copy(paragraphSpacing = paragraphSpacing))

internal fun PhoneSettings.withParagraphs(paragraphs: ParagraphsMode, spacedIndent: Boolean) =
    copy(typography = typography.copy(paragraphs = paragraphs, spacedIndent = spacedIndent))

internal fun PhoneSettings.withAlignment(alignment: TextAlignment) = copy(typography = typography.copy(alignment = alignment))

internal fun PhoneSettings.withHyphenate(enabled: Boolean) = copy(typography = typography.copy(hyphenate = enabled))

internal fun PhoneSettings.withBookStyles(enabled: Boolean) = copy(typography = typography.copy(bookStyles = enabled))

internal fun PhoneSettings.withBookMargins(enabled: Boolean) = copy(typography = typography.copy(bookMargins = enabled))

internal fun PhoneSettings.withBrightness(percent: Int) = copy(brightness = percent)

internal fun PhoneSettings.withFixedView(view: FixedPageView) = copy(fixedView = view)

internal fun PhoneSettings.withSyncAuto(enabled: Boolean) = copy(syncAuto = enabled)

internal fun PhoneSettings.withHighlightStyle(style: HighlightStyle) =
    copy(highlight = highlight.copy(style = style))

internal fun PhoneSettings.withHighlightColor(color: HighlightColor) =
    copy(highlight = highlight.copy(color = color))
