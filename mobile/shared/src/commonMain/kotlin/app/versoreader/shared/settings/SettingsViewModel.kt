package app.versoreader.shared.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.AppLanguageState
import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.EnglishLanguagePlatform
import app.versoreader.shared.core.FOLLOW_PHONE
import app.versoreader.shared.core.FixedCrop
import app.versoreader.shared.core.FixedFit
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.LanguagePlatform
import app.versoreader.shared.core.PageLayoutSettings
import app.versoreader.shared.core.PageNumberSource
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReadaloudHighlight
import app.versoreader.shared.core.ReadingReset
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextAlignment
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.TypographySettings
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.core.next
import app.versoreader.shared.core.toFontSizeHalfPt
import app.versoreader.shared.core.toFontSizePt
import app.versoreader.shared.core.resolveAppLanguage
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

internal const val SEARCH_QUERY_MAX = 100

/** The unsaved text settings while a Text range is dragged, for the pinned preview. */
data class TextDraft(val typography: TypographySettings, val brightness: Int)

/** A one-shot message over Settings; [undo] carries a reading reset's Undo token. */
data class SettingsNotice(val id: Long, val messageId: String, val undo: ReadingReset? = null)

/** A row to scroll to and tint briefly after opening it from search. */
data class SettingsMark(
    val page: SettingsPage,
    val depth: Int,
    val rowId: String,
    val token: Long,
)

/** The open settings path; empty when Settings is closed. */
data class SettingsUiState(
    val path: List<SettingsPage> = emptyList(),
    val searchQuery: String = "",
    val searchFocusToken: Long = 0L,
    val mark: SettingsMark? = null,
    val origin: SettingsOrigin = SettingsOrigin(),
) {
    val page: SettingsPage? get() = path.lastOrNull()
    val depth: Int get() = path.size
}

/**
 * Owns the Settings navigation path and edits the shared [SettingsStore].
 * Opening from the reader starts at Reading so Back returns to the book,
 * while opening from Home starts at the root. Search sits in the same path,
 * so Back from a result returns to Search with its query and scroll, and
 * Back from Search returns to the page it was opened from.
 */
class SettingsViewModel(
    private val core: VersoCore,
    private val languagePlatform: LanguagePlatform = EnglishLanguagePlatform,
    val store: SettingsStore = SettingsStore(core),
) : ViewModel() {
    private val _state = MutableStateFlow(SettingsUiState())
    val state: StateFlow<SettingsUiState> = _state.asStateFlow()

    private val _language = MutableStateFlow(AppLanguageState())
    val language: StateFlow<AppLanguageState> = _language.asStateFlow()

    /** The engine's ranges, steps and defaults for the Text page's rows. */
    private val _limits = MutableStateFlow<TextSettingsLimits?>(null)
    val limits: StateFlow<TextSettingsLimits?> = _limits.asStateFlow()

    /** The unsaved text settings while a Text range is dragged; null otherwise. */
    private val _textDraft = MutableStateFlow<TextDraft?>(null)
    val textDraft: StateFlow<TextDraft?> = _textDraft.asStateFlow()

    private val _marginDraft = MutableStateFlow<PageLayoutSettings?>(null)
    /** The page layout a margin slider is being dragged to, not yet saved. */
    val marginDraft: StateFlow<PageLayoutSettings?> = _marginDraft.asStateFlow()

    /** The last reset, for the Undo notice over Settings; null once it was shown. */
    private val _notice = MutableStateFlow<SettingsNotice?>(null)
    val notice: StateFlow<SettingsNotice?> = _notice.asStateFlow()

    val settings: StateFlow<PhoneSettings?> get() = store.settings
    val fonts: StateFlow<List<BookFont>> get() = store.fonts

    private val languageLock = Mutex()
    private val stack = mutableListOf<SettingsPage>()
    private var origin = SettingsOrigin()
    private var markCounter = 0L
    private var focusCounter = 0L
    private var noticeCounter = 0L
    private var lastPage: SettingsPage? = null

    /**
     * The reader's unsaved-text-settings preview, wired by the app once the
     * reader exists: [preview] lays the open passage out with unsaved text
     * settings and [end] ends that, telling whether the settings were saved.
     */
    private var previewTypography: suspend (TypographySettings) -> Unit = {}
    private var endTypographyPreview: (saved: Boolean) -> Unit = {}

    fun setPreviewHooks(preview: suspend (TypographySettings) -> Unit, end: (saved: Boolean) -> Unit) {
        previewTypography = preview
        endTypographyPreview = end
    }

    init {
        viewModelScope.launch { refreshLanguage() }
        viewModelScope.launch {
            languagePlatform.changes.drop(1).collect { refreshLanguage() }
        }
        viewModelScope.launch { _limits.value = core.settings.textLimits() }
    }

    private suspend fun refreshLanguage() {
        languageLock.withLock { resolveLanguage() }
    }

    private suspend fun resolveLanguage() {
        _language.value = resolveAppLanguage(core, languagePlatform, store.load()?.language)
    }

    /** Switches the interface language live, without touching reading or book settings. */
    private fun setAppLanguage(value: String) {
        val supported = _language.value.supported
        val choice = if (value.equals(FOLLOW_PHONE, ignoreCase = true)) {
            FOLLOW_PHONE
        } else {
            supported.firstOrNull { it.code.equals(value, ignoreCase = true) }?.code ?: return
        }
        viewModelScope.launch {
            languageLock.withLock {
                if (languagePlatform.storesChoice) {
                    languagePlatform.setAppLocale(choice.takeIf { it != FOLLOW_PHONE })
                }
                store.edit { it.withLanguage(choice) }
                resolveLanguage()
            }
        }
    }

    fun openRoot() = show(SettingsPage.Root, SettingsOrigin())

    /** App settings in the reader's More: Back returns to the book, and previews know it. */
    fun openRootFromReader(fixed: Boolean = false) =
        show(SettingsPage.Root, SettingsOrigin(fromReader = true, fixedPage = fixed))

    /** Opens Reading directly, used by the reader's Aa sheet. */
    fun openReading(fixed: Boolean = false) =
        show(SettingsPage.Reading, SettingsOrigin(fromReader = true, fixedPage = fixed))

    /** Opens Page layout directly (holding a footer field), marking [markRowId] when given. */
    fun openPageLayout(markRowId: String? = null, fixed: Boolean = false) {
        stack.clear()
        stack += SettingsPage.PageLayout
        origin = SettingsOrigin(fromReader = true, fixedPage = fixed)
        val mark = markRowId?.takeIf { it.isNotBlank() }?.let {
            markCounter += 1
            SettingsMark(SettingsPage.PageLayout, 1, it, markCounter)
        }
        publish(SettingsPage.PageLayout, query = "", focusToken = 0L, mark = mark)
    }

    /** Opens the typeface page directly, used by the reader's quick sheet. */
    fun openTypeface(fixed: Boolean = false) =
        show(SettingsPage.Typeface, SettingsOrigin(fromReader = true, fixedPage = fixed))

    /** Opens Files and discovery directly, used by Home's discovery notice. */
    fun openFilesAndDiscovery() =
        show(SettingsPage.FilesAndDiscovery, SettingsOrigin())

    /** Opens Audio directly, used by the audiobook player's menu: Back returns to the player. */
    fun openAudio() =
        show(SettingsPage.Audio, SettingsOrigin())

    /** Opens Audio directly, used by the reader's Readaloud sheet: Back returns to the book. */
    fun openAudioFromReader(fixed: Boolean = false) =
        show(SettingsPage.Audio, SettingsOrigin(fromReader = true, fixedPage = fixed))

    /** Opens Storyteller directly, used when Library or a prompt sends the reader there. */
    fun openStoryteller() =
        show(SettingsPage.Storyteller, SettingsOrigin())

    /** Opens Home and Library directly, used by Home's weekly card menu. */
    fun openHomeAndLibrary() =
        show(SettingsPage.HomeAndLibrary, SettingsOrigin())

    fun openPage(page: SettingsPage) {
        // Root keeps the origin: a search from the reader still returns to the book.
        if (page == SettingsPage.Root) return show(SettingsPage.Root, origin)
        if (page == SettingsPage.Search) return
        if (_state.value.page == null) return show(page, origin)
        if (stack.lastOrNull() == page) return
        // Reading theme and Appearance link to each other: going to the page this
        // one was opened from goes back to it instead of piling up pages. One
        // further down stays, so Back still leads through a search between them.
        if (stack.getOrNull(stack.lastIndex - 1) == page) stack.removeAt(stack.lastIndex) else stack += page
        publish(page)
    }

    /** Opens search over the current page with a focused field, or goes back to the search this page came from. */
    fun openSearch() {
        if (stack.isEmpty()) return
        val open = stack.indexOf(SettingsPage.Search)
        val query = if (open >= 0) _state.value.searchQuery else ""
        if (open >= 0) stack.subList(open + 1, stack.size).clear() else stack += SettingsPage.Search
        focusCounter += 1
        publish(SettingsPage.Search, query = query, focusToken = focusCounter)
        viewModelScope.launch { store.refreshFonts() }
    }

    fun setSearchQuery(query: String) {
        if (_state.value.page != SettingsPage.Search) return
        _state.value = _state.value.copy(searchQuery = query.take(SEARCH_QUERY_MAX))
    }

    fun clearSearch() {
        if (_state.value.page != SettingsPage.Search) return
        focusCounter += 1
        _state.value = _state.value.copy(searchQuery = "", searchFocusToken = focusCounter)
    }

    /** Opens a search result's page over Search, marking its row when it has one. */
    fun openResult(target: SettingsTarget, rowId: String = "") {
        if (_state.value.page == null) return
        val page = (target as? SettingsTarget.Page)?.page ?: return
        if (page == SettingsPage.Root) return show(SettingsPage.Root, origin)
        if (page == SettingsPage.Search) return
        stack += page
        val depth = stack.size
        val mark = rowId.takeIf { it.isNotBlank() }?.let {
            markCounter += 1
            SettingsMark(page, depth, it, markCounter)
        }
        publish(page, mark = mark)
    }

    /** Clears a finished tint so it doesn't replay. */
    fun finishMark(mark: SettingsMark) {
        if (_state.value.mark == mark) _state.value = _state.value.copy(mark = null)
    }

    fun back() {
        if (stack.size > 1) {
            val popped = stack.removeAt(stack.lastIndex)
            val query = if (popped == SettingsPage.Search) "" else _state.value.searchQuery
            publish(stack.last(), query = query)
        } else {
            close()
        }
    }

    fun close() {
        endTextPreview()
        _marginDraft.value = null
        stack.clear()
        origin = SettingsOrigin()
        _state.value = SettingsUiState()
    }

    /** Resets the reading settings in one save and offers Undo. */
    fun resetReading() {
        viewModelScope.launch {
            val reset = store.resetReading() ?: return@launch
            noticeCounter += 1
            _notice.value = SettingsNotice(noticeCounter, "settings-reset-done", undo = reset)
        }
    }

    /** The reset's message was shown; don't show it again. */
    fun noticeShown(id: Long) {
        if (_notice.value?.id == id) _notice.value = null
    }

    /** Undoes [reset]: only the fields it changed whose value nothing has changed since. */
    fun undoReadingReset(reset: ReadingReset) {
        viewModelScope.launch { store.undoReadingReset(reset) }
    }

    fun setTheme(theme: Theme) = edit { it.withTheme(theme) }

    fun setThemeDark(theme: Theme) = edit { it.withThemeDark(theme) }

    fun setAppPalette(palette: AppearancePalette) = edit { it.withAppPalette(palette) }

    fun setAppMode(mode: AppearanceMode) = edit { it.withAppMode(mode) }

    fun setAnimations(animations: Animations) = edit { it.withAnimations(animations) }

    fun setFont(font: String) = edit { it.withFont(font) }

    fun setFontSize(sizePt: Float) = edit { it.withFontSize(sizePt) }

    /** One engine step: the coarse one once the size is high. */
    fun stepFontSize(delta: Int) {
        if (delta == 0) return
        viewModelScope.launch {
            // Inside the edit, so quick taps each step on from the one before.
            store.edit {
                val current = it.typography.sizePt.toFontSizeHalfPt()
                val next = _limits.value?.size?.next(current, delta > 0) ?: (current + delta)
                it.withFontSize(next.toFontSizePt())
            }
        }
    }

    fun setAlignment(alignment: TextAlignment) = edit { it.withAlignment(alignment) }

    fun setHyphenate(enabled: Boolean) = edit { it.withHyphenate(enabled) }

    fun setBookStyles(enabled: Boolean) = edit { it.withBookStyles(enabled) }

    fun setBookMargins(enabled: Boolean) = edit { it.withBookMargins(enabled) }

    fun setBrightness(percent: Int) = edit { it.withBrightness(percent) }

    /** Sets the four-way paragraph choice: the mode plus whether spaced paragraphs keep their indent. */
    fun setParagraphStyle(mode: ParagraphsMode, spacedIndent: Boolean) =
        edit { it.withParagraphs(mode, spacedIndent) }

    fun setHeaderField(field: ReaderBarField) = edit { it.withHeaderField(field) }

    fun setFooterField(left: Boolean, field: ReaderBarField) = edit { it.withFooterField(left, field) }

    fun setProgressStyle(style: ProgressBarStyle) = edit { it.withProgressStyle(style) }

    fun setProgressScope(scope: ProgressScope) = edit { it.withProgressScope(scope) }

    fun setPageNumbers(source: PageNumberSource) = edit { it.withPageNumbers(source) }

    fun setTapZones(zone: TapZone) = edit { it.withTapZones(zone) }

    fun setBookmarkCorner(enabled: Boolean) = edit { it.withBookmarkCorner(enabled) }

    fun setPlayerCoverColor(enabled: Boolean) = edit { it.withPlayerCoverColor(enabled) }

    fun setPageAnimation(enabled: Boolean) = edit { it.withPageAnimation(enabled) }

    fun setRotation(rotation: Rotation) = edit { it.withRotation(rotation) }

    fun setKeepScreenOn(enabled: Boolean) = edit { it.withKeepScreenOn(enabled) }

    fun setVolumeButtons(enabled: Boolean) = edit { it.withVolumeButtons(enabled) }

    fun resetFixedDefaults() = edit { it.withFixedView(FixedPageView()) }

    fun setFixedView(transform: (FixedPageView) -> FixedPageView) =
        edit { it.withFixedView(transform(it.fixedView)) }

    fun onChoice(rowId: String, value: String) {
        when (rowId) {
            SettingIds.FixedFit -> fixedFitFromSettingValue(value)?.let { fit -> setFixedView { it.copy(fit = fit) } }
            SettingIds.FixedLayout -> fixedLayoutFromSettingValue(value)
                ?.let { layout -> setFixedView { it.copy(layout = layout) } }
            SettingIds.FixedTrim -> fixedCropFromSettingValue(value)?.let { crop -> setFixedView { it.copy(crop = crop) } }
            SettingIds.Paper -> themeFromSettingValue(value)?.let(::setTheme)
            SettingIds.PaperDark -> themeFromSettingValue(value)?.let(::setThemeDark)
            SettingIds.AppTheme -> appPaletteFromSettingValue(value)?.let(::setAppPalette)
            SettingIds.AppMode -> appModeFromSettingValue(value)?.let(::setAppMode)
            SettingIds.Animations -> animationsFromSettingValue(value)?.let(::setAnimations)
            SettingIds.AppLanguage -> setAppLanguage(value)
            SettingIds.CollectionPreviews -> collectionPreviewsFromSettingValue(value)?.let(::setCollectionPreviews)
            SettingIds.TapZones -> tapZoneFromSettingValue(value)?.let(::setTapZones)
            SettingIds.Rotation -> rotationFromSettingValue(value)?.let(::setRotation)
            SettingIds.LayoutHeader -> readerBarFieldFromSettingValue(value)?.let(::setHeaderField)
            SettingIds.LayoutFooterLeft -> readerBarFieldFromSettingValue(value)?.let { setFooterField(true, it) }
            SettingIds.LayoutFooterRight -> readerBarFieldFromSettingValue(value)?.let { setFooterField(false, it) }
            SettingIds.ProgressBar -> progressBarStyleFromSettingValue(value)?.let(::setProgressStyle)
            SettingIds.ProgressScope -> when (value) {
                "chapter" -> setProgressScope(ProgressScope.Chapter)
                "book" -> setProgressScope(ProgressScope.Book)
            }
            SettingIds.PageNumbers -> when (value) {
                "book" -> setPageNumbers(PageNumberSource.Book)
                "screen" -> setPageNumbers(PageNumberSource.Screen)
            }
            SettingIds.Alignment -> textAlignmentFromSettingValue(value)?.let(::setAlignment)
            SettingIds.ParagraphStyle -> paragraphsFromSettingValue(value)?.let { (mode, indent) ->
                setParagraphStyle(mode, indent)
            }
            SettingIds.HighlightStyle -> highlightStyleFromSettingValue(value)?.let(::setHighlightStyle)
            SettingIds.HighlightColor -> highlightColorFromSettingValue(value)?.let(::setHighlightColor)
            SettingIds.PlaybackSpeed -> value.toFloatOrNull()?.let { speed -> edit { it.copy(playbackSpeed = speed) } }
            SettingIds.AutoRewind -> value.toIntOrNull()?.let { secs -> edit { it.copy(autoRewindSecs = secs) } }
            SettingIds.ReadaloudHighlight, SettingIds.ReadaloudColor -> edit { it.withReadaloudMark(rowId, value) }
            SettingIds.ReadaloudMotion -> value.toIntOrNull()?.let { ms -> edit { it.copy(readaloudMotionMs = ms) } }
        }
    }

    /**
     * A range drag on the Text page: the pinned preview shows the passage with
     * [value] without saving. A margin drag on Page layout only moves that
     * page's preview. The value is saved when the drag ends.
     */
    fun previewTextRange(rowId: String, value: Int) {
        // A drag step can still arrive while the page is closing.
        val page = _state.value.page
        if (page != SettingsPage.Text && page != SettingsPage.PageLayout) return
        val current = store.settings.value ?: return
        if (page == SettingsPage.PageLayout) {
            // Only the margin sliders preview here; the fixed-page ones don't.
            val moved = current.withMargin(rowId, value)
            _marginDraft.value = moved.pageLayout.takeIf { moved != current }
            return
        }
        val updated = current.withTextRange(rowId, value) ?: return
        _textDraft.value = TextDraft(updated.typography, updated.brightness)
        // Brightness isn't typography: the preview image stays as it is.
        if (rowId != SettingIds.Brightness) {
            viewModelScope.launch { previewTypography(updated.typography) }
        }
    }

    /** Ends any text preview: the drag was saved, dropped or left behind. */
    fun endTextPreview(saved: Boolean = false) {
        _textDraft.value = null
        endTypographyPreview(saved)
    }

    /** A drag that will never end, such as on rotation: nothing of it is kept or saved. */
    fun dropDrafts() {
        _marginDraft.value = null
        endTextPreview()
    }

    fun onRange(rowId: String, value: Int) {
        when (rowId) {
            SettingIds.FixedZoom -> return setFixedView { it.copy(zoom = value.coerceIn(100, 500)) }.let {}
            SettingIds.FixedTrimLeft -> return setFixedView { it.copy(cropLeft = value.coerceIn(0, 24)) }.let {}
            SettingIds.FixedTrimRight -> return setFixedView { it.copy(cropRight = value.coerceIn(0, 24)) }.let {}
            SettingIds.FixedTrimTop -> return setFixedView { it.copy(cropTop = value.coerceIn(0, 24)) }.let {}
            SettingIds.FixedTrimBottom -> return setFixedView { it.copy(cropBottom = value.coerceIn(0, 24)) }.let {}
            SettingIds.FixedContrast -> return setFixedView { it.copy(contrast = value.coerceIn(60, 180)) }.let {}
            SettingIds.MarginSides, SettingIds.MarginTop, SettingIds.MarginBottom -> {
                val dragged = _marginDraft.value
                viewModelScope.launch {
                    store.edit { it.withMargin(rowId, value) }
                    // A drag begun meanwhile keeps its draft.
                    if (_marginDraft.value === dragged) _marginDraft.value = null
                }
                return
            }
        }
        when (rowId) {
            SettingIds.SkipBack -> return edit { it.copy(skipBackSecs = value.coerceIn(5, 60)) }
            SettingIds.SkipForward -> return edit { it.copy(skipForwardSecs = value.coerceIn(5, 60)) }
            SettingIds.ReadaloudMotionTime -> return edit { it.copy(readaloudMotionMs = value.coerceIn(0, 1500)) }
        }
        val draft = _textDraft.value
        viewModelScope.launch {
            store.edit { it.withTextRange(rowId, value) ?: it }
            // Only now that it is saved, so the book is laid out once, with the
            // new value. A drag begun meanwhile keeps its draft; its page
            // follows with the next step after that layout.
            if (draft != null && _textDraft.value === draft) endTextPreview(saved = true)
        }
    }

    fun onStep(rowId: String, delta: Int) {
        when (rowId) {
            SettingIds.TextSize -> stepFontSize(delta)
        }
    }

    /** Inline switches in search results and settings pages. */
    fun onToggle(rowId: String, value: Boolean) {
        when (rowId) {
            SettingIds.CrashReports -> setCrashReports(value)
            SettingIds.ShowReadingStats -> setShowReadingStats(value)
            SettingIds.CountListening -> edit { it.copy(countListeningInGoal = value) }
            SettingIds.StretchCovers -> setStretchCovers(value)
            SettingIds.SeriesBadges -> setSeriesBadges(value)
            SettingIds.FormatBadges -> setFormatBadges(value)
            SettingIds.BookmarkCorner -> setBookmarkCorner(value)
            SettingIds.VolumeButtons -> setVolumeButtons(value)
            SettingIds.PageAnimation -> setPageAnimation(value)
            SettingIds.KeepScreenOn -> setKeepScreenOn(value)
            SettingIds.NotesProgress -> setHideNotes(value)
            SettingIds.SkipHidden -> setSkipHidden(value)
            SettingIds.TwoPages -> setTwoPages(value)
            SettingIds.Hyphenation -> setHyphenate(value)
            SettingIds.BookStyles -> setBookStyles(value)
            SettingIds.BookMargins -> setBookMargins(value)
            SettingIds.FixedInvert -> setFixedView { it.copy(invert = value) }
            SettingIds.SyncAuto -> setSyncAuto(value)
            SettingIds.SkipSilence -> edit { it.copy(skipSilence = value) }
            SettingIds.VolumeBoost -> edit { it.copy(volumeBoost = value) }
            SettingIds.AudioOffload -> edit { it.copy(audioOffload = value) }
            SettingIds.ShakeExtend -> edit { it.copy(sleepShakeExtend = value) }
            SettingIds.PlayerCoverColor -> setPlayerCoverColor(value)
            SettingIds.ReadaloudDoubleTap -> edit { it.copy(readaloudDoubleTap = value) }
        }
    }

    fun setShowReadingStats(value: Boolean) = edit { it.copy(showReadingStats = value) }

    /** Turned on, the reports that wait go out, and Home's crash prompt goes with them. */
    private fun setCrashReports(value: Boolean) {
        viewModelScope.launch {
            val saved = store.edit { it.copy(crashReports = value) }
            if (saved?.crashReports == true) core.reports.flushIfEnabled()
        }
    }

    /** The automatic-move switch. */
    fun setSyncAuto(value: Boolean) = edit { it.withSyncAuto(value) }

    fun setCollectionPreviews(value: CollectionPreviews) = edit { it.copy(collectionPreviews = value) }

    fun setLargeDefinitions(value: Boolean) = edit { it.copy(largeDefinitions = value) }

    fun setTranslateLanguage(value: String) = edit { it.copy(translateLanguage = value) }

    fun setTranslateProvider(value: TranslationProvider) = edit { it.copy(translateProvider = value) }

    fun setStretchCovers(value: Boolean) = edit { it.copy(stretchCovers = value) }

    fun setSeriesBadges(value: Boolean) = edit { it.copy(seriesBadges = value) }

    fun setFormatBadges(value: Boolean) = edit { it.copy(formatBadges = value) }

    fun setHideNotes(value: Boolean) = edit { it.copy(hideNotes = value) }

    fun setSkipHidden(value: Boolean) = edit { it.copy(skipHidden = value) }

    fun setTwoPages(value: Boolean) = edit { it.withTwoPages(value) }

    fun setHighlightStyle(style: HighlightStyle) = edit { it.withHighlightStyle(style) }

    fun setHighlightColor(color: HighlightColor) = edit { it.withHighlightColor(color) }

    fun setReadaloudHighlight(highlight: ReadaloudHighlight) = edit { it.copy(readaloudHighlight = highlight) }

    private fun edit(transform: (PhoneSettings) -> PhoneSettings) {
        viewModelScope.launch { store.edit(transform) }
    }

    private fun show(page: SettingsPage, settingsOrigin: SettingsOrigin) {
        stack.clear()
        stack += page
        origin = settingsOrigin
        publish(page, query = "", focusToken = 0L)
    }

    private fun publish(
        page: SettingsPage,
        query: String = _state.value.searchQuery,
        focusToken: Long = _state.value.searchFocusToken,
        mark: SettingsMark? = null,
    ) {
        // Leaving the Text page: the reader must not stay in its preview.
        if (lastPage == SettingsPage.Text && page != SettingsPage.Text) endTextPreview()
        if (page != SettingsPage.PageLayout) _marginDraft.value = null
        lastPage = page
        _state.value = SettingsUiState(
            path = stack.toList(),
            searchQuery = query,
            searchFocusToken = focusToken,
            mark = mark,
            origin = origin,
        )
        // Their samples are set in the book's font.
        when (page) {
            SettingsPage.ReadingTheme, SettingsPage.Text, SettingsPage.Typeface,
            SettingsPage.PageLayout, SettingsPage.Highlights,
            -> viewModelScope.launch { store.refreshFonts() }
            else -> Unit
        }
    }
}

/** The text setting [rowId] addresses, with [value] set; null for other rows. */
private fun PhoneSettings.withTextRange(rowId: String, value: Int): PhoneSettings? = when (rowId) {
    SettingIds.TextSize -> withFontSize(value.toFontSizePt())
    SettingIds.Weight -> withWeight(value)
    SettingIds.LineSpacing -> withLineSpacing(value)
    SettingIds.WordSpacing -> withWordSpacing(value)
    SettingIds.ParagraphSpacing -> withParagraphSpacing(value)
    SettingIds.Brightness -> withBrightness(value)
    else -> null
}
