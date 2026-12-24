package app.versoreader.shared

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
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
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BatteryMonitor
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.EnglishLanguagePlatform
import app.versoreader.shared.core.FileSaver
import app.versoreader.shared.core.LanguagePlatform
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.NoteEntry
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesJump
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.notesJump
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.Sharing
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
import app.versoreader.shared.dictionaries.DefinitionOptions
import app.versoreader.shared.dictionaries.DictionariesActions
import app.versoreader.shared.dictionaries.DictionariesScreen
import app.versoreader.shared.dictionaries.DictionariesViewModel
import app.versoreader.shared.dictionaries.DictionaryGroupScreen
import app.versoreader.shared.dictionaries.TranslationOptions
import app.versoreader.shared.dictionaries.manageErrorSpec
import app.versoreader.shared.discovery.DiscoveryNotice
import app.versoreader.shared.discovery.DiscoveryViewModel
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.firstlaunch.FirstLaunchChoices
import app.versoreader.shared.firstlaunch.FirstLaunchPage
import app.versoreader.shared.firstlaunch.FirstLaunchScreen
import app.versoreader.shared.firstlaunch.FirstLaunchViewModel
import app.versoreader.shared.home.HomeScreen
import app.versoreader.shared.home.HomeSearchScreen
import app.versoreader.shared.home.HomeUiState
import app.versoreader.shared.home.HomeViewModel
import app.versoreader.shared.i18n.DisplayStrings
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportDialogs
import app.versoreader.shared.imports.ImportStatus
import app.versoreader.shared.imports.ImportViewModel
import app.versoreader.shared.imports.Importer
import app.versoreader.shared.library.BookActionsSheets
import app.versoreader.shared.library.BookActionsViewModel
import app.versoreader.shared.library.BookDetailsScreen
import app.versoreader.shared.library.LibraryScreen
import app.versoreader.shared.library.LibrarySegment
import app.versoreader.shared.library.LibraryUiState
import app.versoreader.shared.library.LibraryViewModel
import app.versoreader.shared.library.LocalBookPresses
import app.versoreader.shared.library.LocalNewerPlaces
import app.versoreader.shared.library.UndoKind
import app.versoreader.shared.library.isLinkedFolderPath
import app.versoreader.shared.library.newerPlaces
import app.versoreader.shared.notes.NotesActions
import app.versoreader.shared.notes.NotesScreen
import app.versoreader.shared.notes.NotesUiState
import app.versoreader.shared.notes.NotesViewModel
import app.versoreader.shared.notes.ScopedNotesScreen
import app.versoreader.shared.reader.FooterTarget
import app.versoreader.shared.reader.LinkOpener
import app.versoreader.shared.reader.LookupActions
import app.versoreader.shared.reader.TranslationActions
import app.versoreader.shared.reader.WikipediaActions
import app.versoreader.shared.reader.PageDecoder
import app.versoreader.shared.reader.ReaderActions
import app.versoreader.shared.reader.ReaderDisplay
import app.versoreader.shared.reader.ReaderFinishActions
import app.versoreader.shared.reader.ReaderFinishHost
import app.versoreader.shared.reader.ReaderScreen
import app.versoreader.shared.reader.ReaderViewModel
import app.versoreader.shared.reader.isLight
import app.versoreader.shared.reader.paper
import app.versoreader.shared.reader.readerFailureSpec
import app.versoreader.shared.reader.volumeButtonsTurn
import app.versoreader.shared.settings.SettingIds
import app.versoreader.shared.settings.SettingsActions
import app.versoreader.shared.settings.SettingsPage
import app.versoreader.shared.settings.SettingsScreen
import app.versoreader.shared.settings.SettingsSearchScreen
import app.versoreader.shared.settings.SettingsTarget
import app.versoreader.shared.settings.SettingsViewModel
import app.versoreader.shared.settings.SyncSettingsViewModel
import app.versoreader.shared.settings.TextPreviewData
import app.versoreader.shared.settings.TypefacePage
import app.versoreader.shared.settings.readingDirectionFromSettingValue
import app.versoreader.shared.settings.resolve
import app.versoreader.shared.settings.PageLayoutPreviewData
import app.versoreader.shared.stats.BookStatisticsScreen
import app.versoreader.shared.stats.StatsActions
import app.versoreader.shared.stats.StatsScreen
import app.versoreader.shared.stats.StatsSheets
import app.versoreader.shared.stats.StatsViewModel
import coil3.ImageLoader
import kotlinx.coroutines.flow.first

/** Whether movement is off: by the Animations setting, the phone or the debug mode. */
val LocalReducedMotion = staticCompositionLocalOf { false }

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
    mode: InterfaceMode? = null,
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
    val phoneSettings by settingsViewModel.settings.collectAsState()
    val language by settingsViewModel.language.collectAsState()
    val syncOffers by core.sync.offers.collectAsState()
    val autoMove = phoneSettings?.syncAuto == true
    val newerPlaces = remember(syncOffers, autoMove) { newerPlaces(syncOffers, autoMove) }
    val currentStrings = strings
    // Draw nothing until settings and language are ready, so the first frame already
    // has the saved palette, mode and strings instead of flashing defaults.
    // Settings that can't be read still leave a usable app with the default look.
    if (currentStrings == null || (openError == null && !language.ready)) return
    SideEffect(onReady)
    val stillness = reducedMotion(phoneSettings?.animations, phone = reducedMotion)
    SideEffect { onReducedMotion(stillness) }
    val palette = (phoneSettings?.appPalette ?: AppearancePalette.Modern).toPalette()
    val resolvedMode = mode ?: when (phoneSettings?.appMode ?: AppearanceMode.System) {
        AppearanceMode.System -> InterfaceMode.System
        AppearanceMode.Light -> InterfaceMode.Light
        AppearanceMode.Dark -> InterfaceMode.Dark
        AppearanceMode.Black -> InterfaceMode.Black
    }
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
                    val homeViewModel: HomeViewModel = viewModel(
                        key = "home:$coreKey",
                        factory = viewModelFactory { initializer { HomeViewModel(core) } },
                    )
                    val libraryViewModel: LibraryViewModel = viewModel(
                        key = "library:$coreKey",
                        factory = viewModelFactory { initializer { LibraryViewModel(core) } },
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
                                    core, pageDecoder, sharing, linkOpener,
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
                    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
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
                        factory = viewModelFactory { initializer { StatsViewModel(core) } },
                    )
                    // The day may have changed while the app was away.
                    LifecycleEventEffect(Lifecycle.Event.ON_START) { statsViewModel.returned() }
                    val syncViewModel: SyncSettingsViewModel = viewModel(
                        key = "sync:$coreKey",
                        factory = viewModelFactory { initializer { SyncSettingsViewModel(core) } },
                    )
                    val notesViewModel: NotesViewModel = viewModel(
                        key = "notes:$coreKey",
                        factory = viewModelFactory { initializer { NotesViewModel(core, sharing, fileSaver) } },
                    )
                    val homeState by homeViewModel.state.collectAsState()
                    val statsState by statsViewModel.state.collectAsState()
                    // The statistics sheets and notices are hosted at the App, so the goal
                    // editor opens from Settings as well as from the stats screen itself.
                    val statsActions = remember(statsViewModel, readerViewModel, viewport, dark) {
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
                                // The reader is what shows now; the page closes with it.
                                statsViewModel.dismissBook()
                                if (id != null) readerViewModel.open(id, viewport.screen, dark, reread = true)
                            },
                            onMenu = statsViewModel::openMenu,
                            onEditGoal = statsViewModel::editGoal,
                            onInfo = statsViewModel::openInfo,
                            onAskReset = statsViewModel::askReset,
                            onResetDismiss = statsViewModel::dismissReset,
                            onResetConfirm = statsViewModel::confirmReset,
                            onGoalChoice = statsViewModel::setGoalChoice,
                            onGoalStep = statsViewModel::stepGoal,
                            onGoalDone = statsViewModel::dismissGoal,
                            onGoalDismiss = statsViewModel::dismissGoal,
                            onSheetDismiss = statsViewModel::dismissSheet,
                            onNoticeShown = statsViewModel::noticeShown,
                        )
                    }
                    val notesState by notesViewModel.state.collectAsState()
                    val dictionariesState by dictionariesViewModel.state.collectAsState()
                    val libraryState by libraryViewModel.state.collectAsState()
                    val bookActionsState by bookActionsViewModel.state.collectAsState()
                    val actionSnackbar = remember { SnackbarHostState() }
                    LaunchedEffect(bookActionsState.notice?.id) {
                        val notice = bookActionsState.notice ?: return@LaunchedEffect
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
                    LaunchedEffect(libraryState.deleteFailedTitle) {
                        val failedTitle = libraryState.deleteFailedTitle ?: return@LaunchedEffect
                        val message = currentStrings.fmt(
                            "library-delete-failed",
                            mapOf("title" to isolateBidi(failedTitle)),
                        )
                        actionSnackbar.currentSnackbarData?.dismiss()
                        actionSnackbar.showSnackbar(message, duration = SnackbarDuration.Short)
                        libraryViewModel.deleteFailureShown()
                    }
                    val importState by importViewModel.state.collectAsState()
                    val discoveryState by discoveryViewModel.state.collectAsState()
                    val firstLaunchState by firstLaunchViewModel.state.collectAsState()
                    val readerState by readerViewModel.state.collectAsState()
                    val annotationState by readerViewModel.annotations.collectAsState()
                    val wikipediaState by readerViewModel.wikipedia.collectAsState()
                    val translationState by readerViewModel.translation.collectAsState()
                    val settingsState by settingsViewModel.state.collectAsState()
                    val settingsNotice by settingsViewModel.notice.collectAsState()
                    val syncState by syncViewModel.state.collectAsState()
                    val syncFocus by syncViewModel.focus.collectAsState()
                    val syncNotice by syncViewModel.notice.collectAsState()
                    val phoneSettings by settingsViewModel.settings.collectAsState()
                    val availableFonts by settingsViewModel.fonts.collectAsState()
                    val textLimits by settingsViewModel.limits.collectAsState()
                    val textDraft by settingsViewModel.textDraft.collectAsState()
                    val marginDraft by settingsViewModel.marginDraft.collectAsState()
                    val readerLimits by readerViewModel.limits.collectAsState()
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
                    LaunchedEffect(notesState.notice?.id) {
                        val notice = notesState.notice ?: return@LaunchedEffect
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
                    LaunchedEffect(statsState.notice?.id) {
                        val notice = statsState.notice ?: return@LaunchedEffect
                        actionSnackbar.currentSnackbarData?.dismiss()
                        actionSnackbar.showSnackbar(currentStrings.t(notice.messageId), duration = SnackbarDuration.Short)
                        statsViewModel.noticeShown(notice.id)
                    }
                    LaunchedEffect(dictionariesState.notice?.id) {
                        val notice = dictionariesState.notice ?: return@LaunchedEffect
                        val spec = manageErrorSpec(notice.error)
                        actionSnackbar.currentSnackbarData?.dismiss()
                        actionSnackbar.showSnackbar(currentStrings.fmt(spec.id, spec.args), duration = SnackbarDuration.Short)
                        dictionariesViewModel.noticeShown(notice.id)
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
                    val readerActions = remember(
                        readerViewModel, dictionariesViewModel, settingsViewModel, notesViewModel, rotates,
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
                            onTurn = readerViewModel::turn,
                            onTouched = readerViewModel::onTouched,
                            onSlideFrame = readerViewModel::onSlideFrame,
                            onSlideFinished = readerViewModel::onSlideFinished,
                            onBack = readerViewModel::leave,
                            onGoBack = readerViewModel::goBack,
                            onClearReturn = readerViewModel::clearReturnHistory,
                            onSyncGo = readerViewModel::goToSyncOffer,
                            onSyncStay = readerViewModel::dismissSyncOffer,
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
                                onGetDictionaries = { language ->
                                    readerViewModel.manageDictionaries()
                                    dictionariesViewModel.open(language)
                                },
                                onClose = readerViewModel::dismissLookup,
                                onTab = { readerViewModel.showLookupTab(it, language.effective) },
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
                    val openBook: (BookItem) -> Unit = { book ->
                        readerViewModel.open(book.id, viewport.screen, dark)
                    }
                    var tab by rememberSaveable { mutableStateOf(Tab.Home) }
                    val pages = rememberSaveableStateHolder()
                    val selectTab: (Tab) -> Unit = { next ->
                        if (next != tab) {
                            if (next != Tab.Library) libraryViewModel.dismissDrill()
                            if (next != Tab.Home) homeViewModel.closeSearch()
                        }
                        tab = next
                    }
                    val finishNotice by readerViewModel.finishNotice.collectAsState()
                    LaunchedEffect(finishNotice?.bookId) {
                        val undo = finishNotice ?: return@LaunchedEffect
                        // The notice belongs to Home or Library: it waits for one of them, then shows once.
                        snapshotFlow { readerState.visible to tab }
                            .first { (visible, front) -> !visible && (front == Tab.Home || front == Tab.Library) }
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
                    LaunchedEffect(homeState.search.active) {
                        if (!homeState.search.active) pages.removeState(Destination.HomeSearch.name)
                    }
                    val detailsBook = libraryState.detailsBook
                    val target = navTarget(
                        destination(
                            tab, libraryState.path.isNotEmpty(), libraryState.searchActive,
                            statsState.visible, detailsBook != null, readerState.visible, dictionariesState.visible,
                            settingsState.page,
                            homeSearch = tab == Tab.Home && homeState.search.active,
                            notesBook = notesState.scoped != null,
                            notesBookOnTop = notesState.scoped?.onTop == true,
                            dictionariesGroup = dictionariesState.editingGroupId,
                            bookStats = statsState.bookPage != null,
                        ),
                        settingsState.page,
                        settingsState.depth,
                        libraryState.path.size,
                        dictionariesState.editingGroupId,
                    )
                    val importing = importState.progress != null || importState.summary != null ||
                        importState.notice != null || importState.reconnect != null
                    val modal = importing || readerState.failure != null || bookActionsState.sheet != null
                    val firstLaunchShow = firstLaunchState.show
                    val covered = modal || firstLaunchShow != false || target.destination == Destination.Dictionaries ||
                        target.destination == Destination.DictionaryGroup ||
                        target.destination.isSettings ||
                        (target.destination == Destination.NotesBook && readerState.visible)
                    SideEffect { readerViewModel.setAppScreenCovered(covered) }
                    SideEffect { readerViewModel.setAppDark(dark) }
                    readerDisplay.systemBarAppearance(
                        when {
                            firstLaunchShow == true && !importing &&
                                firstLaunchState.step == FirstLaunchStep.Welcome -> true
                            target.destination == Destination.Reader ->
                                if (readerState.finish != null) !dark else readerState.paper.isLight
                            else -> !dark
                        },
                    )
                    readerDisplay.immersive(
                        target.destination == Destination.Reader && !covered && !readerState.barsVisible,
                    )
                    readerDisplay.readingEffects(
                        active = target.destination == Destination.Reader && !covered,
                        rotation = phoneSettings?.rotation ?: Rotation.FollowPhone,
                        keepScreenOn = phoneSettings?.keepScreenOn ?: true,
                        volumeButtons = phoneSettings?.volumeButtons == true &&
                            volumeButtonsTurn(readerState, annotationState),
                        onTurn = { forward -> readerViewModel.turn(forward) },
                    )
                    // Opens a saved passage: in the live reader, or by opening its book there.
                    val openNote: (NoteEntry) -> Unit = { entry ->
                        when (val jump = notesJump(entry)) {
                            NotesJump.Removed -> notesViewModel.showNotice("notes-book-removed")
                            NotesJump.Unavailable -> notesViewModel.showNotice("notes-book-unavailable")
                            NotesJump.NoPlace -> Unit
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
                    val notesActions = remember(notesViewModel, libraryViewModel, homeViewModel, readerViewModel, viewport, dark) {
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
                            onSetNote = notesViewModel::setNote,
                            onSetStyle = notesViewModel::setStyle,
                            onRemove = notesViewModel::remove,
                            onCopy = { entry -> sharing.copyText(entry.quotation) },
                            onShare = { entry ->
                                sharing.shareText(entry.quotation.ifBlank { entry.book.title })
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
                    var linkFailed by remember { mutableStateOf(false) }
                    val settingsScrollKeys = rememberSaveable(
                        saver = listSaver<MutableSet<String>, String>({ it.toList() }, { it.toMutableSet() }),
                    ) { mutableSetOf() }
                    LaunchedEffect(settingsState.path) {
                        val keys = settingsState.path.mapIndexed { index, page ->
                            settingsScrollKey(page, index + 1)
                        }.toSet()
                        (settingsScrollKeys - keys).forEach(pages::removeState)
                        settingsScrollKeys.clear()
                        settingsScrollKeys += keys
                    }

                    // These pages list the unreadable books, so opening them any way counts as opening the line.
                    LaunchedEffect(settingsState.page, discoveryState.importStatus) {
                        if (settingsState.page == SettingsPage.FilesAndDiscovery ||
                            settingsState.page == SettingsPage.SkippedFiles
                        ) {
                            discoveryViewModel.dismissUnreadable()
                        }
                    }

                    // Read the live request at save time, including a Back before recomposition.
                    val restore = rememberSaveable(saver = Saver<ReaderRestore, String>(
                        save = { readerViewModel.requestedBookId },
                        restore = { ReaderRestore(it) },
                    )) { ReaderRestore(null) }
                    LaunchedEffect(Unit) {
                        if (importState.openBook == null) readerViewModel.restore(restore.bookId, viewport.screen, dark)
                    }
                    LaunchedEffect(readerState.visible, viewport.screen) {
                        if (readerState.visible) readerViewModel.resize(viewport.screen)
                    }
                    // The reader's saved entries changed: a save, a removal or a
                    // resolution finishing, so the pages it can name changed too.
                    LaunchedEffect(annotationState.annotations) {
                        notesViewModel.onReaderAnnotations()
                    }
                    LaunchedEffect(firstLaunchShow, importState.broughtBook) {
                        if (firstLaunchShow == true && importState.broughtBook) firstLaunchViewModel.bookImported()
                    }
                    LaunchedEffect(importState.openBook?.id) {
                        val book = importState.openBook ?: return@LaunchedEffect
                        // A quick import can be over before first launch knows it shows.
                        firstLaunchViewModel.bookImported()
                        tab = tab.returnTab(importState.externalEntry)
                        if (importState.externalEntry) {
                            dictionariesViewModel.close()
                            statsViewModel.close()
                            settingsViewModel.close()
                            libraryViewModel.closeDetails()
                        }
                        openBook(book)
                        importViewModel.openBookHandled()
                    }
                    when {
                        firstLaunchShow == true && !importing &&
                            firstLaunchState.step != FirstLaunchStep.Welcome -> {
                            val books by core.library.librarySnapshot.collectAsState()
                            LaunchedEffect(Unit) { settingsViewModel.store.refreshFonts() }
                            FirstLaunchPage(
                                step = firstLaunchState.step,
                                settings = phoneSettings,
                                appDark = dark,
                                fonts = availableFonts,
                                limits = textLimits,
                                booksFound = books?.books?.size,
                                choices = FirstLaunchChoices(
                                    onMode = settingsViewModel::setAppMode,
                                    onTheme = { theme ->
                                        if (dark) settingsViewModel.setThemeDark(theme)
                                        else settingsViewModel.setTheme(theme)
                                    },
                                    onFont = settingsViewModel::setFont,
                                    onFontSizeStep = settingsViewModel::stepFontSize,
                                    onVolumeButtons = settingsViewModel::setVolumeButtons,
                                    onAnimations = settingsViewModel::setAnimations,
                                ),
                                onBack = firstLaunchViewModel::back,
                                onNext = firstLaunchViewModel::next,
                                onSkip = firstLaunchViewModel::skip,
                            )
                        }
                        firstLaunchShow == true && !importing -> {
                            FirstLaunchScreen(
                                palette = palette,
                                temporaryFolder = firstLaunchState.temporaryFolder,
                                onChooseFolder = {
                                    firstLaunchViewModel.chooseFolder(onLinked = { tab = Tab.Library })
                                },
                                onOpenBook = {
                                    importViewModel.importFromPicker(
                                        onPicked = { firstLaunchViewModel.booksPicked() },
                                    )
                                },
                                onSkip = firstLaunchViewModel::skip,
                                onDismissTemporary = firstLaunchViewModel::dismissTemporary,
                            )
                        }
                        firstLaunchShow != null -> {
                            NavigationSurface(target, modal, onBack = {
                                when (target.destination) {
                                    Destination.Dictionaries -> dictionariesViewModel.close()
                                    Destination.DictionaryGroup -> dictionariesViewModel.closeGroupEditor()
                                    Destination.Settings -> settingsViewModel.back()
                                    Destination.Reader -> readerViewModel.onSystemBack()
                                    Destination.Details -> {
                                        if (libraryViewModel.closeDetails()) tab = Tab.Home
                                    }
                                    Destination.Stats -> statsViewModel.back()
                                    Destination.BookStats -> statsViewModel.back()
                                    Destination.NotesBook -> notesViewModel.closeScoped()
                                    Destination.Search -> {
                                        if (libraryState.selectionActive) libraryViewModel.cancelSelection()
                                        else libraryViewModel.closeSearch()
                                    }
                                    Destination.HomeSearch -> homeViewModel.closeSearch()
                                    Destination.Group -> {
                                        if (libraryState.selectionActive) libraryViewModel.cancelSelection()
                                        else libraryViewModel.closeGroup()
                                    }
                                    Destination.Library -> {
                                        if (libraryState.selectionActive) libraryViewModel.cancelSelection()
                                        else if (!libraryViewModel.leaveLibrary()) selectTab(Tab.Home)
                                    }
                                    else -> selectTab(Tab.Home)
                                }
                            }) { pageMotion ->
                                val dictionariesActions = remember(dictionariesViewModel, settingsViewModel) {
                                    DictionariesActions(
                                        onBack = dictionariesViewModel::close,
                                        onRefresh = dictionariesViewModel::refresh,
                                        onInstall = dictionariesViewModel::install,
                                        onCancel = dictionariesViewModel::cancel,
                                        onAskRemove = dictionariesViewModel::askRemove,
                                        onConfirmRemove = dictionariesViewModel::confirmRemove,
                                        onDismissRemove = dictionariesViewModel::dismissRemove,
                                        onUndoRemove = dictionariesViewModel::undoRemove,
                                        onUndoDismissed = dictionariesViewModel::undoDismissed,
                                        onSetEnabled = dictionariesViewModel::setEnabled,
                                        onMove = dictionariesViewModel::moveDictionary,
                                        onSearchDownloads = dictionariesViewModel::searchDownloads,
                                        onClearDownloadLanguage = dictionariesViewModel::clearDownloadLanguage,
                                        onChooseBookSet = dictionariesViewModel::chooseBookSet,
                                        onOpenGroup = dictionariesViewModel::openGroupEditor,
                                        onCloseGroup = dictionariesViewModel::closeGroupEditor,
                                        onCreateGroup = dictionariesViewModel::createGroup,
                                        onRenameGroup = dictionariesViewModel::renameGroup,
                                        onDeleteGroup = dictionariesViewModel::deleteGroup,
                                        onSetGroupEnabled = dictionariesViewModel::setGroupEnabled,
                                        onSetGroupLanguage = dictionariesViewModel::setGroupLanguage,
                                        onMoveGroup = dictionariesViewModel::moveGroupDictionary,
                                        onResetGroupOrder = dictionariesViewModel::resetGroupOrder,
                                        onLargeDefinitions = settingsViewModel::setLargeDefinitions,
                                        onTranslateLanguage = settingsViewModel::setTranslateLanguage,
                                        onTranslateProvider = settingsViewModel::setTranslateProvider,
                                        onAddKey = dictionariesViewModel::addKey,
                                        onSaveKey = dictionariesViewModel::saveKey,
                                        onCloseKeySheet = dictionariesViewModel::closeKeySheet,
                                        onAskRemoveKey = dictionariesViewModel::askRemoveKey,
                                        onConfirmRemoveKey = dictionariesViewModel::confirmRemoveKey,
                                        onDismissRemoveKey = dictionariesViewModel::dismissRemoveKey,
                                        onKeyRemoveFailedShown = dictionariesViewModel::keyRemoveFailedShown,
                                    )
                                }
                                when (target.destination) {
                                    Destination.NotesBook -> {
                                        val scoped = notesState.scoped
                                        if (scoped != null) {
                                            ScopedNotesScreen(
                                                scoped = scoped,
                                                export = notesState.export,
                                                imageLoader = imageLoader,
                                                actions = notesActions,
                                                savedPosition = notesViewModel::savedPosition,
                                                onPositionChange = notesViewModel::rememberPosition,
                                            )
                                        }
                                    }
                                    Destination.Stats -> {
                                        DisplayStrings { StatsScreen(state = statsState, actions = statsActions) }
                                    }
                                    Destination.BookStats -> {
                                        DisplayStrings { BookStatisticsScreen(state = statsState, actions = statsActions) }
                                    }
                                    Destination.Details -> {
                                        requireNotNull(detailsBook)
                                        BookDetailsScreen(
                                            book = detailsBook,
                                            details = libraryState.details,
                                            loading = libraryState.detailsLoading,
                                            imageLoader = imageLoader,
                                            onBack = {
                                                if (libraryViewModel.closeDetails()) tab = Tab.Home
                                            },
                                            onRead = { readerViewModel.open(detailsBook.id, viewport.screen, dark) },
                                            onDelete = { libraryViewModel.deleteBook(detailsBook.id, detailsBook.title) },
                                            onMarkFinished = { finished ->
                                                bookActionsViewModel.applyBookAction(
                                                    action = if (finished) BookAction.MarkFinished else BookAction.MarkUnfinished,
                                                    bookIds = listOf(detailsBook.id),
                                                )
                                            },
                                            onOpenGroup = { browse, path ->
                                                tab = Tab.Library
                                                libraryViewModel.openFromDetails(browse, path)
                                            },
                                            onMoreActions = {
                                                bookActionsViewModel.openBookMenu(
                                                    book = libraryState.details?.book ?: detailsBook,
                                                    fromDetails = true,
                                                    collectionId = libraryState.currentCollectionId,
                                                )
                                            },
                                            onNotes = {
                                                val noted = libraryState.details?.book ?: detailsBook
                                                notesViewModel.openScoped(
                                                    NotesScope.LibraryBook(noted.id),
                                                    NotesBook(
                                                        key = noted.id,
                                                        bookId = noted.id,
                                                        available = noted.available,
                                                        title = noted.title,
                                                        authors = noted.authors,
                                                    ),
                                                )
                                            },
                                            onStatistics = {
                                                val noted = libraryState.details?.book ?: detailsBook
                                                statsViewModel.showBookById(noted.id, noted.title, noted.authors)
                                            },
                                        )
                                    }
                                    Destination.Reader -> {
                                        Box(Modifier.fillMaxSize()) {
                                            // Screen readers would otherwise reach the book under the finish page.
                                            Box(if (readerState.finish != null) Modifier.clearAndSetSemantics {} else Modifier) {
                                                ReaderScreen(
                                                    state = readerState,
                                                    annotations = annotationState,
                                                    viewport = viewport,
                                                    fixedPlace = readerViewModel.fixedPlace,
                                                    actions = readerActions,
                                                    display = readerDisplay,
                                                    limits = readerLimits,
                                                    wikipedia = wikipediaState,
                                                    translation = translationState,
                                                )
                                            }
                                            val finishActions = remember(readerViewModel, statsViewModel, selectTab, viewport, dark) {
                                                ReaderFinishActions(
                                                    onBack = readerViewModel::closeFinish,
                                                    onUndo = readerViewModel::undoFinish,
                                                    onContinueToNotes = readerViewModel::continueToNotes,
                                                    onNext = { id -> readerViewModel.open(id, viewport.screen, dark) },
                                                    onHome = {
                                                        readerViewModel.leave()
                                                        selectTab(Tab.Home)
                                                    },
                                                    onOpenLibrary = {
                                                        readerViewModel.leave()
                                                        selectTab(Tab.Library)
                                                    },
                                                    onStatistics = {
                                                        val id = readerViewModel.openBookId
                                                        if (id != null) {
                                                            val layout = readerViewModel.state.value.layout
                                                            statsViewModel.showBookById(
                                                                id,
                                                                layout?.title.orEmpty(),
                                                                layout?.authors.orEmpty(),
                                                            )
                                                        }
                                                    },
                                                )
                                            }
                                            DisplayStrings {
                                                ReaderFinishHost(
                                                    finish = readerState.finish,
                                                    title = readerState.layout?.title.orEmpty(),
                                                    authors = readerState.layout?.authors.orEmpty(),
                                                    appearance = palette.toAppearancePalette(),
                                                    dark = dark,
                                                    imageLoader = imageLoader,
                                                    actions = finishActions,
                                                )
                                            }
                                        }
                                    }
                                    Destination.Dictionaries ->
                                        DictionariesScreen(
                                            state = dictionariesState,
                                            definitions = DefinitionOptions(
                                                phoneSettings?.largeDefinitions == true,
                                            ),
                                            translation = TranslationOptions(
                                                language = phoneSettings?.translateLanguage,
                                                provider = phoneSettings?.translateProvider
                                                    ?: TranslationProvider.Google,
                                                appLanguage = language.effective,
                                            ),
                                            actions = dictionariesActions,
                                        )
                                    Destination.DictionaryGroup ->
                                        DictionaryGroupScreen(state = dictionariesState, actions = dictionariesActions)
                                    Destination.Settings -> {
                                        val page = requireNotNull(target.page)
                                        val depth = requireNotNull(target.settings).depth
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
                                            readerViewModel, statsViewModel, syncViewModel,
                                        ) {
                                            SettingsActions(
                                                onBack = settingsViewModel::back,
                                                onOpenPage = settingsViewModel::openPage,
                                                onOpenDictionaries = dictionariesViewModel::open,
                                                onChoice = { rowId, value ->
                                                    if (rowId == SettingIds.ReadingDirection) {
                                                        readingDirectionFromSettingValue(value)
                                                            ?.let(readerViewModel::setReadingDirection)
                                                    } else if (!syncViewModel.onChoice(rowId, value)) {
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
                                                    if (!syncViewModel.onToggle(rowId, value)) {
                                                        settingsViewModel.onToggle(rowId, value)
                                                    }
                                                },
                                                onOpenLink = { url -> linkFailed = !linkOpener.open(url) },
                                                onMarkFinished = settingsViewModel::finishMark,
                                                onAction = { id ->
                                                    when (id) {
                                                        SettingIds.DiscoveryAddFolder -> discoveryViewModel.addFolder()
                                                        SettingIds.DiscoveryRescan -> discoveryViewModel.rescan()
                                                        SettingIds.DiscoveryStop -> discoveryViewModel.stop()
                                                        SettingIds.DailyGoal -> statsViewModel.editGoal()
                                                        SettingIds.ResetReading -> settingsViewModel.resetReading()
                                                        SettingIds.FixedReset -> settingsViewModel.resetFixedDefaults()
                                                        else -> syncViewModel.onAction(id)
                                                    }
                                                },
                                                onField = syncViewModel::fieldEdited,
                                                onSyncTest = syncViewModel::testConnection,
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
                                                    discovery = discoveryState.settings,
                                                    limits = textLimits,
                                                    goal = statsState.goal,
                                                    sync = syncState,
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
                                                    discovery = discoveryState.settings,
                                                    preview = if (
                                                        settingsOrigin.fromReader && readerState.visible
                                                    ) {
                                                        readerState.layout?.let { layout ->
                                                            PageLayoutPreviewData(
                                                                bitmap = readerState.page
                                                                    ?.takeIf { it.page.generation == layout.generation }
                                                                    ?.bitmap,
                                                                chrome = readerState.chrome
                                                                    ?.takeIf { it.generation == layout.generation },
                                                                paper = readerState.paper,
                                                                title = layout.title,
                                                                authors = layout.authors,
                                                                rtl = layout.rtl,
                                                                linesRtl = layout.autoRtl,
                                                                fixed = layout.fixed,
                                                            )
                                                        }
                                                    } else {
                                                        null
                                                    },
                                                    display = readerDisplay,
                                                    appDark = dark,
                                                    limits = textLimits,
                                                    textDraft = textDraft,
                                                    marginDraft = marginDraft,
                                                    goal = statsState.goal,
                                                    sync = syncState,
                                                    focus = syncFocus,
                                                    onFocusShown = syncViewModel::focusShown,
                                                    textPreview = readerState.layout?.let { layout ->
                                                        if (
                                                            settingsOrigin.fromReader &&
                                                            readerState.visible &&
                                                            !layout.fixed
                                                        ) {
                                                            TextPreviewData(
                                                                bitmap = readerState.textPreview?.bitmap
                                                                    ?: readerState.page
                                                                        ?.takeIf { it.page.generation == layout.generation }
                                                                        ?.bitmap,
                                                            )
                                                        } else {
                                                            null
                                                        }
                                                    },
                                                )
                                            }
                                        }
                                    }
                                    else -> {
                                        val pagerState = rememberPagerState(initialPage = tab.ordinal) { Tab.entries.size }
                                        Scaffold(
                                            contentWindowInsets = WindowInsets(0, 0, 0, 0),
                                            bottomBar = {
                                                TabBar(
                                                    tab = tab,
                                                    position = if (target.destination == Destination.HomeSearch) {
                                                        null
                                                    } else {
                                                        {
                                                            pagerTabPosition(
                                                                pagerState.currentPage,
                                                                pagerState.currentPageOffsetFraction,
                                                                Tab.entries.size,
                                                            )
                                                        }
                                                    },
                                                    select = selectTab,
                                                )
                                            },
                                        ) { padding ->
                                            // Consumed, so a page's imePadding doesn't add the tab bar's height again.
                                            Box(Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding).then(pageMotion)) {
                                                if (target.destination == Destination.HomeSearch) {
                                                    pages.SaveableStateProvider(Destination.HomeSearch.name) {
                                                        HomeSearchScreen(
                                                            search = homeState.search,
                                                            imageLoader = imageLoader,
                                                            showFormatBadges = phoneSettings?.formatBadges ?: true,
                                                            onBack = homeViewModel::closeSearch,
                                                            onQueryChange = homeViewModel::setSearchQuery,
                                                            onOpenBook = openBook,
                                                            onShowDetails = { book ->
                                                                bookActionsViewModel.openBookMenu(
                                                                    book = book,
                                                                    fromHome = true,
                                                                )
                                                            },
                                                        )
                                                    }
                                                } else {
                                                    TabPager(
                                                        state = pagerState,
                                                        tab = tab,
                                                        userScrollEnabled = canSwipeTabs(
                                                            tab = tab,
                                                            homeSearchActive = homeState.search.active,
                                                            libraryPathNotEmpty = libraryState.path.isNotEmpty(),
                                                            librarySearchActive = libraryState.searchActive,
                                                            librarySelectionActive = libraryState.selectionActive,
                                                            modal = modal,
                                                        ),
                                                        onTabSettled = selectTab,
                                                    ) { page ->
                                                        pages.SaveableStateProvider(page.name) {
                                                            TabContent(
                                                                page, homeState, libraryState, discoveryState.importStatus, imageLoader,
                                                                palette = palette,
                                                                showReadingStats = phoneSettings?.showReadingStats ?: true,
                                                                collectionPreviews = phoneSettings?.collectionPreviews ?: CollectionPreviews.Mosaics,
                                                                showSeriesBadges = phoneSettings?.seriesBadges ?: true,
                                                                showFormatBadges = phoneSettings?.formatBadges ?: true,
                                                                library = libraryViewModel,
                                                                bookActions = bookActionsViewModel,
                                                                notesState = notesState,
                                                                notes = notesViewModel,
                                                                notesActions = notesActions,
                                                                canSwipeLibrary = !modal,
                                                                openBook = openBook,
                                                                onRefreshReading = homeViewModel::refreshReading,
                                                                onImport = importViewModel::importFromPicker,
                                                                onChooseFolder = discoveryViewModel::addFolder,
                                                                onOpenLibrary = { selectTab(Tab.Library) },
                                                                onSetShowReadingStats = settingsViewModel::setShowReadingStats,
                                                                onOpenHomeAndLibrary = settingsViewModel::openHomeAndLibrary,
                                                                onOpenStats = statsViewModel::open,
                                                                onOpenDictionaries = dictionariesViewModel::open,
                                                                onOpenSettings = settingsViewModel::openRoot,
                                                                onOpenDiscovery = {
                                                                    homeViewModel.onDiscoveryOpened()
                                                                    settingsViewModel.openFilesAndDiscovery()
                                                                },
                                                                onDismissUnreadable = discoveryViewModel::dismissUnreadable,
                                                                onOpenHomeSearch = homeViewModel::openSearch,
                                                                syncRejected = syncState.status.loginRejected,
                                                            )
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        else -> Box(Modifier.fillMaxSize())
                    }
                    if (importing) {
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
                            onDismissRequest = { linkFailed = false },
                            text = { Text(tr("reader-error-external-link-failed")) },
                            confirmButton = {
                                TextButton(shape = Layout.controlShape, onClick = { linkFailed = false }) { Text(tr("common-done")) }
                            },
                        )
                    }
                    discoveryState.pendingUnlink?.let { folder ->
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
                    discoveryState.notice?.let { notice ->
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
                    val failure = readerState.failure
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
                    DisplayStrings {
                        StatsSheets(statsState, statsActions, showDays = target.destination.showsStatsDays)
                    }
                    BookActionsSheets(
                        state = bookActionsState,
                        imageLoader = imageLoader,
                        onDismiss = bookActionsViewModel::dismissSheet,
                        onOpenBook = openBook,
                        onOpenDetails = { book, fromHome ->
                            libraryViewModel.openBook(book, fromHome = fromHome)
                        },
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
                        linkedRoots = discoveryState.roots,
                        onUnlinkFolder = discoveryViewModel::askUnlink,
                    )
                    Box(Modifier.fillMaxSize()) {
                        VersoNoticeHost(
                            state = actionSnackbar,
                            modifier = Modifier.align(Alignment.BottomCenter)
                                .padding(horizontal = Space.l, vertical = 88.dp),
                        )
                    }
                }
                }
            }
        }
    }

/** Languages written right to left, so interface layout follows the app language. */
internal fun isRtlLanguage(code: String): Boolean =
    code.substringBefore('-').substringBefore('_').lowercase() in
        setOf("ar", "he", "fa", "ur", "ps", "sd", "ug", "yi", "dv", "ckb")

private class ReaderRestore(val bookId: String?)

@Composable
private fun TabContent(
    tab: Tab,
    homeState: HomeUiState,
    libraryState: LibraryUiState,
    importStatus: ImportStatus?,
    imageLoader: ImageLoader,
    palette: Palette,
    showReadingStats: Boolean,
    collectionPreviews: CollectionPreviews,
    showSeriesBadges: Boolean,
    showFormatBadges: Boolean,
    library: LibraryViewModel,
    bookActions: BookActionsViewModel,
    notesState: NotesUiState,
    notes: NotesViewModel,
    notesActions: NotesActions,
    canSwipeLibrary: Boolean,
    openBook: (BookItem) -> Unit,
    onRefreshReading: () -> Unit,
    onImport: () -> Unit,
    onChooseFolder: () -> Unit,
    onOpenLibrary: () -> Unit,
    onSetShowReadingStats: (Boolean) -> Unit,
    onOpenHomeAndLibrary: () -> Unit,
    onOpenStats: () -> Unit,
    onOpenDictionaries: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenDiscovery: () -> Unit,
    onDismissUnreadable: () -> Unit,
    onOpenHomeSearch: () -> Unit,
    syncRejected: Boolean,
) {
    when (tab) {
        Tab.Home -> HomeScreen(
            state = homeState,
            importStatus = importStatus,
            showReadingStats = showReadingStats,
            palette = palette,
            imageLoader = imageLoader,
            onRefreshReading = onRefreshReading,
            onOpenBook = openBook,
            onShowDetails = { book ->
                bookActions.openBookMenu(book = book, fromHome = true)
            },
            onOpenSearch = onOpenHomeSearch,
            onOpenStats = onOpenStats,
            onOpenDictionaries = onOpenDictionaries,
            onOpenSettings = onOpenSettings,
            onOpenHomeAndLibrary = onOpenHomeAndLibrary,
            onOpenLibrary = onOpenLibrary,
            onSetShowReadingStats = onSetShowReadingStats,
            onOpenBookFile = onImport,
            onChooseFolder = onChooseFolder,
            onOpenDiscovery = onOpenDiscovery,
            onDismissUnreadable = onDismissUnreadable,
            syncRejected = syncRejected,
        )
        Tab.Library -> LibraryScreen(
            state = libraryState,
            importStatus = importStatus,
            imageLoader = imageLoader,
            onViewModeChange = library::setViewMode,
            onSortChange = library::setSort,
            onBrowseChange = library::setBrowse,
            onOpenGroup = library::openGroup,
            onCloseGroup = library::closeGroup,
            onOpenSearch = library::openSearch,
            onCloseSearch = library::closeSearch,
            onQueryChange = library::setQuery,
            onSearchAllChange = library::setSearchAll,
            onOpenBook = openBook,
            onBookActions = { book ->
                bookActions.openBookMenu(
                    book = book,
                    collectionId = libraryState.currentCollectionId,
                    folderPath = if (
                        libraryState.browse == LibraryBrowse.Folders && !libraryState.searchActive
                    ) {
                        libraryState.currentFolder
                    } else {
                        null
                    },
                )
            },
            onGroupActions = { group ->
                bookActions.openGroupMenu(
                    group = group,
                    browse = libraryState.browse,
                    path = libraryState.path,
                )
            },
            onOpenCurrentGroupActions = {
                // At the top of Folders with one root, the open folder is that root.
                val segment = libraryState.path.lastOrNull()
                    ?: libraryState.currentFolder?.let { LibrarySegment(key = it, name = "") }
                if (segment != null) {
                    bookActions.openGroupMenu(
                        group = LibraryGroup(
                            key = segment.key,
                            name = segment.name,
                            bookCount = libraryState.books?.size ?: 0,
                        ),
                        browse = libraryState.browse,
                        path = libraryState.path,
                        isCurrentOpen = true,
                    )
                }
            },
            onNewCollection = { bookActions.openCreateCollection() },
            onNewFolder = {
                val parent = libraryState.currentFolder
                if (parent != null && isLinkedFolderPath(parent)) {
                    bookActions.openNewFolder(parent, libraryState.path.lastOrNull()?.name)
                }
            },
            onStartSelection = library::startSelection,
            onCancelSelection = library::cancelSelection,
            onToggleSelectBook = library::toggleSelectBook,
            onToggleSelectGroup = library::toggleSelectGroup,
            onSelectAll = library::selectAll,
            onSelectionActions = {
                bookActions.openSelectionActions(
                    browse = libraryState.browse,
                    path = libraryState.path,
                    selectedBooks = library.selectedBooks(),
                    selectedGroups = library.selectedGroups(),
                    collectionId = libraryState.currentCollectionId,
                    folderKey = if (
                        libraryState.browse == LibraryBrowse.Folders && !libraryState.searchActive
                    ) {
                        libraryState.currentFolder
                    } else {
                        null
                    },
                )
            },
            onImport = onImport,
            onOpenSettings = onOpenSettings,
            onOpenUnreadable = onOpenDiscovery,
            onDismissUnreadable = onDismissUnreadable,
            collectionPreviews = collectionPreviews,
            showSeriesBadges = showSeriesBadges,
            showFormatBadges = showFormatBadges,
            onGroupSortChange = library::setGroupSort,
            onGoToPath = library::goToPath,
            savedPosition = { viewKey -> library.savedPosition(viewKey) },
            onPositionChange = { viewKey, position -> library.rememberPosition(viewKey, position) },
            canSwipe = canSwipeLibrary,
            onBrowseSwipe = { library.setBrowse(it, restorePath = false) },
        )
        Tab.Notes -> NotesScreen(
            state = notesState,
            imageLoader = imageLoader,
            actions = notesActions,
            savedPosition = notes::savedPosition,
            onPositionChange = notes::rememberPosition,
        )
    }
}
