package app.versoreader.shared

import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.AbstractApplier
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Composition
import androidx.compose.runtime.MonotonicFrameClock
import androidx.compose.runtime.Recomposer
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.core.ReaderCue
import app.versoreader.shared.core.ReaderNarration
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.Theme
import app.versoreader.shared.firstlaunch.FirstLaunchViewModel
import app.versoreader.shared.home.HomeViewModel
import app.versoreader.shared.imports.ImportViewModel
import app.versoreader.shared.playback.AudioPlayerViewModel
import app.versoreader.shared.playback.SessionAudioPlayer
import app.versoreader.shared.reader.ReaderDisplay
import app.versoreader.shared.reader.ReaderPageImage
import app.versoreader.shared.reader.ReaderSheet
import app.versoreader.shared.reader.ReaderTextPreview
import app.versoreader.shared.reader.ReaderUiState
import app.versoreader.shared.reader.ReaderViewport
import app.versoreader.shared.storyteller.StorytellerBrowserViewModel
import app.versoreader.shared.test.FakeAudioBackend
import app.versoreader.shared.test.FakeImageBitmap
import app.versoreader.shared.test.FakeImporter
import app.versoreader.shared.core.BatteryReading
import app.versoreader.shared.design.showUndo
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LocaleInfo
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.Strings
import app.versoreader.shared.dictionaries.DictionariesViewModel
import app.versoreader.shared.library.BookActionsViewModel
import app.versoreader.shared.library.LibraryViewModel
import app.versoreader.shared.notes.NotesViewModel
import app.versoreader.shared.reader.LookupTool
import app.versoreader.shared.reader.ReaderActions
import app.versoreader.shared.reader.ReaderViewModel
import app.versoreader.shared.reader.testSelection
import app.versoreader.shared.settings.SettingIds
import app.versoreader.shared.settings.SettingsPage
import app.versoreader.shared.settings.SettingsViewModel
import app.versoreader.shared.settings.StorytellerSettingsViewModel
import app.versoreader.shared.settings.SyncSettingsViewModel
import app.versoreader.shared.stats.StatsViewModel
import app.versoreader.shared.test.FakeFileSaver
import app.versoreader.shared.test.FakeLanguagePlatform
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.test.assertSame
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain

/** Headless Compose tests for [App]'s extracted helper wiring. */
@OptIn(ExperimentalCoroutinesApi::class)
class AppWiringTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private class EmptyApplier : AbstractApplier<Unit>(Unit) {
        override fun insertTopDown(index: Int, instance: Unit) {}
        override fun insertBottomUp(index: Int, instance: Unit) {}
        override fun remove(index: Int, count: Int) {}
        override fun move(from: Int, to: Int, count: Int) {}
        override fun onClear() {}
    }

    private object ImmediateFrameClock : MonotonicFrameClock {
        private var frameNanos = 0L
        override suspend fun <R> withFrameNanos(onFrame: (frameTimeNanos: Long) -> R): R {
            frameNanos += 16_000_000L
            return onFrame(frameNanos)
        }
    }

    private val strings = object : Strings {
        override val code: String = "en"
        override val name: String = "English"
        override fun t(id: String): String = id
        override fun fmt(id: String, args: Map<String, String>): String =
            "$id:${args.entries.sortedBy { it.key }.joinToString(",") { "${it.key}=${it.value}" }}"
        override fun count(id: String, count: Long): String = "$id:$count"
    }

    private suspend fun TestScope.runHeadless(content: @Composable () -> Unit, block: suspend () -> Unit) {
        val recomposer = Recomposer(coroutineContext + ImmediateFrameClock)
        val runner = launch(ImmediateFrameClock) { recomposer.runRecomposeAndApplyChanges() }
        val composition = Composition(EmptyApplier(), recomposer)
        try {
            composition.setContent(content)
            advanceUntilIdle()
            block()
        } finally {
            composition.dispose()
            recomposer.cancel()
            runner.cancel()
        }
    }

    @Test
    fun finishNoticeWaitsAcrossNotesAndShowsUndoSnackbarOnceHomeIsShown() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.library.librarySnapshot.value = LibrarySnapshot(
            books = listOf(
                BookItem(
                    id = "book",
                    title = "Dune",
                    authors = "Frank Herbert",
                    series = "",
                    seriesIndex = "",
                    seriesNumber = "",
                    format = "EPUB",
                    coverKey = null,
                    available = true,
                    status = BookStatus.Reading,
                    progress = 9900,
                ),
            ),
            revision = 1L,
            partial = false,
            cached = false,
        )
        val snackbar = SnackbarHostState()
        val bookActionsVm = BookActionsViewModel(core)
        val libraryVm = LibraryViewModel(core, SettingsStore(core))
        val settingsVm = SettingsViewModel(core, FakeLanguagePlatform())
        val syncVm = SyncSettingsViewModel(core)
        val storytellerVm = StorytellerSettingsViewModel(core)
        val notesVm = NotesViewModel(core, FakeSharing(), FakeFileSaver())
        val statsVm = StatsViewModel(core)
        val dictionariesVm = DictionariesViewModel(core) { BatteryReading(percent = 80, charging = false) }
        val readerVm = ReaderViewModel(core, FakePageDecoder(), FakeSharing())

        var readerVisible by mutableStateOf(true)
        var tab by mutableStateOf(Tab.Notes)
        var playerVisible by mutableStateOf(true)

        try {
            runHeadless(
                content = {
                    AppNoticeEffects(
                        core = core,
                        currentStrings = strings,
                        actionSnackbar = snackbar,
                        bookActionsViewModel = bookActionsVm,
                        libraryViewModel = libraryVm,
                        settingsViewModel = settingsVm,
                        syncViewModel = syncVm,
                        storytellerViewModel = storytellerVm,
                        notesViewModel = notesVm,
                        statsViewModel = statsVm,
                        dictionariesViewModel = dictionariesVm,
                        readerVisible = readerVisible,
                        readerViewModel = readerVm,
                        playerVisible = playerVisible,
                        tab = tab,
                    )
                },
            ) {
                readerVm.open("book", ReaderScreen(400, 600, 160))
                advanceUntilIdle()
                val session = core.reader.value as FakeReaderSession
                val undo = FinishUndo("book", finishedAt = 200, rereadSince = 100)
                session.unseenFinish.value = undo
                readerVm.leave()
                advanceUntilIdle()

                // Reader closed onto Notes: finishNotice must stay queued until Home or Library is shown.
                readerVisible = false
                Snapshot.sendApplyNotifications()
                advanceUntilIdle()
                assertEquals(undo, readerVm.finishNotice.value)
                assertNull(snackbar.currentSnackbarData)

                // Switching from Notes to Home must wake snapshotFlow and show the undo snackbar.
                tab = Tab.Home
                Snapshot.sendApplyNotifications()
                advanceUntilIdle()
                assertNull(snackbar.currentSnackbarData, "the player lies over Home")

                playerVisible = false
                Snapshot.sendApplyNotifications()
                advanceUntilIdle()
                val shown = snackbar.currentSnackbarData
                assertNotNull(shown, "expected finish undo snackbar after switching to Home")
                assertEquals("common-undo", shown.visuals.actionLabel)

                shown.performAction()
                advanceUntilIdle()
                assertNull(readerVm.finishNotice.value)
                assertEquals(listOf(undo), core.bookActions.undoneFinishes)

                launch { snackbar.showUndo("action-hidden", "common-undo") }
                advanceUntilIdle()
                assertNotNull(snackbar.currentSnackbarData)
                readerVisible = true
                Snapshot.sendApplyNotifications()
                advanceUntilIdle()
                assertNull(snackbar.currentSnackbarData, "a notice doesn't follow into a book")
            }
        } finally {
            bookActionsVm.viewModelScope.cancel()
            libraryVm.viewModelScope.cancel()
            settingsVm.viewModelScope.cancel()
            syncVm.viewModelScope.cancel()
            notesVm.viewModelScope.cancel()
            statsVm.viewModelScope.cancel()
            dictionariesVm.viewModelScope.cancel()
            readerVm.viewModelScope.cancel()
        }
    }

    /** What the screens asked of the window last. */
    private class RecordingDisplay : ReaderDisplay {
        var lightBackground: Boolean? = null
        var immersive: Boolean? = null
        /** Whether the system bars were already to hide in the frame that showed the reader. */
        var immersiveAtOnce: Boolean? = null
        var active: Boolean? = null
        var rotation: Rotation? = null
        var volumeButtons: Boolean? = null
        var turn: (Boolean) -> Unit = {}

        @Composable
        override fun viewport() = ReaderViewport(ReaderScreen(400, 600, 160))

        @Composable
        override fun immersive(active: Boolean) {
            immersive = active
        }

        @Composable
        override fun systemBarAppearance(lightBackground: Boolean) {
            this.lightBackground = lightBackground
        }

        @Composable
        override fun readingEffects(
            active: Boolean,
            rotation: Rotation,
            keepScreenOn: Boolean,
            volumeButtons: Boolean,
            onTurn: (forward: Boolean) -> Unit,
        ) {
            if (active && this.active != true) immersiveAtOnce = immersive
            this.active = active
            this.rotation = rotation
            this.volumeButtons = volumeButtons
            turn = onTurn
        }
    }

    @Test
    fun aPageTurnLeavesTheAppAloneAndTheWindowFollowsTheReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings
            .copy(firstLaunchDone = true, volumeButtons = true, theme = Theme.Light)
        val player = SessionAudioPlayer(core, FakeAudioBackend(), FakeLanguagePlatform(), backgroundScope) { currentTime }
        val settingsVm = SettingsViewModel(core, FakeLanguagePlatform())
        val store = settingsVm.store
        val homeVm = HomeViewModel(core)
        val libraryVm = LibraryViewModel(core, store)
        val statsVm = StatsViewModel(core)
        val notesVm = NotesViewModel(core, FakeSharing(), FakeFileSaver())
        val dictionariesVm = DictionariesViewModel(core) { BatteryReading(percent = 80, charging = false) }
        val bookActionsVm = BookActionsViewModel(core)
        val importVm = ImportViewModel(core, FakeImporter())
        val firstLaunchVm = FirstLaunchViewModel(core, FakeImporter(), store)
        val readerVm = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = store, audioPlayer = player,
        )
        val playerVm = AudioPlayerViewModel(core, player, store)
        val browserVm = StorytellerBrowserViewModel(core)
        val display = RecordingDisplay()
        var compositions = 0
        var route: AppRoute? = null

        try {
            runHeadless(
                content = {
                    // As in AppContent, which reads nothing else that a turn could change.
                    compositions++
                    val now = rememberAppRoute(
                        tab = Tab.Home,
                        homeViewModel = homeVm,
                        libraryViewModel = libraryVm,
                        statsViewModel = statsVm,
                        notesViewModel = notesVm,
                        dictionariesViewModel = dictionariesVm,
                        bookActionsViewModel = bookActionsVm,
                        importViewModel = importVm,
                        firstLaunchViewModel = firstLaunchVm,
                        readerViewModel = readerVm,
                        playerViewModel = playerVm,
                        settingsViewModel = settingsVm,
                        storytellerBrowserViewModel = browserVm,
                    )
                    route = now
                    // A dark app, so that the light paper is told from it.
                    ReaderWindowEffects(display, now, dark = true, readerVm, settingsVm)
                },
            ) {
                // The flows write the states, and only then can what reads them compose again.
                suspend fun settle() = repeat(3) {
                    advanceUntilIdle()
                    Snapshot.sendApplyNotifications()
                    advanceUntilIdle()
                }
                assertEquals(Destination.Home, route?.target?.destination)
                assertEquals(listOf(false, false, false), listOf(display.lightBackground, display.immersive, display.active))

                readerVm.open("book", ReaderScreen(400, 600, 160))
                settle()
                val session = core.reader.value as FakeReaderSession
                assertEquals(Destination.Reader, route?.target?.destination)
                assertEquals(listOf(true, true, true), listOf(display.lightBackground, display.immersive, display.active))
                assertEquals(false, display.immersiveAtOnce, "the reader's first frame doesn't wait for the system")
                assertEquals(true, display.volumeButtons)

                // A rotation makes the activity again, with the reader on it from the start.
                val rotated = RecordingDisplay()
                runHeadless({ ReaderWindowEffects(rotated, assertNotNull(route), dark = true, readerVm, settingsVm) }) {
                    assertEquals(true, rotated.immersiveAtOnce, "the system bars don't come back for a frame")
                }

                val before = compositions
                display.turn(true)
                settle()
                readerVm.onSlideFinished(assertNotNull(readerVm.state.value.slide).id)
                settle()
                assertEquals(1, readerVm.state.value.page?.page?.page)
                readerVm.showControls()
                settle()
                assertEquals(false, display.immersive, "the system bars show with the controls")
                readerVm.toggleBars()
                settle()
                assertEquals(true, display.immersive)
                readerVm.openSearch()
                settle()
                assertEquals(false, display.volumeButtons, "the search results lie over the page")
                readerVm.closeSearch()
                settle()
                assertEquals(true, display.volumeButtons)
                readerVm.openContents()
                settle()
                assertEquals(false, display.volumeButtons, "a sheet covers the page")
                readerVm.dismissSheet()
                settingsVm.setTheme(Theme.Dark)
                settingsVm.setRotation(Rotation.Landscape)
                settle()
                assertEquals(false, display.lightBackground)
                assertEquals(Rotation.Landscape, display.rotation)
                session.narration.value = ReaderNarration(listOf(ReaderCue(0, 0, null)), place = null)
                settle()
                assertEquals(false, display.volumeButtons, "a readaloud leaves them to the phone")
                assertEquals(before, compositions, "nothing in the open book recomposes the app")

                settingsVm.openRoot()
                settle()
                assertEquals(Destination.Settings, route?.target?.destination)
                assertEquals(listOf(false, false), listOf(display.immersive, display.active))
            }
        } finally {
            listOf(
                settingsVm, homeVm, libraryVm, statsVm, notesVm, dictionariesVm, bookActionsVm, importVm,
                firstLaunchVm, readerVm, playerVm, browserVm,
            ).forEach { it.viewModelScope.cancel() }
        }
    }

    @Test
    fun settingsPreviewsShowTheOpenBooksPageInItsLatestLayout() {
        val session = FakeReaderSession("book")
        val layout = assertNotNull(session.layout.value)
        val drawn = FakeImageBitmap()
        val unsaved = FakeImageBitmap()
        val open = ReaderUiState(visible = true, layout = layout, page = ReaderPageImage(assertNotNull(session.page.value), drawn))
        assertSame(drawn, open.layoutPreview()?.bitmap)
        assertEquals("Book", open.layoutPreview()?.title)
        assertSame(drawn, open.textPagePreview()?.bitmap)

        val relaid = open.copy(layout = layout.copy(generation = layout.generation + 1))
        assertNull(assertNotNull(relaid.layoutPreview()).bitmap, "its page isn't drawn yet")
        assertNull(assertNotNull(relaid.textPagePreview()).bitmap)
        assertSame(unsaved, relaid.copy(textPreview = ReaderTextPreview(1, unsaved)).textPagePreview()?.bitmap)

        val fixed = open.copy(layout = layout.copy(fixed = true))
        assertNotNull(fixed.layoutPreview())
        assertNull(fixed.textPagePreview(), "a comic has no text to set")
        for (closed in listOf(ReaderUiState(), open.copy(visible = false))) {
            assertNull(closed.layoutPreview())
            assertNull(closed.textPagePreview())
        }
    }

    @Test
    fun audioSettingsFromTheReadaloudSheetReturnToTheBook() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val settingsVm = SettingsViewModel(core)
        val dictionariesVm = DictionariesViewModel(core) { BatteryReading(percent = 80, charging = false) }
        val notesVm = NotesViewModel(core, FakeSharing(), FakeFileSaver())
        val readerVm = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = settingsVm.store)
        var actions: ReaderActions? = null
        try {
            runHeadless(
                content = {
                    actions = rememberReaderActions(
                        readerViewModel = readerVm,
                        dictionariesViewModel = dictionariesVm,
                        settingsViewModel = settingsVm,
                        notesViewModel = notesVm,
                        rotates = false,
                        onListen = {},
                        onListenOnly = {},
                    )
                },
            ) {
                readerVm.open("book", ReaderScreen(400, 600, 160))
                advanceUntilIdle()
                val readaloud = requireNotNull(actions).readaloud
                readaloud.onSheet(ReaderSheet.Readaloud)
                assertEquals(ReaderSheet.Readaloud, readerVm.state.value.sheet)
                readaloud.onAudioSettings()
                assertNull(readerVm.state.value.sheet)
                assertEquals(SettingsPage.Audio, settingsVm.state.value.page)
                assertTrue(settingsVm.state.value.origin.fromReader)
                settingsVm.back()
                assertNull(settingsVm.state.value.page)
                assertTrue(readerVm.state.value.visible)
            }
        } finally {
            settingsVm.viewModelScope.cancel()
            dictionariesVm.viewModelScope.cancel()
            notesVm.viewModelScope.cancel()
            readerVm.viewModelScope.cancel()
        }
    }

    @Test
    fun readerLookupTabReadsUpdatedAppLanguageAfterRuntimeLanguageChange() = runTest(dispatcher) {
        val core = FakeVersoCore().apply {
            locales = listOf(LocaleInfo("en", "English"), LocaleInfo("fr", "Français"))
        }
        val languagePlatform = FakeLanguagePlatform(phoneTags = listOf("en"))
        val settingsVm = SettingsViewModel(core, languagePlatform)
        val dictionariesVm = DictionariesViewModel(core) { BatteryReading(percent = 80, charging = false) }
        val notesVm = NotesViewModel(core, FakeSharing(), FakeFileSaver())
        val readerVm = ReaderViewModel(core, FakePageDecoder(), FakeSharing())

        var actions: ReaderActions? = null

        try {
            runHeadless(
                content = {
                    actions = rememberReaderActions(
                        readerViewModel = readerVm,
                        dictionariesViewModel = dictionariesVm,
                        settingsViewModel = settingsVm,
                        notesViewModel = notesVm,
                        rotates = false,
                        onListen = {},
                        onListenOnly = {},
                    )
                },
            ) {
                assertEquals("en", settingsVm.language.value.effective)
                val captured = requireNotNull(actions)

                // Change the app language after rememberReaderActions has already been created.
                settingsVm.onChoice(SettingIds.AppLanguage, "fr")
                advanceUntilIdle()
                assertEquals("fr", settingsVm.language.value.effective)

                readerVm.open("book", ReaderScreen(400, 600, 160))
                advanceUntilIdle()
                val session = core.reader.value as FakeReaderSession
                session.showSelection(testSelection("bonjour"))
                advanceUntilIdle()
                readerVm.lookupSelection()
                advanceUntilIdle()

                captured.lookup.onTab(LookupTool.Translate)
                advanceUntilIdle()

                assertEquals("fr", core.online.translations.single().target)
            }
        } finally {
            settingsVm.viewModelScope.cancel()
            dictionariesVm.viewModelScope.cancel()
            notesVm.viewModelScope.cancel()
            readerVm.viewModelScope.cancel()
        }
    }
}
