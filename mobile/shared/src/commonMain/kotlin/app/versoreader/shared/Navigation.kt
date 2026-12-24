package app.versoreader.shared

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.PredictiveBackHandler
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.fadeOver
import app.versoreader.shared.design.firstTurnMillis
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.library.fillsAtOnce
import app.versoreader.shared.settings.SettingsPage
import kotlin.math.abs
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

internal enum class Tab(val label: String) {
    Home("nav-home"), Library("nav-library"), Notes("nav-notes");

    fun returnTab(external: Boolean) = if (external) Home else this
}

// The existing screen models own their data and dismissal. Project their path
// into one destination so covered screens can't keep focus or intercept Back.
enum class Destination(val depth: Int) {
    Home(0), Library(0), Notes(0), NotesBook(1), Group(1), Search(2), HomeSearch(2),
    Stats(3), Details(3), BookStats(4), Reader(4), Dictionaries(6), DictionaryGroup(7), Settings(5);

    internal val tab: Tab? get() = when (this) {
        Home, HomeSearch -> Tab.Home
        Library, Group, Search -> Tab.Library
        Notes, NotesBook -> Tab.Notes
        else -> null
    }

    val isSettings: Boolean get() = this == Settings

    /** Whether an open day sheet shows here; it waits under the reader and other screens. */
    val showsStatsDays: Boolean get() = this == Stats || this == BookStats
}

/** The open settings page and its depth in the settings path (1-based). */
data class SettingsLocation(val page: SettingsPage, val depth: Int)

/** A destination plus the settings page and Library path depth it currently shows. */
data class NavTarget(
    val destination: Destination,
    val settings: SettingsLocation? = null,
    /** Steps down the current Library tab's path; each level slides like a pushed page. */
    val libraryDepth: Int = 0,
    /** The dictionary group whose editor is pushed over the Dictionaries screen. */
    val dictionariesGroup: String? = null,
) {
    internal val tab: Tab? get() = destination.tab
    val page: SettingsPage? get() = settings?.page

    internal fun motionTo(next: NavTarget, reduced: Boolean): Motion = when {
        reduced || this == next -> Motion.None
        destination == Destination.Settings && next.destination == Destination.Settings ->
            if (requireNotNull(settings).depth > requireNotNull(next.settings).depth) Motion.Pop else Motion.Push
        destination == Destination.DictionaryGroup || next.destination == Destination.DictionaryGroup ->
            if (next.destination == Destination.DictionaryGroup) Motion.Push else Motion.Pop
        destination == Destination.Dictionaries || next.destination == Destination.Dictionaries ->
            if (next.destination == Destination.Dictionaries) Motion.Push else Motion.Pop
        next.destination == Destination.Settings -> Motion.Push
        destination == Destination.Settings -> Motion.Pop
        destination == Destination.Reader || next.destination == Destination.Reader -> Motion.Book
        // Pagers own tab-to-tab movement; NavigationSurface handles push/pop/book transitions.
        tab != null && next.tab != null && tab != next.tab -> Motion.None
        destination == Destination.Group && next.destination == Destination.Group && libraryDepth != next.libraryDepth ->
            if (libraryDepth > next.libraryDepth) Motion.Pop else Motion.Push
        destination.depth > next.destination.depth -> Motion.Pop
        else -> Motion.Push
    }

    /** Library's screen swaps its own content for Search's, so the whole page must not fade as well. */
    internal fun swapsItself(next: NavTarget): Boolean =
        tab == Tab.Library && next.tab == Tab.Library &&
            (destination == Destination.Search) != (next.destination == Destination.Search)
}

fun navTarget(
    destination: Destination,
    page: SettingsPage? = null,
    depth: Int = 0,
    libraryDepth: Int = 0,
    dictionariesGroup: String? = null,
): NavTarget = NavTarget(
    destination,
    if (destination == Destination.Settings && page != null) SettingsLocation(page, depth) else null,
    libraryDepth,
    dictionariesGroup,
)

internal fun settingsScrollKey(page: SettingsPage, depth: Int): String = "settings:${page.id}:$depth"

internal fun destination(
    tab: Tab, group: Boolean, search: Boolean, stats: Boolean,
    details: Boolean, reader: Boolean, dictionaries: Boolean,
    settings: SettingsPage? = null,
    homeSearch: Boolean = false,
    notesBook: Boolean = false,
    /** The scoped Notes view is the surface shown, over the reader when one is live. */
    notesBookOnTop: Boolean = false,
    /** The dictionary group whose editor is pushed over the Dictionaries screen. */
    dictionariesGroup: String? = null,
    /** A book's statistics page is open: over the statistics screen, Book details or the reader. */
    bookStats: Boolean = false,
): Destination = when {
    dictionariesGroup != null -> Destination.DictionaryGroup
    dictionaries -> Destination.Dictionaries
    settings != null -> Destination.Settings
    // Over whatever opened it: the statistics screen, Book details, or the
    // reader's finish screen; Back closes it and that surface returns.
    bookStats -> Destination.BookStats
    notesBook && notesBookOnTop -> Destination.NotesBook
    reader -> Destination.Reader
    // Open from Book details, or left underneath a reader that has left the screen.
    notesBook -> Destination.NotesBook
    details -> Destination.Details
    stats -> Destination.Stats
    homeSearch -> Destination.HomeSearch
    tab == Tab.Home -> Destination.Home
    tab == Tab.Notes -> Destination.Notes
    search -> Destination.Search
    group -> Destination.Group
    else -> Destination.Library
}

internal const val SHORT_MS = 150
internal const val STANDARD_MS = 220
internal const val LONG_MS = 280

internal enum class Motion(val duration: Int, val offset: Float = 0f) {
    None(0), Book(STANDARD_MS), Push(LONG_MS, .32f), Pop(STANDARD_MS, -.12f)
}

/** Whether horizontal swiping between Home, Library and Notes is enabled on the current view. */
internal fun canSwipeTabs(
    tab: Tab,
    homeSearchActive: Boolean,
    libraryPathNotEmpty: Boolean,
    librarySearchActive: Boolean,
    librarySelectionActive: Boolean,
    modal: Boolean = false,
): Boolean = !modal && when (tab) {
    Tab.Home -> !homeSearchActive
    Tab.Library -> !libraryPathNotEmpty && !librarySearchActive && !librarySelectionActive
    Tab.Notes -> true
}

/** Clamped continuous tab position read from a pager's current page and offset fraction. */
internal fun pagerTabPosition(
    currentPage: Int,
    currentPageOffsetFraction: Float,
    tabCount: Int,
): Float {
    val max = (tabCount - 1).coerceAtLeast(0).toFloat()
    return (currentPage + currentPageOffsetFraction).coerceIn(0f, max)
}

/** Maps a logical tab position to a visual step along the bottom bar in LTR or RTL. */
internal fun tabBarStep(position: Float, tabCount: Int, rtl: Boolean): Float {
    val max = (tabCount - 1).coerceAtLeast(0).toFloat()
    val clamped = position.coerceIn(0f, max)
    return if (rtl) max - clamped else clamped
}

/** Only the selected, settled page takes focus and remains reachable to TalkBack. */
internal fun isPagerIndexActive(page: Int, selectedIndex: Int, settledPage: Int): Boolean =
    page == selectedIndex && page == settledPage

/** Only the selected, settled page takes focus and remains reachable to TalkBack. */
internal fun isPagerPageActive(page: Int, selectedTab: Tab, settledPage: Int): Boolean =
    isPagerIndexActive(page, selectedTab.ordinal, settledPage)

/** Initial syncs and reduced motion jump directly instead of animating across pages. */
internal fun shouldSnapPager(firstSync: Boolean, reduced: Boolean): Boolean = firstSync || reduced

/**
 * Initial syncs, reduced motion, and jumps across more than one page snap directly.
 * Library draws its own slide over such a jump, so the pages in between never show.
 */
internal fun shouldSnapPagerJump(
    firstSync: Boolean,
    reduced: Boolean,
    currentPage: Int,
    targetPage: Int,
): Boolean = firstSync || reduced || abs(targetPage - currentPage) > 1

/**
 * Stops sideways scroll/fling past the ends of a horizontal strip (such as Library's tab chips)
 * from bubbling up to an enclosing pager and switching pages.
 */
internal fun blockHorizontalScrollConnection(): NestedScrollConnection =
    object : NestedScrollConnection {
        override fun onPostScroll(
            consumed: Offset,
            available: Offset,
            source: NestedScrollSource,
        ): Offset = Offset(available.x, 0f)

        override suspend fun onPostFling(
            consumed: Velocity,
            available: Velocity,
        ): Velocity = Velocity(available.x, 0f)
    }

/**
 * Whether an unconsumed horizontal scroll/fling from the inner Library pager should carry on
 * to the outer Home/Library/Notes pager.
 *
 * Only drags that started on the first tab (swiping toward Home) or last tab (swiping toward
 * Notes) hand over, so a fast swipe from an adjacent tab never overshoots past the end.
 */
internal fun shouldHandOverLibrarySwipe(
    startPage: Int,
    lastPage: Int,
    deltaX: Float,
    rtl: Boolean,
): Boolean {
    if (deltaX == 0f || lastPage < 0) return false
    val towardStart = if (rtl) deltaX < 0f else deltaX > 0f
    return if (towardStart) startPage == 0 else startPage == lastPage
}

/**
 * Tracks a single touch gesture on the inner Library pager so unconsumed drags at either end
 * hand over cleanly to the outer pager while drags starting on middle tabs stay contained.
 */
internal class LibrarySwipeHandover(
    private val pageCount: Int,
    private val currentPage: () -> Int,
    private val settledPage: () -> Int,
    private val isScrollInProgress: () -> Boolean,
) {
    private var gestureStartPage: Int? = null
    private var handedOverToOuter: Boolean = false

    val hasActiveGesture: Boolean
        get() = gestureStartPage != null

    val isHandedOver: Boolean
        get() = handedOverToOuter

    fun onGestureStart() {
        gestureStartPage = if (isScrollInProgress()) currentPage() else settledPage()
        handedOverToOuter = false
    }

    fun onGestureEnd() {
        gestureStartPage = null
        handedOverToOuter = false
    }

    /** Returns the horizontal delta to consume (blocking the outer pager). */
    fun onPostScroll(availableX: Float, rtl: Boolean, userInput: Boolean): Float {
        if (availableX == 0f) return 0f
        if (!userInput) return availableX
        val start = gestureStartPage ?: (if (isScrollInProgress()) currentPage() else settledPage()).also {
            gestureStartPage = it
        }
        if (handedOverToOuter || shouldHandOverLibrarySwipe(start, pageCount - 1, availableX, rtl)) {
            handedOverToOuter = true
            return 0f
        }
        return availableX
    }
}

/**
 * Settles the outer Home/Library/Notes pager after a release at a horizontal velocity.
 * Returns false, doing nothing, when that pager is at rest on a page.
 */
internal typealias OuterPagerFling = suspend (velocityX: Float) -> Boolean

/** The enclosing [TabPager]'s fling, for a pager nested in one of its pages. */
internal val LocalOuterPagerFling = staticCompositionLocalOf<OuterPagerFling> { { false } }

/**
 * Nested-scroll bridge connecting [LibrarySwipeHandover] to Compose's gesture pipeline.
 *
 * The release goes to the outer pager in onPreFling because it can't get there later: the inner
 * pager reports no leftover velocity at its ends, and Compose's pager drops the horizontal
 * velocity its children pass up. Without it a short, quick swipe snaps back.
 */
internal fun librarySwipeHandoverConnection(
    handover: LibrarySwipeHandover,
    rtl: Boolean,
    flingOuter: OuterPagerFling,
): NestedScrollConnection = object : NestedScrollConnection {
    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
        if (source == NestedScrollSource.UserInput && available.x != 0f && !handover.hasActiveGesture) {
            handover.onGestureStart()
        }
        return Offset.Zero
    }

    override fun onPostScroll(
        consumed: Offset,
        available: Offset,
        source: NestedScrollSource,
    ): Offset {
        val blocked = handover.onPostScroll(
            availableX = available.x,
            rtl = rtl,
            userInput = source == NestedScrollSource.UserInput,
        )
        return Offset(blocked, 0f)
    }

    override suspend fun onPreFling(available: Velocity): Velocity {
        if (available.x == 0f) return Velocity.Zero
        // Ended first: a touch that interrupts the fling cancels this call.
        handover.onGestureEnd()
        return if (flingOuter(available.x)) Velocity(available.x, 0f) else Velocity.Zero
    }

    override suspend fun onPostFling(
        consumed: Velocity,
        available: Velocity,
    ): Velocity {
        handover.onGestureEnd()
        return Velocity(available.x, 0f)
    }
}

/**
 * Coordinates a model-owned page index with a [HorizontalPager] so programmatic changes
 * (taps, Back, links, process restore) are never overridden by intermediate settled pages,
 * and interrupted user swipes emit nothing.
 */
internal class PagerCoordinator(initialIndex: Int, private val pageCount: Int) {
    var selectedIndex: Int = initialIndex
        private set
    private var pendingTarget: Int? = null

    fun onModelIndex(index: Int, settledPage: Int) {
        selectedIndex = index
        pendingTarget = if (settledPage == index) null else index
    }

    fun onUserDragStart() {
        pendingTarget = null
    }

    /**
     * Returns the new index only when a non-programmatic scroll has settled on a page
     * different from [selectedIndex].
     */
    fun onPagerState(settledPage: Int, isScrollInProgress: Boolean): Int? {
        if (isScrollInProgress) return null
        val target = pendingTarget
        if (target != null) {
            if (settledPage == target) {
                pendingTarget = null
            }
            return null
        }
        if (settledPage !in 0 until pageCount) return null
        return if (settledPage != selectedIndex) {
            selectedIndex = settledPage
            settledPage
        } else {
            null
        }
    }
}

/**
 * Coordinates a model-owned [Tab] with a [HorizontalPager] so programmatic changes
 * (taps, Back, links, process restore) are never overridden by intermediate settled pages,
 * and interrupted user swipes emit nothing.
 */
internal class TabPagerCoordinator(initialTab: Tab) {
    private val coordinator = PagerCoordinator(initialTab.ordinal, Tab.entries.size)

    val selectedTab: Tab
        get() = Tab.entries[coordinator.selectedIndex]

    fun onModelTab(tab: Tab, settledPage: Int) = coordinator.onModelIndex(tab.ordinal, settledPage)

    fun onUserDragStart() = coordinator.onUserDragStart()

    fun onPagerState(settledPage: Int, isScrollInProgress: Boolean): Tab? =
        coordinator.onPagerState(settledPage, isScrollInProgress)?.let(Tab.entries::getOrNull)
}

/**
 * Whether the screen that reads it is the one the user has come to: false for a tab page that is
 * built beside it. What should run once per visit waits for this.
 */
internal val LocalPageShown = compositionLocalOf { true }

/** How long the page in view has to itself, with nothing moving, before each other one is built. */
private const val PAGES_IDLE_MS = 500L

/** How long a pager let go between two pages may take to start its own settling. */
private const val SETTLE_START_MS = 100L

/**
 * What moves a pager and the pages in it. A drag that a pager inside it hands over isn't a scroll
 * to [pager], and nothing scrolls between lifting the finger and the fling that settles the page
 * either.
 */
private class PagerTouch(private val pager: PagerState) {
    private var fingerDown by mutableStateOf(false)

    /** Goes up with each touch, and with each frame of a scroll or fling in a page. */
    private var moves = 0

    private val scrolls = object : NestedScrollConnection {
        override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
            moves++
            return Offset.Zero
        }
    }

    /** Returns once nothing has touched or moved the pager or its pages for [forMs]. */
    suspend fun awaitRest(forMs: Long) {
        do {
            snapshotFlow { free }.first { it }
            val before = moves
            delay(forMs)
        } while (!free || moves != before)
    }

    /** Neither a finger nor a scroll has the pager. */
    val free: Boolean get() = !fingerDown && !pager.isScrollInProgress

    /** The page the pager came to rest on, or null while it can still end up on another. */
    val restingPage: Int?
        get() = pager.currentPage.takeIf { free && !betweenPages }

    /** Less than a pixel is only rounding. */
    val betweenPages: Boolean get() = abs(pager.currentPageOffsetFraction) > 0.001f

    /** Sees every touch in the pager, also those its pages use, and takes none. */
    val modifier = Modifier.nestedScroll(scrolls).pointerInput(this) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            fingerDown = true
            moves++
            try {
                // A cancelled gesture ends with an event that has every finger up.
                do {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                } while (event.changes.any { it.pressed })
            } finally {
                fingerDown = false
            }
        }
    }
}

/** Keeps an offscreen or unsettled pager page out of keyboard focus and TalkBack reach. */
internal fun Modifier.pagerPageActive(active: Boolean): Modifier =
    if (active) {
        this
    } else {
        this.focusProperties {
            canFocus = false
            onEnter = { cancelFocusChange() }
        }.clearAndSetSemantics {
            hideFromAccessibility()
        }
    }

@Composable
internal fun TabPager(
    state: PagerState,
    tab: Tab,
    userScrollEnabled: Boolean,
    onTabSettled: (Tab) -> Unit,
    modifier: Modifier = Modifier,
    pageContent: @Composable (Tab) -> Unit,
) {
    val reduced = LocalReducedMotion.current
    val focusManager = LocalFocusManager.current
    val coordinator = remember(state) {
        TabPagerCoordinator(tab).also { it.onModelTab(tab, state.settledPage) }
    }
    var initialized by remember(state) { mutableStateOf(false) }
    var lastTab by remember(state) { mutableStateOf(tab) }
    val latestOnTabSettled by rememberUpdatedState(onTabSettled)
    val latestTab by rememberUpdatedState(tab)
    val latestReduced by rememberUpdatedState(reduced)
    val touch = remember(state) { PagerTouch(state) }
    fun reportRest() {
        val page = touch.restingPage ?: return
        val next = coordinator.onPagerState(page, isScrollInProgress = false)
        if (next != null && next != latestTab) {
            latestOnTabSettled(next)
        }
    }

    SideEffect {
        if (tab != coordinator.selectedTab) {
            coordinator.onModelTab(tab, state.settledPage)
        }
    }
    LaunchedEffect(state, tab, reduced) {
        val firstSync = !initialized
        initialized = true
        if (!firstSync && lastTab != tab) {
            focusManager.clearFocus()
        }
        lastTab = tab
        coordinator.onModelTab(tab, state.settledPage)
        if (state.currentPage != tab.ordinal || state.currentPageOffsetFraction != 0f) {
            val scrollJob = launch {
                if (shouldSnapPager(firstSync, reduced)) {
                    state.scrollToPage(tab.ordinal)
                } else {
                    state.animateScrollToPage(tab.ordinal, animationSpec = tween(STANDARD_MS))
                }
            }
            scrollJob.join()
            // A touch-stop or nested-scroll drag (e.g. an inner pager) cancels the scroll
            // without emitting DragInteraction.Start on this pager; release pendingTarget.
            if (scrollJob.isCancelled && isActive) {
                coordinator.onUserDragStart()
                reportRest()
            } else {
                // There, even if a finger is down by now: its swipe may choose another tab.
                coordinator.onModelTab(tab, state.settledPage)
            }
        }
    }
    LaunchedEffect(state) {
        launch {
            state.interactionSource.interactions.collect { interaction ->
                if (interaction is DragInteraction.Start) {
                    coordinator.onUserDragStart()
                }
            }
        }
        launch {
            // A drag cut off by a sheet, which turns swiping off, has no fling to settle it.
            snapshotFlow { touch.free && touch.betweenPages }.collect { stopped ->
                if (!stopped) return@collect
                delay(SETTLE_START_MS)
                if (!touch.free || !touch.betweenPages) return@collect
                // Its own job, or a finger that stops it would end the collecting too.
                launch {
                    if (latestReduced) {
                        state.scrollToPage(latestTab.ordinal)
                    } else {
                        state.animateScrollToPage(latestTab.ordinal, animationSpec = tween(STANDARD_MS))
                    }
                }
            }
        }
        snapshotFlow { touch.restingPage }.collect { reportRest() }
    }

    val flingBehavior = if (reduced) {
        PagerDefaults.flingBehavior(state = state, snapAnimationSpec = snap())
    } else {
        PagerDefaults.flingBehavior(state = state)
    }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val flingFromInside: OuterPagerFling = remember(state, flingBehavior, rtl) {
        { velocityX ->
            val displaced = state.currentPageOffsetFraction != 0f
            if (displaced) {
                state.scroll {
                    with(flingBehavior) { performFling(if (rtl) velocityX else -velocityX) }
                }
            }
            displaced
        }
    }

    // All three pages stay built, so a tab change builds none. Not from the start: a start or a
    // return from another screen builds the page in view alone, and the others stay empty until
    // they come into view or, one at a time, until nothing moves.
    val built = remember(state) { mutableStateListOf(*Array(Tab.entries.size) { false }) }
    LaunchedEffect(state) {
        withFrameNanos { }
        while (false in built) {
            touch.awaitRest(PAGES_IDLE_MS)
            val next = built.indexOf(false)
            if (next >= 0) built[next] = true
        }
    }

    HorizontalPager(
        state = state,
        modifier = modifier.fillMaxSize().then(touch.modifier),
        userScrollEnabled = userScrollEnabled,
        beyondViewportPageCount = Tab.entries.lastIndex,
        flingBehavior = flingBehavior,
        key = { Tab.entries[it].name },
    ) { page ->
        val item = Tab.entries[page]
        val active = isPagerPageActive(page, tab, state.settledPage)
        val atOnce by remember(state, page) {
            derivedStateOf {
                fillsAtOnce(
                    page, latestTab.ordinal, state.currentPage, state.targetPage, state.currentPageOffsetFraction,
                    dragging = false, hidden = false,
                )
            }
        }
        if (atOnce) SideEffect { built[page] = true }
        Box(Modifier.fillMaxSize().pagerPageActive(active)) {
            CompositionLocalProvider(
                LocalOuterPagerFling provides flingFromInside,
                LocalPageShown provides active,
            ) {
                if (atOnce || built[page]) pageContent(item)
            }
        }
    }
}

// Android cancels the flow when the finger retreats. Never pop from finally.
internal suspend fun commitBack(events: Flow<Float>, preview: (Float) -> Unit, back: () -> Unit) {
    try {
        events.collect { preview(it) }
        back()
    } finally {
        preview(0f)
    }
}

/**
 * Whether the [NavigationSurface] around the reader is arriving or following a Back gesture. Read it
 * while drawing: it is a snapshot state that changes only when a motion starts or ends.
 */
val LocalSurfaceMoving = staticCompositionLocalOf<() -> Boolean> { { false } }

@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun NavigationSurface(
    target: NavTarget,
    modal: Boolean,
    onBack: () -> Unit,
    content: @Composable (Modifier) -> Unit,
) {
    val reduced = LocalReducedMotion.current
    val direction = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1 else 1
    val preview = remember(target, modal) { mutableFloatStateOf(0f) }
    key(target, modal) {
        PredictiveBackHandler(enabled = !modal && target.destination != Destination.Home) { events ->
            commitBack(events.map { it.progress }, { preview.floatValue = it }, onBack)
        }
    }

    val previous = remember { PreviousSurface(target) }
    val motion = remember(target, reduced) { previous.target.motionTo(target, reduced) }
    // Between tab destinations only the page area moves (push/pop inside a tab). The tab bar stays put.
    val pageOnly = remember(target) { previous.target.tab != null && target.tab != null }
    val swapsItself = remember(target) { previous.target.swapsItself(target) }
    SideEffect {
        previous.target = target
    }
    val progress = remember(target, reduced) { Animatable(if (motion == Motion.None) 1f else 0f) }
    LaunchedEffect(progress) {
        // The old content is still in the page until its half of the swap is over; only then the page slides.
        val wait = if (swapsItself) firstTurnMillis(STANDARD_MS) else 0
        if (progress.value < 1f) progress.animateTo(1f, tween(motion.duration - wait, delayMillis = wait))
    }
    // Both holders start again with a new target, so a motion cut short can't leave this at moving.
    val moving = rememberUpdatedState(
        remember(progress, preview, reduced) {
            derivedStateOf { progress.value < 1f || !reduced && preview.floatValue != 0f }
        },
    )
    val isMoving = remember { { moving.value.value } }
    // The app's root Surface. The screen that was left is gone, so nothing else is behind this one.
    val behind = MaterialTheme.colorScheme.surface
    fun Modifier.travel(entering: Boolean, leaving: Boolean): Modifier {
        fun remaining() = if (entering) 1f - progress.value else 0f
        fun gesture() = if (leaving && !reduced) preview.floatValue else 0f
        return graphicsLayer {
            val slide = remaining().takeUnless { swapsItself && it == 1f } ?: 0f
            translationX = direction * size.width * (motion.offset * slide + .08f * gesture())
        }.fadeOver(behind) { (if (swapsItself) 1f else 1f - remaining()) * (1f - gesture() * .15f) }
    }
    val page = Modifier.travel(entering = pageOnly, leaving = target.tab != null)
    CompositionLocalProvider(LocalSurfaceMoving provides isMoving) {
        Box(Modifier.fillMaxSize().travel(entering = !pageOnly, leaving = target.tab == null)) { content(page) }
    }
}

private class PreviousSurface(var target: NavTarget)

@Composable
internal fun TabBar(
    tab: Tab,
    position: (() -> Float)? = null,
    select: (Tab) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val reduced = LocalReducedMotion.current
    val fallbackPosition = if (position == null) {
        animateFloatAsState(tab.ordinal.toFloat(), tween(if (reduced) 0 else STANDARD_MS))
    } else {
        null
    }
    val fontScale = LocalDensity.current.fontScale
    Column(Modifier.navigationBarsPadding()) {
        HorizontalDivider(color = colors.outlineVariant)
        BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            val compact = maxWidth < 340.dp || fontScale > 1.15f
            val gap = Space.s
            Row(
                Modifier.padding(horizontal = Layout.gutter(maxWidth))
                    .padding(top = Space.s, bottom = Space.s).widthIn(max = 680.dp)
                    .fillMaxWidth().selectableGroup().drawBehind {
                        val pos = position?.invoke() ?: fallbackPosition?.value ?: tab.ordinal.toFloat()
                        val space = gap.toPx()
                        val width = (size.width - 2 * space) / 3
                        val step = tabBarStep(pos, Tab.entries.size, layoutDirection == LayoutDirection.Rtl)
                        // Two-line tabs need their whole height.
                        val inset = if (compact) 0f else Layout.controlInset.toPx()
                        drawRoundRect(
                            colors.primaryContainer, Offset(step * (width + space), inset),
                            Size(width, size.height - 2 * inset), CornerRadius(Layout.controlCorner.toPx()),
                        )
                    },
                horizontalArrangement = Arrangement.spacedBy(gap),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Tab.entries.forEach { item ->
                    val selected = item == tab
                    val tint = if (selected) colors.primary else colors.onSurfaceVariant
                    val icon = when (item) {
                        Tab.Home -> VersoIcons.Home
                        Tab.Library -> VersoIcons.Library
                        Tab.Notes -> VersoIcons.Notes
                    }
                    Box(
                        Modifier.weight(1f).heightIn(min = Layout.touchTarget)
                            .selectable(selected, role = Role.Tab) { select(item) },
                        contentAlignment = Alignment.Center,
                    ) {
                        if (compact) {
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                Icon(icon, null, tint = tint)
                                Text(tr(item.label), color = tint, style = MaterialTheme.typography.labelSmall)
                            }
                        } else {
                            Row(horizontalArrangement = Arrangement.spacedBy(Space.s), verticalAlignment = Alignment.CenterVertically) {
                                Icon(icon, null, tint = tint)
                                Text(tr(item.label), color = tint, style = MaterialTheme.typography.labelMedium)
                            }
                        }
                    }
                }
            }
        }
    }
}
