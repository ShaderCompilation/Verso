package app.versoreader.shared.library

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.stopScroll
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items as listItems
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LibrarySwipeHandover
import app.versoreader.shared.LocalOuterPagerFling
import app.versoreader.shared.LocalPageShown
import app.versoreader.shared.LocalSurfaceMoving
import app.versoreader.shared.TracedComposition
import app.versoreader.shared.design.accentFill
import app.versoreader.shared.design.onAccentFill
import app.versoreader.shared.tracedMeasure
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.PagerCoordinator
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.design.Button
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.accentButtonColors
import app.versoreader.shared.isPagerIndexActive
import app.versoreader.shared.librarySwipeHandoverConnection
import app.versoreader.shared.pagerPageActive
import app.versoreader.shared.shouldSnapPagerJump
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryGroupSort
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.design.VersoActionChip
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.covers.AudioBadge
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.covers.CoverBadgeColor
import app.versoreader.shared.covers.CoverSlot
import app.versoreader.shared.i18n.displayStrings
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.versoControlBounds
import app.versoreader.shared.design.VersoChip
import app.versoreader.shared.design.VersoSwap
import app.versoreader.shared.design.motionMillis
import app.versoreader.shared.design.swapSurface
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.imports.ImportStatus
import app.versoreader.shared.imports.ImportStatusLine
import app.versoreader.shared.ui.VersoIcons as UiIcons
import coil3.ImageLoader
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** Books in a grid row: one fewer at large text, where a narrow caption loses most of its words. */
internal fun booksAcross(wide: Boolean, fontScale: Float): Int = (if (wide) 4 else 3) - (if (fontScale > 1.3f) 1 else 0)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryScreen(
    sampleCard: (@Composable () -> Unit)? = null,
    state: LibraryUiState,
    importStatus: ImportStatus?,
    imageLoader: ImageLoader,
    onViewModeChange: (LibraryViewMode) -> Unit,
    onSortChange: (LibrarySort) -> Unit,
    onMediaChange: (LibraryMediaFilter) -> Unit = {},
    onBrowseChange: (LibraryBrowse) -> Unit,
    onOpenGroup: (LibraryGroup) -> Unit,
    onCloseGroup: () -> Unit,
    onOpenSearch: () -> Unit,
    onCloseSearch: () -> Unit,
    onQueryChange: (String) -> Unit,
    onSearchAllChange: (Boolean) -> Unit = {},
    onOpenBook: (BookItem) -> Unit,
    onBookActions: (BookItem) -> Unit,
    onGroupActions: (LibraryGroup) -> Unit = {},
    onOpenCurrentGroupActions: () -> Unit = {},
    onNewCollection: () -> Unit = {},
    onNewFolder: () -> Unit = {},
    onStartSelection: () -> Unit = {},
    onCancelSelection: () -> Unit = {},
    onToggleSelectBook: (String) -> Unit = {},
    onToggleSelectGroup: (String) -> Unit = {},
    onSelectAll: () -> Unit = {},
    onSelectionActions: () -> Unit = {},
    onImport: () -> Unit,
    onAddFolder: () -> Unit = {},
    onBrowseStoryteller: () -> Unit = {},
    onOpenSettings: () -> Unit = {},
    /** Opens the page that lists the books that couldn't be read. */
    onOpenUnreadable: () -> Unit = {},
    onDismissUnreadable: () -> Unit = {},
    collectionPreviews: CollectionPreviews = CollectionPreviews.Mosaics,
    showSeriesBadges: Boolean = true,
    showFormatBadges: Boolean = true,
    onGroupSortChange: (LibraryGroupSort) -> Unit = {},
    onGoToPath: (Int) -> Unit = {},
    savedPosition: (String) -> LibraryPosition = { LibraryPosition() },
    onPositionChange: (String, LibraryPosition) -> Unit = { _, _ -> },
    canSwipe: Boolean = true,
    /** A swipe from one tab came to rest on another. */
    onBrowseSwipe: (from: LibraryBrowse, to: LibraryBrowse) -> Unit = { _, to -> onBrowseChange(to) },
    /** Called when the Library tab becomes visible to the user. */
    onShown: () -> Unit = {},
) {
    val pageShown = LocalPageShown.current
    LaunchedEffect(pageShown) { if (pageShown) onShown() }
    Scaffold(
        modifier = Modifier.imePadding(),
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
    ) { padding ->
        BoxWithConstraints(
            modifier = Modifier.fillMaxSize().padding(padding).statusBarsPadding(),
        ) {
            val gutter = Layout.gutter(maxWidth)
            val wide = maxWidth >= 600.dp
            Column(modifier = Modifier.fillMaxSize()) {
                // A swap's leaving copy keeps what it showed, or it would redraw as the new surface.
                val titleKind = when {
                    state.selectionActive -> TitleKind.Selection
                    state.searchActive -> TitleKind.Search
                    else -> TitleKind.Browse
                }
                VersoSwap(target = titleKind) { kind ->
                    val shown = keptWhileLeaving(kind == titleKind, state)
                    if (kind == TitleKind.Selection) {
                        LibrarySelectionBar(
                            count = shown.selectedCount,
                            gutter = gutter,
                            onCancel = onCancelSelection,
                            onSelectAll = onSelectAll,
                            onActions = onSelectionActions,
                        )
                    } else {
                        LibraryTitleBar(
                            state = shown,
                            onCloseSearch = onCloseSearch,
                            onCloseGroup = onCloseGroup,
                            onOpenSearch = onOpenSearch,
                            onOpenSettings = onOpenSettings,
                            onOpenCurrentGroupActions = onOpenCurrentGroupActions,
                            onViewModeChange = onViewModeChange,
                            onSortChange = onSortChange,
                            onMediaChange = onMediaChange,
                            onGroupSortChange = onGroupSortChange,
                            onStartSelection = onStartSelection,
                            onImport = onImport,
                            onAddFolder = onAddFolder,
                            onBrowseStoryteller = onBrowseStoryteller,
                            onNewCollection = onNewCollection,
                            onNewFolder = onNewFolder,
                        )
                    }
                }
                val inPager = !state.searchActive && state.path.isEmpty()
                // The pager stays under an open group or search. Its own work there waits until
                // the cover has arrived, so opening it, or returning to it from a book, isn't slower.
                val coverSettled = !inPager && coverSettled(state.browse, loaded = state.books != null)
                val pagerBuilt = remember { booleanArrayOf(false) }
                if (inPager || coverSettled) pagerBuilt[0] = true
                val pagerState = if (pagerBuilt[0]) {
                    rememberPagerState(initialPage = state.browse.ordinal) { LibraryBrowse.entries.size }
                } else {
                    null
                }
                VersoSwap(target = state.searchActive) { searching ->
                    val shown = keptWhileLeaving(searching == state.searchActive, state)
                    if (searching) {
                        Column {
                            OutlinedTextField(
                                shape = Layout.controlShape,
                                value = shown.query,
                                onValueChange = onQueryChange,
                                modifier = Modifier.fillMaxWidth().padding(horizontal = gutter, vertical = Space.s),
                                singleLine = true,
                                placeholder = { Text(tr("library-search-placeholder")) },
                                leadingIcon = { Icon(UiIcons.Search, contentDescription = null) },
                                trailingIcon = {
                                    if (shown.query.isNotEmpty()) {
                                        IconButton(onClick = { onQueryChange("") }) {
                                            Icon(UiIcons.Close, contentDescription = tr("library-search-clear"))
                                        }
                                    }
                                },
                            )
                            if (shown.path.isNotEmpty() || shown.browse != LibraryBrowse.AllBooks) {
                                SearchScopeRow(
                                    browse = shown.browse,
                                    path = shown.path,
                                    all = shown.searchAll,
                                    gutter = gutter,
                                    onAllChange = onSearchAllChange,
                                )
                            }
                        }
                    } else if (shown.path.isNotEmpty()) {
                        LibraryBreadcrumbs(
                            browse = shown.browse,
                            path = shown.path,
                            gutter = gutter,
                            onGoToPath = onGoToPath,
                        )
                    } else {
                        if (pagerState != null) {
                            val reduced = LocalReducedMotion.current
                            val scope = rememberCoroutineScope()
                            LibraryTabs(
                                selected = shown.browse,
                                pagerState = pagerState,
                                gutter = gutter,
                                label = { tr(browseLabelId(it)) },
                                onBrowseChange = { tab ->
                                    // Tapped while a swipe leaves it: nothing else would bring the pager back.
                                    if (tab == state.browse &&
                                        (pagerState.currentPage != tab.ordinal || pagerState.currentPageOffsetFraction != 0f)
                                    ) {
                                        scope.launch {
                                            if (reduced) {
                                                pagerState.scrollToPage(tab.ordinal)
                                            } else {
                                                pagerState.animateScrollToPage(tab.ordinal, animationSpec = tween(STANDARD_MS))
                                            }
                                        }
                                    }
                                    onBrowseChange(tab)
                                },
                            )
                        }
                    }
                }
                val showStorytellerShortcut = state.storytellerConfigured && !state.searchActive && state.path.isEmpty()
                if (state.media != LibraryMediaFilter.All || showStorytellerShortcut) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = gutter),
                        horizontalArrangement = Arrangement.spacedBy(Space.xs),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (state.media != LibraryMediaFilter.All) {
                            MediaFilterChip(state.media) { onMediaChange(LibraryMediaFilter.All) }
                        }
                        if (showStorytellerShortcut) {
                            VersoActionChip(
                                label = tr("storyteller-title"),
                                icon = DesignIcons.Cloud,
                                description = tr("storyteller-browser-shortcut-desc"),
                                onClick = onBrowseStoryteller,
                            )
                        }
                    }
                }
                ImportStatusLine(
                    status = importStatus,
                    onOpenUnreadable = onOpenUnreadable,
                    onDismissUnreadable = onDismissUnreadable,
                    modifier = Modifier.padding(horizontal = gutter),
                )
                val pageContent: @Composable (LibraryUiState, Boolean, LibraryFill.Page?, MutableMap<LibraryBrowse, SortResetState>?) -> Unit =
                    { pageState, onScreen, fill, sortResets ->
                        val trace = pageTrace(pageState)
                        Box(Modifier.tracedMeasure(trace.measure), propagateMinConstraints = true) {
                            TracedComposition(trace.compose) {
                                LibraryContent(
                                    state = pageState,
                                    sampleCard = if (pageShown && onScreen && pagerState?.settledPage == pageState.browse.ordinal) {
                                        sampleCard
                                    } else null,
                                    onScreen = onScreen,
                                    fill = fill,
                                    sortResets = sortResets,
                                    imageLoader = imageLoader,
                                    gutter = gutter,
                                    wide = wide,
                                    collectionPreviews = collectionPreviews,
                                    showSeriesBadges = showSeriesBadges,
                                    showFormatBadges = showFormatBadges,
                                    savedPosition = savedPosition,
                                    onPositionChange = onPositionChange,
                                    onOpenGroup = onOpenGroup,
                                    onOpenBook = onOpenBook,
                                    onBookActions = onBookActions,
                                    onGroupActions = onGroupActions,
                                    onToggleSelectBook = onToggleSelectBook,
                                    onToggleSelectGroup = onToggleSelectGroup,
                                    onImport = onImport,
                                    onAddFolder = onAddFolder,
                                    onShowAll = { onMediaChange(LibraryMediaFilter.All) },
                                )
                            }
                        }
                    }
                val surface = librarySurface(state)
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    if (pagerState != null) {
                        LibraryTabPager(
                            state = pagerState,
                            browse = state.browse,
                            groupLayout = state.groupLayout,
                            bookLayout = state.bookLayout,
                            sortRevision = state.sortRevision,
                            bulkRevision = state.bulkRevision,
                            hasGroups = { tab -> state.tabListing(tab).groups.isNotEmpty() },
                            isLoaded = { tab ->
                                (if (tab == state.browse && inPager) state.books else state.tabListing(tab).books) != null
                            },
                            covered = !inPager,
                            coverSettled = coverSettled,
                            // Search fades the tabs out; a group hides them at once.
                            hidden = !inPager && (coverSettled || state.path.isNotEmpty()),
                            userScrollEnabled = canSwipe && !state.selectionActive,
                            onBrowseSettled = onBrowseSwipe,
                            modifier = Modifier.underCover(state.searchActive, state.path.isNotEmpty()),
                        ) { pageBrowse, fill, sortResets ->
                            val page = state.pageState(pageBrowse)
                            // Nobody sees a covered or off-screen page's spinner, and it would ask for every frame.
                            if ((inPager && fill.visible) || page.books != null) {
                                pageContent(page, inPager && pageBrowse == state.browse, fill, sortResets)
                            }
                        }
                    }
                    VersoSwap(target = surface, modifier = Modifier.fillMaxSize()) { target ->
                        val shown = keptWhileLeaving(target == surface, state)
                        Box(Modifier.fillMaxSize()) {
                            if (shown.searchActive || shown.path.isNotEmpty()) {
                                pageContent(shown.contentState(), true, null, null)
                            }
                        }
                    }
                }
            }
        }
    }
}

/** Says that a media filter is on, above the list it narrows; tapping it shows all. */
@Composable
private fun MediaFilterChip(media: LibraryMediaFilter, onClear: () -> Unit) {
    VersoActionChip(
        label = tr(mediaLabelId(media)),
        icon = UiIcons.Close,
        // Tonal, as a filled one under the tabs looks like a second chosen tab.
        trailingIcon = true,
        description = tr(
            if (media == LibraryMediaFilter.Audiobooks) "library-media-on-audiobooks" else "library-media-on-books",
        ),
        onClick = onClear,
    )
}

private enum class TitleKind { Browse, Search, Selection }

private class PageTrace(name: String) {
    val compose = "verso.$name"
    val measure = "verso.$name.measure"
}

private val tabTraces = LibraryBrowse.entries.map { PageTrace("page.${it.name}") }
private val groupTraces = LibraryBrowse.entries.map { PageTrace("group.${it.name}") }
private val searchTrace = PageTrace("search")

private fun pageTrace(state: LibraryUiState): PageTrace = when {
    state.searchActive -> searchTrace
    state.path.isEmpty() -> tabTraces[state.browse.ordinal]
    else -> groupTraces[state.browse.ordinal]
}

/** [value] while this surface is the current one, and then the last it had. */
@Composable
private fun <T> keptWhileLeaving(current: Boolean, value: T): T {
    val kept = remember { mutableListOf(value) }
    if (current) kept[0] = value
    return kept[0]
}

/** Tracks the last layout and bulk-update revisions seen by [LibraryTabPager]. */
private class OffscreenResetState(
    var browse: LibraryBrowse,
    var groupLayout: LibraryViewMode,
    var bookLayout: LibraryViewMode,
    var sortRevision: Long,
    var bulkRevision: Long,
)

/** Per-tab sort-reset progress preserved across off-screen pager page resets and configuration changes. */
private class SortResetState(
    var seenSortRevision: Long,
    var seenListing: Long,
    var pending: Boolean = false,
)

private val SortResetsSaver = listSaver<MutableMap<LibraryBrowse, SortResetState>, Any>(
    save = { map ->
        buildList(map.size * 4) {
            for ((tab, reset) in map) {
                add(tab.ordinal)
                add(reset.seenSortRevision)
                add(reset.seenListing)
                add(reset.pending)
            }
        }
    },
    restore = { saved ->
        val map = mutableMapOf<LibraryBrowse, SortResetState>()
        var i = 0
        while (i + 3 < saved.size) {
            val tab = LibraryBrowse.entries.getOrNull(saved[i] as Int)
            if (tab != null) {
                map[tab] = SortResetState(
                    seenSortRevision = saved[i + 1] as Long,
                    seenListing = saved[i + 2] as Long,
                    pending = saved[i + 3] as Boolean,
                )
            }
            i += 4
        }
        map
    },
)

/** Measures the child so lazy lists keep their viewport and scroll place, but skips placement when off-screen. */
private fun Modifier.placeWhen(placed: () -> Boolean): Modifier = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints)
    layout(placeable.width, placeable.height) {
        if (placed()) placeable.place(0, 0)
    }
}

/**
 * Library's tabs side by side. While [covered] by a group or search it never reports a tab,
 * slides, or takes input, and it moves to a new [browse] once [coverSettled], or when uncovered.
 * All seven pages stay alive and off-screen ones stay unplaced and warm lazily while resting;
 * see [LibraryFill].
 */
@Composable
private fun LibraryTabPager(
    state: PagerState,
    browse: LibraryBrowse,
    groupLayout: LibraryViewMode,
    bookLayout: LibraryViewMode,
    sortRevision: Long,
    bulkRevision: Long,
    hasGroups: (LibraryBrowse) -> Boolean,
    isLoaded: (LibraryBrowse) -> Boolean,
    covered: Boolean,
    coverSettled: Boolean,
    hidden: Boolean,
    userScrollEnabled: Boolean,
    onBrowseSettled: (from: LibraryBrowse, to: LibraryBrowse) -> Unit,
    modifier: Modifier = Modifier,
    pageContent: @Composable (LibraryBrowse, LibraryFill.Page, MutableMap<LibraryBrowse, SortResetState>) -> Unit,
) {
    val reduced = LocalReducedMotion.current
    val focusManager = LocalFocusManager.current
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val pageShown = LocalPageShown.current
    val surfaceMoving = LocalSurfaceMoving.current
    val coordinator = remember(state) {
        PagerCoordinator(browse.ordinal, LibraryBrowse.entries.size).also {
            it.onModelIndex(browse.ordinal, state.settledPage)
        }
    }
    val handover = remember(state) {
        LibrarySwipeHandover(
            pageCount = LibraryBrowse.entries.size,
            currentPage = { state.currentPage },
            settledPage = { state.settledPage },
            isScrollInProgress = { state.isScrollInProgress },
        )
    }
    val flingOuter = LocalOuterPagerFling.current
    val handoverConnection = remember(handover, rtl, flingOuter) {
        librarySwipeHandoverConnection(handover, rtl, flingOuter)
    }
    var initialized by remember(state) { mutableStateOf(false) }
    var lastBrowse by remember(state) { mutableStateOf(browse) }
    val slide = rememberLibraryTabSlide()
    slide.Run()
    val latestOnBrowseSettled by rememberUpdatedState(onBrowseSettled)
    val browseNow = rememberUpdatedState(browse)
    val latestBrowse by browseNow
    val latestCovered by rememberUpdatedState(covered)
    val latestCoverSettled by rememberUpdatedState(coverSettled)
    val latestPageShown by rememberUpdatedState(pageShown)
    val hiddenNow = rememberUpdatedState(hidden)
    val fill = remember(state) { LibraryFill(state, browseNow, hiddenNow) }
    val sortResets = rememberSaveable(saver = SortResetsSaver) { mutableMapOf() }
    val resetTracker = remember(state) {
        OffscreenResetState(browse, groupLayout, bookLayout, sortRevision, bulkRevision)
    }
    if (resetTracker.browse != browse) {
        resetTracker.browse = browse
        fill.holdUnbuilt(browse)
    }
    val groupsChanged = resetTracker.groupLayout != groupLayout
    val booksChanged = resetTracker.bookLayout != bookLayout
    val allChanged = resetTracker.sortRevision != sortRevision || resetTracker.bulkRevision != bulkRevision
    if (groupsChanged || booksChanged || allChanged) {
        resetTracker.groupLayout = groupLayout
        resetTracker.bookLayout = bookLayout
        resetTracker.sortRevision = sortRevision
        resetTracker.bulkRevision = bulkRevision
        fill.resetOffscreen(active = if (hidden) null else browse) { tab ->
            allChanged ||
                (groupsChanged && hasGroups(tab)) ||
                (booksChanged && !hasGroups(tab))
        }
    }
    // Pause warming while on Home/Notes, during navigation transitions, during tab slides, or while a cover arrives.
    fill.Run(
        resting = { latestPageShown && !surfaceMoving() && !slide.running && (!latestCovered || latestCoverSettled) },
        canWarm = isLoaded,
    )
    val wasCovered = remember(state) { booleanArrayOf(covered) }

    SideEffect {
        // Before this frame is measured, so the tab left behind never shows.
        if (wasCovered[0] && !covered &&
            (state.currentPage != browse.ordinal || state.currentPageOffsetFraction != 0f)
        ) {
            state.requestScrollToPage(browse.ordinal)
        }
        // The page stays, so a book focused on it would still take the keyboard.
        if (covered && !wasCovered[0]) focusManager.clearFocus()
        wasCovered[0] = covered
        if (browse.ordinal != coordinator.selectedIndex) {
            coordinator.onModelIndex(browse.ordinal, state.settledPage)
        }
    }
    LaunchedEffect(state, browse, reduced, covered, coverSettled) {
        val firstSync = !initialized
        initialized = true
        if (covered) {
            lastBrowse = browse
            // A swipe still settling would pick a tab, which closes the group or search.
            state.stopScroll(MutatePriority.PreventUserInput)
            if (coverSettled) state.scrollToPage(browse.ordinal)
            return@LaunchedEffect
        }
        if (!firstSync && lastBrowse != browse) {
            focusManager.clearFocus()
        }
        lastBrowse = browse
        coordinator.onModelIndex(browse.ordinal, state.settledPage)
        if (state.currentPage != browse.ordinal || state.currentPageOffsetFraction != 0f) {
            val scrollJob = launch {
                if (shouldSnapPagerJump(firstSync, reduced, state.currentPage, browse.ordinal)) {
                    if (!firstSync && !reduced) slide.start(forward = browse.ordinal > state.currentPage)
                    if (!firstSync) fill.holdUnbuilt(browse)
                    state.scrollToPage(browse.ordinal)
                } else {
                    slide.cancel()
                    fill.holdUnbuilt(browse)
                    state.animateScrollToPage(browse.ordinal, animationSpec = tween(STANDARD_MS))
                }
            }
            scrollJob.join()
            // A touch-stop or nested-scroll drag cancels the scroll without emitting
            // DragInteraction.Start on this pager; release pendingTarget and reconcile.
            if (scrollJob.isCancelled && isActive) {
                coordinator.onUserDragStart()
                if (!state.isScrollInProgress) {
                    val next = coordinator.onPagerState(state.settledPage, false)
                    if (next != null && next != latestBrowse.ordinal) {
                        latestOnBrowseSettled(latestBrowse, LibraryBrowse.entries[next])
                    }
                }
            }
        }
    }
    LaunchedEffect(state) {
        launch {
            state.interactionSource.interactions.collect { interaction ->
                if (interaction is DragInteraction) fill.dragging = interaction is DragInteraction.Start
                if (interaction is DragInteraction.Start) {
                    slide.cancel()
                    coordinator.onUserDragStart()
                    if (!handover.isHandedOver) handover.onGestureStart()
                } else if (interaction is DragInteraction.Cancel) {
                    handover.onGestureEnd()
                }
            }
        }
        snapshotFlow { state.settledPage to state.isScrollInProgress }
            .distinctUntilChanged()
            .collect { (settledPage, scrolling) ->
                if (latestCovered) return@collect
                val next = coordinator.onPagerState(settledPage, scrolling)
                if (next != null && next != latestBrowse.ordinal) {
                    latestOnBrowseSettled(latestBrowse, LibraryBrowse.entries[next])
                }
            }
    }

    val flingBehavior = if (reduced) {
        PagerDefaults.flingBehavior(state = state, snapAnimationSpec = snap())
    } else {
        PagerDefaults.flingBehavior(state = state)
    }

    HorizontalPager(
        state = state,
        modifier = modifier.fillMaxSize().swapSurface(active = !covered).then(slide.modifier())
            .nestedScroll(handoverConnection),
        userScrollEnabled = userScrollEnabled && !covered,
        beyondViewportPageCount = LibraryBrowse.entries.lastIndex,
        flingBehavior = flingBehavior,
        key = { LibraryBrowse.entries[it].name },
    ) { page ->
        val item = LibraryBrowse.entries[page]
        val active = isPagerIndexActive(page, browse.ordinal, state.settledPage)
        val pageFill = fill.page(item)
        Box(
            Modifier
                .fillMaxSize()
                .placeWhen { pageFill.visible }
                .pagerPageActive(active),
        ) {
            if (pageFill.builds(loaded = isLoaded(item))) pageContent(item, pageFill, sortResets)
        }
    }
}

@Composable
private fun SearchScopeRow(
    browse: LibraryBrowse,
    path: List<LibrarySegment>,
    all: Boolean,
    gutter: Dp,
    onAllChange: (Boolean) -> Unit,
) {
    val scopeLabel = if (path.isEmpty()) {
        tr(browseLabelId(browse))
    } else {
        when {
            path.size >= 2 && (browse == LibraryBrowse.Authors || browse == LibraryBrowse.Genres) ->
                tr("library-scope-series")
            browse == LibraryBrowse.Folders -> tr("library-scope-folder")
            browse == LibraryBrowse.Authors -> tr("library-scope-author")
            browse == LibraryBrowse.Genres -> tr("library-scope-genre")
            else -> tr("library-scope-group")
        }
    }
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = gutter, vertical = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        VersoChip(
            label = tr("library-search-all-books"),
            selected = all,
            onClick = { onAllChange(true) },
        )
        VersoChip(
            label = scopeLabel,
            selected = !all,
            onClick = { onAllChange(false) },
        )
    }
}

@Composable
private fun LibraryBreadcrumbs(
    browse: LibraryBrowse,
    path: List<LibrarySegment>,
    gutter: Dp,
    onGoToPath: (Int) -> Unit,
) {
    val scrollState = rememberScrollState()
    LaunchedEffect(path) {
        withFrameNanos { }
        scrollState.scrollTo(scrollState.maxValue)
    }
    Row(
        modifier = Modifier.fillMaxWidth().horizontalScroll(scrollState)
            .padding(horizontal = gutter, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        CrumbButton(label = tr(browseLabelId(browse)), onClick = { onGoToPath(0) })
        Icon(
            UiIcons.ChevronRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(14.dp),
        )
        for (index in 0 until path.size - 1) {
            CrumbButton(
                label = segmentName(path[index], browse),
                onClick = { onGoToPath(index + 1) },
            )
            Icon(
                UiIcons.ChevronRight,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(14.dp),
            )
        }
        Text(
            text = segmentName(path.last(), browse),
            modifier = Modifier.padding(horizontal = Space.xs),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
        )
    }
}

@Composable
private fun CrumbButton(label: String, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier.heightIn(min = Layout.touchTarget)
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .versoControlBounds(source)
            .padding(horizontal = Space.s),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = MaterialTheme.colorScheme.primary,
            style = MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@Composable
private fun LibraryContent(
    sampleCard: (@Composable () -> Unit)?,
    state: LibraryUiState,
    /** False for a pager page beside the one in view. */
    onScreen: Boolean,
    /** Decides when a pager page's items are whole; null has them whole at once. */
    fill: LibraryFill.Page?,
    /** Per-tab sort-reset state preserved across off-screen pager resets; null outside the pager. */
    sortResets: MutableMap<LibraryBrowse, SortResetState>? = null,
    imageLoader: ImageLoader,
    gutter: Dp,
    wide: Boolean,
    collectionPreviews: CollectionPreviews,
    showSeriesBadges: Boolean,
    showFormatBadges: Boolean,
    savedPosition: (String) -> LibraryPosition,
    onPositionChange: (String, LibraryPosition) -> Unit,
    onOpenGroup: (LibraryGroup) -> Unit,
    onOpenBook: (BookItem) -> Unit,
    onBookActions: (BookItem) -> Unit,
    onGroupActions: (LibraryGroup) -> Unit,
    onToggleSelectBook: (String) -> Unit,
    onToggleSelectGroup: (String) -> Unit,
    onImport: () -> Unit,
    onAddFolder: () -> Unit,
    onShowAll: () -> Unit,
) {
    val books = state.books
    when {
        books == null -> Box(
            modifier = Modifier.fillMaxSize(),
            contentAlignment = Alignment.Center,
        ) {
            CircularProgressIndicator()
        }
        books.isEmpty() && (state.searchActive || state.groups.isEmpty()) -> EmptyLibrary(
            state = state,
            sampleCard = sampleCard,
            onImport = onImport,
            onAddFolder = onAddFolder,
            onShowAll = onShowAll,
        )
        else -> {
            val reducedMotion = LocalReducedMotion.current
            val motionMs = motionMillis(reducedMotion)
            val animateMotion = motionMs > 0
            val tileStyles = rememberLibraryTileStyles()
            // A new listing is a new switch: only the reader's choice of layout moves covers.
            // Groups and books each have a layout, so losing the last group can change it too.
            key(state.browse, state.path, state.searchActive, state.groups.isEmpty()) {
            // Each layout's first item that is more than half in view.
            val topItems = remember { arrayOfNulls<() -> Int?>(LibraryViewMode.entries.size) }
            LibraryLayoutSwitch(
                mode = state.viewMode,
                animate = onScreen,
                onSwitch = { from, to ->
                    // What the reader sees first stays on screen.
                    val index = topItems[from.ordinal]?.invoke() ?: savedPosition(state.viewKey(from)).index
                    onPositionChange(state.viewKey(to), LibraryPosition(index))
                },
            ) { mode, current ->
            val viewKey = state.viewKey(mode)
            key(viewKey) {
                val initial = savedPosition(viewKey)
                val groups = if (state.searchActive) emptyList() else state.groups
                // The tiles' handlers capture these and not the state, so an unchanged tile skips.
                val browse = state.browse
                val selecting = state.selectionActive
                val selectedGroups = state.selectedGroupKeys
                val selectedBooks = state.selectedBookIds
                val squareSlot = state.media == LibraryMediaFilter.Audiobooks
                val grid = mode == LibraryViewMode.Grid
                val columns = if (wide) 12 else 6
                val fontScale = LocalDensity.current.fontScale
                if (grid) {
                    val maxIndex = (groups.size + books.size + if (groups.isNotEmpty() && books.isNotEmpty()) 1 else 0)
                        .coerceAtLeast(1) - 1
                    val gridState = rememberLazyGridState(
                        initialFirstVisibleItemIndex = initial.index.coerceAtMost(maxIndex),
                        initialFirstVisibleItemScrollOffset = initial.offset,
                    )
                    SideEffect {
                        if (current) topItems[mode.ordinal] = {
                            gridState.layoutInfo.visibleItemsInfo
                                .firstOrNull { it.offset.y + it.size.height / 2 > 0 }?.index
                        }
                    }
                    LaunchedEffect(gridState, viewKey) {
                        snapshotFlow {
                            LibraryPosition(gridState.firstVisibleItemIndex, gridState.firstVisibleItemScrollOffset)
                        }.distinctUntilChanged().collect { onPositionChange(viewKey, it) }
                    }
                    if (current) {
                        ResetScrollAfterSort(state, sortResets) {
                            if (onScreen && animateMotion) gridState.animateScrollToItem(0) else gridState.scrollToItem(0)
                        }
                    }
                LazyVerticalGrid(
                    columns = GridCells.Fixed(columns),
                    state = gridState,
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(start = gutter, end = gutter, top = Space.s, bottom = Space.xl),
                    horizontalArrangement = Arrangement.spacedBy(Space.m),
                    verticalArrangement = Arrangement.spacedBy(Space.l),
                ) {
                    gridItems(
                        groups,
                        key = { "group:${it.key}" },
                        span = { GridItemSpan(columns / 2) },
                        contentType = { "group" },
                    ) { group ->
                        GroupGridItem(
                            group = group,
                            filled = fill?.itemFilled() ?: true,
                            browse = browse,
                            imageLoader = imageLoader,
                            previews = collectionPreviews,
                            styles = tileStyles,
                            selectionActive = selecting,
                            selected = group.key in selectedGroups,
                            onClick = {
                                if (selecting) {
                                    onToggleSelectGroup(group.key)
                                } else {
                                    onOpenGroup(group)
                                }
                            },
                            onLongClick = { onGroupActions(group) },
                            modifier = if (animateMotion) Modifier.animateItem(placementSpec = tween(motionMs)) else Modifier,
                        )
                    }
                    if (groups.isNotEmpty() && books.isNotEmpty()) {
                        item(key = "divider", span = { GridItemSpan(columns) }, contentType = "divider") {
                            HorizontalDivider(
                                color = MaterialTheme.colorScheme.outlineVariant,
                                modifier = Modifier.padding(vertical = 2.dp),
                            )
                        }
                    }
                    val bookSpan = columns / booksAcross(wide, fontScale)
                    gridItems(
                        books,
                        key = { "book:${it.id}" },
                        span = { GridItemSpan(bookSpan) },
                        contentType = { "book" },
                    ) { book ->
                        BookGridItem(
                            book = book,
                            filled = fill?.itemFilled() ?: true,
                            squareSlot = squareSlot,
                            imageLoader = imageLoader,
                            showSeriesBadges = showSeriesBadges,
                            showFormatBadges = showFormatBadges,
                            originLabel = if (browse == LibraryBrowse.Folders) {
                                tr(if (book.linked) "file-origin-original-short" else "file-origin-copy-short")
                            } else {
                                null
                            },
                            styles = tileStyles,
                            selectionActive = selecting,
                            selected = book.id in selectedBooks,
                            onClick = {
                                if (selecting) {
                                    onToggleSelectBook(book.id)
                                } else {
                                    onOpenBook(book)
                                }
                            },
                            onLongClick = { onBookActions(book) },
                            modifier = if (animateMotion) Modifier.animateItem(placementSpec = tween(motionMs)) else Modifier,
                        )
                    }
                }
            } else {
                val maxIndex = (groups.size + books.size + if (groups.isNotEmpty() && books.isNotEmpty()) 1 else 0)
                    .coerceAtLeast(1) - 1
                val listState = rememberLazyListState(
                    initialFirstVisibleItemIndex = initial.index.coerceAtMost(maxIndex),
                    initialFirstVisibleItemScrollOffset = initial.offset,
                )
                SideEffect {
                    if (current) topItems[mode.ordinal] = {
                        listState.layoutInfo.visibleItemsInfo.firstOrNull { it.offset + it.size / 2 > 0 }?.index
                    }
                }
                LaunchedEffect(listState, viewKey) {
                    snapshotFlow {
                        LibraryPosition(listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset)
                    }.distinctUntilChanged().collect { onPositionChange(viewKey, it) }
                }
                if (current) {
                    ResetScrollAfterSort(state, sortResets) {
                        if (onScreen && animateMotion) listState.animateScrollToItem(0) else listState.scrollToItem(0)
                    }
                }
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(start = gutter, end = gutter, top = Space.s, bottom = Space.xl),
                ) {
                    listItems(groups, key = { "group:${it.key}" }, contentType = { "group" }) { group ->
                        GroupRow(
                            group = group,
                            filled = fill?.itemFilled() ?: true,
                            browse = browse,
                            imageLoader = imageLoader,
                            previews = collectionPreviews,
                            styles = tileStyles,
                            selectionActive = selecting,
                            selected = group.key in selectedGroups,
                            onClick = {
                                if (selecting) {
                                    onToggleSelectGroup(group.key)
                                } else {
                                    onOpenGroup(group)
                                }
                            },
                            onLongClick = { onGroupActions(group) },
                            modifier = if (animateMotion) Modifier.animateItem(placementSpec = tween(motionMs)) else Modifier,
                        )
                    }
                    if (groups.isNotEmpty() && books.isNotEmpty()) {
                        item(key = "divider", contentType = "divider") {
                            HorizontalDivider(
                                color = MaterialTheme.colorScheme.outlineVariant,
                                modifier = Modifier.padding(vertical = Space.s),
                            )
                        }
                    }
                    listItems(books, key = { "book:${it.id}" }, contentType = { "book" }) { book ->
                        BookRow(
                            book = book,
                            filled = fill?.itemFilled() ?: true,
                            imageLoader = imageLoader,
                            showFormatBadges = showFormatBadges,
                            originLabel = if (browse == LibraryBrowse.Folders) {
                                tr(if (book.linked) "file-origin-original-short" else "file-origin-copy-short")
                            } else {
                                null
                            },
                            styles = tileStyles,
                            selectionActive = selecting,
                            selected = book.id in selectedBooks,
                            onClick = {
                                if (selecting) {
                                    onToggleSelectBook(book.id)
                                } else {
                                    onOpenBook(book)
                                }
                            },
                            onLongClick = { onBookActions(book) },
                            onMoreClick = { onBookActions(book) },
                            modifier = if (animateMotion) Modifier.animateItem(placementSpec = tween(motionMs)) else Modifier,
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

/**
 * Goes to the top when the list in a new order arrives. Pager tabs keep their tracker in
 * [sortResets] so an off-screen page reset never drops a pending sort scroll.
 */
@Composable
private fun ResetScrollAfterSort(
    state: LibraryUiState,
    sortResets: MutableMap<LibraryBrowse, SortResetState>? = null,
    scrollToTop: suspend () -> Unit,
) {
    val latestScrollToTop by rememberUpdatedState(scrollToTop)
    val sortRevision = state.sortRevisionFor(state.browse)
    if (sortResets != null) {
        val tracker = remember(sortResets, state.browse) {
            sortResets.getOrPut(state.browse) {
                SortResetState(seenSortRevision = sortRevision, seenListing = state.listingRevision)
            }
        }
        LaunchedEffect(tracker, sortRevision, state.listingRevision) {
            if (sortRevision != tracker.seenSortRevision) {
                // Lower after the app was restarted, which counts from zero again.
                tracker.pending = sortRevision > tracker.seenSortRevision
                tracker.seenSortRevision = sortRevision
            }
            if (state.listingRevision != tracker.seenListing) {
                tracker.seenListing = state.listingRevision
                if (tracker.pending) {
                    tracker.pending = false
                    latestScrollToTop()
                }
            }
        }
        return
    }
    var seenSortRevision by rememberSaveable { mutableStateOf(sortRevision) }
    var seenListing by rememberSaveable { mutableStateOf(state.listingRevision) }
    var pending by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(sortRevision, state.listingRevision) {
        if (sortRevision != seenSortRevision) {
            // Lower after the app was restarted, which counts from zero again.
            pending = sortRevision > seenSortRevision
            seenSortRevision = sortRevision
        }
        if (state.listingRevision != seenListing) {
            seenListing = state.listingRevision
            if (pending) {
                pending = false
                latestScrollToTop()
            }
        }
    }
}

internal data class EmptyLibrarySpec(
    val titleId: String,
    val bodyId: String? = null,
    val showAddFolder: Boolean = false,
    val showImport: Boolean = false,
)

internal fun emptyLibrarySpec(state: LibraryUiState): EmptyLibrarySpec = when {
    state.searchActive && state.query.isNotBlank() -> EmptyLibrarySpec("library-no-results")
    state.media != LibraryMediaFilter.All -> EmptyLibrarySpec(emptyMediaMessageId(state.media))
    state.searchActive -> EmptyLibrarySpec("library-search-placeholder")
    state.browse == LibraryBrowse.Folders && state.path.isNotEmpty() ->
        EmptyLibrarySpec("library-empty-folder", showImport = true)
    state.browse == LibraryBrowse.Genres && state.path.isEmpty() ->
        EmptyLibrarySpec("library-empty-genres-title", "library-empty-genres-body", showImport = true)
    state.browse == LibraryBrowse.Collections && state.path.isEmpty() ->
        EmptyLibrarySpec("library-empty-collections-title", "library-empty-collections-body")
    state.path.isNotEmpty() -> EmptyLibrarySpec("library-empty-group", showImport = true)
    state.browse == LibraryBrowse.AllBooks ->
        EmptyLibrarySpec("library-empty", showAddFolder = true, showImport = true)
    state.browse == LibraryBrowse.Authors -> EmptyLibrarySpec("library-empty-authors")
    state.browse == LibraryBrowse.Series -> EmptyLibrarySpec("library-empty-series")
    else -> EmptyLibrarySpec("library-empty-group")
}

internal fun LibraryUiState.showSampleReadaloud(): Boolean =
    books?.isEmpty() == true && !searchActive && path.isEmpty() &&
        ((browse == LibraryBrowse.AllBooks && media == LibraryMediaFilter.All) || media == LibraryMediaFilter.Audiobooks)

@Composable
private fun EmptyLibrary(
    state: LibraryUiState,
    sampleCard: (@Composable () -> Unit)?,
    onImport: () -> Unit,
    onAddFolder: () -> Unit,
    onShowAll: () -> Unit,
) {
    val filtered = state.media != LibraryMediaFilter.All
    val spec = emptyLibrarySpec(state)
    val title = tr(spec.titleId)
    val body = spec.bodyId?.let { tr(it) }
    val showImport = spec.showImport
    Box(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(Space.l),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            Icon(
                imageVector = when {
                    state.searchActive -> UiIcons.Search
                    state.browse == LibraryBrowse.Folders -> DesignIcons.Folder
                    else -> UiIcons.Library
                },
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(40.dp),
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleLarge,
                color = MaterialTheme.colorScheme.onSurface,
            )
            if (body != null) {
                Text(
                    text = body,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (filtered) {
                Button(onClick = onShowAll, shape = Layout.controlShape) {
                    Text(tr("library-show-all"))
                }
            }
            if (spec.showAddFolder) {
                Button(onClick = onAddFolder, shape = Layout.controlShape) {
                    Icon(DesignIcons.Folder, contentDescription = null)
                    Spacer(Modifier.width(Space.s))
                    Text(tr("discovery-add-folder"))
                }
            }
            if (showImport) {
                Button(
                    onClick = onImport,
                    shape = Layout.controlShape,
                    colors = if (spec.showAddFolder) ButtonDefaults.filledTonalButtonColors() else accentButtonColors(),
                ) {
                    Icon(UiIcons.Add, contentDescription = null)
                    Spacer(Modifier.width(Space.s))
                    Text(tr("import-books"))
                }
            }
            if (state.showSampleReadaloud() && sampleCard != null) {
                Spacer(Modifier.height(Space.s))
                sampleCard()
            }
        }
    }
}

/** Pre-merged [TextStyle]s with explicit theme colors for hot Library tiles rendered with [BasicText]. */
@Immutable
internal data class LibraryTileStyles(
    val bookTitle: TextStyle,
    val groupTitle: TextStyle,
    val subtitle: TextStyle,
    val status: TextStyle,
    val badge: TextStyle,
)

@Composable
internal fun rememberLibraryTileStyles(): LibraryTileStyles {
    val colors = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val onSurface = colors.onSurface
    val onSurfaceVariant = colors.onSurfaceVariant
    val primary = colors.primary
    return remember(onSurface, onSurfaceVariant, primary, typography) {
        LibraryTileStyles(
            bookTitle = typography.titleSmall.copy(
                color = onSurface,
                fontWeight = FontWeight.Bold,
            ),
            groupTitle = typography.titleSmall.copy(
                color = onSurface,
            ),
            subtitle = typography.bodySmall.copy(
                color = onSurfaceVariant,
            ),
            status = typography.labelSmall.copy(
                color = primary,
                fontWeight = FontWeight.SemiBold,
            ),
            badge = typography.labelSmall.copy(
                color = Color.White,
                fontSize = 11.sp,
                lineHeight = 11.sp,
                fontWeight = FontWeight.Bold,
            ),
        )
    }
}

/** Progress fraction for the cover bottom bar in Grid view, or null when no bar should be drawn. */
internal fun bookCoverProgress(status: BookStatus, progress: Int): Float? = when (status) {
    BookStatus.Finished -> 1f
    BookStatus.DidNotFinish -> null
    BookStatus.Reading, BookStatus.Unread -> if (progress > 0) {
        (progress / 10_000f).coerceIn(0f, 1f)
    } else {
        null
    }
}

@Composable
private fun GroupMoreButton(
    contentDescription: String,
    tint: Color,
    onClick: () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier
            .size(Layout.touchTarget)
            .semantics { this.contentDescription = contentDescription }
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .versoControlBounds(source)
            .drawBehind {
                // The dots of an 18 dp [DesignIcons.More].
                val radius = 0.75.dp.toPx()
                val step = 5.25.dp.toPx()
                val cy = size.height / 2f
                val cx = size.width / 2f
                drawCircle(tint, radius, Offset(cx - step, cy))
                drawCircle(tint, radius, Offset(cx, cy))
                drawCircle(tint, radius, Offset(cx + step, cy))
            },
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun GroupGridItem(
    group: LibraryGroup,
    /** False for a shell of the same size: see [LibraryFill]. */
    filled: Boolean,
    browse: LibraryBrowse,
    imageLoader: ImageLoader,
    previews: CollectionPreviews,
    styles: LibraryTileStyles,
    selectionActive: Boolean,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val name = groupDisplayName(group, browse)
    Column(
        modifier = modifier.fillMaxWidth()
            .then(
                if (!filled) {
                    Modifier
                } else if (selectionActive) {
                    Modifier.semantics { this.selected = selected }
                        .clickable(role = Role.Checkbox, onClick = onClick)
                } else {
                    Modifier.combinedClickable(
                        role = Role.Button,
                        onClick = onClick,
                        onLongClick = onLongClick,
                        onLongClickLabel = tr("group-actions-for", mapOf("name" to name)),
                    )
                },
            ),
    ) {
        Box(modifier = Modifier.movingCover("group:${group.key}").fillMaxWidth().aspectRatio(1.2f)) {
            if (filled) {
                GroupCoverArt(
                    covers = group.covers,
                    browse = browse,
                    imageLoader = imageLoader,
                    previews = previews,
                )
            }
            if (filled && selectionActive) {
                Box(modifier = Modifier.align(Alignment.TopEnd).padding(Space.s)) {
                    SelectionTick(selected = selected)
                }
            }
        }
        Spacer(Modifier.height(Space.s))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f).padding(start = Space.xs)) {
                BasicText(
                    text = name,
                    style = styles.groupTitle,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                BasicText(
                    text = groupCountText(group, browse),
                    style = styles.subtitle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (!filled) {
                if (!selectionActive) Spacer(Modifier.size(Layout.touchTarget))
            } else if (!selectionActive) {
                GroupMoreButton(
                    contentDescription = tr("group-actions-for", mapOf("name" to name)),
                    tint = styles.subtitle.color,
                    onClick = onLongClick,
                )
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun GroupRow(
    group: LibraryGroup,
    filled: Boolean,
    browse: LibraryBrowse,
    imageLoader: ImageLoader,
    previews: CollectionPreviews,
    styles: LibraryTileStyles,
    selectionActive: Boolean,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val name = groupDisplayName(group, browse)
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth()
                .then(
                    if (!filled) {
                        Modifier
                    } else if (selectionActive) {
                        Modifier.semantics { this.selected = selected }
                            .clickable(role = Role.Checkbox, onClick = onClick)
                    } else {
                        Modifier.combinedClickable(
                            role = Role.Button,
                            onClick = onClick,
                            onLongClick = onLongClick,
                            onLongClickLabel = tr("group-actions-for", mapOf("name" to name)),
                        )
                    },
                )
                .padding(vertical = Space.s),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.m),
        ) {
            Box(modifier = Modifier.movingCover("group:${group.key}").width(84.dp).aspectRatio(1.2f)) {
                if (filled) {
                    GroupCoverArt(
                        covers = group.covers,
                        browse = browse,
                        imageLoader = imageLoader,
                        previews = previews,
                    )
                }
                if (filled && selectionActive) {
                    Box(modifier = Modifier.align(Alignment.TopEnd).padding(Space.xs)) {
                        SelectionTick(selected = selected)
                    }
                }
            }
            Column(modifier = Modifier.weight(1f)) {
                BasicText(
                    text = name,
                    style = styles.groupTitle,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                BasicText(
                    text = groupCountText(group, browse),
                    style = styles.subtitle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (!filled) {
                if (!selectionActive) Spacer(Modifier.size(Layout.touchTarget))
            } else if (!selectionActive) {
                IconButton(onClick = onLongClick) {
                    Icon(
                        DesignIcons.More,
                        contentDescription = tr("group-actions-for", mapOf("name" to name)),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
}

@Composable
private fun SelectionTick(selected: Boolean) {
    val colors = MaterialTheme.colorScheme
    Surface(
        modifier = Modifier.size(24.dp),
        shape = CircleShape,
        color = if (selected) colors.accentFill else colors.surface.copy(alpha = 0.9f),
        border = if (selected) null else BorderStroke(1.5.dp, colors.outline),
    ) {
        if (selected) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    imageVector = DesignIcons.Check,
                    contentDescription = null,
                    tint = colors.onAccentFill,
                    modifier = Modifier.size(14.dp),
                )
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun BookGridItem(
    book: BookItem,
    filled: Boolean,
    squareSlot: Boolean,
    imageLoader: ImageLoader,
    showSeriesBadges: Boolean,
    showFormatBadges: Boolean,
    originLabel: String?,
    styles: LibraryTileStyles,
    selectionActive: Boolean,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val seriesBadge = bookSeriesBadge(book, showSeriesBadges)
    val formatBadge = bookFormatBadge(book, showFormatBadges)
    val audioBadge = bookAudioBadge(book)
    val strings = displayStrings()
    val audioTime = remember(strings, book) { strings.audioTime(book.audio, book.status) }
    val progress = if (filled) shownProgress(book.id, book.progress) else book.progress
    val coverProgress = if (filled) bookCoverProgress(book.status, progress) else null
    val statusDescription = if (filled && !selectionActive) bookStatusText(book, originLabel, time = null) else null
    Column(
        modifier = modifier.then(
            if (!filled) {
                Modifier
            } else if (selectionActive) {
                Modifier.semantics { this.selected = selected }
                    .clickable(role = Role.Checkbox, onClick = onClick)
            } else {
                Modifier.then(
                    if (statusDescription != null) {
                        Modifier.semantics { stateDescription = statusDescription }
                    } else {
                        Modifier
                    },
                ).combinedClickable(
                    onClick = onClick,
                    onLongClick = onLongClick,
                    onLongClickLabel = tr("book-actions-for", mapOf("title" to book.title)),
                ).opensEarly(book)
            },
        ),
    ) {
        CoverSlot(book, Modifier.fillMaxWidth(), square = squareSlot) {
            if (filled) {
                BookCover(
                    coverKey = book.coverKey,
                    title = book.title,
                    imageLoader = imageLoader,
                    progress = coverProgress,
                    modifier = Modifier.movingCover("book:${book.id}").fillMaxSize(),
                )
                if (selectionActive) {
                    Box(modifier = Modifier.align(Alignment.TopEnd).padding(Space.s)) {
                        SelectionTick(selected = selected)
                    }
                } else if (seriesBadge != null) {
                    Box(modifier = Modifier.align(Alignment.TopEnd).padding(Space.xs)) {
                        CoverBadge(
                            text = seriesBadge,
                            style = styles.badge,
                            description = tr(
                                "library-series-badge",
                                mapOf("number" to seriesBadge, "series" to book.series),
                            ),
                        )
                    }
                }
                if (audioBadge != null) {
                    AudioBadge(audioBadge, Modifier.align(Alignment.TopStart).padding(Space.xs))
                }
                if (formatBadge != null) {
                    Box(modifier = Modifier.align(Alignment.BottomStart).padding(start = Space.s, bottom = Space.s)) {
                        CoverBadge(text = formatBadge, style = styles.badge)
                    }
                }
            }
        }
        BasicText(
            text = book.title,
            style = styles.bookTitle,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = Space.s),
        )
        if (book.authors.isNotBlank()) {
            BasicText(
                text = book.authors,
                style = styles.subtitle,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 2.dp),
            )
        }
        if (audioTime != null) {
            BasicText(
                text = audioTime,
                style = styles.subtitle,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 2.dp),
            )
        }
    }
}

@Composable
private fun CoverBadge(text: String, style: TextStyle, description: String? = null) {
    Box(
        modifier = Modifier
            .heightIn(min = 20.dp)
            .clip(Layout.itemShape)
            .background(CoverBadgeColor)
            .then(
                if (description != null) {
                    Modifier.semantics { contentDescription = description }
                } else {
                    Modifier
                },
            )
            .padding(horizontal = Space.xs, vertical = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(
            text = text,
            style = style,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun BookRow(
    book: BookItem,
    imageLoader: ImageLoader,
    showFormatBadges: Boolean,
    /** False for a shell of the same size: see [LibraryFill]. */
    filled: Boolean = true,
    originLabel: String? = null,
    styles: LibraryTileStyles = rememberLibraryTileStyles(),
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    selectionActive: Boolean = false,
    selected: Boolean = false,
    onMoreClick: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val formatBadge = bookFormatBadge(book, showFormatBadges)
    val audioBadge = bookAudioBadge(book)
    val strings = displayStrings()
    val narrator = remember(strings, book) { strings.narratedBy(book.audio) }
    val authorLine = listOfNotNull(
        book.authors.takeIf { it.isNotBlank() },
        formatBadge,
    ).joinToString(" · ")
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth()
                .then(
                    if (!filled) {
                        Modifier
                    } else if (selectionActive) {
                        Modifier.semantics { this.selected = selected }
                            .clickable(role = Role.Checkbox, onClick = onClick)
                    } else {
                        Modifier.combinedClickable(
                            onClick = onClick,
                            onLongClick = onLongClick,
                            onLongClickLabel = tr("book-actions-for", mapOf("title" to book.title)),
                        ).opensEarly(book)
                    },
                )
                .padding(vertical = Space.s),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CoverSlot(book, Modifier.width(54.dp), alignment = Alignment.Center) {
                if (filled) {
                    BookCover(
                        coverKey = book.coverKey,
                        title = book.title,
                        imageLoader = imageLoader,
                        modifier = Modifier.movingCover("book:${book.id}").fillMaxSize(),
                        small = true,
                    )
                    if (audioBadge != null) {
                        AudioBadge(audioBadge, Modifier.align(Alignment.TopStart).padding(2.dp), small = true)
                    }
                }
            }
            Spacer(Modifier.width(Space.l))
            Column(modifier = Modifier.weight(1f)) {
                BasicText(
                    text = book.title,
                    style = styles.bookTitle,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (authorLine.isNotEmpty()) {
                    BasicText(
                        text = authorLine,
                        style = styles.subtitle,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
                if (narrator != null) {
                    BasicText(
                        text = narrator,
                        style = styles.subtitle,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
                if (book.series.isNotBlank()) {
                    val seriesLine = if (book.seriesNumber.isNotBlank()) {
                        tr("book-series-number", mapOf("series" to book.series, "number" to book.seriesNumber))
                    } else {
                        book.series
                    }
                    BasicText(
                        text = seriesLine,
                        style = styles.subtitle,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
                BookStatusLine(book, originLabel, styles.status)
            }
            if (selectionActive) {
                Spacer(Modifier.width(Space.s))
                SelectionTick(selected = selected)
            } else if (onMoreClick != null && !filled) {
                Spacer(Modifier.size(Layout.touchTarget))
            } else if (onMoreClick != null) {
                IconButton(onClick = onMoreClick) {
                    Icon(
                        imageVector = DesignIcons.More,
                        contentDescription = tr("book-actions-for", mapOf("title" to book.title)),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
}

@Composable
private fun bookStatusText(
    book: BookItem,
    originLabel: String?,
    /** Null where the tile already says it in a line of its own. */
    time: String?,
): String? {
    val progress = shownProgress(book.id, book.progress)
    val status = when (book.status) {
        BookStatus.Finished -> tr("book-status-finished")
        BookStatus.DidNotFinish -> tr("book-status-did-not-finish")
        BookStatus.Reading, BookStatus.Unread -> if (progress > 0) {
            val percent = ((progress + 50) / 100).coerceIn(0, 100)
            val message = if (book.audio?.kind == AudioKind.Audiobook) "book-progress-listened" else "library-progress-read"
            tr(message, mapOf("percent" to percent.toString()))
        } else {
            null
        }
    }
    return listOfNotNull(status, time, originLabel).joinToString(" · ").ifEmpty { null }
}

@Composable
private fun BookStatusLine(book: BookItem, originLabel: String? = null, style: TextStyle) {
    val time = displayStrings().audioTime(book.audio, book.status)
    val text = bookStatusText(book, originLabel, time) ?: return
    BasicText(
        text = text,
        style = style,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(top = 2.dp),
    )
}

internal fun bookSeriesBadge(book: BookItem, enabled: Boolean): String? =
    if (!enabled) null else book.seriesNumber.takeIf { it.isNotBlank() && book.series.isNotBlank() }

/** The badge of a book with audio. */
internal fun bookAudioBadge(book: BookItem): AudioKind? = book.audio?.kind

/** Other than EPUB; an audiobook has its own badge instead. */
internal fun bookFormatBadge(book: BookItem, enabled: Boolean): String? =
    if (!enabled || book.audio?.kind == AudioKind.Audiobook) {
        null
    } else {
        book.format.takeIf { it.isNotBlank() && !it.equals("EPUB", ignoreCase = true) }
    }

@Composable
private fun groupDisplayName(group: LibraryGroup, browse: LibraryBrowse): String =
    displayGroupName(group.name, group.key, browse)

@Composable
internal fun segmentName(segment: LibrarySegment, browse: LibraryBrowse): String =
    displayGroupName(segment.name, segment.key, browse)

@Composable
private fun displayGroupName(name: String, key: String, browse: LibraryBrowse): String {
    if (name.isNotEmpty()) return name
    return when (browse) {
        LibraryBrowse.Authors -> tr("library-unknown-author")
        LibraryBrowse.Series -> tr("library-standalones")
        LibraryBrowse.Status -> when (key) {
            "reading" -> tr("book-status-reading")
            "unread" -> tr("book-status-unread")
            "finished" -> tr("book-status-finished")
            "did-not-finish" -> tr("book-status-did-not-finish")
            else -> key
        }
        else -> key
    }
}

@Composable
private fun groupCountText(group: LibraryGroup, browse: LibraryBrowse): String {
    val count = if (group.bookCount <= 0) tr("library-group-empty") else tr("library-book-count", group.bookCount.toLong())
    if (browse != LibraryBrowse.Folders) return count
    val origin = tr(if (group.linked) "file-origin-original-short" else "file-origin-copy-short")
    return "$count · $origin"
}

private fun browseLabelId(browse: LibraryBrowse): String = when (browse) {
    LibraryBrowse.AllBooks -> "browse-all-books"
    LibraryBrowse.Folders -> "browse-folders"
    LibraryBrowse.Authors -> "browse-authors"
    LibraryBrowse.Series -> "browse-series"
    LibraryBrowse.Genres -> "browse-genres"
    LibraryBrowse.Status -> "browse-status"
    LibraryBrowse.Collections -> "browse-collections"
}
