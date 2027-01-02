package app.versoreader.shared.reader

import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.SelectionAdjust
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.SelectionHandleGeometry
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain

@OptIn(ExperimentalCoroutinesApi::class)
class ReaderSelectionTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun kotlinx.coroutines.test.TestScope.openReader(core: FakeVersoCore, viewModel: ReaderViewModel): FakeReaderSession {
        viewModel.open("book-1", ReaderScreen(width = 400, height = 800, dpi = 160))
        advanceUntilIdle()
        return core.reader.value as FakeReaderSession
    }

    private fun selection(
        text: String = "word",
        page: Int = 0,
        startPage: Int = 0,
        endPage: Int = 0,
        canShorten: Boolean = false,
        canSave: Boolean = true,
    ) = ReaderSelection(
        generation = 1,
        page = page,
        text = text,
        rects = listOf(SelectionRect(x = 40, y = 60, width = 80, height = 24)),
        startVisible = page == startPage,
        endVisible = page == endPage,
        startRtl = false,
        endRtl = false,
        startPosition = "/p/1",
        endPosition = "/p/5",
        startPage = startPage,
        endPage = endPage,
        canShorten = canShorten,
        startHandle = SelectionHandleGeometry(41, 72, 40, 60, above = true, visible = page == startPage, rtl = false),
        endHandle = SelectionHandleGeometry(119, 72, 120, 84, above = false, visible = page == endPage, rtl = false),
        canSave = canSave,
    )

    @Test
    fun holdWithSmallJitterStaysSingleWordLookupWhileDragOpensMenu() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        session.selectionAtStart = selection("mercury")
        advanceUntilIdle()

        // Hold + 4px jitter (within 12dp slop) + lift -> opens lookup card, not menu, and never drags Rust.
        viewModel.startSelection(80, 70)
        advanceUntilIdle()
        viewModel.dragSelection(84, 72)
        assertTrue(session.selectionDrags.isEmpty(), "jitter inside touch slop must not send dragSelection")
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.lookup)
        assertFalse(viewModel.annotations.value.selectionMenu)

        // Hold + drag beyond slop + lift -> closes stale lookup, sends dragSelection, opens passage menu.
        viewModel.startSelection(80, 70)
        advanceUntilIdle()
        assertNull(viewModel.state.value.lookup, "new hold clears previous lookup")
        viewModel.dragSelection(160, 70)
        assertEquals(listOf(160 to 70), session.selectionDrags)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertNull(viewModel.state.value.lookup)
        assertTrue(viewModel.annotations.value.selectionMenu)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun movementAndAdjustmentDismissStaleLookup() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        session.selectionAtStart = selection("gull")
        advanceUntilIdle()

        viewModel.startSelection(80, 70)
        advanceUntilIdle()
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.lookup)

        // Grabbing a handle dismisses the stale lookup immediately.
        viewModel.beginHandleDrag(SelectionHandle.End)
        assertNull(viewModel.state.value.lookup)
        viewModel.endSelectionTouch()
        advanceUntilIdle()

        // Re-open lookup, then adjust selection -> stale lookup clears.
        viewModel.lookupSelection()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.lookup)
        viewModel.adjustSelection(SelectionAdjust.ExtendWord)
        advanceUntilIdle()
        assertNull(viewModel.state.value.lookup)
        assertTrue(viewModel.annotations.value.selectionMenu)
        assertEquals("gull next", viewModel.annotations.value.selection?.text)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun cancelSelectionTouchDropsSelectionAndClearsLookup() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        session.selectionAtStart = selection("anchor")
        advanceUntilIdle()

        viewModel.startSelection(80, 70)
        advanceUntilIdle()
        viewModel.dragSelection(160, 70)
        viewModel.cancelSelectionTouch()
        advanceUntilIdle()

        assertNull(viewModel.annotations.value.selection)
        assertFalse(viewModel.annotations.value.selectionMenu)
        assertNull(viewModel.state.value.lookup)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun selectTextSheetRequestsWordsAndOpensLookupForChosenWord() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        advanceUntilIdle()

        viewModel.openSelectText()
        advanceUntilIdle()
        assertEquals(ReaderSheet.SelectText, viewModel.state.value.sheet)
        assertEquals(listOf("Alpha", "Beta", "Gamma"), viewModel.state.value.pageWords?.words)

        viewModel.selectPageWord(1)
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet)
        assertEquals("Word1", viewModel.annotations.value.selection?.text)
        assertNotNull(viewModel.state.value.lookup)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theCardsAdjustClosesItAndShowsTheStepsOnTheKeptSelection() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        session.showSelection(selection("one two", canShorten = true))
        advanceUntilIdle()
        viewModel.lookupSelection()
        assertNotNull(viewModel.state.value.lookup)
        assertFalse(viewModel.annotations.value.selectionMenu)

        viewModel.openSelectionSteps()
        assertNull(viewModel.state.value.lookup)
        assertEquals("one two", viewModel.annotations.value.selection?.text)
        assertTrue(viewModel.annotations.value.selectionMenu)
        assertFalse(viewModel.state.value.barsVisible, "the steps must not open the controls")

        // A page jump keeps the menu for the next step too.
        viewModel.adjustSelection(SelectionAdjust.ShowStart)
        assertTrue(viewModel.annotations.value.selectionMenu)

        // The menu may move away between two fast taps: the second one, on the page, keeps the selection.
        viewModel.dismissSelection()
        assertNotNull(viewModel.annotations.value.selection)
        advanceUntilIdle()
        viewModel.dismissSelection()
        assertNull(viewModel.annotations.value.selection)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theStepsShownAreTheOnesThatApply() {
        val sentence = SelectionAdjust.SelectSentence
        val start = SelectionAdjust.ShowStart
        val end = SelectionAdjust.ShowEnd
        val next = SelectionAdjust.ContinueNextPage
        assertEquals(listOf(sentence, next), selectionSteps(selection(), pages = 5))
        assertEquals(listOf(sentence), selectionSteps(selection(page = 4, startPage = 4, endPage = 4), pages = 5))
        assertEquals(listOf(start, next), selectionSteps(selection(page = 2, endPage = 2), pages = 5))
        assertEquals(listOf(end), selectionSteps(selection(page = 0, endPage = 2), pages = 5))
        assertEquals(listOf(start, end), selectionSteps(selection(page = 1, endPage = 2), pages = 5))
    }

    @Test
    fun theMenuStaysUntilTheSelectionGoesUnderIt() {
        fun top(from: Float, to: Float, kept: Float? = null, height: Float = 100f) =
            selectionMenuTop(from, to, height, top = 10f, bottom = 800f, gap = 8f, kept = kept)
        // At first below the selection, or above it where there is no room.
        assertEquals(208f, top(100f, 200f))
        assertEquals(592f, top(700f, 780f))
        // It stays while the selection shrinks or grows without reaching it.
        assertEquals(208f, top(100f, 150f, kept = 208f))
        assertEquals(592f, top(700f, 790f, kept = 592f))
        // Reached, it goes above, or as far below as it can.
        assertEquals(192f, top(300f, 420f, kept = 408f))
        assertEquals(700f, top(100f, 230f, kept = 208f))
        // Taller than before, it no longer fits over the selection.
        assertEquals(550f, top(200f, 230f, kept = 90f, height = 250f))
        // Nowhere free: the roomier end at first, then no more moving.
        assertEquals(700f, top(20f, 760f))
        assertEquals(10f, top(20f, 790f, kept = 10f))
    }

    @Test
    fun continuingOntoAnotherPageEndsAsAPassage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        session.selectionAtStart = selection("mercury")
        advanceUntilIdle()

        viewModel.startSelection(80, 70)
        advanceUntilIdle()
        viewModel.continueSelectionPage(forward = true)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertNull(viewModel.state.value.lookup, "a passage isn't looked up as one word")
        assertTrue(viewModel.annotations.value.selectionMenu)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun cancelledHandleDragBringsTheMenuBackWithTheSelection() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        session.showSelection(selection("passage"))
        advanceUntilIdle()

        viewModel.beginHandleDrag(SelectionHandle.End)
        viewModel.cancelSelectionTouch()
        // Rust selects the passage from before the drag again.
        session.showSelection(selection("passage"))
        advanceUntilIdle()
        assertTrue(viewModel.annotations.value.selectionMenu)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun pageWordsLeaveWithTheirPageAndBook() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        openReader(core, viewModel)
        viewModel.openSelectText()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.pageWords)
        viewModel.dismissSheet()
        viewModel.turn(forward = true)
        advanceUntilIdle()
        viewModel.state.value.slide?.let { viewModel.onSlideFinished(it.id) }
        advanceUntilIdle()
        assertNull(viewModel.state.value.pageWords, "another page's words")

        viewModel.openSelectText()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.pageWords)
        viewModel.leave()
        advanceUntilIdle()
        assertNull(viewModel.state.value.pageWords, "another book's words")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun selectTextAsksForWordsAgainAfterARelayout() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openReader(core, viewModel)
        advanceUntilIdle()

        viewModel.openSelectText()
        advanceUntilIdle()
        assertEquals(ReaderSheet.SelectText, viewModel.state.value.sheet)
        assertNotNull(viewModel.state.value.pageWords)

        // A rotation.
        val next = session.layout.value!!.generation + 1
        session.layout.value = session.layout.value!!.copy(generation = next)
        session.page.value = session.pageAt(0)
        advanceUntilIdle()

        assertEquals(ReaderSheet.SelectText, viewModel.state.value.sheet)
        assertNotNull(viewModel.state.value.pageWords)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun copySelectionShowsCopiedNotice() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sharing = FakeSharing()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), sharing)
        val session = openReader(core, viewModel)
        session.showSelection(selection("quoted passage"))
        advanceUntilIdle()

        viewModel.copySelection()
        advanceUntilIdle()
        assertEquals(listOf("quoted passage"), sharing.copied)
        assertEquals(ReaderMessage.Copied, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theCardKeepsItsTextWhenANewLayoutDropsTheSelection() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sharing = FakeSharing()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), sharing)
        val session = openReader(core, viewModel)
        advanceUntilIdle()

        fun rotateUnderTheCard() {
            session.showSelection(selection("“A gull”.").copy(generation = session.layout.value!!.generation))
            advanceUntilIdle()
            viewModel.lookupSelection()
            val next = session.layout.value!!.generation + 1
            session.layout.value = session.layout.value!!.copy(generation = next)
            session.page.value = session.pageAt(0)
            advanceUntilIdle()
            assertNotNull(viewModel.state.value.lookup)
            assertNull(viewModel.annotations.value.selection)
        }

        rotateUnderTheCard()
        viewModel.copySelection()
        assertEquals(listOf("“A gull”."), sharing.copied)
        assertNull(viewModel.state.value.lookup)
        rotateUnderTheCard()
        viewModel.shareSelection()
        assertEquals(listOf("“A gull”."), sharing.shared)
        rotateUnderTheCard()
        viewModel.searchSelection()
        advanceUntilIdle()
        assertEquals(listOf("A gull"), session.searchQueries)
        assertNull(viewModel.state.value.lookup)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun edgeContinuationRespectsRtlHandlesAndPageBounds() {
        val viewport = ReaderViewport(
            left = 0,
            top = 0,
            right = 0,
            bottom = 0,
            screen = ReaderScreen(width = 400, height = 800, dpi = 160),
        )
        // Top/bottom zones.
        assertEquals(-1, edgeContinuationDirection(Offset(200f, 10f), viewport, false, 32f, null, true, true))
        assertEquals(1, edgeContinuationDirection(Offset(200f, 790f), viewport, false, 32f, null, true, true))
        assertEquals(0, edgeContinuationDirection(Offset(200f, 400f), viewport, false, 32f, null, true, true))
        // Leading/trailing LTR vs RTL.
        assertEquals(-1, edgeContinuationDirection(Offset(10f, 400f), viewport, false, 32f, null, true, true))
        assertEquals(1, edgeContinuationDirection(Offset(390f, 400f), viewport, false, 32f, null, true, true))
        assertEquals(1, edgeContinuationDirection(Offset(10f, 400f), viewport, true, 32f, null, true, true))
        assertEquals(-1, edgeContinuationDirection(Offset(390f, 400f), viewport, true, 32f, null, true, true))
        // Handle clamping: Start won't push forward, End won't pull backward.
        assertEquals(0, edgeContinuationDirection(Offset(200f, 790f), viewport, false, 32f, SelectionHandle.Start, true, true))
        assertEquals(0, edgeContinuationDirection(Offset(200f, 10f), viewport, false, 32f, SelectionHandle.End, true, true))
        // Page bounds.
        assertEquals(0, edgeContinuationDirection(Offset(200f, 10f), viewport, false, 32f, null, false, true))
        assertEquals(0, edgeContinuationDirection(Offset(200f, 790f), viewport, false, 32f, null, true, false))
    }

    @Test
    fun selectionHandlesStayReachableAndRespectExclusionRects() {
        val viewport = ReaderViewport(
            left = 10,
            top = 20,
            right = 0,
            bottom = 0,
            screen = ReaderScreen(width = 400, height = 800, dpi = 160),
        )
        val sel = selection("hello")
        val page = app.versoreader.shared.core.ReaderPage(1, 1, 0, 0, 1, 0, 0, "1 / 5", false)
        val exclusions = selectionGestureExclusions(sel, page, viewport, gap = 12f, targetRadius = 24f)
        assertEquals(2, exclusions.size)
        val startCenter = selectionHandleCenter(sel.startHandle, viewport, gap = 12f)
        val endCenter = selectionHandleCenter(sel.endHandle, viewport, gap = 12f)
        assertEquals(SelectionHandle.Start, selectionHandleAt(sel, startCenter + Offset(10f, 0f), viewport, 12f, 24f))
        assertEquals(SelectionHandle.End, selectionHandleAt(sel, endCenter + Offset(0f, 10f), viewport, 12f, 24f))
        assertNull(selectionHandleAt(sel, Offset(300f, 500f), viewport, 12f, 24f))
    }
}
