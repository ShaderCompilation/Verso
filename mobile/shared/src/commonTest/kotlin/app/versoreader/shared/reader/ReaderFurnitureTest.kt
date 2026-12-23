package app.versoreader.shared.reader

import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.settings.MARGIN_RANGE_MM
import app.versoreader.shared.settings.ProgressBarStyle
import app.versoreader.shared.settings.ReaderBarField
import app.versoreader.shared.settings.withFooterField
import app.versoreader.shared.settings.withHeaderField
import app.versoreader.shared.settings.withProgressStyle
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class ReaderFurnitureTest {
    /** The engine keeps margin (2 mm at least) + 3 mm bar + line strip free of text; the furniture must not leave it. */
    @Test
    fun furnitureStaysInsideTheRoomKeptFreeOfText() {
        for (mm in MARGIN_RANGE_MM) for (style in ProgressBarStyle.entries) for (fixed in listOf(false, true)) {
            val layout = FakeVersoCore().settings.phoneSettings
                .withHeaderField(ReaderBarField.Title)
                .withFooterField(left = true, field = ReaderBarField.Chapter)
                .withProgressStyle(style)
                .pageLayout
                .copy(marginsSides = mm, marginsTop = mm, marginsBottom = mm)
            val place = furniturePlacement(layout, fixed)
            val name = "$mm mm $style fixed=$fixed $place"
            val marginMm = if (fixed) 2 else maxOf(mm, 2)
            val dp = 160f / 25.4f
            assertTrue(place.footerCenter + FURNITURE_TEXT_HALF_DP <= place.footerRoom, name)
            assertTrue(place.footerRoom <= (marginMm + 3 + 1.2f) * dp + 0.01f, name)
            assertTrue(place.footerCenter - FURNITURE_TEXT_HALF_DP >= 0f, name)
            assertTrue(place.headerCenter - FURNITURE_TEXT_HALF_DP >= 0f, name)
            assertTrue(place.headerCenter + FURNITURE_TEXT_HALF_DP <= (marginMm + 3) * dp, name)
            if (style != ProgressBarStyle.Off) {
                assertTrue(place.lineCenter >= 3f, name)
                assertTrue(place.lineCenter + 3f <= place.footerCenter - FURNITURE_TEXT_HALF_DP + 2f, name)
            }
        }
    }

    @Test
    fun contentKeptBelowTheStatusBarTakesTheCutoutRoomOnce() {
        val screen = ReaderScreen(width = 1080, height = 1044, dpi = 480)
        val window = ReaderViewport(screen, top = 141)
        assertEquals(window, window.insideContent(0, 0, 0, 0))
        // Split screen: the content starts below a status bar taller than the cutout.
        assertEquals(
            ReaderViewport(screen.copy(height = 1029)),
            window.insideContent(0, 156, 0, 0),
        )
    }

    @Test
    fun theFirstRotationTapTurnsAwayFromWhatThePhoneShows() {
        val upright = ReaderScreen(width = 1080, height = 2400, dpi = 480)
        assertEquals(Rotation.Landscape, ReaderViewport(upright).otherRotation())
        assertEquals(Rotation.Portrait, ReaderViewport(upright.copy(width = 2400, height = 1080)).otherRotation())
    }

    /** A 400 dp wide phone at 160 dpi, so that pixels are dp. */
    @Test
    fun headerGoesBesideTheCameraWhereItsBookStartsAndThereIsRoom() {
        val screen = ReaderScreen(width = 400, height = 800, dpi = 160)
        val middle = ReaderViewport(screen, top = 40, camera = TopCamera(185, 215))
        val left = middle.copy(camera = TopCamera(20, 60))
        val right = middle.copy(camera = TopCamera(340, 380))
        val landscape = ReaderViewport(screen.copy(width = 760, height = 400), left = 40)
        val pad = BAR_PAD_MM * MM_TO_DP
        val cases = listOf(
            Triple("middle", middle, false) to HeaderBeside(20f, 157f, 40f, alignRight = false),
            Triple("middle, right to left", middle, true) to HeaderBeside(223f, 157f, 40f, alignRight = true),
            Triple("left", left, false) to HeaderBeside(68f, 312f, 40f, alignRight = true),
            Triple("left, right to left", left, true) to HeaderBeside(68f, 312f, 40f, alignRight = true),
            Triple("right", right, false) to HeaderBeside(20f, 312f, 40f, alignRight = false),
            Triple("right, right to left", right, true) to HeaderBeside(20f, 312f, 40f, alignRight = false),
            Triple("no camera", ReaderViewport(screen), false) to null,
            Triple("landscape", landscape, false) to null,
            Triple("wide notch", middle.copy(camera = TopCamera(90, 310)), false) to null,
            Triple("low strip", middle.copy(top = 20), false) to null,
        )
        for ((case, expected) in cases) {
            val (name, viewport, rtl) = case
            assertEquals(expected, headerBesideCamera(viewport, sideDp = 20f, linesRtl = rtl), name)
            assertEquals(expected != null, viewport.withHeaderPlace().screen.headerOutside, name)
        }
        // A wide side margin leaves the header its least width, and a round corner pushes it in.
        assertEquals(72f, headerBesideCamera(middle, sideDp = 126f, linesRtl = false)?.width)
        val round = headerBesideCamera(middle.copy(camera = TopCamera(185, 215, corner = 60)), 0f, linesRtl = false)
        assertTrue((round?.left ?: 0f) > pad)
    }
}
