package app.versoreader.shared

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppLanguageState
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.core.AudioPlayer
import app.versoreader.shared.core.AudioPoint
import app.versoreader.shared.core.BatteryMonitor
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.EnglishLanguagePlatform
import app.versoreader.shared.core.FileSaver
import app.versoreader.shared.core.LanguagePlatform
import app.versoreader.shared.core.NoteEntry
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesJump
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.notesJump
import app.versoreader.shared.core.Reports
import app.versoreader.shared.core.Sharing
import app.versoreader.shared.core.SleepTimer
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.design.AlertDialog
import app.versoreader.shared.design.InterfaceMode
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Palette
import app.versoreader.shared.design.PressIndication
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.reducedMotion
import app.versoreader.shared.design.rippleConfiguration
import app.versoreader.shared.design.toAppearancePalette
import app.versoreader.shared.design.toPalette
import app.versoreader.shared.design.VersoNoticeHost
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.design.showUndo
import app.versoreader.shared.dictionaries.DictionariesViewModel
import app.versoreader.shared.dictionaries.manageErrorSpec
import app.versoreader.shared.discovery.DiscoveryNotice
import app.versoreader.shared.discovery.DiscoveryViewModel
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.firstlaunch.FirstLaunchViewModel
import app.versoreader.shared.firstlaunch.SampleReadaloudCard
import app.versoreader.shared.home.HomeViewModel
import app.versoreader.shared.i18n.DisplayStrings
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportDialogs
import app.versoreader.shared.imports.ImportViewModel
import app.versoreader.shared.imports.Importer
import app.versoreader.shared.library.BookActionsSheets
import app.versoreader.shared.library.BookActionsViewModel
import app.versoreader.shared.library.CompanionViewModel
import app.versoreader.shared.library.LibraryViewModel
import app.versoreader.shared.library.LocalBookPresses
import app.versoreader.shared.library.LocalNewerPlaces
import app.versoreader.shared.library.UndoKind
import app.versoreader.shared.library.newerPlaces
import app.versoreader.shared.notes.NotesActions
import app.versoreader.shared.notes.NotesViewModel
import app.versoreader.shared.notes.plainText
import app.versoreader.shared.playback.AudioPlayerActions
import app.versoreader.shared.playback.AudioPlayerScreen
import app.versoreader.shared.playback.AudioPlayerViewModel
import app.versoreader.shared.playback.PlayerSheetActions
import app.versoreader.shared.playback.SoundActions
import app.versoreader.shared.playback.listedBook
import app.versoreader.shared.playback.playerOptions
import app.versoreader.shared.reader.FooterTarget
import app.versoreader.shared.reader.LinkOpener
import app.versoreader.shared.reader.LookupActions
import app.versoreader.shared.reader.NarrationPlayer
import app.versoreader.shared.reader.ReadaloudActions
import app.versoreader.shared.reader.TranslationActions
import app.versoreader.shared.reader.WikipediaActions
import app.versoreader.shared.reader.PageDecoder
import app.versoreader.shared.reader.ReaderActions
import app.versoreader.shared.reader.ReaderDisplay
import app.versoreader.shared.reader.ReaderFinishActions
import app.versoreader.shared.reader.ReaderFinishHost
import app.versoreader.shared.reader.ReaderViewModel
import app.versoreader.shared.reader.ReaderViewport
import app.versoreader.shared.reader.readerFailureSpec
import app.versoreader.shared.reports.FeedbackScreen
import app.versoreader.shared.reports.FeedbackViewModel
import app.versoreader.shared.settings.SettingIds
import app.versoreader.shared.settings.SettingsActions
import app.versoreader.shared.settings.SettingsPage
import app.versoreader.shared.settings.SettingsScreen
import app.versoreader.shared.settings.SettingsSearchScreen
import app.versoreader.shared.settings.SettingsTarget
import app.versoreader.shared.settings.SettingsViewModel
import app.versoreader.shared.settings.StorytellerSettingsViewModel
import app.versoreader.shared.settings.SyncSettingsViewModel
import app.versoreader.shared.settings.TypefacePage
import app.versoreader.shared.settings.readingDirectionFromSettingValue
import app.versoreader.shared.settings.resolve
import app.versoreader.shared.stats.StatsActions
import app.versoreader.shared.stats.StatsSheets
import app.versoreader.shared.stats.StatsViewModel
import app.versoreader.shared.storyteller.StorytellerBrowserViewModel
import coil3.ImageLoader
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** Whether movement is off: by the Animations setting, the phone or the debug mode. */
val LocalReducedMotion = staticCompositionLocalOf { false }

/** What the saved settings decide for the whole app, whichever screen shows. */
private data class AppLook(val palette: AppearancePalette, val mode: AppearanceMode, val animations: Animations)

/** The app's root screen: strings, error state and the navigation shell. */
@Composable
fun App(
    core: VersoCore,
    importer: Importer,
    sharing: Sharing,
    fileSaver: FileSaver,
    imageLoader: ImageLoader,
    pageDecoder: PageDecoder,
    linkOpener: LinkOpener,
    readerDisplay: ReaderDisplay,
    battery: BatteryMonitor,
    audioPlayer: AudioPlayer,
    sleepTimer: SleepTimer,
    mode: InterfaceMode? = null,
    /** Hears the light or dark setting, or [mode] in its place: at the start and when it changes. */
    onMode: (InterfaceMode) -> Unit = {},
    /** The phone's own choice; [onReducedMotion] hears what it comes to with the Animations setting. */
    reducedMotion: Boolean = false,
    onReducedMotion: (Boolean) -> Unit = {},
    languagePlatform: LanguagePlatform = EnglishLanguagePlatform,
    appVersion: String = "",
    /** A layout direction to use instead of the app language's. */
    rightToLeft: Boolean? = null,
    onReady: () -> Unit = {},
) {
    val strings = core.strings.collectAsState().value
    val openError = core.openError.collectAsState().value
    val viewport = readerDisplay.viewport()
    val rotates = readerDisplay.rotates()
    val coreKey = core.hashCode()
    val settingsViewModel: SettingsViewModel = viewModel(
        key = "settings:$coreKey",
        factory = viewModelFactory {
            initializer {
                SettingsViewModel(core, languagePlatform)
            }
        },
    )
    val look by settingsViewModel.settings.collectPart { it?.run { AppLook(appPalette, appMode, animations) } }
    val autoMove by settingsViewModel.settings.collectPart { it?.syncAuto == true }
    val language by settingsViewModel.language.collectAsState()
    val syncOffers by core.sync.offers.collectAsState()
    val newerPlaces = remember(syncOffers, autoMove) { newerPlaces(syncOffers, autoMove) }
    val currentStrings = strings
    // Draw nothing until settings and language are ready, so the first frame already
    // has the saved palette, mode and strings instead of flashing defaults.
    // Settings that can't be read still leave a usable app with the default look.
    if (currentStrings == null || (openError == null && !language.ready)) return
    SideEffect(onReady)
    val stillness = reducedMotion(look?.animations, phone = reducedMotion)
    SideEffect { onReducedMotion(stillness) }
    val palette = (look?.palette ?: AppearancePalette.Modern).toPalette()
    val resolvedMode = mode ?: when (look?.mode ?: AppearanceMode.System) {
        AppearanceMode.System -> InterfaceMode.System
        AppearanceMode.Light -> InterfaceMode.Light
        AppearanceMode.Dark -> InterfaceMode.Dark
        AppearanceMode.Black -> InterfaceMode.Black
    }
    LaunchedEffect(resolvedMode) { onMode(resolvedMode) }
    val dark = when (resolvedMode) {
        InterfaceMode.System -> isSystemInDarkTheme()
        InterfaceMode.Light -> false
        InterfaceMode.Dark, InterfaceMode.Black -> true
    }
    val direction = if (rightToLeft ?: isRtlLanguage(currentStrings.code)) LayoutDirection.Rtl else LayoutDirection.Ltr
    VersoTheme(palette = palette, mode = resolvedMode) {
        Surface(modifier = Modifier.fillMaxSize()) {
            CompositionLocalProvider(
                LocalStrings provides currentStrings,
                LocalReducedMotion provides stillness,
                LocalRippleConfiguration provides rippleConfiguration(stillness),
                LocalIndication provides PressIndication,
                LocalNewerPlaces provides newerPlaces,
                LocalBookPresses provides core.library,
                LocalLayoutDirection provides direction,
            ) {
                if (openError != null) {
                    readerDisplay.systemBarAppearance(lightBackground = !dark)
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(text = tr("open-failed"))
                    }
                } else {
                    AppContent(
                        core = core,
                        coreKey = coreKey,
                        importer = importer,
                        sharing = sharing,
                        fileSaver = fileSaver,
                        imageLoader = imageLoader,
                        pageDecoder = pageDecoder,
                        linkOpener = linkOpener,
                        readerDisplay = readerDisplay,
                        battery = battery,
                        audioPlayer = audioPlayer,
                        sleepTimer = sleepTimer,
                        settingsViewModel = settingsViewModel,
                        currentStrings = currentStrings,
                        viewport = viewport,
                        rotates = rotates,
                        language = language,
                        palette = palette,
                        dark = dark,
                        appVersion = appVersion,
                    )
                }
            }
        }
    }
}

// Split out of App() (along with the action/notice/settings/overlay helpers below) so no
// minified DEX method approaches R8's 256-register limit (AGP 9.5.3 / R8 truncates registers
// above v255 in and-int/lit8 and causes a VerifyError at startup).
@Composable
private fun AppContent(
    core: VersoCore,
    coreKey: Int,
    importer: Importer,
    sharing: Sharing,
    fileSaver: FileSaver,
    imageLoader: ImageLoader,
    pageDecoder: PageDecoder,
    linkOpener: LinkOpener,
    readerDisplay: ReaderDisplay,
    battery: BatteryMonitor,
    audioPlayer: AudioPlayer,
    sleepTimer: SleepTimer,
    settingsViewModel: SettingsViewModel,
    currentStrings: Strings,
    viewport: ReaderViewport,
    rotates: Boolean,
    language: AppLanguageState,
    palette: Palette,
    dark: Boolean,
    appVersion: String,
) {
    // To the end of this composable. It reads only [AppRoute] and other rare changes of the view
    // models' states, each of which is collected whole by the host that shows it.
    beginTrace("verso.app")
    val homeViewModel: HomeViewModel = viewModel(
        key = "home:$coreKey",
        factory = viewModelFactory { initializer { HomeViewModel(core, audioPlayer.saves, settingsViewModel.store.goalCounting, settingsViewModel.settings) } },
    )
    val libraryViewModel: LibraryViewModel = viewModel(
        key = "library:$coreKey",
        factory = viewModelFactory { initializer { LibraryViewModel(core, settingsViewModel.store) } },
    )
    val bookActionsViewModel: BookActionsViewModel = viewModel(
        key = "book-actions:$coreKey",
        factory = viewModelFactory {
            initializer {
                BookActionsViewModel(
                    core = core,
                    onActionDone = libraryViewModel::onActionDone,
                    onLinkedFilesChanged = libraryViewModel::onLinkedFileChange,
                )
            }
        },
    )
    val companionViewModel: CompanionViewModel = viewModel(
        key = "companions:$coreKey",
        factory = viewModelFactory { initializer { CompanionViewModel(core) } },
    )
    val importViewModel: ImportViewModel = viewModel(
        key = "import:$coreKey",
        factory = viewModelFactory { initializer { ImportViewModel(core, importer) } },
    )
    val discoveryViewModel: DiscoveryViewModel = viewModel(
        key = "discovery:$coreKey",
        factory = viewModelFactory {
            initializer { DiscoveryViewModel(core, importer, libraryViewModel::onFolderUnlinked) }
        },
    )
    val firstLaunchViewModel: FirstLaunchViewModel = viewModel(
        key = "first-launch:$coreKey",
        factory = viewModelFactory {
            initializer {
                FirstLaunchViewModel(core, importer, settingsViewModel.store)
            }
        },
    )
    val readerViewModel: ReaderViewModel = viewModel(
        key = "reader:$coreKey",
        factory = viewModelFactory {
            initializer {
                ReaderViewModel(
                    core, pageDecoder, sharing, linkOpener, audioPlayer = audioPlayer,
                    settingsStore = settingsViewModel.store,
                )
            }
        },
    )
    // The Text page's preview lays the open passage out through the
    // live reader session, unsaved; it ends when the page does.
    SideEffect {
        settingsViewModel.setPreviewHooks(
            preview = { typography -> readerViewModel.previewTypography(typography) },
            end = readerViewModel::endPreview,
        )
    }
    // An unsaved text preview must not outlive the app being in
    // front: the reader would come back still previewing.
    LifecycleEventEffect(Lifecycle.Event.ON_START) { readerViewModel.readaloud.foreground(true) }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        readerViewModel.readaloud.foreground(false)
        settingsViewModel.endTextPreview()
        // Before the app's own flush, which saves what was shown until then.
        readerViewModel.leavePlace()
    }
    val dictionariesViewModel: DictionariesViewModel = viewModel(
        key = "dictionaries:$coreKey",
        factory = viewModelFactory {
            initializer { DictionariesViewModel(core, settingsViewModel.store, battery) }
        },
    )
    val statsViewModel: StatsViewModel = viewModel(
        key = "stats:$coreKey",
        factory = viewModelFactory { initializer { StatsViewModel(core, audioPlayer.saves, settingsViewModel.store) } },
    )
    // The day may have changed while the app was away.
    LifecycleEventEffect(Lifecycle.Event.ON_START) { statsViewModel.returned() }
    val syncViewModel: SyncSettingsViewModel = viewModel(
        key = "sync:$coreKey",
        factory = viewModelFactory { initializer { SyncSettingsViewModel(core) } },
    )
    val storytellerViewModel: StorytellerSettingsViewModel = viewModel(
        key = "storyteller:$coreKey",
        factory = viewModelFactory { initializer { StorytellerSettingsViewModel(core) } },
    )
    val storytellerBrowserViewModel: StorytellerBrowserViewModel = viewModel(
        key = "storyteller-browser:$coreKey",
        factory = viewModelFactory { initializer { StorytellerBrowserViewModel(core) } },
    )
    val notesViewModel: NotesViewModel = viewModel(
        key = "notes:$coreKey",
        factory = viewModelFactory { initializer { NotesViewModel(core, sharing, fileSaver) } },
    )
    val playerViewModel: AudioPlayerViewModel = viewModel(
        key = "player:$coreKey",
        factory = viewModelFactory { initializer { AudioPlayerViewModel(core, audioPlayer, settingsViewModel.store) } },
    )
    // For places that know a book only by its id: an audiobook has no pages to open.
    val openBookId: (String, Boolean) -> Unit = remember(readerViewModel, playerViewModel, viewport, dark) {
        { id, again ->
            if (core.library.listedBook(id)?.audio?.kind != AudioKind.Audiobook) {
                readerViewModel.open(id, viewport.screen, dark, reread = again)
            } else if (again) {
                playerViewModel.play(id, AudioPoint(0, 0))
            } else {
                playerViewModel.open(id)
            }
        }
    }
    // The statistics sheets and notices are hosted at the App, so the goal
    // editor opens from Settings as well as from the stats screen itself.
    val statsActions = rememberStatsActions(
        statsViewModel,
        openAgain = remember(openBookId) { { id -> openBookId(id, true) } },
    )
    val actionSnackbar = remember { SnackbarHostState() }
    val switchToAudiobook: (String) -> Unit = remember(readerViewModel, playerViewModel) {
        { audiobook ->
            // Closed rather than left under the player: opened again, the ebook offers what was heard.
            readerViewModel.leave()
            playerViewModel.switchTo(audiobook)
        }
    }
    val readerActions = rememberReaderActions(
        readerViewModel = readerViewModel,
        dictionariesViewModel = dictionariesViewModel,
        settingsViewModel = settingsViewModel,
        notesViewModel = notesViewModel,
        rotates = rotates,
        onListen = switchToAudiobook,
        // The reader closes once the player is on top.
        onListenOnly = playerViewModel::show,
        narration = rememberNarrationPlayer(audioPlayer, sleepTimer, playerViewModel),
    )
    var tab by rememberSaveable { mutableStateOf(Tab.Home) }
    val playBookmark: (String, AudioPoint) -> Unit = remember(playerViewModel) {
        { bookId, at -> playerViewModel.play(bookId, at) }
    }
    val openBook: (BookItem) -> Unit = remember(readerViewModel, playerViewModel, viewport, dark) {
        { book ->
            if (book.audio?.kind == AudioKind.Audiobook) {
                playerViewModel.open(book.id)
            } else {
                // Another app may hand over an ebook while the player shows.
                playerViewModel.collapse()
                readerViewModel.open(book.id, viewport.screen, dark)
            }
        }
    }
    var miniPlayerHeight by remember { mutableStateOf(0.dp) }
    val pages = rememberSaveableStateHolder()
    val selectTab: (Tab) -> Unit = remember(libraryViewModel, homeViewModel) {
        { next ->
            if (next != tab) {
                if (next != Tab.Library) libraryViewModel.dismissDrill()
                if (next != Tab.Home) homeViewModel.closeSearch()
            }
            tab = next
        }
    }
    val route = rememberAppRoute(
        tab = tab,
        homeViewModel = homeViewModel,
        libraryViewModel = libraryViewModel,
        statsViewModel = statsViewModel,
        notesViewModel = notesViewModel,
        dictionariesViewModel = dictionariesViewModel,
        bookActionsViewModel = bookActionsViewModel,
        importViewModel = importViewModel,
        firstLaunchViewModel = firstLaunchViewModel,
        readerViewModel = readerViewModel,
        playerViewModel = playerViewModel,
        settingsViewModel = settingsViewModel,
        storytellerBrowserViewModel = storytellerBrowserViewModel,
    )
    val target = route.target
    AppNoticeEffects(
        core = core,
        currentStrings = currentStrings,
        actionSnackbar = actionSnackbar,
        bookActionsViewModel = bookActionsViewModel,
        libraryViewModel = libraryViewModel,
        settingsViewModel = settingsViewModel,
        syncViewModel = syncViewModel,
        storytellerViewModel = storytellerViewModel,
        notesViewModel = notesViewModel,
        statsViewModel = statsViewModel,
        dictionariesViewModel = dictionariesViewModel,
        readerVisible = route.readerVisible,
        playerVisible = route.playerVisible,
        readerViewModel = readerViewModel,
        tab = tab,
    )
    // Here, so that a failure is told also when Details was left before the answer.
    LaunchedEffect(companionViewModel, currentStrings) {
        companionViewModel.state.map { it.failure }.distinctUntilChanged().filterNotNull().collect { message ->
            actionSnackbar.currentSnackbarData?.dismiss()
            actionSnackbar.showSnackbar(currentStrings.t(message), duration = SnackbarDuration.Short)
            companionViewModel.failureShown()
        }
    }
    val settingsPage = route.settingsPath.lastOrNull()
    LaunchedEffect(settingsPage) {
        if (settingsPage != SettingsPage.Storyteller) {
            storytellerViewModel.clearReauth()
        }
    }
    LaunchedEffect(storytellerViewModel, storytellerBrowserViewModel) {
        storytellerViewModel.signInSuccessToken.collect { token ->
            if (token > 0L) storytellerBrowserViewModel.onReauthenticated()
        }
    }
    LaunchedEffect(importer) {
        importer.lateFolders.collect { pick ->
            when (pick) {
                is FolderPick.Linked -> {
                    discoveryViewModel.onFolderPicked(pick)
                    firstLaunchViewModel.folderLinked()
                }
                is FolderPick.Temporary -> {
                    if (firstLaunchViewModel.state.value.show == true) {
                        firstLaunchViewModel.folderTemporary(pick.name)
                    } else {
                        discoveryViewModel.onFolderPicked(pick)
                    }
                }
            }
        }
    }
    LaunchedEffect(route.homeSearchActive) {
        if (!route.homeSearchActive) pages.removeState(Destination.HomeSearch.name)
    }
    SideEffect { readerViewModel.setAppScreenCovered(route.covered) }
    SideEffect { readerViewModel.setAppDark(dark) }
    ReaderWindowEffects(
        display = readerDisplay,
        route = route,
        dark = dark,
        readerViewModel = readerViewModel,
        settingsViewModel = settingsViewModel,
    )
    val notesActions = rememberNotesActions(
        notesViewModel = notesViewModel,
        libraryViewModel = libraryViewModel,
        homeViewModel = homeViewModel,
        readerViewModel = readerViewModel,
        sharing = sharing,
        viewport = viewport,
        dark = dark,
        selectTab = selectTab,
        playBookmark = playBookmark,
    )
    var linkFailed by remember { mutableStateOf(false) }
    val settingsScrollKeys = rememberSaveable(
        saver = listSaver<MutableSet<String>, String>({ it.toList() }, { it.toMutableSet() }),
    ) { mutableSetOf() }
    LaunchedEffect(route.settingsPath) {
        val keys = route.settingsPath.mapIndexed { index, page ->
            settingsScrollKey(page, index + 1)
        }.toSet()
        (settingsScrollKeys - keys).forEach(pages::removeState)
        settingsScrollKeys.clear()
        settingsScrollKeys += keys
    }

    // These pages list the unreadable books, so opening them any way counts as opening the line.
    LaunchedEffect(settingsPage, discoveryViewModel) {
        if (settingsPage == SettingsPage.FilesAndDiscovery || settingsPage == SettingsPage.SkippedFiles) {
            discoveryViewModel.state.map { it.importStatus }.distinctUntilChanged().collect {
                discoveryViewModel.dismissUnreadable()
            }
        }
    }

    val (importedBook, externalEntry, broughtBook) = importViewModel.state
        .collectPart { Triple(it.openBook, it.externalEntry, it.broughtBook) }.value
    // Read the live request at save time, including a Back before recomposition.
    val restore = rememberSaveable(saver = Saver<ReaderRestore, String>(
        save = { readerViewModel.requestedBookId },
        restore = { ReaderRestore(it) },
    )) { ReaderRestore(null) }
    LaunchedEffect(Unit) {
        if (importedBook == null) readerViewModel.restore(restore.bookId, viewport.screen, dark)
    }
    val restorePlayer = rememberSaveable(saver = Saver<PlayerRestore, String>(
        save = { playerViewModel.shownBookId },
        restore = { PlayerRestore(it) },
    )) { PlayerRestore(null) }
    LaunchedEffect(Unit) {
        if (importedBook == null) playerViewModel.restore(restorePlayer.bookId)
    }
    LaunchedEffect(route.readerVisible, imageLoader) {
        // Release strong references while reading. A quick return can reuse surviving covers.
        if (route.readerVisible) imageLoader.memoryCache?.trimToSize(0)
    }
    LaunchedEffect(route.readerVisible, viewport.screen) {
        if (route.readerVisible) readerViewModel.resize(viewport.screen)
    }
    // A readaloud can be open in both, but its reader holds the annotations,
    // so a bookmark made in the player over it would fail.
    val playerOnTop = target.destination == Destination.Player
    LaunchedEffect(playerOnTop, audioPlayer) {
        if (!playerOnTop) return@LaunchedEffect
        audioPlayer.state.map { it?.bookId }.distinctUntilChanged().collect { id ->
            if (id != null && id == readerViewModel.openBookId) readerViewModel.leave()
        }
    }
    // The reader's saved entries changed: a save, a removal or a
    // resolution finishing, so the pages it can name changed too.
    LaunchedEffect(readerViewModel, notesViewModel) {
        readerViewModel.annotations.map { it.annotations }.distinctUntilChanged().collect {
            notesViewModel.onReaderAnnotations()
        }
    }
    LaunchedEffect(route.firstLaunch, broughtBook) {
        if (route.firstLaunch == true && broughtBook) firstLaunchViewModel.bookImported()
    }
    LaunchedEffect(importedBook?.id) {
        val book = importedBook ?: return@LaunchedEffect
        // A quick import can be over before first launch knows it shows.
        firstLaunchViewModel.bookImported()
        tab = tab.returnTab(externalEntry)
        if (externalEntry) {
            dictionariesViewModel.close()
            statsViewModel.close()
            storytellerBrowserViewModel.close()
            settingsViewModel.close()
            libraryViewModel.closeDetails()
            // One book's Notes would lie over the reader.
            notesViewModel.closeScoped()
        }
        openBook(book)
        importViewModel.openBookHandled()
    }
    val onMiniPlayerHeight: (Dp) -> Unit = remember { { miniPlayerHeight = it } }
    when {
        route.showsFirstLaunch && route.firstLaunchStep != FirstLaunchStep.Welcome -> FirstLaunchPageHost(
            dictionaries = dictionariesViewModel,
            step = route.firstLaunchStep,
            dark = dark,
            library = core.library,
            linked = core.linked,
            samples = core.samples,
            settingsViewModel = settingsViewModel,
            firstLaunchViewModel = firstLaunchViewModel,
        )
        route.showsFirstLaunch -> FirstLaunchWelcomeHost(
            palette = palette,
            firstLaunchViewModel = firstLaunchViewModel,
            onLinked = { tab = Tab.Library },
        )
        route.firstLaunch != null -> {
            NavigationSurface(target, route.modal, onBack = {
                when (target.destination) {
                    Destination.Dictionaries -> dictionariesViewModel.close()
                    Destination.DictionaryGroup -> dictionariesViewModel.closeGroupEditor()
                    Destination.Settings -> settingsViewModel.back()
                    Destination.Reader -> readerViewModel.onSystemBack()
                    Destination.Player ->
                        if (playerViewModel.state.value.finish != null) {
                            playerViewModel.dismissFinish()
                        } else {
                            playerViewModel.collapse()
                        }
                    Destination.Details -> {
                        if (libraryViewModel.closeDetails()) tab = Tab.Home
                    }
                    Destination.Stats -> statsViewModel.back()
                    Destination.BookStats -> statsViewModel.back()
                    Destination.StorytellerBrowser -> storytellerBrowserViewModel.close()
                    Destination.NotesBook -> notesViewModel.closeScoped()
                    Destination.Search -> {
                        if (libraryViewModel.state.value.selectionActive) libraryViewModel.cancelSelection()
                        else libraryViewModel.closeSearch()
                    }
                    Destination.HomeSearch -> homeViewModel.closeSearch()
                    Destination.Group -> {
                        if (libraryViewModel.state.value.selectionActive) libraryViewModel.cancelSelection()
                        else libraryViewModel.closeGroup()
                    }
                    Destination.Library -> {
                        if (libraryViewModel.state.value.selectionActive) libraryViewModel.cancelSelection()
                        else if (!libraryViewModel.leaveLibrary()) selectTab(Tab.Home)
                    }
                    else -> selectTab(Tab.Home)
                }
            }) { pageMotion ->
                when (target.destination) {
                    Destination.NotesBook -> ScopedNotesHost(
                        notesViewModel = notesViewModel,
                        imageLoader = imageLoader,
                        actions = notesActions,
                        // No tab bar here, so the player keeps clear of the navigation bar itself.
                        bottomBar = {
                            MiniPlayerHost(
                                audioPlayer = audioPlayer,
                                library = core.library,
                                settingsViewModel = settingsViewModel,
                                imageLoader = imageLoader,
                                onOpen = playerViewModel::show,
                                onHeight = onMiniPlayerHeight,
                                modifier = Modifier.navigationBarsPadding(),
                            )
                        },
                    )
                    Destination.Stats -> StatsHost(statsViewModel, statsActions)
                    Destination.BookStats -> BookStatsHost(statsViewModel, statsActions)
                    Destination.StorytellerBrowser -> StorytellerBrowserHost(
                        browserViewModel = storytellerBrowserViewModel,
                        storytellerViewModel = storytellerViewModel,
                        settingsViewModel = settingsViewModel,
                        imageLoader = imageLoader,
                        openBook = openBook,
                    )
                    Destination.Details -> DetailsHost(
                        libraryViewModel = libraryViewModel,
                        companionViewModel = companionViewModel,
                        bookActionsViewModel = bookActionsViewModel,
                        playerViewModel = playerViewModel,
                        notesViewModel = notesViewModel,
                        statsViewModel = statsViewModel,
                        audioPlayer = audioPlayer,
                        imageLoader = imageLoader,
                        openBook = openBook,
                        onBack = { if (libraryViewModel.closeDetails()) tab = Tab.Home },
                        onRead = { id -> readerViewModel.open(id, viewport.screen, dark) },
                        onOpenGroup = { browse, path ->
                            tab = Tab.Library
                            playerViewModel.collapse()
                            storytellerBrowserViewModel.close()
                            // Details opened from the player may have a reader under them.
                            if (readerViewModel.state.value.visible) readerViewModel.leave()
                            libraryViewModel.openFromDetails(browse, path)
                        },
                    )
                    Destination.Player -> {
                        // Leaves everything under the finish page too, for the page it names.
                        val leaveTo: (Tab) -> Unit = { next ->
                            playerViewModel.dismissFinish()
                            playerViewModel.collapse()
                            if (readerViewModel.state.value.visible) readerViewModel.leave()
                            statsViewModel.close()
                            storytellerBrowserViewModel.close()
                            libraryViewModel.closeDetails()
                            notesViewModel.closeScoped()
                            selectTab(next)
                        }
                        PlayerDestination(
                            core = core,
                            audioPlayer = audioPlayer,
                            sleepTimer = sleepTimer,
                            playerViewModel = playerViewModel,
                            settingsViewModel = settingsViewModel,
                            notesViewModel = notesViewModel,
                            libraryViewModel = libraryViewModel,
                            readerViewModel = readerViewModel,
                            imageLoader = imageLoader,
                            appearance = palette.toAppearancePalette(),
                            dark = dark,
                            onHome = { leaveTo(Tab.Home) },
                            onOpenLibrary = { leaveTo(Tab.Library) },
                            onRead = { id ->
                                // A book's Notes may lie over a reader.
                                notesViewModel.readerRaised()
                                readerViewModel.open(id, viewport.screen, dark, switching = true)
                            },
                            onReadAlong = { id ->
                                notesViewModel.readerRaised()
                                readerViewModel.open(id, viewport.screen, dark, alongAudio = true)
                            },
                            onNext = { id ->
                                playerViewModel.dismissFinish()
                                // A book's pages would open under the player.
                                if (core.library.listedBook(id)?.audio?.kind != AudioKind.Audiobook) {
                                    playerViewModel.collapse()
                                }
                                openBookId(id, false)
                            },
                        )
                    }
                    Destination.Reader -> ReaderHost(
                        readerViewModel = readerViewModel,
                        statsViewModel = statsViewModel,
                        storytellerBrowserViewModel = storytellerBrowserViewModel,
                        viewport = viewport,
                        display = readerDisplay,
                        actions = readerActions,
                        appearance = palette.toAppearancePalette(),
                        dark = dark,
                        imageLoader = imageLoader,
                        openBookId = openBookId,
                        selectTab = selectTab,
                    )
                    Destination.Dictionaries -> DictionariesHost(
                        dictionariesViewModel = dictionariesViewModel,
                        settingsViewModel = settingsViewModel,
                        appLanguage = language.effective,
                    )
                    Destination.DictionaryGroup -> DictionaryGroupHost(dictionariesViewModel, settingsViewModel)
                    Destination.Settings -> AppSettingsDestination(
                        page = requireNotNull(target.page),
                        depth = requireNotNull(target.settings).depth,
                        pages = pages,
                        settingsViewModel = settingsViewModel,
                        language = language,
                        appVersion = appVersion,
                        discoveryViewModel = discoveryViewModel,
                        dictionariesViewModel = dictionariesViewModel,
                        readerViewModel = readerViewModel,
                        readerDisplay = readerDisplay,
                        rotates = rotates,
                        dark = dark,
                        statsViewModel = statsViewModel,
                        syncViewModel = syncViewModel,
                        storytellerViewModel = storytellerViewModel,
                        linkOpener = linkOpener,
                        onLinkFailed = { linkFailed = true },
                        reports = core.reports,
                        coreKey = coreKey,
                    )
                    else -> TabsHost(
                        tab = tab,
                        homeSearch = target.destination == Destination.HomeSearch,
                        modal = route.modal,
                        pages = pages,
                        pageMotion = pageMotion,
                        selectTab = selectTab,
                        libraryViewModel = libraryViewModel,
                        miniPlayer = {
                            MiniPlayerHost(
                                audioPlayer = audioPlayer,
                                library = core.library,
                                settingsViewModel = settingsViewModel,
                                imageLoader = imageLoader,
                                onOpen = playerViewModel::show,
                                onHeight = onMiniPlayerHeight,
                            )
                        },
                        homeSearchPage = {
                            HomeSearchHost(homeViewModel, settingsViewModel, bookActionsViewModel, imageLoader, openBook)
                        },
                    ) { page ->
                        when (page) {
                            Tab.Home -> HomeTabHost(
                                homeViewModel = homeViewModel,
                                settingsViewModel = settingsViewModel,
                                discoveryViewModel = discoveryViewModel,
                                syncViewModel = syncViewModel,
                                storytellerViewModel = storytellerViewModel,
                                bookActionsViewModel = bookActionsViewModel,
                                palette = palette,
                                imageLoader = imageLoader,
                                audioPlayer = audioPlayer,
                                openBook = openBook,
                                onImport = importViewModel::importFromPicker,
                                onOpenLibrary = { selectTab(Tab.Library) },
                                onOpenStats = statsViewModel::open,
                            )
                            Tab.Library -> LibraryTabHost(
                                sampleCard = { SampleReadaloudCard(core.samples) },
                                libraryViewModel = libraryViewModel,
                                homeViewModel = homeViewModel,
                                settingsViewModel = settingsViewModel,
                                discoveryViewModel = discoveryViewModel,
                                storytellerViewModel = storytellerViewModel,
                                storytellerBrowserViewModel = storytellerBrowserViewModel,
                                bookActionsViewModel = bookActionsViewModel,
                                imageLoader = imageLoader,
                                canSwipe = !route.modal,
                                openBook = openBook,
                                onImport = importViewModel::importFromPicker,
                            )
                            Tab.Notes -> NotesTabHost(notesViewModel, imageLoader, notesActions)
                        }
                    }
                }
            }
        }
        else -> Box(Modifier.fillMaxSize())
    }
    AppOverlays(
        importing = route.importing,
        importViewModel = importViewModel,
        linkFailed = linkFailed,
        onDismissLinkFailed = { linkFailed = false },
        discoveryViewModel = discoveryViewModel,
        readerViewModel = readerViewModel,
        statsViewModel = statsViewModel,
        statsActions = statsActions,
        showStatsDays = target.destination.showsStatsDays,
        bookActionsViewModel = bookActionsViewModel,
        libraryViewModel = libraryViewModel,
        imageLoader = imageLoader,
        openBook = openBook,
        actionSnackbar = actionSnackbar,
        miniPlayerHeight = miniPlayerHeight,
        audioPlayer = audioPlayer,
        playerViewModel = playerViewModel,
    )
    endTrace()
}

@Composable
private fun rememberStatsActions(
    statsViewModel: StatsViewModel,
    openAgain: (String) -> Unit,
): StatsActions = remember(statsViewModel, openAgain) {
    StatsActions(
        onBack = statsViewModel::back,
        onRetry = statsViewModel::refresh,
        onTab = statsViewModel::setTab,
        onSpan = statsViewModel::setSpan,
        onOlder = statsViewModel::older,
        onNewer = statsViewModel::newer,
        onMetric = statsViewModel::setMetric,
        onDrill = statsViewModel::drill,
        onCalendarKind = statsViewModel::setCalendarKind,
        onCalendarUnit = statsViewModel::setCalendarUnit,
        onCalendarStep = statsViewModel::stepCalendar,
        onCalendarMonth = statsViewModel::openMonth,
        onCalendarTitle = statsViewModel::openYears,
        onYear = statsViewModel::jumpToYear,
        onDay = statsViewModel::openDay,
        onDayDismiss = statsViewModel::dismissDay,
        onDayGroup = statsViewModel::setDayGroup,
        onDayBook = statsViewModel::showBookById,
        onBookFilter = statsViewModel::setBookFilter,
        onBookQuery = statsViewModel::setBookQuery,
        onBookSortSheet = statsViewModel::openSort,
        onBookSort = statsViewModel::setBookSort,
        onBook = statsViewModel::showBook,
        onSeeAllBooks = statsViewModel::seeAllBooks,
        onClearBookScope = statsViewModel::clearBookScope,
        onBookRead = statsViewModel::setBookRead,
        onBookTimelineDay = statsViewModel::openBookDay,
        onBookTimelineDayDismiss = statsViewModel::dismissBookDay,
        onBookCalendarKind = statsViewModel::setBookCalendarKind,
        onBookCalendarStep = statsViewModel::stepBookCalendar,
        onBookCalendarMonth = statsViewModel::openBookMonth,
        onBookCalendarTitle = statsViewModel::openYears,
        onBookReset = statsViewModel::askBookReset,
        onBookResetDismiss = statsViewModel::dismissBookReset,
        onBookResetConfirm = statsViewModel::confirmBookReset,
        onBookReread = statsViewModel::askBookReread,
        onBookRereadDismiss = statsViewModel::dismissBookReread,
        onBookRereadConfirm = {
            val id = statsViewModel.state.value.bookPage?.book?.bookId
            statsViewModel.dismissBookReread()
            // The reader or the player is what shows now; the page closes with it.
            statsViewModel.dismissBook()
            if (id != null) openAgain(id)
        },
        onMenu = statsViewModel::openMenu,
        onEditGoal = statsViewModel::editGoal,
        onInfo = statsViewModel::openInfo,
        onAskReset = statsViewModel::askReset,
        onResetDismiss = statsViewModel::dismissReset,
        onResetConfirm = statsViewModel::confirmReset,
        onGoalChoice = statsViewModel::setGoalChoice,
        onGoalStep = statsViewModel::stepGoal,
        onCountListening = statsViewModel::setCountListening,
        onGoalDone = statsViewModel::dismissGoal,
        onGoalDismiss = statsViewModel::dismissGoal,
        onSheetDismiss = statsViewModel::dismissSheet,
        onNoticeShown = statsViewModel::noticeShown,
    )
}

private fun soundActions(playerViewModel: AudioPlayerViewModel) = SoundActions(
    onSpeed = playerViewModel::setSpeed,
    onOwnSpeed = playerViewModel::setOwnSpeed,
    onSkipSilence = playerViewModel::setSkipSilence,
    onVolumeBoost = playerViewModel::setVolumeBoost,
    onShakeExtend = playerViewModel::setShakeExtend,
)

@Composable
private fun rememberNarrationPlayer(
    audioPlayer: AudioPlayer,
    sleepTimer: SleepTimer,
    playerViewModel: AudioPlayerViewModel,
): NarrationPlayer = remember(audioPlayer, sleepTimer, playerViewModel) {
    NarrationPlayer(audioPlayer, sleepTimer, soundActions(playerViewModel))
}

private fun readaloudActions(
    readerViewModel: ReaderViewModel,
    settingsViewModel: SettingsViewModel,
    narration: NarrationPlayer?,
    onListenOnly: () -> Unit,
    onAudioSettings: () -> Unit,
): ReadaloudActions {
    val readaloud = readerViewModel.readaloud
    return ReadaloudActions(
        onPlayOrPause = readaloud::playOrPause,
        onSkipBack = readaloud::skipBack,
        onSkipForward = readaloud::skipForward,
        onListenOnly = { readaloud.listen(onListenOnly) },
        onClose = readaloud::stop,
        onSync = readaloud::syncToAudio,
        onPlaySelection = readerViewModel::playSelection,
        onSheet = readerViewModel::openReadaloudSheet,
        player = narration,
        onChoice = settingsViewModel::onChoice,
        onToggle = settingsViewModel::onToggle,
        onRange = settingsViewModel::onRange,
        onAudioSettings = onAudioSettings,
    )
}

@Composable
internal fun rememberReaderActions(
    readerViewModel: ReaderViewModel,
    dictionariesViewModel: DictionariesViewModel,
    settingsViewModel: SettingsViewModel,
    notesViewModel: NotesViewModel,
    rotates: Boolean,
    onListen: (audiobook: String) -> Unit,
    /** Shows the player, which has the open readaloud. */
    onListenOnly: () -> Unit,
    /** The player as the Readaloud sheet has it. */
    narration: NarrationPlayer? = null,
): ReaderActions = remember(
    readerViewModel, dictionariesViewModel, settingsViewModel, notesViewModel, rotates, onListen, onListenOnly, narration,
) {
    // A held header or footer field opens Page layout with its row marked.
    val openFieldLayout: (String) -> Unit = { row ->
        val fixed = readerViewModel.state.value.layout?.fixed == true
        readerViewModel.dismissSheet()
        settingsViewModel.openPageLayout(markRowId = row, fixed = fixed)
    }
    val openFooterLayout: (Boolean) -> Unit = { left ->
        openFieldLayout(if (left) SettingIds.LayoutFooterLeft else SettingIds.LayoutFooterRight)
    }
    // A full page over the reader: the sheet closes, and Back returns to the book.
    val fromReader: ((fixed: Boolean) -> Unit) -> Unit = { open ->
        val fixed = readerViewModel.state.value.layout?.fixed == true
        readerViewModel.dismissSheet()
        open(fixed)
    }
    ReaderActions(
        onTap = readerViewModel::onTap,
        onPress = readerViewModel::onPress,
        onPressEnd = readerViewModel::onPressEnd,
        onTurn = readerViewModel::turn,
        onTouched = readerViewModel::onTouched,
        onSlideFrame = readerViewModel::onSlideFrame,
        onSlideFinished = readerViewModel::onSlideFinished,
        onPageRested = readerViewModel::onPageRested,
        onNeighbourDragged = readerViewModel::onNeighbourDragged,
        onBack = readerViewModel::leave,
        onGoBack = readerViewModel::goBack,
        onClearReturn = readerViewModel::clearReturnHistory,
        onSyncGo = readerViewModel::goToSyncOffer,
        onSyncStay = readerViewModel::dismissSyncOffer,
        onHandoffGo = readerViewModel::goToHandoff,
        onHandoffStay = readerViewModel::dismissHandoff,
        onSwitch = { readerViewModel.state.value.audiobook?.let(onListen) },
        readaloud = readaloudActions(
            readerViewModel, settingsViewModel, narration, onListenOnly,
            onAudioSettings = { fromReader(settingsViewModel::openAudioFromReader) },
        ),
        onProgress = readerViewModel::goToProgress,
        onNoticeShown = readerViewModel::noticeShown,
        onContents = readerViewModel::openContents,
        onGoTo = readerViewModel::openGoTo,
        onSettings = readerViewModel::openSettingsSheet,
        onView = readerViewModel::openViewSheet,
        onFixedViewChange = readerViewModel::setFixedView,
        onFixedViewReset = readerViewModel::resetFixedView,
        onFixedPan = readerViewModel::setFixedPan,
        onFixedDoubleTap = readerViewModel::doubleTapFixed,
        onFixedPinchCommit = readerViewModel::commitFixedPinch,
        onFixedFrame = readerViewModel::onFixedFrame,
        onMore = readerViewModel::openMore,
        onDirection = readerViewModel::openDirection,
        onPageText = readerViewModel::openPageText,
        onCopyPageText = readerViewModel::copyPageText,
        onSharePageText = readerViewModel::sharePageText,
        onSavedPassages = {
            val bookId = readerViewModel.openBookId
            if (bookId != null) {
                notesViewModel.openScoped(NotesScope.LibraryBook(bookId))
            } else {
                readerViewModel.openAnnotations()
            }
        },
        onPreviousChapter = readerViewModel::previousChapter,
        onNextChapter = readerViewModel::nextChapter,
        onReadingDirection = readerViewModel::setReadingDirection,
        onAllReadingSettings = { fromReader(settingsViewModel::openReading) },
        onAppSettings = { fromReader(settingsViewModel::openRootFromReader) },
        onTypefaces = { fromReader(settingsViewModel::openTypeface) },
        onFont = readerViewModel::setFont,
        onLineSpacingStep = readerViewModel::stepLineSpacing,
        onSideMarginStep = readerViewModel::stepSideMargin,
        onRotate = settingsViewModel::setRotation.takeIf { rotates },
        onSearch = readerViewModel::openSearch,
        onSearchClose = readerViewModel::closeSearch,
        onSearchSubmit = readerViewModel::submitSearch,
        onSearchResult = readerViewModel::openSearchResult,
        onSearchShowResults = readerViewModel::showSearchResults,
        onSearchPrevious = readerViewModel::previousSearchHit,
        onSearchNext = readerViewModel::nextSearchHit,
        onBookmark = readerViewModel::toggleBookmark,
        onBookmarkConfirm = readerViewModel::confirmBookmarkRemoval,
        onBookmarkConfirmDismiss = readerViewModel::dismissBookmarkConfirm,
        onBookmarkConfirmEdit = readerViewModel::editBookmarkConfirmNote,
        onBookmarkAddNote = readerViewModel::addBookmarkNote,
        onUndoBookmarkRemoval = readerViewModel::restoreRemovedBookmark,
        onDismissSheet = readerViewModel::dismissSheet,
        onContentsEntry = readerViewModel::selectContentsEntry,
        onContentsGroup = readerViewModel::toggleContentsGroup,
        onContentsLeftOut = readerViewModel::setContentsLeftOut,
        onContentsHideNotes = readerViewModel::setContentsHideNotes,
        onAnnotationsExport = readerViewModel::exportAnnotations,
        onAnnotationSelect = readerViewModel::selectAnnotation,
        onAnnotationEditNote = readerViewModel::editAnnotationNote,
        onAnnotationShare = readerViewModel::shareAnnotation,
        onAnnotationDelete = readerViewModel::deleteAnnotation,
        onGoToPage = { readerViewModel.goToPage(it) },
        onGoToPercent = { readerViewModel.goToPercent(it) },
        onFooterCycle = readerViewModel::cycleFooter,
        onFooterHold = openFooterLayout,
        onShowControls = readerViewModel::showControls,
        onThemeChange = readerViewModel::setTheme,
        onFontSizeStep = readerViewModel::stepFontSize,
        onBrightnessChange = readerViewModel::setBrightness,
        onSelectionStart = { x, y ->
            when (readerViewModel.footerHoldTarget(x, y)) {
                FooterTarget.Left -> openFooterLayout(true)
                FooterTarget.Right -> openFooterLayout(false)
                else -> if (readerViewModel.headerHeld(y)) {
                    openFieldLayout(SettingIds.LayoutHeader)
                } else {
                    readerViewModel.startSelection(x, y)
                }
            }
        },
        onSelectionDrag = readerViewModel::dragSelection,
        onSelectionEnd = readerViewModel::endSelectionTouch,
        onSelectionCancel = readerViewModel::cancelSelectionTouch,
        onSelectionContinuePage = readerViewModel::continueSelectionPage,
        onSelectionAdjustMenu = readerViewModel::openSelectionSteps,
        onSelectionAdjust = readerViewModel::adjustSelection,
        onSelectText = readerViewModel::openSelectText,
        onSelectPageWord = readerViewModel::selectPageWord,
        onHandleDragStart = readerViewModel::beginHandleDrag,
        onSelectionDismiss = readerViewModel::dismissSelection,
        onSelectionHighlight = readerViewModel::highlightSelection,
        onSelectionHighlightHold = readerViewModel::openHighlightPalette,
        onSelectionNote = readerViewModel::openSelectionNote,
        onSelectionCopy = readerViewModel::copySelection,
        onSelectionShare = readerViewModel::shareSelection,
        onSelectionLookup = readerViewModel::lookupSelection,
        onSelectionSearch = readerViewModel::searchSelection,
        onHighlightMenuDismiss = readerViewModel::dismissHighlightMenu,
        onHighlightStyle = readerViewModel::changeHighlightStyle,
        onHighlightColor = readerViewModel::changeHighlightColor,
        onHighlightNote = readerViewModel::openHighlightNote,
        onHighlightCopy = readerViewModel::copyHighlight,
        onHighlightShare = readerViewModel::shareHighlight,
        onHighlightDelete = readerViewModel::deleteHighlight,
        onHighlightAdjust = readerViewModel::startHighlightAdjust,
        onHighlightAdjustSave = readerViewModel::saveHighlightAdjust,
        onHighlightAdjustCancel = readerViewModel::cancelHighlightAdjust,
        onPaletteStyle = readerViewModel::pickPaletteStyle,
        onPaletteColor = readerViewModel::pickPaletteColor,
        onPaletteSave = readerViewModel::paletteHighlight,
        onNoteChange = readerViewModel::updateNoteDraft,
        onNoteSave = readerViewModel::saveNote,
        onNoteCancel = readerViewModel::cancelNote,
        onNoteDiscard = readerViewModel::discardNote,
        onNoteKeepEditing = readerViewModel::keepEditingNote,
        lookup = LookupActions(
            onDictionary = readerViewModel::showLookupDictionary,
            onLookup = readerViewModel::lookupText,
            onEdit = readerViewModel::editLookup,
            onDraft = readerViewModel::draftLookup,
            onRestore = readerViewModel::restoreLookup,
            onBack = readerViewModel::lookupBack,
            onFull = readerViewModel::setLookupFull,
            onGroup = readerViewModel::chooseLookupGroup,
            onOpenDictionaries = {
                readerViewModel.manageDictionaries()
                dictionariesViewModel.open()
            },
            onGetDictionaries = { lang ->
                readerViewModel.manageDictionaries()
                dictionariesViewModel.open(lang)
            },
            onClose = readerViewModel::dismissLookup,
            onTab = { readerViewModel.showLookupTab(it, settingsViewModel.language.value.effective) },
            wikipedia = WikipediaActions(
                onSearch = readerViewModel::searchWikipedia,
                onSearchShortened = readerViewModel::searchShortenedWikipedia,
                onArticle = readerViewModel::openWikipediaArticle,
                onLanguage = readerViewModel::chooseWikipediaLanguage,
                onRetry = readerViewModel::retryWikipedia,
                onOpenInBrowser = readerViewModel::openWikipediaInBrowser,
                onBack = readerViewModel::lookupBack,
            ),
            translation = TranslationActions(
                onText = readerViewModel::editTranslation,
                onTranslate = readerViewModel::translate,
                onTranslateShortened = readerViewModel::translateShortened,
                onRetry = readerViewModel::retryTranslation,
                onRestore = readerViewModel::restoreTranslationText,
                onSource = readerViewModel::chooseTranslationSource,
                onTarget = readerViewModel::chooseTranslationTarget,
                onProvider = readerViewModel::chooseTranslationProvider,
                onSettings = {
                    readerViewModel.manageDictionaries()
                    dictionariesViewModel.open()
                },
            ),
        ),
        onLookupHighlight = readerViewModel::highlightLookup,
        onLookupNote = readerViewModel::noteLookup,
        onFootnoteDismiss = readerViewModel::dismissFootnote,
        onFootnoteGoTo = readerViewModel::goToFootnote,
        onExternalLinkOpen = readerViewModel::openExternalLink,
        onExternalLinkCopy = readerViewModel::copyExternalLink,
        onExternalLinkDismiss = readerViewModel::dismissExternalLink,
        onViewerClose = readerViewModel::closeViewer,
        onViewerImageDisposed = readerViewModel::onViewerImageDisposed,
    )
}

@Composable
private fun rememberNotesActions(
    notesViewModel: NotesViewModel,
    libraryViewModel: LibraryViewModel,
    homeViewModel: HomeViewModel,
    readerViewModel: ReaderViewModel,
    sharing: Sharing,
    viewport: ReaderViewport,
    dark: Boolean,
    selectTab: (Tab) -> Unit,
    playBookmark: (String, AudioPoint) -> Unit,
): NotesActions {
    // Opens a saved passage: in the live reader, or by opening its book there.
    val openNote: (NoteEntry) -> Unit = { entry ->
        when (val jump = notesJump(entry)) {
            NotesJump.Removed -> notesViewModel.showNotice("notes-book-removed")
            NotesJump.Unavailable -> notesViewModel.showNotice("notes-book-unavailable")
            NotesJump.NoPlace -> Unit
            // The player tells on the Mini-Player what it can't play.
            is NotesJump.Listen -> playBookmark(jump.bookId, jump.at)
            is NotesJump.Passage -> {
                notesViewModel.readerRaised()
                if (readerViewModel.openBookId == jump.bookId) {
                    readerViewModel.jumpToPassage(jump.position)
                } else {
                    readerViewModel.open(jump.bookId, viewport.screen, dark, jump.position)
                }
            }
        }
    }
    return remember(notesViewModel, libraryViewModel, homeViewModel, readerViewModel, playBookmark, viewport, dark) {
        NotesActions(
            onTab = notesViewModel::setTab,
            onToggleSearch = notesViewModel::toggleSearch,
            onQuery = notesViewModel::setQuery,
            onShow = notesViewModel::setShow,
            onColor = notesViewModel::setColor,
            onSort = notesViewModel::setSort,
            onBooksSort = notesViewModel::setBooksSort,
            onClearFilters = notesViewModel::clearFilters,
            onOpenBook = { book -> notesViewModel.openScoped(NotesScope.Book(book.key), book) },
            onJump = openNote,
            capNote = notesViewModel::capNote,
            onEditNote = notesViewModel::editNote,
            onCloseNote = notesViewModel::closeNote,
            onSetNote = notesViewModel::setNote,
            onSetStyle = notesViewModel::setStyle,
            onRemove = notesViewModel::remove,
            onCopy = { entry -> sharing.copyText(entry.plainText) },
            onShare = { entry ->
                sharing.shareText(
                    if (entry.audio != null) {
                        "${entry.book.title}\n${entry.plainText}"
                    } else {
                        entry.plainText.ifEmpty { entry.book.title }
                    },
                )
            },
            onCloseScoped = notesViewModel::closeScoped,
            onScopedToggleSearch = notesViewModel::scopedToggleSearch,
            onScopedQuery = notesViewModel::scopedSetQuery,
            onScopedShow = notesViewModel::scopedSetShow,
            onScopedColor = notesViewModel::scopedSetColor,
            onScopedSort = notesViewModel::scopedSetSort,
            onScopedClearFilters = notesViewModel::scopedClearFilters,
            onLoadMoreEntries = notesViewModel::loadMoreEntries,
            onLoadMoreBooks = notesViewModel::loadMoreBooks,
            onLoadMoreScoped = notesViewModel::loadMoreScoped,
            onRetry = notesViewModel::retry,
            onShown = notesViewModel::onShown,
            onScopedShown = notesViewModel::onScopedShown,
            onBrowseLibrary = { selectTab(Tab.Library) },
            onExport = notesViewModel::openExport,
            onExportFormat = notesViewModel::setExportFormat,
            onExportClose = notesViewModel::closeExport,
            onExportCopy = notesViewModel::exportCopy,
            onExportShare = notesViewModel::exportShare,
            onExportSave = notesViewModel::exportSave,
        )
    }
}

@Composable
internal fun AppNoticeEffects(
    core: VersoCore,
    currentStrings: Strings,
    actionSnackbar: SnackbarHostState,
    bookActionsViewModel: BookActionsViewModel,
    libraryViewModel: LibraryViewModel,
    settingsViewModel: SettingsViewModel,
    syncViewModel: SyncSettingsViewModel,
    storytellerViewModel: StorytellerSettingsViewModel,
    notesViewModel: NotesViewModel,
    statsViewModel: StatsViewModel,
    dictionariesViewModel: DictionariesViewModel,
    readerVisible: Boolean,
    readerViewModel: ReaderViewModel,
    playerVisible: Boolean,
    tab: Tab,
) {
    val actionNotice by bookActionsViewModel.state.collectPart { it.notice }
    val deleteFailedTitle by libraryViewModel.state.collectPart { it.deleteFailedTitle }
    val notesNotice by notesViewModel.state.collectPart { it.notice }
    val statsNotice by statsViewModel.state.collectPart { it.notice }
    val dictionariesNotice by dictionariesViewModel.state.collectPart { it.notice }
    val settingsNotice by settingsViewModel.notice.collectAsState()
    val syncNotice by syncViewModel.notice.collectAsState()
    val storytellerNotice by storytellerViewModel.notice.collectAsState()
    val finishNotice by readerViewModel.finishNotice.collectAsState()
    val currentReaderVisible by rememberUpdatedState(readerVisible)
    val currentPlayerVisible by rememberUpdatedState(playerVisible)
    val currentTab by rememberUpdatedState(tab)
    // These notices are about the tabs, and sit where the tab bar is: one still up doesn't follow into a book.
    val bookOpen = readerVisible || playerVisible
    LaunchedEffect(bookOpen) {
        if (bookOpen) actionSnackbar.currentSnackbarData?.dismiss()
    }
    LaunchedEffect(actionNotice?.id) {
        val notice = actionNotice ?: return@LaunchedEffect
        val message = when {
            notice.count != null -> currentStrings.count(notice.messageId, notice.count)
            notice.args.isEmpty() -> currentStrings.t(notice.messageId)
            else -> currentStrings.fmt(notice.messageId, notice.args)
        }
        val undo = notice.undo
        if (undo != null) {
            if (actionSnackbar.showUndo(message, currentStrings.t("common-undo"))) {
                bookActionsViewModel.undo(undo)
            }
        } else {
            actionSnackbar.currentSnackbarData?.dismiss()
            actionSnackbar.showSnackbar(message, duration = SnackbarDuration.Short)
        }
        bookActionsViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(deleteFailedTitle) {
        val failedTitle = deleteFailedTitle ?: return@LaunchedEffect
        val message = currentStrings.fmt(
            "library-delete-failed",
            mapOf("title" to isolateBidi(failedTitle)),
        )
        actionSnackbar.currentSnackbarData?.dismiss()
        actionSnackbar.showSnackbar(message, duration = SnackbarDuration.Short)
        libraryViewModel.deleteFailureShown()
    }
    LaunchedEffect(settingsNotice?.id) {
        val notice = settingsNotice ?: return@LaunchedEffect
        val message = currentStrings.t(notice.messageId)
        val undo = notice.undo
        if (undo != null) {
            if (actionSnackbar.showUndo(message, currentStrings.t("common-undo"))) {
                settingsViewModel.undoReadingReset(undo)
            }
        } else {
            actionSnackbar.currentSnackbarData?.dismiss()
            actionSnackbar.showSnackbar(message, duration = SnackbarDuration.Short)
        }
        settingsViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(syncNotice?.id) {
        val notice = syncNotice ?: return@LaunchedEffect
        actionSnackbar.currentSnackbarData?.dismiss()
        actionSnackbar.showSnackbar(notice.message.resolve(currentStrings), duration = SnackbarDuration.Short)
        syncViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(storytellerNotice?.id) {
        val notice = storytellerNotice ?: return@LaunchedEffect
        actionSnackbar.currentSnackbarData?.dismiss()
        actionSnackbar.showSnackbar(notice.message.resolve(currentStrings), duration = SnackbarDuration.Short)
        storytellerViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(notesNotice?.id) {
        val notice = notesNotice ?: return@LaunchedEffect
        val message = if (notice.args.isEmpty()) {
            currentStrings.t(notice.messageId)
        } else {
            currentStrings.fmt(notice.messageId, notice.args)
        }
        val undo = notice.undo
        if (undo != null) {
            if (actionSnackbar.showUndo(message, currentStrings.t("common-undo"))) {
                notesViewModel.undo(notice)
            }
        } else {
            actionSnackbar.currentSnackbarData?.dismiss()
            actionSnackbar.showSnackbar(message, duration = SnackbarDuration.Short)
        }
        notesViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(statsNotice?.id) {
        val notice = statsNotice ?: return@LaunchedEffect
        actionSnackbar.currentSnackbarData?.dismiss()
        actionSnackbar.showSnackbar(currentStrings.t(notice.messageId), duration = SnackbarDuration.Short)
        statsViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(dictionariesNotice?.id) {
        val notice = dictionariesNotice ?: return@LaunchedEffect
        val spec = manageErrorSpec(notice.error)
        actionSnackbar.currentSnackbarData?.dismiss()
        actionSnackbar.showSnackbar(currentStrings.fmt(spec.id, spec.args), duration = SnackbarDuration.Short)
        dictionariesViewModel.noticeShown(notice.id)
    }
    LaunchedEffect(finishNotice?.bookId) {
        val undo = finishNotice ?: return@LaunchedEffect
        // The notice belongs to Home or Library: it waits for one of them, then shows once.
        snapshotFlow { Triple(currentReaderVisible, currentPlayerVisible, currentTab) }
            .first { (reader, player, front) -> !reader && !player && (front == Tab.Home || front == Tab.Library) }
        val title = core.library.librarySnapshot.value?.books?.firstOrNull { it.id == undo.bookId }?.title
        val message = if (title.isNullOrBlank()) {
            currentStrings.t("finish-marked-finished-unknown")
        } else {
            currentStrings.fmt("finish-marked-finished", mapOf("title" to isolateBidi(title)))
        }
        if (actionSnackbar.showUndo(message, currentStrings.t("common-undo"))) {
            bookActionsViewModel.undo(UndoKind.Finish(undo))
        }
        readerViewModel.dismissFinishNotice()
    }
}

@Composable
private fun AppSettingsDestination(
    page: SettingsPage,
    depth: Int,
    pages: SaveableStateHolder,
    settingsViewModel: SettingsViewModel,
    language: AppLanguageState,
    appVersion: String,
    discoveryViewModel: DiscoveryViewModel,
    dictionariesViewModel: DictionariesViewModel,
    readerViewModel: ReaderViewModel,
    readerDisplay: ReaderDisplay,
    rotates: Boolean,
    dark: Boolean,
    statsViewModel: StatsViewModel,
    syncViewModel: SyncSettingsViewModel,
    storytellerViewModel: StorytellerSettingsViewModel,
    linkOpener: LinkOpener,
    onLinkFailed: () -> Unit,
    reports: Reports,
    coreKey: Int,
) {
    val settingsState by settingsViewModel.state.collectAsState()
    val phoneSettings by settingsViewModel.settings.collectAsState()
    val availableFonts by settingsViewModel.fonts.collectAsState()
    val textLimits by settingsViewModel.limits.collectAsState()
    val discovery by discoveryViewModel.state.collectPart { it.settings }
    val goal by statsViewModel.state.collectPart { it.goal }
    val syncState by syncViewModel.state.collectAsState()
    val storytellerState by storytellerViewModel.state.collectAsState()
    // Whole, for the previews of the book under this page.
    val readerState by readerViewModel.state.collectAsState()
    val textDraft by settingsViewModel.textDraft.collectAsState()
    val marginDraft by settingsViewModel.marginDraft.collectAsState()
    val syncFocus by syncViewModel.focus.collectAsState()
    val storytellerFocus by storytellerViewModel.focus.collectAsState()
    val storytellerLink by storytellerViewModel.browserLink.collectAsState()
    LaunchedEffect(storytellerLink) {
        storytellerLink?.let { link ->
            storytellerViewModel.browserLinkOpened()
            if (!linkOpener.open(link)) onLinkFailed()
        }
    }
    val settingsOrigin = settingsState.origin.copy(
        readingDirection = readerState.layout?.direction
            ?: settingsState.origin.readingDirection,
        automaticRtl = readerState.layout?.autoRtl
            ?: settingsState.origin.automaticRtl,
        publisherFonts = readerState.layout?.publisherFonts == true,
        rotates = rotates,
    )
    val settingsActions = remember(
        settingsViewModel, dictionariesViewModel, discoveryViewModel,
        readerViewModel, statsViewModel, syncViewModel, storytellerViewModel,
    ) {
        SettingsActions(
            onBack = settingsViewModel::back,
            onOpenPage = settingsViewModel::openPage,
            onOpenDictionaries = dictionariesViewModel::open,
            onChoice = { rowId, value ->
                if (rowId == SettingIds.ReadingDirection) {
                    readingDirectionFromSettingValue(value)
                        ?.let(readerViewModel::setReadingDirection)
                } else if (!syncViewModel.onChoice(rowId, value) && !storytellerViewModel.onChoice(rowId, value)) {
                    settingsViewModel.onChoice(rowId, value)
                }
            },
            onRange = settingsViewModel::onRange,
            onRangePreview = settingsViewModel::previewTextRange,
            onRangeDropped = settingsViewModel::dropDrafts,
            onStep = settingsViewModel::onStep,
            onOpenSearch = { settingsViewModel.openSearch() },
            onSearchChange = settingsViewModel::setSearchQuery,
            onSearchClear = settingsViewModel::clearSearch,
            onOpenResult = { entry ->
                when (entry.target) {
                    is SettingsTarget.Page ->
                        settingsViewModel.openResult(entry.target, entry.rowId)
                    SettingsTarget.Dictionaries -> dictionariesViewModel.open()
                }
            },
            onToggle = { rowId, value ->
                if (!syncViewModel.onToggle(rowId, value) && !storytellerViewModel.onToggle(rowId, value)) {
                    settingsViewModel.onToggle(rowId, value)
                }
            },
            onOpenLink = { url -> if (!linkOpener.open(url)) onLinkFailed() },
            onMarkFinished = settingsViewModel::finishMark,
            onAction = { id ->
                when (id) {
                    SettingIds.DiscoveryAddFolder -> discoveryViewModel.addFolder()
                    SettingIds.DiscoveryRescan -> discoveryViewModel.rescan()
                    SettingIds.DiscoveryStop -> discoveryViewModel.stop()
                    SettingIds.DailyGoal -> statsViewModel.editGoal()
                    SettingIds.ResetReading -> settingsViewModel.resetReading()
                    SettingIds.FixedReset -> settingsViewModel.resetFixedDefaults()
                    else -> if (!syncViewModel.onAction(id)) storytellerViewModel.onAction(id)
                }
            },
            onField = { rowId, value ->
                if (!storytellerViewModel.fieldEdited(rowId, value)) {
                    syncViewModel.fieldEdited(rowId, value)
                }
            },
            onSyncTest = syncViewModel::testConnection,
            onStorytellerSignIn = storytellerViewModel::signIn,
            onReconnectFolder = discoveryViewModel::reconnectFolder,
            onUnlinkFolder = discoveryViewModel::askUnlink,
        )
    }
    pages.SaveableStateProvider(settingsScrollKey(page, depth)) {
        when (page) {
            SettingsPage.Search -> SettingsSearchScreen(
                query = settingsState.searchQuery,
                focusToken = settingsState.searchFocusToken,
                settings = phoneSettings,
                fonts = availableFonts,
                origin = settingsOrigin,
                actions = settingsActions,
                language = language,
                version = appVersion,
                discovery = discovery,
                limits = textLimits,
                goal = goal,
                sync = syncState,
                storyteller = storytellerState,
            )
            SettingsPage.Feedback -> FeedbackScreen(
                // The activity keeps it, so the draft waits here when the page is left.
                viewModel(
                    key = "feedback:$coreKey",
                    factory = viewModelFactory {
                        initializer {
                            FeedbackViewModel(
                                reports,
                                settingsViewModel.state.map { it.page == SettingsPage.Feedback }.distinctUntilChanged(),
                            )
                        }
                    },
                ),
                onBack = settingsViewModel::back,
            )
            SettingsPage.Typeface -> TypefacePage(
                fonts = availableFonts,
                selected = phoneSettings?.typography?.font.orEmpty(),
                onSelect = settingsViewModel::setFont,
                onBack = settingsViewModel::back,
                publisherFonts = settingsOrigin.publisherFonts,
            )
            else -> SettingsScreen(
                page = page,
                settings = phoneSettings,
                fonts = availableFonts,
                actions = settingsActions,
                origin = settingsOrigin,
                language = language,
                version = appVersion,
                mark = settingsState.mark?.takeIf {
                    it.page == page && it.depth == depth
                },
                discovery = discovery,
                preview = if (settingsOrigin.fromReader) readerState.layoutPreview() else null,
                display = readerDisplay,
                appDark = dark,
                limits = textLimits,
                textDraft = textDraft,
                marginDraft = marginDraft,
                goal = goal,
                sync = syncState,
                focus = syncFocus,
                onFocusShown = syncViewModel::focusShown,
                storyteller = storytellerState,
                storytellerFocus = storytellerFocus,
                onStorytellerFocusShown = storytellerViewModel::focusShown,
                textPreview = if (settingsOrigin.fromReader) readerState.textPagePreview() else null,
            )
        }
    }
}

@Composable
private fun AppOverlays(
    importing: Boolean,
    importViewModel: ImportViewModel,
    linkFailed: Boolean,
    onDismissLinkFailed: () -> Unit,
    discoveryViewModel: DiscoveryViewModel,
    readerViewModel: ReaderViewModel,
    statsViewModel: StatsViewModel,
    statsActions: StatsActions,
    showStatsDays: Boolean,
    bookActionsViewModel: BookActionsViewModel,
    libraryViewModel: LibraryViewModel,
    imageLoader: ImageLoader,
    openBook: (BookItem) -> Unit,
    actionSnackbar: SnackbarHostState,
    /** Notices sit above it and the tab bar. */
    miniPlayerHeight: Dp,
    audioPlayer: AudioPlayer,
    playerViewModel: AudioPlayerViewModel,
) {
    if (importing) {
        val importState by importViewModel.state.collectAsState()
        ImportDialogs(
            state = importState,
            onDismissSummary = importViewModel::dismissSummary,
            onCancelProgress = importViewModel::cancelBatch,
            onNoticeShown = importViewModel::noticeShown,
            onReconnect = importViewModel::reconnect,
            onCancelReconnect = importViewModel::cancelReconnect,
        )
    }
    if (linkFailed) {
        AlertDialog(
            onDismissRequest = onDismissLinkFailed,
            text = { Text(tr("reader-error-external-link-failed")) },
            confirmButton = {
                TextButton(shape = Layout.controlShape, onClick = onDismissLinkFailed) { Text(tr("common-done")) }
            },
        )
    }
    val pendingUnlink by discoveryViewModel.state.collectPart { it.pendingUnlink }
    pendingUnlink?.let { folder ->
        val label = safeDisplayName(folder.label).ifBlank { tr("discovery-folder-unnamed") }
        VersoConfirmation(
            title = tr("discovery-unlink-title"),
            message = tr("discovery-unlink-body", mapOf("name" to isolateBidi(label))),
            confirmLabel = tr("discovery-unlink-confirm"),
            cancelLabel = tr("common-cancel"),
            onDismiss = discoveryViewModel::cancelUnlink,
            onConfirm = discoveryViewModel::confirmUnlink,
        )
    }
    val discoveryNotice by discoveryViewModel.state.collectPart { it.notice }
    discoveryNotice?.let { notice ->
        val (title, body) = when (notice) {
            is DiscoveryNotice.TemporaryFolder -> tr("first-launch-temporary-title") to tr(
                "first-launch-temporary-body",
                mapOf("name" to isolateBidi(safeDisplayName(notice.name))),
            )
            DiscoveryNotice.UnlinkFailed -> null to tr("discovery-unlink-failed")
        }
        AlertDialog(
            onDismissRequest = discoveryViewModel::dismissNotice,
            title = title?.let { { Text(it) } },
            text = { Text(body) },
            confirmButton = {
                TextButton(shape = Layout.controlShape, onClick = discoveryViewModel::dismissNotice) { Text(tr("common-done")) }
            },
        )
    }
    val failure = readerViewModel.state.collectPart { it.failure }.value
    if (!importing && failure != null) {
        val spec = readerFailureSpec(failure)
        val message = if (spec.args.isEmpty()) tr(spec.id) else tr(spec.id, spec.args)
        AlertDialog(
            onDismissRequest = readerViewModel::dismissFailure,
            text = { Text(message) },
            confirmButton = {
                TextButton(shape = Layout.controlShape, onClick = readerViewModel::dismissFailure) {
                    Text(tr("common-done"))
                }
            },
        )
    }
    StatsSheetsHost(statsViewModel, statsActions, showDays = showStatsDays)
    BookActionsHost(
        bookActionsViewModel = bookActionsViewModel,
        libraryViewModel = libraryViewModel,
        discoveryViewModel = discoveryViewModel,
        playerViewModel = playerViewModel,
        audioPlayer = audioPlayer,
        imageLoader = imageLoader,
        openBook = openBook,
    )
    Box(Modifier.fillMaxSize()) {
        VersoNoticeHost(
            state = actionSnackbar,
            modifier = Modifier.align(Alignment.BottomCenter)
                .padding(horizontal = Space.l).padding(bottom = 88.dp + miniPlayerHeight),
        )
    }
}

@Composable
private fun StatsSheetsHost(statsViewModel: StatsViewModel, actions: StatsActions, showDays: Boolean) {
    val state by statsViewModel.state.collectAsState()
    DisplayStrings {
        StatsSheets(state, actions, showDays = showDays)
    }
}

@Composable
private fun BookActionsHost(
    bookActionsViewModel: BookActionsViewModel,
    libraryViewModel: LibraryViewModel,
    discoveryViewModel: DiscoveryViewModel,
    playerViewModel: AudioPlayerViewModel,
    audioPlayer: AudioPlayer,
    imageLoader: ImageLoader,
    openBook: (BookItem) -> Unit,
) {
    val state by bookActionsViewModel.state.collectAsState()
    val linkedRoots by discoveryViewModel.state.collectPart { it.roots }
    // The player's state changes twice a second, this only with what plays.
    val playingBookId by audioPlayer.state.collectPart { playing -> playing?.takeIf { it.active }?.bookId }
    BookActionsSheets(
        state = state,
        imageLoader = imageLoader,
        onDismiss = bookActionsViewModel::dismissSheet,
        onOpenBook = openBook,
        onOpenDetails = { book, fromHome ->
            libraryViewModel.openBook(book, fromHome = fromHome)
        },
        playingBookId = playingBookId,
        onListen = { book -> if (book.id == playingBookId) audioPlayer.pause() else playerViewModel.play(book.id) },
        onOpenGroup = libraryViewModel::openGroup,
        onSearchInGroup = libraryViewModel::searchInGroup,
        onApplyBookAction = bookActionsViewModel::applyBookAction,
        onOpenAddToCollection = bookActionsViewModel::openAddToCollection,
        onOpenCreateCollection = bookActionsViewModel::openCreateCollection,
        onOpenRenameCollection = bookActionsViewModel::openRenameCollection,
        onOpenDeleteCollection = bookActionsViewModel::openDeleteCollection,
        onOpenDeleteBooks = bookActionsViewModel::openDeleteBooks,
        onConfirmDeleteBooks = libraryViewModel::deleteBooks,
        onToggleCollectionMembership = bookActionsViewModel::toggleCollectionMembership,
        onRemoveFromCollection = bookActionsViewModel::removeFromCollection,
        onUpdateCollectionName = bookActionsViewModel::updateCollectionName,
        onSubmitCreateCollection = bookActionsViewModel::submitCreateCollection,
        onSubmitRenameCollection = bookActionsViewModel::submitRenameCollection,
        onConfirmDeleteCollection = bookActionsViewModel::confirmDeleteCollection,
        onOpenDeleteLinked = bookActionsViewModel::openDeleteLinked,
        onNewFolder = bookActionsViewModel::openNewFolder,
        onRenameFolder = bookActionsViewModel::openRenameFolder,
        onOpenMoveFolder = bookActionsViewModel::openMoveFolder,
        onOpenMoveBook = bookActionsViewModel::openMoveBook,
        onOpenMoveSelection = { items, title, root ->
            bookActionsViewModel.openMoveSelection(items, title, root)
        },
        onNavigateMove = bookActionsViewModel::navigateMoveTo,
        onSubmitMove = bookActionsViewModel::submitMove,
        onNewFolderFromMove = bookActionsViewModel::openNewFolderFromMove,
        onUpdateNewFolderName = bookActionsViewModel::updateNewFolderName,
        onSubmitNewFolder = bookActionsViewModel::submitNewFolder,
        onUpdateRenameFolderName = bookActionsViewModel::updateRenameFolderName,
        onSubmitRenameFolder = bookActionsViewModel::submitRenameFolder,
        onConfirmLinkedDelete = bookActionsViewModel::confirmDeleteLinked,
        linkedRoots = linkedRoots,
        onUnlinkFolder = discoveryViewModel::askUnlink,
    )
}

/** Languages written right to left, so interface layout follows the app language. */
internal fun isRtlLanguage(code: String): Boolean =
    code.substringBefore('-').substringBefore('_').lowercase() in
        setOf("ar", "he", "fa", "ur", "ps", "sd", "ug", "yi", "dv", "ckb")

private class ReaderRestore(val bookId: String?)

private class PlayerRestore(val bookId: String?)

@Composable
private fun PlayerDestination(
    core: VersoCore,
    audioPlayer: AudioPlayer,
    sleepTimer: SleepTimer,
    playerViewModel: AudioPlayerViewModel,
    settingsViewModel: SettingsViewModel,
    notesViewModel: NotesViewModel,
    libraryViewModel: LibraryViewModel,
    readerViewModel: ReaderViewModel,
    imageLoader: ImageLoader,
    appearance: AppearancePalette,
    dark: Boolean,
    onHome: () -> Unit,
    onOpenLibrary: () -> Unit,
    onRead: (String) -> Unit,
    onReadAlong: (String) -> Unit,
    onNext: (String) -> Unit,
) {
    val state by playerViewModel.state.collectAsState()
    val phoneSettings by settingsViewModel.settings.collectAsState()
    val read by rememberUpdatedState(onRead)
    val readAlong by rememberUpdatedState(onReadAlong)
    val actions = remember(
        core, audioPlayer, playerViewModel, settingsViewModel, notesViewModel, libraryViewModel, readerViewModel,
    ) {
        AudioPlayerActions(
            onCollapse = playerViewModel::collapse,
            onDetails = {
                val book = audioPlayer.state.value?.let { core.library.listedBook(it.bookId) }
                if (book != null) {
                    // A book's Notes under the player would lie over its details.
                    notesViewModel.closeScoped()
                    if (libraryViewModel.state.value.detailsBook?.id != book.id) {
                        playerViewModel.showDetails()
                        libraryViewModel.openBook(book)
                    } else if (readerViewModel.state.value.visible) {
                        // They are open, but under the reader.
                        playerViewModel.showDetails()
                    } else {
                        // They are what the player was opened from.
                        playerViewModel.collapse()
                    }
                }
            },
            onSwitch = {
                playerViewModel.state.value.ebook?.let { ebook ->
                    // The reader has no control to stop it with.
                    audioPlayer.pause()
                    playerViewModel.collapse()
                    read(ebook)
                }
            },
            onRead = {
                audioPlayer.state.value?.let { playing ->
                    playerViewModel.collapse()
                    readAlong(playing.bookId)
                }
            },
            onCoverColors = settingsViewModel::setPlayerCoverColor,
            onPlayOrPause = playerViewModel::playOrPause,
            onJump = playerViewModel::jumpTo,
            onSkipBack = {
                playerViewModel.dismissHandoff()
                audioPlayer.skipBack()
            },
            onSkipForward = {
                playerViewModel.dismissHandoff()
                audioPlayer.skipForward()
            },
            onPreviousChapter = playerViewModel::previousChapter,
            onNextChapter = playerViewModel::nextChapter,
            onReturn = playerViewModel::goBack,
            onDismissReturn = playerViewModel::dismissReturn,
            onHandoffGo = playerViewModel::goToHandoff,
            onHandoffStay = playerViewModel::dismissHandoff,
            onSyncGo = playerViewModel::goToSyncOffer,
            onSyncStay = playerViewModel::dismissSyncOffer,
            onBookmark = playerViewModel::addBookmark,
            onUndoBookmark = playerViewModel::undoBookmark,
            onNoticeShown = playerViewModel::noticeShown,
            onSheet = playerViewModel::openSheet,
            onAudioSettings = {
                playerViewModel.leaveForSettings()
                settingsViewModel.openAudio()
            },
            sheets = PlayerSheetActions(
                onDismiss = playerViewModel::closeSheet,
                onJump = playerViewModel::jumpFromSheet,
                onEditNote = playerViewModel::editNote,
                onCloseNote = playerViewModel::closeNote,
                onSetNote = playerViewModel::setBookmarkNote,
                onRemoveBookmark = playerViewModel::removeBookmark,
                capNote = notesViewModel::capNote,
                sound = soundActions(playerViewModel),
            ),
        )
    }
    // The player's state changes twice a second, this only with what plays.
    val title by audioPlayer.state.collectPart { it?.title.orEmpty() to it?.authors.orEmpty() }
    DisplayStrings {
        Box(Modifier.fillMaxSize()) {
            // Screen readers would otherwise reach the player under the finish page.
            Box(if (state.finish != null) Modifier.clearAndSetSemantics {} else Modifier) {
                AudioPlayerScreen(
                    player = audioPlayer,
                    state = state,
                    library = core.library,
                    options = playerOptions(phoneSettings),
                    imageLoader = imageLoader,
                    timer = sleepTimer,
                    actions = actions,
                )
            }
            val finishActions = remember(
                core, audioPlayer, playerViewModel, notesViewModel, onNext, onHome, onOpenLibrary,
            ) {
                ReaderFinishActions(
                    onBack = playerViewModel::dismissFinish,
                    onUndo = playerViewModel::undoFinish,
                    onContinueToNotes = {},
                    onNext = onNext,
                    onHome = onHome,
                    onOpenLibrary = onOpenLibrary,
                    onStatistics = {},
                    onNotes = {
                        val book = audioPlayer.state.value?.let { core.library.listedBook(it.bookId) }
                        if (book != null) {
                            playerViewModel.dismissFinish()
                            playerViewModel.collapse()
                            notesViewModel.openScoped(
                                NotesScope.LibraryBook(book.id),
                                NotesBook(
                                    key = book.id,
                                    bookId = book.id,
                                    available = book.available,
                                    title = book.title,
                                    authors = book.authors,
                                ),
                            )
                        }
                    },
                )
            }
            ReaderFinishHost(
                finish = state.finish,
                title = title.first,
                authors = title.second,
                appearance = appearance,
                dark = dark,
                imageLoader = imageLoader,
                actions = finishActions,
            )
        }
    }
}
