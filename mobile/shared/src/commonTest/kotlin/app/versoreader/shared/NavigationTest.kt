package app.versoreader.shared

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.unit.Velocity
import app.versoreader.shared.settings.SettingsPage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class NavigationTest {
    @Test
    fun rapidTabChangesRestoreLibraryDepthAndOnlyTheTopSurfaceWins() {
        fun top(tab: Tab, reader: Boolean = false, dictionaries: Boolean = false) =
            destination(tab, group = true, search = true, stats = false, details = false, reader, dictionaries)

        assertEquals(
            listOf(Destination.Search, Destination.Notes, Destination.Home, Destination.Search),
            listOf(Tab.Library, Tab.Notes, Tab.Home, Tab.Library).map { top(it) },
        )
        assertEquals(Destination.Dictionaries, top(Tab.Library, reader = true, dictionaries = true))
        assertEquals(Destination.Reader, top(Tab.Library, reader = true))
        assertEquals(Destination.Home, top(Tab.Library.returnTab(external = true)))
        assertEquals(Destination.Search, top(Tab.Library.returnTab(external = false)))
    }

    @Test
    fun theScopedNotesSitsOverTheReaderWhileItIsOnTopAndUnderItAfterAJump() {
        // Opened from the reader: the scoped view is shown over the live reader.
        assertEquals(
            Destination.NotesBook,
            destination(
                Tab.Home, false, false, false, details = false, reader = true, dictionaries = false,
                notesBook = true, notesBookOnTop = true,
            ),
        )
        // A jump raised the reader over it; the scoped view stays open underneath.
        assertEquals(
            Destination.Reader,
            destination(
                Tab.Home, false, false, false, details = false, reader = true, dictionaries = false,
                notesBook = true, notesBookOnTop = false,
            ),
        )
        // Back out of the reader: the scoped view comes back.
        assertEquals(
            Destination.NotesBook,
            destination(
                Tab.Home, false, false, false, details = false, reader = false, dictionaries = false,
                notesBook = true, notesBookOnTop = false,
            ),
        )
        // Opened from Book details: it sits over the details screen.
        assertEquals(
            Destination.NotesBook,
            destination(
                Tab.Home, false, false, false, details = true, reader = false, dictionaries = false,
                notesBook = true, notesBookOnTop = true,
            ),
        )
    }

    @Test
    fun aBookStatisticsPageSitsOverTheStatisticsScreenDetailsAndTheReader() {
        // Opened from the statistics screen, Book details or the reader's
        // finish screen, the page is what shows; Back pops it and the surface
        // underneath returns.
        val bookPage = { stats: Boolean, details: Boolean, reader: Boolean ->
            destination(
                tab = Tab.Home, group = false, search = false, stats = stats,
                details = details, reader = reader, dictionaries = false, bookStats = true,
            )
        }
        assertEquals(Destination.BookStats, bookPage(true, false, false))
        assertEquals(Destination.BookStats, bookPage(false, true, false))
        assertEquals(Destination.BookStats, bookPage(false, false, true))
        assertEquals(
            Destination.Stats,
            destination(Tab.Home, false, false, stats = true, details = false, reader = false, dictionaries = false),
        )
        assertEquals(
            Destination.Details,
            destination(Tab.Home, false, false, stats = false, details = true, reader = false, dictionaries = false),
        )

        val stats = navTarget(Destination.Stats)
        val page = navTarget(Destination.BookStats)
        assertEquals(Motion.Push, stats.motionTo(page, reduced = false))
        assertEquals(Motion.Pop, page.motionTo(stats, reduced = false))
        assertEquals(Motion.None, stats.motionTo(page, reduced = true))

        // An open day sheet waits under the reader, for Read again from it.
        assertEquals(setOf(Destination.Stats, Destination.BookStats), Destination.entries.filter { it.showsStatsDays }.toSet())
    }

    @Test
    fun homeSearchSitsOverHomeWhileLibrarySearchStaysOnLibrary() {
        assertEquals(
            Destination.HomeSearch,
            destination(Tab.Home, false, false, false, false, false, false, homeSearch = true),
        )
        assertEquals(Tab.Home, Destination.HomeSearch.tab)
        assertEquals(Tab.Library, Destination.Search.tab)
        val home = navTarget(Destination.Home)
        val search = navTarget(Destination.HomeSearch)
        assertEquals(Motion.Push, home.motionTo(search, reduced = false))
        assertEquals(Motion.Pop, search.motionTo(home, reduced = false))
    }

    @Test
    fun backOnlyCommitsOnCompletionAndCancellationResetsThePreview() = runTest {
        var pops = 0
        val frames = mutableListOf<Float>()
        assertFailsWith<CancellationException> {
            commitBack(flow { emit(.7f); throw CancellationException() }, frames::add) { pops++ }
        }
        assertEquals(listOf(.7f, 0f), frames)
        assertEquals(0, pops)
        commitBack(flowOf(.5f, 1f), frames::add) { pops++ }
        assertEquals(1, pops)
    }

    @Test
    fun settingsPagesSitOverHomeAndTheReaderAndDictionariesSitOverSettings() {
        fun top(reader: Boolean = false, dictionaries: Boolean = false, settings: SettingsPage? = null, depth: Int = 0) =
            navTarget(
                destination(
                    Tab.Home, group = true, search = true, stats = false, details = false,
                    reader = reader, dictionaries = dictionaries, settings = settings,
                ),
                settings, depth,
            )

        assertEquals(
            Destination.Settings,
            destination(Tab.Home, false, false, false, false, false, false, SettingsPage.Root),
        )
        assertEquals(Destination.Settings, top(settings = SettingsPage.Root, depth = 1).destination)
        assertEquals(SettingsPage.Root, top(settings = SettingsPage.Root, depth = 1).page)
        assertEquals(Destination.Settings, top(reader = true, settings = SettingsPage.Text, depth = 3).destination)
        assertEquals(SettingsPage.Text, top(reader = true, settings = SettingsPage.Text, depth = 3).page)
        assertEquals(Destination.Dictionaries, top(dictionaries = true, settings = SettingsPage.Root, depth = 1).destination)

        val home = navTarget(Destination.Home)
        val root = navTarget(Destination.Settings, SettingsPage.Root, depth = 1)
        val reading = navTarget(Destination.Settings, SettingsPage.Reading, depth = 2)
        val text = navTarget(Destination.Settings, SettingsPage.Text, depth = 3)
        val reader = navTarget(Destination.Reader)
        val dictionaries = navTarget(Destination.Dictionaries)
        val path = listOf(
            home, root, reading, text, reading, reader, reading, reader, home,
            root, dictionaries, root,
        )
        assertEquals(
            listOf(
                Motion.Push, Motion.Push, Motion.Push, Motion.Pop, Motion.Pop, Motion.Push,
                Motion.Pop, Motion.Book, Motion.Push, Motion.Push, Motion.Pop,
            ),
            path.zipWithNext { a, b -> a.motionTo(b, reduced = false) },
        )
    }

    @Test
    fun motionFollowsDepthPagersOwnTabsAndReducedMotionSuppressesEveryDirection() {
        val path = listOf(
            Destination.Home, Destination.Search, Destination.Details, Destination.Reader,
            Destination.Dictionaries, Destination.Reader, Destination.Library, Destination.Library,
        ).map(::navTarget)
        assertEquals(
            listOf(Motion.None, Motion.Push, Motion.Book, Motion.Push, Motion.Pop, Motion.Book, Motion.None),
            path.zipWithNext { a, b -> a.motionTo(b, reduced = false) },
        )
        assertEquals(Motion.None, navTarget(Destination.Home).motionTo(navTarget(Destination.Library), reduced = false))
        assertEquals(Motion.None, navTarget(Destination.Library).motionTo(navTarget(Destination.Notes), reduced = false))
        path.zipWithNext().forEach { (a, b) -> assertEquals(Motion.None, a.motionTo(b, reduced = true)) }
        assertTrue(shouldSnapPager(firstSync = true, reduced = false))
        assertTrue(shouldSnapPager(firstSync = false, reduced = true))
        assertFalse(shouldSnapPager(firstSync = false, reduced = false))
    }

    @Test
    fun dictionariesReturnToWhereTheyWereOpenedAndTheirGroupEditorPopsBack() {
        fun top(reader: Boolean = false, dictionaries: Boolean = false, group: String? = null, settings: SettingsPage? = null) =
            destination(Tab.Home, false, false, false, false, reader, dictionaries, settings, dictionariesGroup = group)

        // Opened from the reader: Back shows the reader again.
        assertEquals(Destination.Dictionaries, top(reader = true, dictionaries = true))
        assertEquals(Destination.Reader, top(reader = true, dictionaries = false))
        // Opened from Settings: Back returns to the same page.
        assertEquals(Destination.Dictionaries, top(dictionaries = true, settings = SettingsPage.Root))
        assertEquals(Destination.Settings, top(dictionaries = false, settings = SettingsPage.Root))
        // Opened from Home: Back returns Home.
        assertEquals(Destination.Home, top(dictionaries = false))
        // A group's editor sits over the Dictionaries screen.
        assertEquals(Destination.DictionaryGroup, top(dictionaries = true, group = "at-sea"))

        val list = navTarget(Destination.Dictionaries)
        val editor = navTarget(Destination.DictionaryGroup, dictionariesGroup = "at-sea")
        val settings = navTarget(Destination.Settings, SettingsPage.Root, depth = 1)
        val reader = navTarget(Destination.Reader)
        assertEquals(Motion.Push, list.motionTo(editor, reduced = false))
        assertEquals(Motion.Pop, editor.motionTo(list, reduced = false))
        assertEquals(Motion.Pop, editor.motionTo(settings, reduced = false))
        assertEquals(Motion.Pop, editor.motionTo(reader, reduced = false))
        assertEquals(Motion.Push, reader.motionTo(list, reduced = false))
        assertEquals(Motion.Push, settings.motionTo(list, reduced = false))
        assertEquals(Motion.Pop, list.motionTo(settings, reduced = false))
    }

    @Test
    fun eachLibraryPathLevelSlidesDirectionally() {
        val root = navTarget(Destination.Library)
        val one = navTarget(Destination.Group, libraryDepth = 1)
        val two = navTarget(Destination.Group, libraryDepth = 2)
        assertEquals(
            listOf(Motion.Push, Motion.Push, Motion.Pop, Motion.Pop),
            listOf(root, one, two, one, root).zipWithNext { a, b -> a.motionTo(b, reduced = false) },
        )
    }

    @Test
    fun onlySearchOverLibrarySwapsItself() {
        val (library, group, search) = listOf(Destination.Library, Destination.Group, Destination.Search).map(::navTarget)
        for (under in listOf(library, group)) {
            assertTrue(under.swapsItself(search))
            assertTrue(search.swapsItself(under))
        }
        val others = listOf(
            library to group, search to search, search to navTarget(Destination.Details),
            navTarget(Destination.Home) to navTarget(Destination.HomeSearch), navTarget(Destination.Home) to search,
        )
        for ((a, b) in others) assertFalse(a.swapsItself(b), "$a to $b")
    }

    @Test
    fun interruptedSwipeHasNoSideEffectsAndSettledSwipeReportsOnce() {
        val coordinator = TabPagerCoordinator(Tab.Home)
        coordinator.onUserDragStart()
        assertNull(coordinator.onPagerState(settledPage = 0, isScrollInProgress = true))
        assertNull(coordinator.onPagerState(settledPage = 0, isScrollInProgress = false))
        assertEquals(Tab.Home, coordinator.selectedTab)

        coordinator.onUserDragStart()
        assertNull(coordinator.onPagerState(settledPage = 0, isScrollInProgress = true))
        assertEquals(Tab.Library, coordinator.onPagerState(settledPage = 1, isScrollInProgress = false))
        assertNull(coordinator.onPagerState(settledPage = 1, isScrollInProgress = false))
        assertEquals(Tab.Library, coordinator.selectedTab)

        coordinator.onModelTab(Tab.Library, settledPage = 1)
        coordinator.onUserDragStart()
        assertNull(coordinator.onPagerState(settledPage = 1, isScrollInProgress = true))
        assertNull(coordinator.onPagerState(settledPage = 1, isScrollInProgress = false))
        assertEquals(Tab.Library, coordinator.selectedTab)
    }

    @Test
    fun rapidTapsStayWithTheModelAndUserDragInterruptsProgrammaticScroll() {
        val coordinator = TabPagerCoordinator(Tab.Home)
        coordinator.onModelTab(Tab.Notes, settledPage = 0)
        coordinator.onModelTab(Tab.Library, settledPage = 0)
        assertNull(coordinator.onPagerState(settledPage = 2, isScrollInProgress = false))
        assertEquals(Tab.Library, coordinator.selectedTab)
        assertNull(coordinator.onPagerState(settledPage = 1, isScrollInProgress = false))

        coordinator.onModelTab(Tab.Notes, settledPage = 1)
        coordinator.onModelTab(Tab.Home, settledPage = 1)
        assertNull(coordinator.onPagerState(settledPage = 2, isScrollInProgress = false))
        assertNull(coordinator.onPagerState(settledPage = 0, isScrollInProgress = false))
        assertEquals(Tab.Home, coordinator.selectedTab)

        coordinator.onModelTab(Tab.Notes, settledPage = 0)
        coordinator.onUserDragStart()
        assertEquals(Tab.Home, coordinator.onPagerState(settledPage = 0, isScrollInProgress = false))
        assertEquals(Tab.Home, coordinator.selectedTab)
    }

    @Test
    fun processRestoreNeverLetsAStalePagerOverrideTheModelTab() {
        val restored = TabPagerCoordinator(Tab.Notes).apply {
            onModelTab(Tab.Notes, settledPage = 0)
        }
        assertNull(restored.onPagerState(settledPage = 0, isScrollInProgress = false))
        assertEquals(Tab.Notes, restored.selectedTab)
        assertNull(restored.onPagerState(settledPage = 2, isScrollInProgress = false))
        assertEquals(Tab.Notes, restored.selectedTab)

        restored.onUserDragStart()
        assertEquals(Tab.Library, restored.onPagerState(settledPage = 1, isScrollInProgress = false))
    }

    @Test
    fun swipingIsDisabledInGroupsSearchSelectionAndModals() {
        assertTrue(canSwipeTabs(Tab.Home, false, false, false, false))
        assertFalse(canSwipeTabs(Tab.Home, homeSearchActive = true, false, false, false))
        assertFalse(canSwipeTabs(Tab.Home, false, false, false, false, modal = true))

        assertTrue(canSwipeTabs(Tab.Library, false, false, false, false))
        assertFalse(canSwipeTabs(Tab.Library, false, libraryPathNotEmpty = true, false, false))
        assertFalse(canSwipeTabs(Tab.Library, false, false, librarySearchActive = true, false))
        assertFalse(canSwipeTabs(Tab.Library, false, false, false, librarySelectionActive = true))
        assertFalse(canSwipeTabs(Tab.Library, false, false, false, false, modal = true))

        assertTrue(canSwipeTabs(Tab.Notes, false, false, false, false))
        assertFalse(canSwipeTabs(Tab.Notes, false, false, false, false, modal = true))
    }

    @Test
    fun tabIndicatorFollowsFingerInLtrAndRtlAndClampsToEnds() {
        assertEquals(0f, pagerTabPosition(0, -0.3f, 3))
        assertEquals(0.4f, pagerTabPosition(0, 0.4f, 3), 1e-4f)
        assertEquals(2f, pagerTabPosition(2, 0.5f, 3))

        assertEquals(0f, tabBarStep(0f, 3, rtl = false))
        assertEquals(0.4f, tabBarStep(0.4f, 3, rtl = false), 1e-4f)
        assertEquals(2f, tabBarStep(2f, 3, rtl = false))

        assertEquals(2f, tabBarStep(0f, 3, rtl = true))
        assertEquals(1.6f, tabBarStep(0.4f, 3, rtl = true), 1e-4f)
        assertEquals(1f, tabBarStep(1f, 3, rtl = true))
        assertEquals(0f, tabBarStep(2f, 3, rtl = true))
        assertEquals(2f, tabBarStep(-0.5f, 3, rtl = true))
        assertEquals(0f, tabBarStep(2.5f, 3, rtl = true))
    }

    @Test
    fun onlyTheSelectedSettledPageIsActiveForFocusAndTalkBack() {
        assertTrue(isPagerPageActive(0, Tab.Home, settledPage = 0))
        assertFalse(isPagerPageActive(1, Tab.Home, settledPage = 0))
        assertFalse(isPagerPageActive(2, Tab.Home, settledPage = 0))

        // While animating to Notes, neither the outgoing nor incoming page takes focus.
        assertFalse(isPagerPageActive(0, Tab.Notes, settledPage = 0))
        assertFalse(isPagerPageActive(1, Tab.Notes, settledPage = 0))
        assertFalse(isPagerPageActive(2, Tab.Notes, settledPage = 0))

        // Once settled on Notes, only Notes is active.
        assertFalse(isPagerPageActive(0, Tab.Notes, settledPage = 2))
        assertFalse(isPagerPageActive(1, Tab.Notes, settledPage = 2))
        assertTrue(isPagerPageActive(2, Tab.Notes, settledPage = 2))
    }

    @Test
    fun libraryPagerHandsOverOnlyAtFirstAndLastEndsInLtrAndRtl() = runTest {
        var current = 0
        var settled = 0
        var scrolling = false
        val handover = LibrarySwipeHandover(
            pageCount = 7,
            currentPage = { current },
            settledPage = { settled },
            isScrollInProgress = { scrolling },
        )
        var outerDisplaced = false
        val outerFlings = mutableListOf<Float>()
        val flingOuter: OuterPagerFling = { velocityX ->
            if (outerDisplaced) outerFlings += velocityX
            outerDisplaced
        }
        val ltr = librarySwipeHandoverConnection(handover, rtl = false, flingOuter)
        val rtl = librarySwipeHandoverConnection(handover, rtl = true, flingOuter)

        // A release goes to the outer pager when the drag moved it, and otherwise stays inside.
        suspend fun NestedScrollConnection.release(velocityX: Float, outerMoved: Boolean) {
            outerDisplaced = outerMoved
            outerFlings.clear()
            val velocity = Velocity(velocityX, 0f)
            assertEquals(if (outerMoved) velocity else Velocity.Zero, onPreFling(velocity))
            assertEquals(if (outerMoved) listOf(velocityX) else emptyList(), outerFlings)
            assertFalse(handover.hasActiveGesture)
            assertFalse(handover.isHandedOver)
            assertEquals(velocity, onPostFling(Velocity.Zero, velocity))
        }

        // LTR: at first tab (0), dragging right hands over to Home and fling follows.
        assertEquals(Offset.Zero, ltr.onPreScroll(Offset(18f, 0f), NestedScrollSource.UserInput))
        assertEquals(Offset.Zero, ltr.onPostScroll(Offset.Zero, Offset(18f, 0f), NestedScrollSource.UserInput))
        ltr.release(900f, outerMoved = true)

        // LTR: at last tab (6), dragging left hands over to Notes and fling follows.
        current = 6
        settled = 6
        assertEquals(Offset.Zero, ltr.onPreScroll(Offset(-20f, 0f), NestedScrollSource.UserInput))
        assertEquals(Offset.Zero, ltr.onPostScroll(Offset.Zero, Offset(-20f, 0f), NestedScrollSource.UserInput))
        ltr.release(-1100f, outerMoved = true)

        // LTR: fast swipe from Folders (1) into All Books (0) never overshoots into Home.
        current = 1
        settled = 1
        assertEquals(Offset.Zero, ltr.onPreScroll(Offset(30f, 0f), NestedScrollSource.UserInput))
        current = 0
        scrolling = true
        assertEquals(Offset(24f, 0f), ltr.onPostScroll(Offset(6f, 0f), Offset(24f, 0f), NestedScrollSource.UserInput))
        ltr.release(800f, outerMoved = false)
        scrolling = false

        // LTR: fast swipe from Status (5) into Collections (6) never overshoots into Notes.
        current = 5
        settled = 5
        assertEquals(Offset.Zero, ltr.onPreScroll(Offset(-30f, 0f), NestedScrollSource.UserInput))
        current = 6
        scrolling = true
        assertEquals(Offset(-18f, 0f), ltr.onPostScroll(Offset(-12f, 0f), Offset(-18f, 0f), NestedScrollSource.UserInput))
        ltr.release(-700f, outerMoved = false)
        scrolling = false

        // RTL: first tab (0) hands over on negative X (toward Home), last tab (6) on positive X (toward Notes).
        current = 0
        settled = 0
        assertEquals(Offset.Zero, rtl.onPreScroll(Offset(-15f, 0f), NestedScrollSource.UserInput))
        assertEquals(Offset.Zero, rtl.onPostScroll(Offset.Zero, Offset(-15f, 0f), NestedScrollSource.UserInput))
        rtl.release(-600f, outerMoved = true)

        current = 6
        settled = 6
        assertEquals(Offset.Zero, rtl.onPreScroll(Offset(15f, 0f), NestedScrollSource.UserInput))
        assertEquals(Offset.Zero, rtl.onPostScroll(Offset.Zero, Offset(15f, 0f), NestedScrollSource.UserInput))
        rtl.release(600f, outerMoved = true)

        // RTL: swipe from adjacent tab (1) never overshoots into Home.
        current = 1
        settled = 1
        assertEquals(Offset.Zero, rtl.onPreScroll(Offset(-25f, 0f), NestedScrollSource.UserInput))
        current = 0
        assertEquals(Offset(-25f, 0f), rtl.onPostScroll(Offset.Zero, Offset(-25f, 0f), NestedScrollSource.UserInput))
        rtl.release(-500f, outerMoved = false)

        // Non-user-input (animation/side effect) never hands over even at an end.
        current = 0
        settled = 0
        assertEquals(Offset(12f, 0f), ltr.onPostScroll(Offset.Zero, Offset(12f, 0f), NestedScrollSource.SideEffect))
    }

    @Test
    fun libraryTabRowSidewaysScrollNeverBubblesToChangePage() = runTest {
        val blocker = blockHorizontalScrollConnection()
        assertEquals(
            Offset(42f, 0f),
            blocker.onPostScroll(Offset.Zero, Offset(42f, 15f), NestedScrollSource.UserInput),
        )
        assertEquals(
            Offset(-38f, 0f),
            blocker.onPostScroll(Offset(-5f, 0f), Offset(-38f, -10f), NestedScrollSource.UserInput),
        )
        assertEquals(
            Velocity(1200f, 0f),
            blocker.onPostFling(Velocity.Zero, Velocity(1200f, 300f)),
        )
        assertEquals(
            Velocity(-950f, 0f),
            blocker.onPostFling(Velocity.Zero, Velocity(-950f, -200f)),
        )
    }

    @Test
    fun distantLibraryTabsJumpWhileAdjacentTabsAnimate() {
        assertFalse(shouldSnapPagerJump(firstSync = false, reduced = false, currentPage = 0, targetPage = 1))
        assertFalse(shouldSnapPagerJump(firstSync = false, reduced = false, currentPage = 3, targetPage = 2))
        assertTrue(shouldSnapPagerJump(firstSync = false, reduced = false, currentPage = 0, targetPage = 2))
        assertTrue(shouldSnapPagerJump(firstSync = false, reduced = false, currentPage = 6, targetPage = 1))
        assertTrue(shouldSnapPagerJump(firstSync = true, reduced = false, currentPage = 0, targetPage = 1))
        assertTrue(shouldSnapPagerJump(firstSync = false, reduced = true, currentPage = 0, targetPage = 1))
    }

    @Test
    fun pagerCoordinatorHandlesMultiTabJumpsAndInterruptedSwipes() {
        val coordinator = PagerCoordinator(initialIndex = 0, pageCount = 7)
        coordinator.onModelIndex(index = 5, settledPage = 0)
        assertNull(coordinator.onPagerState(settledPage = 2, isScrollInProgress = false))
        assertEquals(5, coordinator.selectedIndex)
        assertNull(coordinator.onPagerState(settledPage = 5, isScrollInProgress = false))

        coordinator.onUserDragStart()
        assertNull(coordinator.onPagerState(settledPage = 5, isScrollInProgress = true))
        assertEquals(4, coordinator.onPagerState(settledPage = 4, isScrollInProgress = false))
        assertEquals(4, coordinator.selectedIndex)
    }
}
