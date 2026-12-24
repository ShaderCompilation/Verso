package app.versoreader.shared.reader

import androidx.compose.animation.core.exponentialDecay
import androidx.compose.runtime.MonotonicFrameClock
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.FixedArea
import app.versoreader.shared.core.FixedAreaPage
import app.versoreader.shared.core.FixedLayout
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.FixedViewport
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.math.roundToInt
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain

@OptIn(ExperimentalCoroutinesApi::class)
class ReaderContinuousTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() = Dispatchers.setMain(dispatcher)

    @AfterTest
    fun tearDown() = Dispatchers.resetMain()

    /** Pages 2..4, 1000 px apart; page 3 is wider than the 400 px view and drawn from its 50th px. */
    private fun area(id: Long, generation: Long = 1, zoomId: Long = 0) = FixedArea(
        id = id,
        generation = generation,
        zoomId = zoomId,
        width = 500,
        height = 1600,
        viewLeft = 0,
        viewTop = 40,
        viewWidth = 400,
        viewHeight = 720,
        marginColor = 0xFFFFFFFF,
        gapColor = 0xFFECECEC,
        bookPages = 9,
        pages = (2..4).map { page ->
            val wide = page == 3
            FixedAreaPage(
                page = page,
                top = (page - 3) * 1000f + 200f,
                slotHeight = 1000f,
                width = if (wide) 800f else 300f,
                height = 988f,
                travelX = if (wide) 400f else 0f,
                drawnX = if (wide) 50 else 0,
                drawnTop = 0,
                drawnWidth = if (wide) 500 else 300,
                drawnHeight = 100,
            )
        },
    )

    /** A whole book of five narrow pages, all of it drawn. */
    private fun book(id: Long, generation: Long) = area(id, generation).copy(
        bookPages = 5,
        pages = (0..4).map {
            val top = it * 1000
            FixedAreaPage(
                page = it, top = top.toFloat(), slotHeight = 1000f, width = 300f, height = 988f, travelX = 0f,
                drawnX = 0, drawnTop = top, drawnWidth = 300, drawnHeight = 988,
            )
        },
    )

    private fun viewport(
        page: Int,
        panX: Float = 0f,
        panY: Float = 0f,
        generation: Long = 1,
        zoomId: Long = 0,
        placeId: Long = 1,
    ) =
        FixedViewport(
            generation = generation, page = page, baseScale = 1f, scale = 1f, pageWidth = 400f, pageHeight = 988f,
            travelX = 0f, travelY = 1000f, panX = panX, panY = panY, cols = 1, rows = 2, viewIndex = 0, viewCount = 2,
            zoom = 100, canFitWidth = false, drawX = 0, drawY = 0, drawWidth = 400, drawHeight = 720,
            continuous = true, zoomId = zoomId, placeId = placeId,
        )

    /** Opens a book in Continuous, with nothing drawn yet. */
    private fun TestScope.open(viewModel: ReaderViewModel, core: FakeVersoCore): Pair<FakeReaderSession, Long> {
        viewModel.open("pdf-book", ReaderScreen(400, 800, 160))
        advanceUntilIdle()
        val session = assertNotNull(core.reader.value as? FakeReaderSession)
        val generation = assertNotNull(session.layout.value).generation + 1
        session.layout.value = session.layout.value?.copy(
            generation = generation,
            fixed = true,
            fixedView = FixedPageView(layout = FixedLayout.Continuous),
        )
        session.page.value = assertNotNull(session.page.value).copy(generation = generation, page = 3)
        return session to generation
    }

    /** Frames every 16 ms, each drawing what the one before it left. */
    private fun TestScope.frames(viewModel: ReaderViewModel) = object : MonotonicFrameClock {
        override suspend fun <R> withFrameNanos(onFrame: (Long) -> R): R {
            delay(16)
            viewModel.fixedPlace.shown?.let(viewModel::onFixedFrame)
            return onFrame(testScheduler.currentTime * 1_000_000)
        }
    }

    @Test
    fun aPlaceMovesTheDrawnAreaAndNeverAnOldOne() {
        val area = area(1)
        val place = assertNotNull(area.placeOf(viewport(3, panX = 0.25f, panY = 0.5f), null))
        assertEquals(700, place.row)
        val (narrow, wide) = area.pages
        assertEquals(50, place.left(narrow))
        assertEquals(-50, place.left(wide))
        // Another page of the same area, above the row the bitmap starts at.
        assertEquals(-300, area.placeOf(viewport(2, panY = 0.5f), null)?.row)
        assertNull(area.placeOf(viewport(6), null))
        assertNull(area.placeOf(viewport(3, generation = 2), null))
        assertNull(area.placeOf(viewport(3, zoomId = 1), null))

        // A search mark lies on its page, cut where the view ends.
        val mark = SearchHitMark(
            searchId = 1, index = 0, generation = 1, page = 3, part = 0,
            rects = listOf(SelectionRect(1000, 6000, 1000, 100), SelectionRect(1000, 0, 1000, 100)), ofPage = true,
        )
        val screen = ReaderViewport(ReaderScreen(400, 800, 160), top = 10)
        val rect = markRects(mark, place, screen).single()
        assertEquals(listOf(0, 143, 60, 153), listOf(rect.left, rect.top, rect.right, rect.bottom).map { it.roundToInt() })
        assertEquals(emptyList(), markRects(mark.copy(page = 7), place, screen))
        // The search bar folds for where the page is scrolled to, not for where the match is on it.
        assertFalse(matchUnderBar(matchOnScreen(mark, place, screen), barTop = 640))
        assertTrue(matchUnderBar(matchOnScreen(mark, place.copy(panY = 0f), screen), barTop = 640))
    }

    @Test
    fun aPlaceGoesOnPastWhatIsDrawnAndKnown() {
        val moves = mutableListOf<Int>()
        val place = ContinuousPlace(
            object : ContinuousPlaceListener {
                override fun moved(place: FixedPlaceImage, placeId: Long, dx: Float, dy: Float) {
                    moves += place.page
                }
                override fun rested() = Unit
                override fun pulledPastEnd() = Unit
            },
        )
        place.onViewport(viewport(3, panY = 0.5f))
        assertTrue(place.show(area(1), null))
        place.grab()
        // Two pages past the last one known, which are taken to be like it.
        place.drag(0f, 3000f, 80f)
        assertEquals(6 to 0.5f, place.shown?.let { it.page to it.panY })
        assertEquals(false, place.shown?.drawn)
        assertEquals(listOf(6, 7), place.shown?.visible()?.map { it.page })
        // An area of where it was before doesn't take it back; the book's ends stop it.
        assertFalse(place.show(area(2), null))
        place.drag(0f, 9000f, 80f)
        assertEquals(8, place.shown?.page)
        assertEquals(true, place.shown?.atEnd)
        place.drag(0f, -20_000f, 80f)
        assertEquals(0 to 0f, place.shown?.let { it.page to it.panY })
        assertEquals(listOf(6, 8, 0), moves)

        // Rust's word on this place is an echo; only a new one counts.
        place.onViewport(viewport(3, panY = 0.1f))
        assertEquals(0, place.shown?.page)
        place.onViewport(viewport(3, panY = 0.1f, placeId = 2))
        assertEquals(3 to 0.1f, place.shown?.let { it.page to it.panY })
    }

    @Test
    fun aFlingIsSavedWhereItRestsAndWhereTheReaderLeavesIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val (session, generation) = open(viewModel, core)
        session.emit(ReaderEvent.FixedViewport(viewport(0, generation = generation)))
        session.emit(ReaderEvent.FixedArea(book(1, generation)))
        advanceUntilIdle()
        val place = viewModel.fixedPlace
        fun shown() = place.shown?.let { Triple(1L, it.page, it.panY) }
        // With animations off, a fling still goes on instead of jumping to its end.
        val noMotion = object : MotionDurationScale {
            override val scaleFactor = 0f
        }
        fun fling(velocity: Float = 5000f) =
            launch(frames(viewModel) + noMotion) { place.fling(Offset(0f, velocity), exponentialDecay()) }

        assertFalse(place.grab())
        place.drag(0f, 100f, 80f)
        val first = fling()
        advanceTimeBy(1000)
        assertEquals(emptyList(), session.presentedPlaces, "nothing is saved on every frame")
        advanceTimeBy(1100)
        assertEquals(listOf(false), session.presentedSettled, "but now and then")
        first.join()
        viewModel.onFixedFrame(assertNotNull(place.shown))
        advanceUntilIdle()
        assertEquals(shown() to true, session.presentedPlaces.last() to session.presentedSettled.last())
        assertEquals(1, session.presentedPlaces.last().second, "it went on by itself")

        // A touch stops the next one, and leaving the one after it.
        val second = fling()
        advanceTimeBy(200)
        val caught = shown()
        assertTrue(place.grab())
        second.join()
        assertEquals(caught, shown())
        place.release()
        assertTrue(place.atRest)

        // So does a sheet over the page.
        val covered = fling(-5000f)
        advanceTimeBy(200)
        assertFalse(place.atRest)
        viewModel.openContents()
        val under = shown()
        covered.join()
        assertEquals(under, shown())
        assertTrue(place.atRest)
        viewModel.dismissSheet()

        val third = fling()
        advanceTimeBy(200)
        viewModel.onFixedFrame(assertNotNull(place.shown))
        val left = shown()
        viewModel.leave()
        advanceUntilIdle()
        assertTrue(third.isCompleted)
        assertEquals(left, session.presentedPlaces.last())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun onlyAPullFromRestAtTheEndGoesPastIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val (session, generation) = open(viewModel, core)
        session.emit(ReaderEvent.FixedViewport(viewport(3, generation = generation)))
        session.emit(ReaderEvent.FixedArea(book(1, generation)))
        advanceUntilIdle()
        val place = viewModel.fixedPlace
        fun pull(vararg moves: Float): Int {
            place.grab()
            moves.forEach { place.drag(0f, it, 80f) }
            place.release()
            return session.pullsPastEnd
        }
        assertEquals(0, pull(2000f, 500f), "the drag that reaches the end")
        assertEquals(true, place.shown?.atEnd)
        assertEquals(0, pull(50f))
        assertEquals(0, pull(50f), "two short ones don't add up")
        assertEquals(0, pull(-10f, 500f), "nor one that first went back")
        // One that catches a fling at the end isn't from rest.
        pull(-1500f)
        val fling = launch(frames(viewModel)) { place.fling(Offset(0f, 9000f), exponentialDecay()) }
        while (place.shown?.atEnd != true) advanceTimeBy(16)
        assertEquals(0, pull(500f))
        fling.join()
        assertEquals(1, pull(50f, 40f, 500f))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun twoBitmapsAreReusedAndOneStillOnTheScreenIsNeverDrawnInto() = runTest(dispatcher) {
        val session = FakeReaderSession("pdf-book")
        val decoder = FakePageDecoder()
        val shown = mutableListOf<Long>()
        var fits = true
        val loader = FixedAreaLoader(this, decoder, { area, _ -> fits.also { if (it) shown += area.id } })
        loader.load(session, area(1))
        advanceUntilIdle()
        loader.load(session, area(2))
        advanceUntilIdle()
        assertEquals(listOf(1L, 2L), shown)

        // The screen still shows the first; only the latest of those waiting is copied.
        loader.load(session, area(3))
        loader.load(session, area(4))
        loader.onFrame(1)
        advanceUntilIdle()
        assertEquals(listOf(1L, 2L), shown)
        loader.onFrame(2)
        advanceUntilIdle()
        assertEquals(listOf(1L, 2L, 4L), shown)
        assertEquals(listOf(1L, 2L, 4L), session.areaRequests)
        assertSame(decoder.areaBitmaps[0], decoder.areaBitmaps[2])
        assertEquals(1, decoder.areaReuses)

        // One the reader zoomed away from meanwhile isn't shown, and holds nothing up.
        loader.onFrame(4)
        fits = false
        loader.load(session, area(5))
        advanceUntilIdle()
        fits = true
        loader.load(session, area(6))
        advanceUntilIdle()
        assertEquals(6L, shown.last())
        assertEquals(2, decoder.areaBitmaps.toSet().size)
        assertEquals(0, session.pixelsLent)
    }

    @Test
    fun aFailedCopyIsTriedOnceMoreWithoutTheSpareAndThenReported() = runTest(dispatcher) {
        val session = FakeReaderSession("pdf-book")
        val decoder = FakePageDecoder()
        val shown = mutableListOf<Long>()
        val failed = mutableListOf<Long>()
        val loader = FixedAreaLoader(this, decoder, { area, _ -> shown.add(area.id) }, { failed += it.id })
        // Out of memory once, on the very first area: nobody has to scroll to see it.
        decoder.areaFailures = 1
        loader.load(session, area(1))
        advanceUntilIdle()
        assertEquals(listOf(1L), shown)
        assertEquals(emptyList(), failed)

        decoder.areaFailures = 2
        loader.load(session, area(2))
        advanceUntilIdle()
        assertEquals(listOf(1L) to listOf(2L), shown to failed)
        assertEquals(0, session.pixelsLent)

        // With memory short, the spare goes and the next area makes its own.
        loader.load(session, area(3))
        advanceUntilIdle()
        loader.onFrame(3)
        loader.trim()
        loader.load(session, area(4))
        advanceUntilIdle()
        assertEquals(listOf(1L, 3L, 4L), shown)
        assertEquals(3, decoder.areaBitmaps.toSet().size)
    }

    @Test
    fun rowsOfAnAreaSplitOverItsStrips() {
        assertEquals(listOf(0 to 10..99, 1 to 100..199, 2 to 200..200), stripsOf(10..200, 100))
        assertEquals(listOf(1 to 100..150), stripsOf(100..150, 100))
        assertEquals(emptyList(), stripsOf(5..4, 100))
    }

    @Test
    fun onlyThePlaceTheScreenDrewIsPresented() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val (session, generation) = open(viewModel, core)
        session.emit(ReaderEvent.FixedViewport(viewport(3, generation = generation)))
        session.emit(ReaderEvent.FixedArea(area(1, generation)))
        advanceUntilIdle()
        assertEquals(0L, viewModel.state.value.fixedZoom)
        val first = assertNotNull(viewModel.fixedPlace.shown)
        assertEquals(emptyList(), session.presentedPlaces, "drawn, but not on the screen yet")

        viewModel.onFixedFrame(first)
        session.emit(ReaderEvent.FixedViewport(viewport(3, panY = 0.4f, generation = generation, placeId = 2)))
        advanceUntilIdle()
        assertEquals(0.4f, viewModel.fixedPlace.shown?.panY)
        assertEquals(listOf(Triple(1L, 3, 0f)), session.presentedPlaces)

        // A place outside the area waits for the next one, and the last one stays.
        session.emit(ReaderEvent.FixedViewport(viewport(9, generation = generation, placeId = 3)))
        advanceUntilIdle()
        assertEquals(3, viewModel.fixedPlace.shown?.page)

        // Under an app screen nothing is read; back on it, the place on the screen counts.
        viewModel.setAppScreenCovered(true)
        viewModel.onFixedFrame(first.copy(panY = 0.4f))
        advanceUntilIdle()
        assertEquals(1, session.presentedPlaces.size)
        viewModel.setAppScreenCovered(false)
        advanceUntilIdle()
        assertEquals(Triple(1L, 3, 0.4f), session.presentedPlaces.last())
        viewModel.viewModelScope.cancel()
    }
}
