package app.versoreader.shared.reader

import app.versoreader.shared.core.ContentsEntry
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.settings.ProgressBarStyle
import app.versoreader.shared.settings.ReaderBarField
import app.versoreader.shared.settings.withFooterField
import app.versoreader.shared.settings.withHeaderField
import app.versoreader.shared.settings.withProgressStyle
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

class ReaderTurnsTest {
    @Test
    fun edgeAndHalfZonesTurnByBookDirectionAndLeftHandedMirrorsThem() {
        val cases = listOf(
            Triple(0.1f to 0.5f, false to TapZone.Standard, ReaderTapAction.Back),
            Triple(0.9f to 0.5f, false to TapZone.Standard, ReaderTapAction.Forward),
            Triple(0.1f to 0.5f, true to TapZone.Standard, ReaderTapAction.Forward),
            Triple(0.9f to 0.5f, true to TapZone.Standard, ReaderTapAction.Back),
            // Left-handed is the opposite side of Standard at the same book direction.
            Triple(0.1f to 0.5f, false to TapZone.Mirrored, ReaderTapAction.Forward),
            Triple(0.9f to 0.5f, false to TapZone.Mirrored, ReaderTapAction.Back),
            Triple(0.1f to 0.5f, true to TapZone.Mirrored, ReaderTapAction.Back),
            Triple(0.9f to 0.5f, true to TapZone.Mirrored, ReaderTapAction.Forward),
            Triple(0.45f to 0.1f, false to TapZone.Halves, ReaderTapAction.Back),
            Triple(0.55f to 0.1f, false to TapZone.Halves, ReaderTapAction.Forward),
            Triple(0.45f to 0.1f, true to TapZone.Halves, ReaderTapAction.Forward),
            Triple(0.55f to 0.1f, true to TapZone.Halves, ReaderTapAction.Back),
            // The edge boundaries are not back; the side past the box is forward.
            Triple(0.3f to 0.1f, false to TapZone.Standard, ReaderTapAction.Forward),
            Triple(0.7f to 0.1f, true to TapZone.Standard, ReaderTapAction.Forward),
        )
        for ((point, state, expected) in cases) {
            val (x, y) = point
            val (rtl, zone) = state
            assertEquals(
                expected,
                readerTapAction(x, y, rtl, zone),
                "x=$x y=$y rtl=$rtl zone=$zone",
            )
        }
    }

    @Test
    fun theMiddleBoxAndSwipeOnlyShowControls() {
        assertEquals(ReaderTapAction.Menu, readerTapAction(0.5f, 0.5f, rtl = false, TapZone.Standard))
        assertEquals(ReaderTapAction.Menu, readerTapAction(0.3f, 0.3f, rtl = true, TapZone.Standard))
        assertEquals(ReaderTapAction.Menu, readerTapAction(0.7f, 0.7f, rtl = true, TapZone.Mirrored))
        // Outside the middle box, the same x is forward instead of showing controls.
        assertEquals(ReaderTapAction.Forward, readerTapAction(0.5f, 0.1f, rtl = false, TapZone.Standard))
        assertEquals(ReaderTapAction.Forward, readerTapAction(0.5f, 0.9f, rtl = true, TapZone.Standard))
        for (rtl in listOf(false, true)) {
            for (point in listOf(0.1f to 0.5f, 0.5f to 0.5f, 0.9f to 0.5f)) {
                assertEquals(
                    ReaderTapAction.Menu,
                    readerTapAction(point.first, point.second, rtl, TapZone.SwipeOnly),
                )
            }
        }
    }

    @Test
    fun chapterTargetsStepBetweenChapterStartsAndStopAtTheEdges() {
        val entries = listOf(
            ContentsEntry("One", 1, 0, "/c1"),
            ContentsEntry("Two", 1, 20, "/c2"),
            ContentsEntry("Three", 1, 40, "/c3"),
        )
        assertEquals(entries[1], chapterTarget(entries, 45, forward = false))
        assertEquals(entries[0], chapterTarget(entries, 10, forward = false))
        assertEquals(entries[2], chapterTarget(entries, 30, forward = true))
        assertNull(chapterTarget(entries, 45, forward = true))
        assertNull(chapterTarget(entries, 40, forward = true))
        assertNull(chapterTarget(entries, 0, forward = false))
        assertNull(chapterTarget(emptyList(), 0, forward = true))
        val shared = listOf(entries[0], entries[1], ContentsEntry("Two, one", 2, 20, "/c2/s1"))
        assertEquals(entries[0], chapterTarget(shared, 20, forward = false), "entries on this page are passed over")
    }

    @Test
    fun volumeButtonsTurnOnlyThePageInView() {
        val bare = ReaderAnnotationUi()
        val search = ReaderSearchUi(query = "whale")
        for ((state, turns) in listOf(
            ReaderUiState() to true,
            ReaderUiState(barsVisible = true) to true,
            ReaderUiState(search = search.copy(view = ReaderSearchView.Bar)) to true,
            ReaderUiState(search = search) to false,
            ReaderUiState(sheet = ReaderSheet.Contents) to false,
            ReaderUiState(externalLink = "https://example.com") to false,
        )) {
            assertEquals(turns, volumeButtonsTurn(state, bare), "$state")
        }
        assertFalse(volumeButtonsTurn(ReaderUiState(), bare.copy(selectionMenu = true)))
    }

    @Test
    fun footerTouchesReachItsFieldsWithoutTakingTheText() {
        val settings = FakeVersoCore().settings.phoneSettings
        val place = furniturePlacement(settings.pageLayout, fixed = false)
        fun at(up: Float, x: Float = 0.2f, hold: Boolean = false, of: PhoneSettings = settings) =
            footerTargetAt(of, fixed = false, heightDp = 800f, x = x, y = 1f - up / 800f, hold = hold)
        assertEquals(FooterTarget.Left, at(place.footerCenter))
        assertEquals(FooterTarget.Right, at(place.footerCenter, x = 0.8f))
        // A tap reaches a little over the last line; a hold there selects its text.
        assertEquals(FooterTarget.Left, at(place.footerRoom + 4f))
        assertNull(at(place.footerRoom + 4f, hold = true))
        assertEquals(FooterTarget.Left, at(place.footerRoom - 4f, hold = true))
        assertNull(at(100f))
        // The bar is below the fields, and only while there is one.
        assertEquals(FooterTarget.Bar, at(1f))
        assertNull(at(1f, of = settings.withProgressStyle(ProgressBarStyle.Off)))
        // An empty side belongs to the page.
        assertNull(at(place.footerCenter, of = settings.withFooterField(left = true, ReaderBarField.Nothing)))
    }

    @Test
    fun aHoldOnTheHeaderIsAboveTheTextInThePageAndAboveThePageBesideTheCamera() {
        val settings = FakeVersoCore().settings.phoneSettings.withHeaderField(ReaderBarField.Title)
        val room = furniturePlacement(settings.pageLayout, fixed = false).headerCenter * 2f
        for ((outside, y, held) in listOf(
            Triple(false, 0f, true),
            Triple(false, room - 1f, true),
            Triple(false, room + 1f, false),
            Triple(true, 0f, true),
            Triple(true, 1f, false),
        )) {
            assertEquals(held, headerHeldAt(settings, fixed = false, headerOutside = outside, yDp = y), "$outside $y")
        }
        val off = settings.withHeaderField(ReaderBarField.Nothing)
        assertFalse(headerHeldAt(off, fixed = false, headerOutside = true, yDp = 0f))
    }

    @Test
    fun volumeKeysTurnOncePerPressAndOnlyWhileReading() {
        assertEquals(
            VolumeKeyAction.TurnForward,
            volumeKeyAction(ReaderVolumeKey.Down, down = true, repeat = false, enabled = true, readerTopmost = true),
        )
        assertEquals(
            VolumeKeyAction.TurnBack,
            volumeKeyAction(ReaderVolumeKey.Up, down = true, repeat = false, enabled = true, readerTopmost = true),
        )
        for (key in ReaderVolumeKey.entries) {
            assertEquals(
                VolumeKeyAction.Consume,
                volumeKeyAction(key, down = true, repeat = true, enabled = true, readerTopmost = true),
                "auto-repeat is consumed without another turn",
            )
            assertEquals(
                VolumeKeyAction.Consume,
                volumeKeyAction(key, down = false, repeat = false, enabled = true, readerTopmost = true),
                "the release is consumed with its press",
            )
            assertEquals(
                VolumeKeyAction.System,
                volumeKeyAction(key, down = true, repeat = false, enabled = false, readerTopmost = true),
                "off passes the key to the system",
            )
            assertEquals(
                VolumeKeyAction.System,
                volumeKeyAction(key, down = true, repeat = false, enabled = true, readerTopmost = false),
                "outside the reader the key reaches the system",
            )
            assertEquals(
                VolumeKeyAction.System,
                volumeKeyAction(key, down = false, repeat = false, enabled = false, readerTopmost = false),
            )
        }
    }

    @Test
    fun swipesTurnForwardWithTheBookDirection() {
        assertEquals(true, swipeTurnsForward(-10f, rtl = false))
        assertEquals(false, swipeTurnsForward(10f, rtl = false))
        assertEquals(true, swipeTurnsForward(10f, rtl = true))
        assertEquals(false, swipeTurnsForward(-10f, rtl = true))
        assertEquals(false, swipeTurnsForward(0f, rtl = false))
        assertEquals(false, swipeTurnsForward(0f, rtl = true))
    }
}
