package app.versoreader.shared.settings

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.Destination
import app.versoreader.shared.Tab
import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.BarItem
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.FOLLOW_PHONE
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightMark
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LocaleInfo
import app.versoreader.shared.core.PageNumberSource
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReadaloudHighlight
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.Theme
import app.versoreader.shared.destination
import app.versoreader.shared.reader.ReaderSheet
import app.versoreader.shared.settingsScrollKey
import app.versoreader.shared.reader.ReaderViewModel
import app.versoreader.shared.test.FakeLanguagePlatform
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class SettingsViewModelTest {
    private val dispatcher = StandardTestDispatcher()
    private val screen = ReaderScreen(width = 400, height = 600, dpi = 160)

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun translationTargetPersistsEvenWithoutAnOfflineSample() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        advanceUntilIdle()
        settings.setTranslateLanguage("hy")
        advanceUntilIdle()
        assertEquals("hy", core.settings.phoneSettings.translateLanguage)
        settings.viewModelScope.cancel()
    }

    @Test
    fun pagesWithSamplesInTheBooksFontLoadTheFonts() = runTest(dispatcher) {
        for (page in listOf(
            SettingsPage.ReadingTheme,
            SettingsPage.Text,
            SettingsPage.Typeface,
            SettingsPage.PageLayout,
            SettingsPage.Highlights,
        )) {
            val core = FakeVersoCore()
            val settings = SettingsViewModel(core)
            settings.openReading()
            advanceUntilIdle()
            settings.openPage(page)
            advanceUntilIdle()
            assertEquals(core.fonts, settings.fonts.value, "$page")
            settings.viewModelScope.cancel()
        }
    }

    @Test
    fun turningCrashReportsOnSendsWhatWaitsOnceItIsSaved() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        advanceUntilIdle()

        settings.onToggle(SettingIds.CrashReports, true)
        advanceUntilIdle()
        assertTrue(core.settings.phoneSettings.crashReports)
        assertEquals(1, core.reports.flushes)

        settings.onToggle(SettingIds.CrashReports, false)
        advanceUntilIdle()
        assertFalse(core.settings.phoneSettings.crashReports)
        assertEquals(1, core.reports.flushes)
        settings.viewModelScope.cancel()
    }

    @Test
    fun sheetAndPageShareSettingsWithoutLosingRapidEdits() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        assertNotNull(settings.settings.value)
        assertEquals(settings.settings.value, reader.state.value.settings)

        // A change in the reader's quick sheet shows on the Settings page data.
        reader.setTheme(Theme.Dark)
        advanceUntilIdle()
        assertEquals(Theme.Dark, settings.settings.value?.theme)
        assertEquals(Theme.Dark, reader.state.value.settings?.theme)
        val theme = settingsPage(SettingsPage.ReadingTheme, settings.settings.value)
        val text = settingsPage(SettingsPage.Text, settings.settings.value, settings.fonts.value, limits = core.settings.textLimits)
        val paper = theme.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.Paper }
        assertEquals("dark", paper.selected)
        val size = text.rows.filterIsInstance<SettingStepper>().first { it.id == SettingIds.TextSize }
        assertEquals(SettingKind.Stepper, size.kind)
        assertEquals(14, size.value)

        // A change on a Settings page shows in the quick sheet's model.
        settings.onRange(SettingIds.TextSize, 28)
        settings.setFont("Noto Serif")
        advanceUntilIdle()
        assertEquals(14f, core.settings.phoneSettings.typography.sizePt)
        assertEquals("Noto Serif", core.settings.phoneSettings.typography.font)
        assertEquals(14f, reader.state.value.settings?.typography?.sizePt)
        assertEquals("Noto Serif", reader.state.value.settings?.typography?.font)
        val updated = settingsPage(SettingsPage.Reading, settings.settings.value)
        val summary = updated.rows.filterIsInstance<SettingPageRow>().first { it.id == SettingsPage.Text.id }
        assertEquals(
            SettingText.Key("settings-reading-text-value", mapOf("font" to "Noto Serif", "size" to "14")),
            summary.value,
        )

        // Rapid edits from both screens serialize and keep every field.
        val before = core.settings.updates.size
        val changesBefore = session.settingsChanges
        reader.setFontSize(16f)
        settings.setTheme(Theme.Sepia)
        reader.setBrightness(70)
        settings.onRange(SettingIds.LineSpacing, 150)
        advanceUntilIdle()
        assertEquals(16f, core.settings.phoneSettings.typography.sizePt)
        assertEquals(Theme.Sepia, core.settings.phoneSettings.theme)
        assertEquals(70, core.settings.phoneSettings.brightness)
        assertEquals(150, core.settings.phoneSettings.typography.lineSpacing)
        assertEquals("Noto Serif", core.settings.phoneSettings.typography.font)
        assertEquals("phone", core.settings.phoneSettings.language)
        assertEquals(before + 4, core.settings.updates.size)
        assertTrue(session.settingsChanges > changesBefore, "the live book relayouts for the saved changes")

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun choosingTapZonesSavesTheSettingAndUpdatesTheOpenReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        assertNotNull(reader.state.value.settings)

        settings.onChoice(SettingIds.TapZones, "halves")
        advanceUntilIdle()
        assertEquals(TapZone.Halves, core.settings.phoneSettings.tapZones)
        assertEquals(TapZone.Halves, reader.state.value.settings?.tapZones)
        val page = settingsPage(SettingsPage.Turns, settings.settings.value)
        assertEquals("halves", page.rows.filterIsInstance<SettingChoice>().single().selected)
        assertEquals(
            "settings-tap-zones-halves-note",
            (page.rows.filterIsInstance<SettingNote>().single().name as SettingText.Key).id,
        )

        // An unknown value is ignored without saving.
        val saves = core.settings.updates.size
        settings.onChoice(SettingIds.TapZones, "bogus")
        advanceUntilIdle()
        assertEquals(saves, core.settings.updates.size)
        assertEquals(TapZone.Halves, core.settings.phoneSettings.tapZones)
        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }


    @Test
    fun highlightChoicesSaveAndUpdateTheOpenReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store)
        reader.open("book", screen)
        advanceUntilIdle()

        settings.onChoice(SettingIds.HighlightColor, "blue")
        settings.onChoice(SettingIds.HighlightStyle, "underline")
        advanceUntilIdle()
        assertEquals(
            HighlightMark(HighlightStyle.Underline, HighlightColor.Blue),
            core.settings.phoneSettings.highlight,
        )
        assertEquals(core.settings.phoneSettings.highlight, reader.state.value.settings?.highlight)

        val page = settingsPage(SettingsPage.Highlights, settings.settings.value)
        assertEquals(
            "blue",
            page.rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.HighlightColor }.selected,
        )
        assertEquals(
            "underline",
            page.rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.HighlightStyle }.selected,
        )

        // An unknown value is ignored without saving.
        val saves = core.settings.updates.size
        settings.onChoice(SettingIds.HighlightColor, "bogus")
        advanceUntilIdle()
        assertEquals(saves, core.settings.updates.size)
        assertEquals(HighlightColor.Blue, core.settings.phoneSettings.highlight.color)
        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun bookmarkCornerAndPageAnimationToggleAndUpdateTheReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        assertTrue(core.settings.phoneSettings.bookmarkCorner)
        assertTrue(core.settings.phoneSettings.pageAnimation)

        settings.onToggle(SettingIds.BookmarkCorner, false)
        settings.onToggle(SettingIds.PageAnimation, false)
        settings.onToggle(SettingIds.VolumeButtons, false)
        advanceUntilIdle()
        assertEquals(false, core.settings.phoneSettings.bookmarkCorner)
        assertEquals(false, core.settings.phoneSettings.pageAnimation)
        assertEquals(false, reader.state.value.settings?.bookmarkCorner)
        assertEquals(false, reader.state.value.settings?.pageAnimation)
        val rows = settingsPage(SettingsPage.Turns, settings.settings.value).rows.filterIsInstance<SettingSwitch>()
        assertTrue(rows.none { it.checked })

        settings.onChoice(SettingIds.ReadaloudHighlight, "Dim")
        settings.onChoice(SettingIds.ReadaloudColor, "pink")
        settings.onChoice(SettingIds.ReadaloudMotion, "1000")
        settings.onToggle(SettingIds.ReadaloudDoubleTap, false)
        advanceUntilIdle()
        val narration = assertNotNull(reader.state.value.settings)
        assertEquals(ReadaloudHighlight.Dim, narration.readaloudHighlight)
        assertEquals(HighlightColor.Pink, narration.readaloudColor)
        assertEquals(1000, narration.readaloudMotionMs)
        assertEquals(false, narration.readaloudDoubleTap)
        settings.onChoice(SettingIds.ReadaloudColor, "accent")
        settings.onRange(SettingIds.ReadaloudMotionTime, 330)
        advanceUntilIdle()
        assertNull(core.settings.phoneSettings.readaloudColor)
        assertEquals(330, core.settings.phoneSettings.readaloudMotionMs)

        settings.onToggle(SettingIds.BookmarkCorner, true)
        settings.onToggle(SettingIds.PageAnimation, true)
        advanceUntilIdle()
        assertTrue(core.settings.phoneSettings.bookmarkCorner)
        assertTrue(core.settings.phoneSettings.pageAnimation)
        val restored = settingsPage(SettingsPage.Turns, settings.settings.value).rows
            .filterIsInstance<SettingSwitch>().associateBy { it.id }
        assertTrue(restored.getValue(SettingIds.BookmarkCorner).checked)
        assertTrue(restored.getValue(SettingIds.PageAnimation).checked)
        assertEquals(false, restored.getValue(SettingIds.VolumeButtons).checked)
        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun screenRotationKeepAwakeAndVolumeButtonsSaveAndUpdateTheReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        assertEquals(Rotation.FollowPhone, core.settings.phoneSettings.rotation)
        assertTrue(core.settings.phoneSettings.keepScreenOn)
        assertTrue(core.settings.phoneSettings.volumeButtons)
        assertEquals(Rotation.FollowPhone, reader.state.value.settings?.rotation)

        settings.onChoice(SettingIds.Rotation, "landscape")
        settings.onToggle(SettingIds.KeepScreenOn, false)
        settings.onToggle(SettingIds.VolumeButtons, false)
        advanceUntilIdle()
        assertEquals(Rotation.Landscape, core.settings.phoneSettings.rotation)
        assertFalse(core.settings.phoneSettings.keepScreenOn)
        assertFalse(core.settings.phoneSettings.volumeButtons)
        assertEquals(Rotation.Landscape, reader.state.value.settings?.rotation)
        assertFalse(reader.state.value.settings?.keepScreenOn ?: true)
        assertFalse(reader.state.value.settings?.volumeButtons ?: true)

        val screenRows = settingsPage(SettingsPage.Screen, settings.settings.value).rows
        assertEquals(false, screenRows.filterIsInstance<SettingSwitch>().single().checked)
        assertEquals("landscape", screenRows.filterIsInstance<SettingChoice>().single().selected)
        val turns = settingsPage(SettingsPage.Turns, settings.settings.value).rows.filterIsInstance<SettingSwitch>()
        assertFalse(turns.single { it.id == SettingIds.VolumeButtons }.checked)

        val saves = core.settings.updates.size
        settings.onChoice(SettingIds.Rotation, "sideways")
        advanceUntilIdle()
        assertEquals(saves, core.settings.updates.size, "an unknown rotation is ignored")
        assertEquals(Rotation.Landscape, core.settings.phoneSettings.rotation)
        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun homeStatisticsCanBeHiddenAndRestoredFromHomeAndLibrary() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        advanceUntilIdle()
        assertEquals(true, settings.settings.value?.showReadingStats)
        assertEquals(true, core.settings.phoneSettings.showReadingStats)

        settings.openHomeAndLibrary()
        assertEquals(listOf(SettingsPage.HomeAndLibrary), settings.state.value.path)
        settings.onToggle(SettingIds.ShowReadingStats, false)
        advanceUntilIdle()
        assertEquals(false, settings.settings.value?.showReadingStats)
        assertEquals(false, core.settings.phoneSettings.showReadingStats)
        val rows = settingsPage(SettingsPage.HomeAndLibrary, settings.settings.value).rows
        assertEquals(false, rows.filterIsInstance<SettingSwitch>().single { it.id == SettingIds.ShowReadingStats }.checked)

        settings.onToggle(SettingIds.ShowReadingStats, true)
        advanceUntilIdle()
        assertEquals(true, settings.settings.value?.showReadingStats)
        assertEquals(true, core.settings.phoneSettings.showReadingStats)
        settings.viewModelScope.cancel()
    }

    @Test
    fun libraryPreviewsAndBadgesSaveFromHomeAndLibrary() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        advanceUntilIdle()
        settings.onChoice(SettingIds.CollectionPreviews, "stacks")
        settings.onToggle(SettingIds.StretchCovers, false)
        settings.onToggle(SettingIds.SeriesBadges, false)
        settings.onToggle(SettingIds.FormatBadges, false)
        advanceUntilIdle()
        assertEquals(CollectionPreviews.Stacks, settings.settings.value?.collectionPreviews)
        assertEquals(false, settings.settings.value?.seriesBadges)
        assertEquals(false, settings.settings.value?.formatBadges)
        assertEquals(CollectionPreviews.Stacks, core.settings.phoneSettings.collectionPreviews)
        assertEquals(false, core.settings.phoneSettings.stretchCovers)
        assertEquals(false, core.settings.phoneSettings.seriesBadges)
        assertEquals(false, core.settings.phoneSettings.formatBadges)
        val rows = settingsPage(SettingsPage.HomeAndLibrary, settings.settings.value).rows
        assertEquals("stacks", rows.filterIsInstance<SettingChoice>().single().selected)
        assertEquals(
            listOf(false, false),
            rows.filterIsInstance<SettingSwitch>().filter { it.id == SettingIds.SeriesBadges || it.id == SettingIds.FormatBadges }
                .map { it.checked },
        )
        settings.viewModelScope.cancel()
    }

    @Test
    fun backReturnsToHomeOrTheBookPageSkippingTheQuickSheet() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        fun top(reader: Boolean = false, dictionaries: Boolean = false, page: SettingsPage? = settings.state.value.page) =
            destination(
                Tab.Home, group = false, search = false, stats = false, details = false,
                reader = reader, dictionaries = dictionaries, settings = page,
            )

        // From Home: Settings → Reading → Back → Settings → Back → Home.
        settings.openRoot()
        assertEquals(Destination.Settings, top())
        assertEquals(SettingsPage.Root, settings.state.value.page)
        assertEquals(1, settings.state.value.depth)
        settings.openPage(SettingsPage.Reading)
        assertEquals(Destination.Settings, top())
        assertEquals(SettingsPage.Reading, settings.state.value.page)
        assertEquals(2, settings.state.value.depth)
        assertEquals(listOf(SettingsPage.Root, SettingsPage.Reading), settings.state.value.path)
        settings.back()
        assertEquals(Destination.Settings, top())
        assertEquals(SettingsPage.Root, settings.state.value.page)
        assertEquals(1, settings.state.value.depth)
        assertEquals(listOf(SettingsPage.Root), settings.state.value.path)
        settings.back()
        assertNull(settings.state.value.page)
        assertEquals(0, settings.state.value.depth)
        assertEquals(Destination.Home, top())

        // From the reader: All reading settings opens Reading directly over the live book.
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        reader.openSettingsSheet()
        advanceUntilIdle()
        assertEquals(ReaderSheet.Settings, reader.state.value.sheet)

        reader.dismissSheet()
        settings.openReading()
        advanceUntilIdle()
        assertEquals(SettingsPage.Reading, settings.state.value.page)
        assertEquals(1, settings.state.value.depth, "Reading opened from the reader is its own first page")
        assertNull(reader.state.value.sheet, "the quick sheet is skipped when All reading settings opens")
        assertEquals(Destination.Settings, top(reader = reader.state.value.visible))
        reader.setAppScreenCovered(top(reader = true).isSettings)
        assertEquals(listOf(true), session.covered, "the live reader is covered by Settings")
        assertTrue(reader.state.value.visible)

        // Back returns to the book page, not the quick sheet.
        settings.back()
        assertNull(settings.state.value.page)
        assertEquals(0, settings.state.value.depth)
        assertEquals(Destination.Reader, top(reader = reader.state.value.visible))
        reader.setAppScreenCovered(top(reader = true).isSettings)
        assertEquals(listOf(true), session.covered, "the reader's controls cover the page until dismissed")
        assertNull(reader.state.value.sheet)
        assertTrue(reader.state.value.visible)
        assertFalse(session.closed)
        reader.toggleBars()
        assertEquals(listOf(true, false), session.covered)

        // Dictionaries sits over Settings, and Back returns to Settings.
        settings.openRoot()
        assertEquals(Destination.Settings, top())
        assertEquals(SettingsPage.Root, settings.state.value.page)
        assertEquals(Destination.Dictionaries, top(dictionaries = true))
        settings.close()
        assertNull(settings.state.value.page)
        assertEquals(0, settings.state.value.depth)

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun typefacePageReturnsToItsOriginFromSettingsAndTheReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        fun top(reader: Boolean = false, page: SettingsPage? = settings.state.value.page) =
            destination(
                Tab.Home, group = false, search = false, stats = false, details = false,
                reader = reader, dictionaries = false, settings = page,
            )

        // From Settings: Reading -> Text -> Typeface, and Back returns to Text.
        settings.openRoot()
        advanceUntilIdle()
        settings.openPage(SettingsPage.Reading)
        settings.openPage(SettingsPage.Text)
        settings.openPage(SettingsPage.Typeface)
        assertEquals(
            listOf(SettingsPage.Root, SettingsPage.Reading, SettingsPage.Text, SettingsPage.Typeface),
            settings.state.value.path,
        )
        assertEquals(Destination.Settings, top())
        settings.setFont("Noto Serif")
        advanceUntilIdle()
        assertEquals("Noto Serif", core.settings.phoneSettings.typography.font)
        settings.back()
        assertEquals(
            listOf(SettingsPage.Root, SettingsPage.Reading, SettingsPage.Text),
            settings.state.value.path,
        )
        assertEquals(SettingsPage.Text, settings.state.value.page)

        // From the reader: the quick sheet opens Typeface directly and Back returns to the book.
        settings.close()
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        reader.openSettingsSheet()
        advanceUntilIdle()
        assertEquals(ReaderSheet.Settings, reader.state.value.sheet)

        reader.dismissSheet()
        settings.openTypeface()
        advanceUntilIdle()
        assertEquals(listOf(SettingsPage.Typeface), settings.state.value.path)
        assertEquals(SettingsOrigin(fromReader = true), settings.state.value.origin)
        assertNull(reader.state.value.sheet, "the quick sheet is skipped when the typeface page opens")
        assertEquals(Destination.Settings, top(reader = reader.state.value.visible))
        settings.setFont("Literata")
        advanceUntilIdle()
        assertEquals("Literata", reader.state.value.settings?.typography?.font)

        settings.back()
        assertNull(settings.state.value.page)
        assertEquals(SettingsOrigin(), settings.state.value.origin)
        assertEquals(Destination.Reader, top(reader = reader.state.value.visible))

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun searchStaysInPathAndBackRestoresQueryScrollKeyAndOrigin() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        settings.openRoot()
        advanceUntilIdle()

        // Search pushes over the root page and takes a focus request.
        settings.openSearch()
        assertEquals(listOf(SettingsPage.Root, SettingsPage.Search), settings.state.value.path)
        assertEquals(SettingsPage.Search, settings.state.value.page)
        assertTrue(settings.state.value.searchFocusToken > 0L)
        val searchKey = settingsScrollKey(SettingsPage.Search, 2)
        val rootScrollKey = settingsScrollKey(SettingsPage.Root, 1)
        assertEquals(listOf(rootScrollKey, searchKey), settings.state.value.path.mapIndexed { index, page ->
            settingsScrollKey(page, index + 1)
        })
        settings.setSearchQuery("night")
        assertEquals("night", settings.state.value.searchQuery)

        // Opening a result pushes its page, keeping Search and its scroll key beneath it.
        settings.openResult(SettingsTarget.Page(SettingsPage.ReadingTheme), SettingIds.Paper)
        assertEquals(
            listOf(SettingsPage.Root, SettingsPage.Search, SettingsPage.ReadingTheme),
            settings.state.value.path,
        )
        assertEquals("night", settings.state.value.searchQuery, "the query stays while a result is open")
        val mark = assertNotNull(settings.state.value.mark)
        assertEquals(SettingsMark(SettingsPage.ReadingTheme, 3, SettingIds.Paper, mark.token), mark)
        val resultKeys = settings.state.value.path.mapIndexed { index, page -> settingsScrollKey(page, index + 1) }
        assertTrue(searchKey in resultKeys, "Search keeps its saved scroll under the result page")

        // Back from the result returns to Search with the same query and scroll key.
        settings.back()
        assertEquals(listOf(SettingsPage.Root, SettingsPage.Search), settings.state.value.path)
        assertEquals("night", settings.state.value.searchQuery)
        assertNull(settings.state.value.mark, "the tint doesn't replay on Back")

        // Searching again from a result goes back to the same search instead of stacking another.
        settings.openResult(SettingsTarget.Page(SettingsPage.ReadingTheme), SettingIds.Paper)
        settings.openSearch()
        assertEquals(listOf(SettingsPage.Root, SettingsPage.Search), settings.state.value.path)
        assertEquals("night", settings.state.value.searchQuery)
        assertEquals(searchKey, settings.state.value.path.mapIndexed { index, page ->
            settingsScrollKey(page, index + 1)
        }.last())

        // Back from Search returns to the page it was opened from and clears the query.
        settings.back()
        assertEquals(listOf(SettingsPage.Root), settings.state.value.path)
        assertEquals("", settings.state.value.searchQuery)
        assertEquals(listOf(rootScrollKey), settings.state.value.path.mapIndexed { index, page ->
            settingsScrollKey(page, index + 1)
        })

        // A new search starts empty with a fresh focus request; closing it returns to its origin.
        settings.openSearch()
        val firstFocus = settings.state.value.searchFocusToken
        settings.setSearchQuery("paper")
        settings.openResult(SettingsTarget.Page(SettingsPage.Text), SettingIds.TextSize)
        val firstMark = assertNotNull(settings.state.value.mark)
        settings.back()
        assertEquals("paper", settings.state.value.searchQuery)
        settings.openResult(SettingsTarget.Dictionaries)
        assertEquals(
            listOf(SettingsPage.Root, SettingsPage.Search),
            settings.state.value.path,
            "Dictionaries is opened by its screen, not pushed into the Settings path",
        )
        settings.back()
        assertEquals(listOf(SettingsPage.Root), settings.state.value.path)

        // Opened from the reader: origin keeps reader and fixed-page facts, retained across pages.
        settings.openReading(fixed = true)
        assertEquals(SettingsOrigin(fromReader = true, fixedPage = true), settings.state.value.origin)
        settings.openSearch()
        assertTrue(settings.state.value.searchFocusToken > firstFocus)
        settings.setSearchQuery("lora")
        settings.openResult(SettingsTarget.Page(SettingsPage.Text), SettingIds.Typeface)
        val secondMark = assertNotNull(settings.state.value.mark)
        assertTrue(secondMark.token > firstMark.token)
        settings.finishMark(secondMark)
        assertNull(settings.state.value.mark)
        settings.back()
        assertEquals(listOf(SettingsPage.Reading, SettingsPage.Search), settings.state.value.path)
        assertEquals("lora", settings.state.value.searchQuery)
        settings.back()
        assertEquals(listOf(SettingsPage.Reading), settings.state.value.path)
        assertEquals(SettingsOrigin(fromReader = true, fixedPage = true), settings.state.value.origin)
        settings.back()
        assertNull(settings.state.value.page)
        assertEquals(SettingsOrigin(), settings.state.value.origin)

        // App settings in the reader's More: the main page keeps the book through search.
        settings.openRootFromReader()
        settings.openSearch()
        settings.openResult(SettingsTarget.Page(SettingsPage.Root))
        assertEquals(SettingsOrigin(fromReader = true), settings.state.value.origin)
        settings.openPage(SettingsPage.Reading)
        settings.back()
        assertEquals(listOf(SettingsPage.Root), settings.state.value.path)
        settings.back()
        assertNull(settings.state.value.page)

        // Opened from the app resets reader context.
        settings.openReading(fixed = true)
        settings.openRoot()
        assertEquals(SettingsOrigin(), settings.state.value.origin)
    }

    @Test
    fun repeatedStepperTapsWhileASaveIsInFlightKeepEveryStep() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        val before = core.settings.phoneSettings.typography.sizePt
        val gate = CompletableDeferred<Unit>()
        core.settings.updateGate = gate

        // The first tap holds the save's lock; the second is a delta applied to
        // the first tap's result, not an absolute value computed from the old UI state.
        settings.onStep(SettingIds.TextSize, 1)
        reader.stepFontSize(1)
        settings.onStep(SettingIds.TextSize, 1)
        runCurrent()
        assertEquals(1, core.settings.updates.size)
        gate.complete(Unit)
        core.settings.updateGate = null
        advanceUntilIdle()

        assertEquals(before + 1.5f, core.settings.phoneSettings.typography.sizePt)
        assertEquals(before + 1.5f, settings.settings.value?.typography?.sizePt)
        assertEquals(before + 1.5f, reader.state.value.settings?.typography?.sizePt)

        // The Aa sheet's side margin steps the same way, one saved value per tap.
        val margin = core.settings.phoneSettings.pageLayout.marginsSides
        reader.stepSideMargin(1)
        reader.stepSideMargin(1)
        advanceUntilIdle()
        assertEquals(margin + 2, core.settings.phoneSettings.pageLayout.marginsSides)

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun appAppearanceIsIndependentOfReadingPaper() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()

        settings.onChoice(SettingIds.AppTheme, "warm")
        settings.onChoice(SettingIds.AppMode, "black")
        settings.onChoice(SettingIds.Animations, "off")
        advanceUntilIdle()
        assertEquals(Animations.Off, core.settings.phoneSettings.animations)
        assertEquals(AppearancePalette.Warm, core.settings.phoneSettings.appPalette)
        assertEquals(AppearanceMode.Black, core.settings.phoneSettings.appMode)
        assertEquals(Theme.Light, core.settings.phoneSettings.theme, "the app's theme leaves reading paper alone")
        assertEquals(Theme.GitHubDark, core.settings.phoneSettings.themeDark, "the app's theme leaves dark reading paper alone")
        settings.onChoice(SettingIds.PaperDark, "black")
        advanceUntilIdle()
        assertEquals(Theme.Black, core.settings.phoneSettings.themeDark)
        assertEquals(Theme.Light, core.settings.phoneSettings.theme)
        assertEquals(Theme.Light, reader.state.value.settings?.theme)
        assertEquals("Literata", core.settings.phoneSettings.typography.font)

        settings.setTheme(Theme.Sepia)
        advanceUntilIdle()
        assertEquals(Theme.Sepia, core.settings.phoneSettings.theme)
        assertEquals(Theme.Sepia, reader.state.value.settings?.theme)
        assertEquals(AppearancePalette.Warm, core.settings.phoneSettings.appPalette, "reading paper leaves the app's colors alone")
        assertEquals(AppearanceMode.Black, core.settings.phoneSettings.appMode)

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun languageChoiceAppliesLiveKeepsTheOpenPageAndSurvivesRecreation() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            locales = listOf(LocaleInfo("en", "English"), LocaleInfo("es", "Español"))
        }
        val platform = FakeLanguagePlatform(storesChoice = false, phoneTags = listOf("en"))
        val settings = SettingsViewModel(core, platform)
        settings.openRoot()
        // Appearance and Reading theme link to each other without piling up.
        settings.openPage(SettingsPage.Appearance)
        settings.openPage(SettingsPage.ReadingTheme)
        settings.openPage(SettingsPage.Appearance)
        assertEquals(listOf(SettingsPage.Root, SettingsPage.Appearance), settings.state.value.path)
        // A search opened from Appearance stays on the way back.
        settings.openSearch()
        settings.openResult(SettingsTarget.Page(SettingsPage.ReadingTheme))
        settings.openPage(SettingsPage.Appearance)
        repeat(2) { settings.back() }
        assertEquals(
            listOf(SettingsPage.Root, SettingsPage.Appearance, SettingsPage.Search),
            settings.state.value.path,
        )
        settings.back()
        settings.openPage(SettingsPage.Language)
        advanceUntilIdle()
        val path = settings.state.value.path
        assertEquals(listOf(SettingsPage.Root, SettingsPage.Appearance, SettingsPage.Language), path)

        settings.onChoice(SettingIds.AppLanguage, "es")
        advanceUntilIdle()
        assertEquals("es", core.settings.phoneSettings.language)
        assertEquals("es", settings.language.value.choice)
        assertEquals("es", settings.language.value.effective)
        assertEquals("Español", settings.language.value.resolvedName)
        assertEquals(path, settings.state.value.path, "the open page stays")
        assertEquals(listOf("en", "es"), core.appliedLanguages)
        assertEquals(emptyList<String?>(), platform.localeWrites, "older phones keep the choice in settings")

        // A new view-model after recreation loads the saved choice.
        val recreated = SettingsViewModel(core, platform)
        advanceUntilIdle()
        assertEquals("es", recreated.language.value.choice)
        assertEquals("es", recreated.language.value.effective)
        assertEquals("es", recreated.store.settings.value?.language)
        assertEquals(listOf("en", "es", "es"), core.appliedLanguages)

        settings.viewModelScope.cancel()
        recreated.viewModelScope.cancel()
    }

    @Test
    fun systemPerAppLanguageAndVersoShareOneChoice() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            locales = listOf(LocaleInfo("en", "English"), LocaleInfo("es", "Español"))
        }
        val platform = FakeLanguagePlatform(storesChoice = true, phoneTags = listOf("de-AT", "en"))
        val settings = SettingsViewModel(core, platform)
        advanceUntilIdle()

        settings.onChoice(SettingIds.AppLanguage, "es")
        advanceUntilIdle()
        assertEquals("es", platform.appLocaleTag)
        assertEquals(listOf<String?>("es"), platform.localeWrites)
        assertEquals("es", settings.language.value.choice)

        // Android's per-app setting survives a new screen and is shown by the page.
        val recreated = SettingsViewModel(core, platform)
        advanceUntilIdle()
        assertEquals("es", recreated.language.value.choice)
        assertEquals("es", recreated.language.value.effective)
        assertEquals("es", recreated.language.value.dictionaryLanguage)
        val languagePage = settingsPage(SettingsPage.Language, core.settings.phoneSettings, language = recreated.language.value)
        val choice = languagePage.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.AppLanguage }
        assertEquals("es", choice.selected)
        assertEquals(listOf("phone", "en", "es"), choice.options.map { it.value })

        // A change from the system settings page (empty app locales) is followed live.
        platform.appLocaleTag = null
        platform.refresh()
        advanceUntilIdle()
        assertEquals(FOLLOW_PHONE, settings.language.value.choice)
        assertEquals("de-AT", settings.language.value.dictionaryLanguage)
        assertEquals("en", settings.language.value.effective)

        settings.onChoice(SettingIds.AppLanguage, "es")
        advanceUntilIdle()
        settings.onChoice(SettingIds.AppLanguage, FOLLOW_PHONE)
        advanceUntilIdle()
        assertEquals(null, platform.appLocaleTag)
        assertEquals(listOf<String?>("es", "es", null), platform.localeWrites)
        assertEquals(FOLLOW_PHONE, settings.language.value.choice)
        assertEquals("en", settings.language.value.effective)

        settings.viewModelScope.cancel()
        recreated.viewModelScope.cancel()
    }

    @Test
    fun unsupportedPhoneLanguageFallsBackToEnglishAndSaysWhy() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            locales = listOf(LocaleInfo("en", "English"), LocaleInfo("es", "Español"))
        }
        val platform = FakeLanguagePlatform(storesChoice = false, phoneTags = listOf("de"))
        val settings = SettingsViewModel(core, platform)
        advanceUntilIdle()
        val state = settings.language.value
        assertEquals(FOLLOW_PHONE, state.choice)
        assertEquals("en", state.effective)
        assertTrue(state.phoneUnsupported)
        assertEquals("de", state.dictionaryLanguage)
        assertEquals("Deutsch", state.phoneName)
        val page = settingsPage(SettingsPage.Language, core.settings.phoneSettings, language = state)
        val row = page.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.AppLanguage }
        val follow = row.options.first { it.value == FOLLOW_PHONE }
        val hint = follow.hint as SettingText.Key
        assertEquals("settings-language-unsupported", hint.id)
        assertEquals("Deutsch", hint.args["name"])

        // An unsupported explicit system language also falls back to English.
        val explicit = FakeLanguagePlatform(storesChoice = true, appLocaleTag = "fr", phoneTags = listOf("en"))
        val other = SettingsViewModel(core, explicit)
        advanceUntilIdle()
        assertEquals("en", other.language.value.effective)
        assertEquals("en", other.language.value.choice)
        assertTrue(core.appliedLanguages.contains("en"))

        settings.viewModelScope.cancel()
        other.viewModelScope.cancel()
    }

    @Test
    fun languageChangeLeavesBooksAndOtherSettingsUntouched() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            locales = listOf(LocaleInfo("en", "English"), LocaleInfo("es", "Español"))
            library.librarySnapshot.value = LibrarySnapshot(
                revision = 1, partial = false, cached = false,
                books = listOf(
                    BookItem(
                        id = "dune", title = "Dune", authors = "Frank Herbert", series = "", seriesIndex = "",
                        seriesNumber = "", format = "epub", coverKey = null, available = true,
                    ),
                ),
            )
            settings.phoneSettings = settings.phoneSettings.copy(
                theme = Theme.Sepia,
                appPalette = AppearancePalette.Warm,
                appMode = AppearanceMode.Black,
                typography = settings.phoneSettings.typography.copy(font = "Literata", sizePt = 14f),
                pageLayout = settings.phoneSettings.pageLayout.copy(marginsSides = 6),
            )
        }
        val settings = SettingsViewModel(core, FakeLanguagePlatform(phoneTags = listOf("es")))
        advanceUntilIdle()
        assertEquals("es", settings.language.value.effective)

        settings.onChoice(SettingIds.AppLanguage, "en")
        advanceUntilIdle()
        assertEquals("en", core.settings.phoneSettings.language)
        assertEquals("en", settings.language.value.effective)
        val snapshot = core.library.librarySnapshot.value
        assertEquals("Dune", snapshot?.books?.first()?.title, "book titles stay as they are")
        assertEquals("Frank Herbert", snapshot?.books?.first()?.authors)
        assertEquals(Theme.Sepia, core.settings.phoneSettings.theme)
        assertEquals(AppearancePalette.Warm, core.settings.phoneSettings.appPalette)
        assertEquals(AppearanceMode.Black, core.settings.phoneSettings.appMode)
        assertEquals("Literata", core.settings.phoneSettings.typography.font)
        assertEquals(14f, core.settings.phoneSettings.typography.sizePt)
        assertEquals(6, core.settings.phoneSettings.pageLayout.marginsSides)

        settings.viewModelScope.cancel()
    }

    @Test
    fun pageLayoutChoicesSaveLiveAndHoldingAFieldMarksItOnItsPage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store,
        )
        reader.open("book", screen)
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        val changesBefore = session.settingsChanges

        settings.onChoice(SettingIds.LayoutHeader, "title")
        settings.onChoice(SettingIds.LayoutFooterLeft, "nothing")
        settings.onChoice(SettingIds.ProgressBar, "chapters")
        settings.onChoice(SettingIds.ProgressScope, "chapter")
        settings.onChoice(SettingIds.PageNumbers, "book")
        settings.onRange(SettingIds.MarginSides, 0)
        settings.onRange(SettingIds.MarginTop, 3)
        settings.onRange(SettingIds.MarginBottom, 12)
        advanceUntilIdle()
        val saved = core.settings.phoneSettings
        val layout = saved.pageLayout
        assertTrue(layout.top.on)
        assertEquals(BarItem.BookTitle, layout.top.center)
        assertEquals(null, layout.bottom.left)
        assertEquals(BarItem.TimeLeftChapter, layout.bottom.right, "the other footer side stays")
        assertTrue(layout.bottom.on)
        assertTrue(layout.chapterMarks)
        assertEquals(ProgressScope.Chapter, saved.progressScope)
        assertEquals(PageNumberSource.Book, saved.pageNumbers)
        assertEquals(0, layout.marginsSides)
        assertEquals(3, layout.marginsTop)
        assertEquals(12, layout.marginsBottom)
        assertTrue(session.settingsChanges > changesBefore, "live reader settings follow")

        // Restoring the left side and hiding the right turns the bar off only
        // when both are empty; the sides stay independent.
        settings.onChoice(SettingIds.LayoutFooterLeft, "page")
        settings.onChoice(SettingIds.LayoutFooterRight, "nothing")
        advanceUntilIdle()
        assertEquals(BarItem.Page, core.settings.phoneSettings.pageLayout.bottom.left)
        assertEquals(null, core.settings.phoneSettings.pageLayout.bottom.right)
        assertTrue(core.settings.phoneSettings.pageLayout.bottom.on)
        settings.onChoice(SettingIds.LayoutFooterLeft, "nothing")
        advanceUntilIdle()
        assertEquals(null, core.settings.phoneSettings.pageLayout.bottom.left)
        assertFalse(core.settings.phoneSettings.pageLayout.bottom.on)

        settings.openPageLayout(markRowId = SettingIds.LayoutFooterRight, fixed = true)
        assertEquals(SettingsPage.PageLayout, settings.state.value.page)
        assertEquals(1, settings.state.value.depth)
        assertEquals(SettingsOrigin(fromReader = true, fixedPage = true), settings.state.value.origin)
        val mark = assertNotNull(settings.state.value.mark)
        assertEquals(SettingsPage.PageLayout, mark.page)
        assertEquals(1, mark.depth)
        assertEquals(SettingIds.LayoutFooterRight, mark.rowId)
        settings.finishMark(mark)
        assertNull(settings.state.value.mark)
        settings.back()
        assertNull(settings.state.value.page, "Back returns from the directly opened page to the reader")

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun textRangeDragsPreviewThenSaveAndThePageLeavingEndThePreview() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store)
        settings.setPreviewHooks(preview = { reader.previewTypography(it) }, end = reader::endPreview)
        reader.open("book", screen)
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession

        // A drag previews the unsaved value; nothing is saved and the sample follows it.
        settings.openPage(SettingsPage.Text)
        advanceUntilIdle()
        settings.previewTextRange(SettingIds.Weight, 600)
        advanceUntilIdle()
        assertEquals(400, core.settings.phoneSettings.typography.weight, "a drag saves nothing")
        assertEquals(listOf(600), session.previewCalls.map { it.weight })
        assertEquals(600, settings.textDraft.value?.typography?.weight)

        // Releasing saves it and ends the preview after the save.
        settings.onRange(SettingIds.Weight, 600)
        advanceUntilIdle()
        assertEquals(600, core.settings.phoneSettings.typography.weight)
        assertNull(settings.textDraft.value)
        assertEquals(1, session.endPreviewCalls)

        // A drag back to the saved value saves nothing but still ends the preview.
        settings.previewTextRange(SettingIds.Weight, 600)
        advanceUntilIdle()
        val updates = core.settings.updates.size
        settings.onRange(SettingIds.Weight, 600)
        advanceUntilIdle()
        assertEquals(updates, core.settings.updates.size, "the unchanged value is not saved again")
        assertEquals(2, session.endPreviewCalls)

        // Brightness drags dim the preview without laying the passage out again.
        settings.previewTextRange(SettingIds.Brightness, 60)
        advanceUntilIdle()
        assertEquals(60, settings.textDraft.value?.brightness)
        assertEquals(2, session.previewCalls.size, "brightness is not typography")
        settings.onRange(SettingIds.Brightness, 60)
        advanceUntilIdle()
        assertEquals(60, core.settings.phoneSettings.brightness)
        assertEquals(3, session.endPreviewCalls)

        // Leaving the Text page and closing Settings end a preview too.
        settings.openPage(SettingsPage.Text)
        settings.previewTextRange(SettingIds.LineSpacing, 150)
        advanceUntilIdle()
        settings.openPage(SettingsPage.Typeface)
        advanceUntilIdle()
        assertNull(settings.textDraft.value)
        assertEquals(4, session.endPreviewCalls)
        settings.previewTextRange(SettingIds.LineSpacing, 150)
        advanceUntilIdle()
        settings.close()
        advanceUntilIdle()
        assertEquals(5, session.endPreviewCalls)
        val asked = session.previewCalls.size
        settings.previewTextRange(SettingIds.LineSpacing, 155)
        advanceUntilIdle()
        assertEquals(asked, session.previewCalls.size, "a drag step after the page closed starts nothing")

        // Without a preview image (a fixed page or a book that can't lay out in
        // part) the drag still saves on release.
        session.previewUnavailable = true
        settings.openPage(SettingsPage.Text)
        settings.previewTextRange(SettingIds.LineSpacing, 150)
        advanceUntilIdle()
        assertEquals(150, settings.textDraft.value?.typography?.lineSpacing)
        settings.onRange(SettingIds.LineSpacing, 150)
        advanceUntilIdle()
        assertEquals(150, core.settings.phoneSettings.typography.lineSpacing)

        // A cancelled drag, and the app going to the background, end the
        // preview without saving the value it showed.
        settings.previewTextRange(SettingIds.LineSpacing, 160)
        advanceUntilIdle()
        assertEquals(160, settings.textDraft.value?.typography?.lineSpacing)
        settings.endTextPreview()
        advanceUntilIdle()
        assertNull(settings.textDraft.value)
        assertEquals(7, session.endPreviewCalls)
        assertEquals(150, core.settings.phoneSettings.typography.lineSpacing, "the cancelled value is not saved")

        // The preview ends only once the new value is saved, so the book is laid out once.
        val savedAtEnd = mutableListOf<Int>()
        settings.setPreviewHooks(preview = {}, end = { savedAtEnd += core.settings.phoneSettings.typography.weight })
        settings.previewTextRange(SettingIds.Weight, 700)
        settings.onRange(SettingIds.Weight, 700)
        advanceUntilIdle()
        assertEquals(listOf(700), savedAtEnd)

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }

    @Test
    fun aMarginSliderMoveSavesOnceSoTheBookIsLaidOutOnce() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        settings.openPage(SettingsPage.PageLayout)
        advanceUntilIdle()
        val sides = core.settings.phoneSettings.pageLayout.marginsSides
        val saves = core.settings.updates.size
        listOf(8, 12, 15).forEach { settings.previewTextRange(SettingIds.MarginSides, it) }
        advanceUntilIdle()
        assertEquals(saves, core.settings.updates.size, "a moving slider saves nothing, so nothing is laid out")
        assertEquals(15, settings.marginDraft.value?.marginsSides)
        assertEquals(sides, core.settings.phoneSettings.pageLayout.marginsSides)

        settings.onRange(SettingIds.MarginSides, 15)
        advanceUntilIdle()
        assertEquals(saves + 1, core.settings.updates.size)
        assertEquals(15, core.settings.phoneSettings.pageLayout.marginsSides)
        assertNull(settings.marginDraft.value)

        settings.previewTextRange(SettingIds.MarginTop, 9)
        settings.dropDrafts()
        assertNull(settings.marginDraft.value, "a slider gone mid-drag drops it")

        settings.previewTextRange(SettingIds.MarginTop, 9)
        settings.close()
        assertNull(settings.marginDraft.value, "leaving drops a drag")
        settings.viewModelScope.cancel()
    }

    @Test
    fun resetReadingSettingsOffersUndoAndTheLiveReaderFollows() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settings = SettingsViewModel(core)
        val reader = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = settings.store)
        reader.open("book", screen)
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        settings.setFont("Noto Serif")
        settings.setBrightness(60)
        settings.setTheme(Theme.Sepia)
        settings.setBookmarkCorner(false)
        settings.setBookStyles(false)
        settings.setHighlightStyle(HighlightStyle.Underline)
        settings.setHighlightColor(HighlightColor.Blue)
        advanceUntilIdle()
        val changesBefore = session.settingsChanges

        settings.resetReading()
        advanceUntilIdle()
        assertEquals("Literata", core.settings.phoneSettings.typography.font)
        assertEquals(100, core.settings.phoneSettings.brightness)
        assertEquals(Theme.Light, core.settings.phoneSettings.theme)
        assertTrue(core.settings.phoneSettings.bookmarkCorner)
        assertTrue(core.settings.phoneSettings.typography.bookStyles)
        assertEquals(HighlightMark(), core.settings.phoneSettings.highlight)
        assertEquals(settings.settings.value, reader.state.value.settings)
        assertTrue(session.settingsChanges > changesBefore, "the open book follows the reset")
        val notice = assertNotNull(settings.notice.value)
        assertEquals("settings-reset-done", notice.messageId)
        val undo = assertNotNull(notice.undo)
        settings.noticeShown(notice.id)
        assertNull(settings.notice.value)

        // Undo restores what the reset changed, in one save.
        settings.undoReadingReset(undo)
        advanceUntilIdle()
        assertEquals("Noto Serif", core.settings.phoneSettings.typography.font)
        assertEquals(60, core.settings.phoneSettings.brightness)
        assertEquals(Theme.Sepia, core.settings.phoneSettings.theme)
        assertFalse(core.settings.phoneSettings.bookmarkCorner)
        assertFalse(core.settings.phoneSettings.typography.bookStyles)
        assertEquals(HighlightMark(HighlightStyle.Underline, HighlightColor.Blue), core.settings.phoneSettings.highlight)
        assertEquals(settings.settings.value, reader.state.value.settings)

        // A field changed after the reset keeps its new value when Undo runs.
        settings.resetReading()
        advanceUntilIdle()
        val second = assertNotNull(settings.notice.value)
        val secondUndo = assertNotNull(second.undo)
        settings.setBrightness(70)
        advanceUntilIdle()
        settings.undoReadingReset(secondUndo)
        advanceUntilIdle()
        assertEquals(70, core.settings.phoneSettings.brightness, "a value changed since the reset stays")

        reader.viewModelScope.cancel()
        settings.viewModelScope.cancel()
    }
}
