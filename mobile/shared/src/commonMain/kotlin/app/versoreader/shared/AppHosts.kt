package app.versoreader.shared

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.Scaffold
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.AudioPlayer
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.core.Library
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LinkedFolders
import app.versoreader.shared.core.NotesBook
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.Samples
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.rememberDemoAudioPlayer
import app.versoreader.shared.design.Palette
import app.versoreader.shared.dictionaries.DefinitionOptions
import app.versoreader.shared.dictionaries.DictionariesActions
import app.versoreader.shared.dictionaries.DictionariesScreen
import app.versoreader.shared.dictionaries.DictionariesViewModel
import app.versoreader.shared.dictionaries.DictionaryGroupScreen
import app.versoreader.shared.dictionaries.TranslationOptions
import app.versoreader.shared.discovery.DiscoveryViewModel
import app.versoreader.shared.firstlaunch.FirstLaunchChoices
import app.versoreader.shared.firstlaunch.FirstLaunchPage
import app.versoreader.shared.firstlaunch.FirstLaunchScreen
import app.versoreader.shared.firstlaunch.FirstLaunchViewModel
import app.versoreader.shared.firstlaunch.LookupPage
import app.versoreader.shared.firstlaunch.ReadaloudDemo
import app.versoreader.shared.firstlaunch.ReadaloudPage
import app.versoreader.shared.firstlaunch.shouldShowBooksFound
import app.versoreader.shared.home.HomeScreen
import app.versoreader.shared.home.HomeSearchScreen
import app.versoreader.shared.home.HomeViewModel
import app.versoreader.shared.i18n.DisplayStrings
import app.versoreader.shared.imports.ImportViewModel
import app.versoreader.shared.library.BookActionsViewModel
import app.versoreader.shared.library.BookDetailsScreen
import app.versoreader.shared.library.CompanionActions
import app.versoreader.shared.library.CompanionViewModel
import app.versoreader.shared.library.LibraryScreen
import app.versoreader.shared.library.LibrarySegment
import app.versoreader.shared.library.LibraryTileActions
import app.versoreader.shared.library.LibraryViewModel
import app.versoreader.shared.library.isLinkedFolderPath
import app.versoreader.shared.notes.NotesActions
import app.versoreader.shared.notes.NotesScreen
import app.versoreader.shared.notes.NotesViewModel
import app.versoreader.shared.notes.ScopedNotesScreen
import app.versoreader.shared.playback.AudioPlayerViewModel
import app.versoreader.shared.playback.MiniPlayer
import app.versoreader.shared.reader.ReaderActions
import app.versoreader.shared.reader.ReaderDisplay
import app.versoreader.shared.reader.ReaderFinishActions
import app.versoreader.shared.reader.ReaderFinishHost
import app.versoreader.shared.reader.ReaderScreen
import app.versoreader.shared.reader.ReaderUiState
import app.versoreader.shared.reader.ReaderViewModel
import app.versoreader.shared.reader.ReaderViewport
import app.versoreader.shared.reader.paper
import app.versoreader.shared.settings.PageLayoutPreviewData
import app.versoreader.shared.settings.SettingsViewModel
import app.versoreader.shared.settings.StorytellerSettingsViewModel
import app.versoreader.shared.settings.SyncSettingsViewModel
import app.versoreader.shared.settings.TextPreviewData
import app.versoreader.shared.stats.BookStatisticsScreen
import app.versoreader.shared.stats.StatsActions
import app.versoreader.shared.stats.StatsScreen
import app.versoreader.shared.stats.StatsViewModel
import app.versoreader.shared.storyteller.StorytellerBrowserActions
import app.versoreader.shared.storyteller.StorytellerBrowserScreen
import app.versoreader.shared.storyteller.StorytellerBrowserViewModel
import coil3.ImageLoader

/*
 * The screens as the app shows them. Each host collects its own view models' states, so that a change
 * in one recomposes that screen and not the whole app.
 */

/** The open book and its finish page. */
@Composable
internal fun ReaderHost(
    readerViewModel: ReaderViewModel,
    statsViewModel: StatsViewModel,
    storytellerBrowserViewModel: StorytellerBrowserViewModel,
    viewport: ReaderViewport,
    display: ReaderDisplay,
    actions: ReaderActions,
    appearance: AppearancePalette,
    dark: Boolean,
    imageLoader: ImageLoader,
    openBookId: (id: String, again: Boolean) -> Unit,
    selectTab: (Tab) -> Unit,
) {
    val state by readerViewModel.state.collectAsState()
    val annotations by readerViewModel.annotations.collectAsState()
    val limits by readerViewModel.limits.collectAsState()
    val wikipedia by readerViewModel.wikipedia.collectAsState()
    val translation by readerViewModel.translation.collectAsState()
    // Read by the reader where it is used, as it changes while the readaloud plays.
    val readaloudState = readerViewModel.readaloud.state.collectAsState()
    val readaloud = remember(readaloudState) { { readaloudState.value } }
    val finishActions = remember(readerViewModel, statsViewModel, storytellerBrowserViewModel, selectTab, openBookId) {
        ReaderFinishActions(
            onBack = readerViewModel::closeFinish,
            onUndo = readerViewModel::undoFinish,
            onContinueToNotes = readerViewModel::continueToNotes,
            onNext = { id -> openBookId(id, false) },
            onHome = {
                readerViewModel.leave()
                storytellerBrowserViewModel.close()
                selectTab(Tab.Home)
            },
            onOpenLibrary = {
                readerViewModel.leave()
                storytellerBrowserViewModel.close()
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
    Box(Modifier.fillMaxSize()) {
        // Screen readers would otherwise reach the book under the finish page.
        Box(if (state.finish != null) Modifier.clearAndSetSemantics {} else Modifier) {
            ReaderScreen(
                state = state,
                annotations = annotations,
                neighbours = readerViewModel.neighbours,
                viewport = viewport,
                fixedPlace = readerViewModel.fixedPlace,
                actions = actions,
                display = display,
                limits = limits,
                wikipedia = wikipedia,
                translation = translation,
                readaloud = readaloud,
            )
        }
        DisplayStrings {
            ReaderFinishHost(
                finish = state.finish,
                title = state.layout?.title.orEmpty(),
                authors = state.layout?.authors.orEmpty(),
                appearance = appearance,
                dark = dark,
                imageLoader = imageLoader,
                actions = finishActions,
            )
        }
    }
}

/** The shown page for Settings' Page layout preview; null while no book is open. */
internal fun ReaderUiState.layoutPreview(): PageLayoutPreviewData? {
    val layout = layout?.takeIf { visible } ?: return null
    return PageLayoutPreviewData(
        bitmap = page?.takeIf { it.page.generation == layout.generation }?.bitmap,
        chrome = chrome?.takeIf { it.generation == layout.generation },
        paper = paper,
        title = layout.title,
        authors = layout.authors,
        rtl = layout.rtl,
        linesRtl = layout.autoRtl,
        fixed = layout.fixed,
    )
}

/** The shown page, or its unsaved preview, for Settings' Text page; null without a book with real text. */
internal fun ReaderUiState.textPagePreview(): TextPreviewData? {
    val layout = layout?.takeIf { visible && !it.fixed } ?: return null
    return TextPreviewData(
        bitmap = textPreview?.bitmap ?: page?.takeIf { it.page.generation == layout.generation }?.bitmap,
    )
}

/** Home, Library and Notes side by side over the Mini-Player and the tab bar, or Home's search. */
@Composable
internal fun TabsHost(
    tab: Tab,
    homeSearch: Boolean,
    modal: Boolean,
    pages: SaveableStateHolder,
    /** The motion of the page area alone, under a tab bar that stays put. */
    pageMotion: Modifier,
    selectTab: (Tab) -> Unit,
    libraryViewModel: LibraryViewModel,
    miniPlayer: @Composable () -> Unit,
    homeSearchPage: @Composable () -> Unit,
    page: @Composable (Tab) -> Unit,
) {
    val (libraryInPath, librarySearch, librarySelection) = libraryViewModel.state
        .collectPart { Triple(it.path.isNotEmpty(), it.searchActive, it.selectionActive) }.value
    val pagerState = rememberPagerState(initialPage = tab.ordinal) { Tab.entries.size }
    Scaffold(
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
        bottomBar = {
            Column {
                miniPlayer()
                TabBar(
                    tab = tab,
                    position = if (homeSearch) {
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
            }
        },
    ) { padding ->
        // Consumed, so a page's imePadding doesn't add the tab bar's height again.
        Box(Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding).then(pageMotion)) {
            if (homeSearch) {
                pages.SaveableStateProvider(Destination.HomeSearch.name) { homeSearchPage() }
            } else {
                TabPager(
                    state = pagerState,
                    tab = tab,
                    userScrollEnabled = canSwipeTabs(
                        tab = tab,
                        homeSearchActive = false,
                        libraryPathNotEmpty = libraryInPath,
                        librarySearchActive = librarySearch,
                        librarySelectionActive = librarySelection,
                        modal = modal,
                    ),
                    onTabSettled = selectTab,
                ) { shown ->
                    pages.SaveableStateProvider(shown.name) { page(shown) }
                }
            }
        }
    }
}

@Composable
internal fun HomeTabHost(
    homeViewModel: HomeViewModel,
    settingsViewModel: SettingsViewModel,
    discoveryViewModel: DiscoveryViewModel,
    syncViewModel: SyncSettingsViewModel,
    storytellerViewModel: StorytellerSettingsViewModel,
    bookActionsViewModel: BookActionsViewModel,
    palette: Palette,
    imageLoader: ImageLoader,
    audioPlayer: AudioPlayer,
    openBook: (BookItem) -> Unit,
    onImport: () -> Unit,
    onOpenLibrary: () -> Unit,
    onOpenStats: () -> Unit,
) {
    val state by homeViewModel.state.collectAsState()
    val crash by homeViewModel.crash.state.collectAsState()
    val importStatus by discoveryViewModel.state.collectPart { it.importStatus }
    val showReadingStats by settingsViewModel.settings.collectPart { it?.showReadingStats ?: true }
    val syncRejected by syncViewModel.state.collectPart { it.status.loginRejected }
    val storytellerRejected by storytellerViewModel.state
        .collectPart { it.setup?.signedIn == true && it.status.authPaused }
    HomeScreen(
        state = state,
        importStatus = importStatus,
        showReadingStats = showReadingStats,
        palette = palette,
        imageLoader = imageLoader,
        audioPlayer = audioPlayer,
        onRefreshReading = homeViewModel::refreshReading,
        onOpenBook = openBook,
        onShowDetails = { book -> bookActionsViewModel.openBookMenu(book = book, fromHome = true) },
        onOpenSearch = homeViewModel::openSearch,
        onOpenStats = onOpenStats,
        onOpenSettings = settingsViewModel::openRoot,
        onOpenHomeAndLibrary = settingsViewModel::openHomeAndLibrary,
        onOpenLibrary = onOpenLibrary,
        onSetShowReadingStats = settingsViewModel::setShowReadingStats,
        onOpenBookFile = onImport,
        onChooseFolder = discoveryViewModel::addFolder,
        onOpenDiscovery = {
            homeViewModel.onDiscoveryOpened()
            settingsViewModel.openFilesAndDiscovery()
        },
        onDismissUnreadable = discoveryViewModel::dismissUnreadable,
        syncRejected = syncRejected || storytellerRejected,
        crash = crash,
        onSendCrash = homeViewModel.crash::send,
        onDismissCrash = homeViewModel.crash::dismiss,
        onCrashNoticeShown = homeViewModel.crash::noticeShown,
    )
}

@Composable
internal fun HomeSearchHost(
    homeViewModel: HomeViewModel,
    settingsViewModel: SettingsViewModel,
    bookActionsViewModel: BookActionsViewModel,
    imageLoader: ImageLoader,
    openBook: (BookItem) -> Unit,
) {
    val search by homeViewModel.state.collectPart { it.search }
    val showFormatBadges by settingsViewModel.settings.collectPart { it?.formatBadges ?: true }
    HomeSearchScreen(
        search = search,
        imageLoader = imageLoader,
        showFormatBadges = showFormatBadges,
        onBack = homeViewModel::closeSearch,
        onQueryChange = homeViewModel::setSearchQuery,
        onOpenBook = openBook,
        onShowDetails = { book -> bookActionsViewModel.openBookMenu(book = book, fromHome = true) },
    )
}

@Composable
internal fun LibraryTabHost(
    sampleCard: @Composable () -> Unit,
    libraryViewModel: LibraryViewModel,
    homeViewModel: HomeViewModel,
    settingsViewModel: SettingsViewModel,
    discoveryViewModel: DiscoveryViewModel,
    storytellerViewModel: StorytellerSettingsViewModel,
    storytellerBrowserViewModel: StorytellerBrowserViewModel,
    bookActionsViewModel: BookActionsViewModel,
    imageLoader: ImageLoader,
    canSwipe: Boolean,
    openBook: (BookItem) -> Unit,
    onImport: () -> Unit,
) {
    val state by libraryViewModel.state.collectAsState()
    val importStatus by discoveryViewModel.state.collectPart { it.importStatus }
    val (collectionPreviews, showSeriesBadges, showFormatBadges) = settingsViewModel.settings.collectPart {
        Triple(it?.collectionPreviews ?: CollectionPreviews.Mosaics, it?.seriesBadges ?: true, it?.formatBadges ?: true)
    }.value
    val tiles = remember(libraryViewModel, bookActionsViewModel) {
        LibraryTileActions(libraryViewModel, bookActionsViewModel)
    }
    LibraryScreen(
        sampleCard = sampleCard,
        state = state,
        importStatus = importStatus,
        imageLoader = imageLoader,
        onViewModeChange = libraryViewModel::setViewMode,
        onSortChange = libraryViewModel::setSort,
        onMediaChange = libraryViewModel::setMedia,
        onBrowseChange = libraryViewModel::setBrowse,
        onOpenGroup = libraryViewModel::openGroup,
        onCloseGroup = libraryViewModel::closeGroup,
        onOpenSearch = libraryViewModel::openSearch,
        onCloseSearch = libraryViewModel::closeSearch,
        onQueryChange = libraryViewModel::setQuery,
        onSearchAllChange = libraryViewModel::setSearchAll,
        onOpenBook = openBook,
        onBookActions = tiles::book,
        onGroupActions = tiles::group,
        onOpenCurrentGroupActions = {
            // At the top of Folders with one root, the open folder is that root.
            val segment = state.path.lastOrNull()
                ?: state.currentFolder?.let { LibrarySegment(key = it, name = "") }
            if (segment != null) {
                bookActionsViewModel.openGroupMenu(
                    group = LibraryGroup(
                        key = segment.key,
                        name = segment.name,
                        bookCount = state.books?.size ?: 0,
                    ),
                    browse = state.browse,
                    path = state.path,
                    media = state.media,
                    isCurrentOpen = true,
                )
            }
        },
        onNewCollection = { bookActionsViewModel.openCreateCollection() },
        onNewFolder = {
            val parent = state.currentFolder
            if (parent != null && isLinkedFolderPath(parent)) {
                bookActionsViewModel.openNewFolder(parent, state.path.lastOrNull()?.name)
            }
        },
        onStartSelection = libraryViewModel::startSelection,
        onCancelSelection = libraryViewModel::cancelSelection,
        onToggleSelectBook = libraryViewModel::toggleSelectBook,
        onToggleSelectGroup = libraryViewModel::toggleSelectGroup,
        onSelectAll = libraryViewModel::selectAll,
        onSelectionActions = {
            bookActionsViewModel.openSelectionActions(
                browse = state.browse,
                path = state.path,
                selectedBooks = libraryViewModel.selectedBooks(),
                selectedGroups = libraryViewModel.selectedGroups(),
                media = state.media,
                collectionId = state.currentCollectionId,
                folderKey = state.actionFolder,
            )
        },
        onImport = onImport,
        onAddFolder = discoveryViewModel::addFolder,
        onBrowseStoryteller = {
            if (storytellerViewModel.state.value.setup?.signedIn == true) {
                storytellerBrowserViewModel.open()
            } else {
                settingsViewModel.openStoryteller()
            }
        },
        onOpenSettings = settingsViewModel::openRoot,
        onShown = libraryViewModel::onLibraryVisited,
        onOpenUnreadable = {
            homeViewModel.onDiscoveryOpened()
            settingsViewModel.openFilesAndDiscovery()
        },
        onDismissUnreadable = discoveryViewModel::dismissUnreadable,
        collectionPreviews = collectionPreviews,
        showSeriesBadges = showSeriesBadges,
        showFormatBadges = showFormatBadges,
        onGroupSortChange = libraryViewModel::setGroupSort,
        onGoToPath = libraryViewModel::goToPath,
        savedPosition = { viewKey -> libraryViewModel.savedPosition(viewKey) },
        onPositionChange = { viewKey, position -> libraryViewModel.rememberPosition(viewKey, position) },
        canSwipe = canSwipe,
        onBrowseSwipe = libraryViewModel::swipeBrowse,
    )
}

@Composable
internal fun NotesTabHost(notesViewModel: NotesViewModel, imageLoader: ImageLoader, actions: NotesActions) {
    val state by notesViewModel.state.collectAsState()
    NotesScreen(
        state = state,
        imageLoader = imageLoader,
        actions = actions,
        savedPosition = notesViewModel::savedPosition,
        onPositionChange = notesViewModel::rememberPosition,
    )
}

/** One book's saved passages. */
@Composable
internal fun ScopedNotesHost(
    notesViewModel: NotesViewModel,
    imageLoader: ImageLoader,
    actions: NotesActions,
    bottomBar: @Composable () -> Unit,
) {
    val state by notesViewModel.state.collectAsState()
    ScopedNotesScreen(
        scoped = state.scoped ?: return,
        export = state.export,
        editing = state.editing,
        imageLoader = imageLoader,
        actions = actions,
        savedPosition = notesViewModel::savedPosition,
        onPositionChange = notesViewModel::rememberPosition,
        bottomBar = bottomBar,
    )
}

@Composable
internal fun MiniPlayerHost(
    audioPlayer: AudioPlayer,
    library: Library,
    settingsViewModel: SettingsViewModel,
    imageLoader: ImageLoader,
    onOpen: () -> Unit,
    onHeight: (Dp) -> Unit,
    modifier: Modifier = Modifier,
) {
    val skipBackSecs by settingsViewModel.settings.collectPart { it?.skipBackSecs ?: 10 }
    MiniPlayer(
        player = audioPlayer,
        library = library,
        skipBackSecs = skipBackSecs,
        imageLoader = imageLoader,
        onOpen = onOpen,
        onHeight = onHeight,
        modifier = modifier,
    )
}

@Composable
internal fun StatsHost(statsViewModel: StatsViewModel, actions: StatsActions) {
    val state by statsViewModel.state.collectAsState()
    DisplayStrings { StatsScreen(state = state, actions = actions) }
}

/** One book's statistics. */
@Composable
internal fun BookStatsHost(statsViewModel: StatsViewModel, actions: StatsActions) {
    val state by statsViewModel.state.collectAsState()
    DisplayStrings { BookStatisticsScreen(state = state, actions = actions) }
}

@Composable
internal fun StorytellerBrowserHost(
    browserViewModel: StorytellerBrowserViewModel,
    storytellerViewModel: StorytellerSettingsViewModel,
    settingsViewModel: SettingsViewModel,
    imageLoader: ImageLoader,
    openBook: (BookItem) -> Unit,
) {
    val state by browserViewModel.state.collectAsState()
    val actions = remember(browserViewModel, storytellerViewModel, settingsViewModel, openBook) {
        StorytellerBrowserActions(
            onBack = browserViewModel::close,
            onRefresh = browserViewModel::refresh,
            onOpenSettings = {
                storytellerViewModel.clearReauth()
                settingsViewModel.openStoryteller()
            },
            onReauth = {
                storytellerViewModel.requestReauth()
                settingsViewModel.openStoryteller()
            },
            onQueryChange = browserViewModel::setQuery,
            onFilterChange = browserViewModel::setFilter,
            onDownload = browserViewModel::download,
            onCancelDownload = browserViewModel::cancelDownload,
            onOpenBook = openBook,
            onNoticeShown = browserViewModel::noticeShown,
        )
    }
    StorytellerBrowserScreen(state = state, imageLoader = imageLoader, actions = actions)
}

/** Book details; nothing once their book is gone. */
@Composable
internal fun DetailsHost(
    libraryViewModel: LibraryViewModel,
    companionViewModel: CompanionViewModel,
    bookActionsViewModel: BookActionsViewModel,
    playerViewModel: AudioPlayerViewModel,
    notesViewModel: NotesViewModel,
    statsViewModel: StatsViewModel,
    audioPlayer: AudioPlayer,
    imageLoader: ImageLoader,
    openBook: (BookItem) -> Unit,
    onBack: () -> Unit,
    onRead: (id: String) -> Unit,
    onOpenGroup: (LibraryBrowse, List<LibrarySegment>) -> Unit,
) {
    val state by libraryViewModel.state.collectAsState()
    val companion by companionViewModel.state.collectAsState()
    val book = state.detailsBook ?: return
    LaunchedEffect(book.id) { companionViewModel.show(book.id) }
    BookDetailsScreen(
        book = book,
        companion = companion,
        companionActions = remember(companionViewModel, openBook) {
            CompanionActions(
                onOpen = openBook,
                onLink = companionViewModel::link,
                onUnlink = companionViewModel::unlink,
                onDismiss = companionViewModel::dismiss,
                onChoose = companionViewModel::openPicker,
                onQuery = companionViewModel::setQuery,
                onClosePicker = companionViewModel::closePicker,
            )
        },
        details = state.details,
        loading = state.detailsLoading,
        imageLoader = imageLoader,
        audioPlayer = audioPlayer,
        onBack = onBack,
        onRead = { onRead(book.id) },
        onListen = { playerViewModel.play(book.id) },
        onDelete = { libraryViewModel.deleteBook(book.id, book.title) },
        onMarkFinished = { finished ->
            bookActionsViewModel.applyBookAction(
                action = if (finished) BookAction.MarkFinished else BookAction.MarkUnfinished,
                bookIds = listOf(book.id),
            )
        },
        onOpenGroup = onOpenGroup,
        onMoreActions = {
            bookActionsViewModel.openBookMenu(
                book = state.details?.book ?: book,
                fromDetails = true,
                collectionId = state.currentCollectionId,
            )
        },
        onNotes = {
            val noted = state.details?.book ?: book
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
            val noted = state.details?.book ?: book
            statsViewModel.showBookById(noted.id, noted.title, noted.authors)
        },
    )
}

@Composable
internal fun DictionariesHost(
    dictionariesViewModel: DictionariesViewModel,
    settingsViewModel: SettingsViewModel,
    appLanguage: String,
) {
    val state by dictionariesViewModel.state.collectAsState()
    val settings by settingsViewModel.settings.collectAsState()
    DictionariesScreen(
        state = state,
        definitions = DefinitionOptions(settings?.largeDefinitions == true),
        translation = TranslationOptions(
            language = settings?.translateLanguage,
            provider = settings?.translateProvider ?: TranslationProvider.Google,
            appLanguage = appLanguage,
        ),
        actions = rememberDictionariesActions(dictionariesViewModel, settingsViewModel),
    )
}

/** The editor of one dictionary group, over the Dictionaries screen. */
@Composable
internal fun DictionaryGroupHost(dictionariesViewModel: DictionariesViewModel, settingsViewModel: SettingsViewModel) {
    val state by dictionariesViewModel.state.collectAsState()
    DictionaryGroupScreen(state = state, actions = rememberDictionariesActions(dictionariesViewModel, settingsViewModel))
}

@Composable
private fun rememberDictionariesActions(
    dictionariesViewModel: DictionariesViewModel,
    settingsViewModel: SettingsViewModel,
): DictionariesActions = remember(dictionariesViewModel, settingsViewModel) {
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

/** A screen of first launch after the welcome one. */
@Composable
internal fun FirstLaunchPageHost(
    dictionaries: DictionariesViewModel,
    step: FirstLaunchStep,
    dark: Boolean,
    library: Library,
    linked: LinkedFolders,
    samples: Samples,
    settingsViewModel: SettingsViewModel,
    firstLaunchViewModel: FirstLaunchViewModel,
) {
    val settings by settingsViewModel.settings.collectAsState()
    val fonts by settingsViewModel.fonts.collectAsState()
    val limits by settingsViewModel.limits.collectAsState()
    val booksCount by library.librarySnapshot.collectPart { it?.books?.size ?: 0 }
    val scanRunning by linked.linkedScan.collectPart { it.running }
    val hasLinkedFolder by firstLaunchViewModel.state.collectPart { it.hasLinkedFolder }
    val booksFound = if (shouldShowBooksFound(hasLinkedFolder, scanRunning, booksCount)) booksCount else null
    LaunchedEffect(Unit) { settingsViewModel.store.refreshFonts() }
    FirstLaunchPage(
        lookup = {
            val language by settingsViewModel.language.collectAsState()
            val packs by dictionaries.packs.collectAsState()
            val languages by dictionaries.state.collectPart { it.translationLanguages }
            LaunchedEffect(dictionaries) {
                dictionaries.refresh()
                dictionaries.loadTranslationLanguages()
            }
            settings?.let {
                LookupPage(
                    it, dark, fonts, language, languages, packs,
                    settingsViewModel::setTranslateLanguage, dictionaries::refresh, dictionaries::install,
                )
            }
        },
        readaloud = {
            val player = rememberDemoAudioPlayer(ReadaloudDemo.AUDIO_ASSET)
            settings?.let {
                ReadaloudPage(
                    settings = it,
                    dark = dark,
                    fonts = fonts,
                    player = player,
                    samples = samples,
                    onHighlight = settingsViewModel::setReadaloudHighlight,
                )
            }
        },
        step = step,
        hasLinkedFolder = hasLinkedFolder,
        settings = settings,
        appDark = dark,
        fonts = fonts,
        limits = limits,
        booksFound = booksFound,
        scanning = scanRunning,
        choices = FirstLaunchChoices(
            onMode = settingsViewModel::setAppMode,
            onPalette = settingsViewModel::setAppPalette,
            onTheme = { theme ->
                if (dark) settingsViewModel.setThemeDark(theme)
                else settingsViewModel.setTheme(theme)
            },
            onFont = settingsViewModel::setFont,
            onFontSizeStep = settingsViewModel::stepFontSize,
            onVolumeButtons = settingsViewModel::setVolumeButtons,
            onAnimations = settingsViewModel::setAnimations,
            onTapZones = settingsViewModel::setTapZones,
        ),
        onBack = firstLaunchViewModel::back,
        onNext = firstLaunchViewModel::next,
    )
}

/** First launch's welcome screen. */
@Composable
internal fun FirstLaunchWelcomeHost(
    palette: Palette,
    firstLaunchViewModel: FirstLaunchViewModel,
    onLinked: () -> Unit,
) {
    val temporaryFolder by firstLaunchViewModel.state.collectPart { it.temporaryFolder }
    FirstLaunchScreen(
        palette = palette,
        temporaryFolder = temporaryFolder,
        onChooseFolder = { firstLaunchViewModel.chooseFolder(onLinked = onLinked) },
        onNext = firstLaunchViewModel::next,
        onDismissTemporary = firstLaunchViewModel::dismissTemporary,
    )
}
