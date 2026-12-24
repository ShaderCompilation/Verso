package app.versoreader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Recomposer
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.Destination
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.NavigationSurface
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.InterfaceMode
import app.versoreader.shared.design.VersoSwap
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.navTarget
import app.versoreader.shared.reader.ReadingPaper
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** What each frame of a swap shows, over a light page: a red surface gives way to a blue one. */
@RunWith(AndroidJUnit4::class)
class SwapFadeTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = mutableStateOf(RED)
    private val screen = mutableStateOf(navTarget(Destination.Home))

    /** Where a frame is looked at, from the left edge (0) to the right one. */
    private var probe = 0.5f

    /** The surfaces that are composed now. */
    private val live = mutableSetOf<Color>()

    /** How much of each surface a frame shows, from 0 to 1. */
    private data class Frame(
        val red: Float,
        val blue: Float,
        /** The surfaces are mixed with white alone. */
        val overWhite: Boolean,
        val live: Set<Color>,
        val compositions: Long,
    )

    @Test
    fun theLeavingSurfaceStaysUntilTheFadeEndsAndNothingComposesMeanwhile() = swap { view ->
        val frames = framesUntil(view, { target.value = BLUE }) { it.live == setOf(BLUE) }
        assertTrue("one after the other: $frames", frames.none { it.red > 0f && it.blue > 0f })
        assertTrue("fades over the app's color, not the book's paper: $frames", frames.all { it.overWhite })
        val leaving = frames.filter { it.red > 0f }
        val arriving = frames.filter { it.blue > 0f }
        assertTrue("red fades: $leaving", leaving.map { it.red }.distinct().size > 3)
        assertEquals("red only fades out", leaving.map { it.red }.sortedDescending(), leaving.map { it.red })
        assertTrue("blue fades: $arriving", arriving.map { it.blue }.distinct().size > 3)
        assertEquals("blue only fades in", arriving.map { it.blue }.sorted(), arriving.map { it.blue })
        val fading = frames.filter { it.red in 0.01f..0.9f || it.blue in 0.01f..0.95f }
        assertTrue("red is there until the end", fading.all { RED in it.live })
        assertEquals("compositions while fading: $fading", 1, fading.map { it.compositions }.distinct().size)
        assertEquals("blue is whole at the end", 1f, frames.last().blue, 0.02f)
    }

    @Test
    fun aNewTargetHalfwayGoesOnFromWhatIsShown() = swap { view ->
        val frames = framesUntil(view, { target.value = BLUE }) { frame ->
            // In the very frame that shows red half gone, so that no other comes in between.
            if (frame.red < 0.6f) target.value = RED
            target.value == RED && frame.live == setOf(RED)
        }
        val shown = frames.map { it.red }
        assertTrue("no jump: $shown", shown.zipWithNext().all { (a, b) -> abs(b - a) < 0.25f })
        assertTrue("red was half gone: $shown", shown.min() in 0.1f..0.6f)
        assertTrue("blue never showed", frames.all { it.blue == 0f })
        assertEquals("red is whole again", 1f, shown.last(), 0.02f)
    }

    @Test
    fun reducedMotionSwapsAtOnce() = swap(reduced = true) { view ->
        val frames = framesUntil(view, { target.value = BLUE }) { it.live == setOf(BLUE) }
        assertTrue("no half-shown surface: $frames", frames.all { it.red == 0f || it.red > 0.98f } && frames.all { it.blue == 0f || it.blue > 0.98f })
        assertTrue("at once: $frames", frames.size <= 4)
        assertEquals("blue is whole", 1f, frames.last().blue, 0.02f)
    }

    /** Library and Search: the page itself neither fades nor moves while the old surface is still there. */
    @Test
    fun aScreenThatSwapsItselfKeepsTheLeavingSurfaceInPlace() = swap(durationMs = 220) { view ->
        // Near the edge a page that slides uncovers first.
        for ((next, edge) in listOf(Destination.Search to 0.02f, Destination.Library to 0.98f)) {
            instrumentation.runOnMainSync {
                probe = edge
                screen.value = navTarget(if (next == Destination.Search) Destination.Library else Destination.Search)
                target.value = RED
            }
            SystemClock.sleep(800)
            val frames = framesUntil(view, {
                screen.value = navTarget(next)
                target.value = BLUE
            }) { it.live == setOf(BLUE) && it.blue > 0.98f }
            val red = frames.map { it.red }
            assertTrue("whole at first, to $next: $red", red.first() > 0.9f)
            assertTrue("red fades in place, to $next: $red", red.count { it > 0.02f && it < 0.98f } >= 2)
            assertEquals("red only fades out, to $next", red.sortedDescending(), red)
        }
    }

    /** An arriving screen shows nothing in its first frame, which once cost what was inside it. */
    @Test
    fun theLeavingSurfaceIsOnScreenWhileItsScreenArrives() = swap { view ->
        instrumentation.runOnMainSync {
            screen.value = navTarget(Destination.Reader)
            target.value = BLUE
        }
        // The screen has arrived, and red is still nearly whole.
        SystemClock.sleep(450)
        val place = IntArray(2)
        instrumentation.runOnMainSync { view.getLocationOnScreen(place) }
        // What the phone itself draws: drawing the view again wouldn't show the loss.
        val screenshot = checkNotNull(instrumentation.uiAutomation.takeScreenshot())
        val color = screenshot.getPixel(place[0] + view.width / 2, place[1] + view.height / 2)
        val red = (android.graphics.Color.red(color) - android.graphics.Color.blue(color)) / 255f
        assertTrue("red shows: $red", red > 0.3f)
    }

    private fun swap(reduced: Boolean = false, durationMs: Int = 2000, test: (View) -> Unit) {
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            lateinit var view: View
            scenario.onActivity { activity ->
                activity.setContent {
                    VersoTheme(mode = InterfaceMode.Light) {
                        CompositionLocalProvider(LocalReducedMotion provides reduced) {
                            // As in the reader's sheets: the paper is the book's, what they stand on the app's.
                            ReadingPaper(Theme.Sepia) {
                                NavigationSurface(screen.value, modal = false, onBack = {}) { page ->
                                    VersoSwap(target.value, page.fillMaxSize().background(Color.White), durationMs = durationMs) { color ->
                                        DisposableEffect(Unit) {
                                            live += color
                                            onDispose { live -= color }
                                        }
                                        Box(Modifier.fillMaxSize().background(color))
                                    }
                                }
                            }
                        }
                    }
                }
                view = activity.findViewById<ViewGroup>(android.R.id.content)
            }
            instrumentation.waitForIdleSync()
            SystemClock.sleep(500)
            test(view)
        }
    }

    private fun frame(view: View): Frame {
        val bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
        Canvas(bitmap).apply { translate(-view.width * probe, -view.height / 2f) }.also(view::draw)
        val color = bitmap.getPixel(0, 0)
        val (r, g, b) = listOf(android.graphics.Color.red(color), android.graphics.Color.green(color), android.graphics.Color.blue(color))
        val tilt = (r - b) / 255f
        // The page's own white may be a little off.
        return Frame(
            red = tilt.takeIf { it > 0.02f } ?: 0f,
            blue = -(tilt.takeIf { it < -0.02f } ?: 0f),
            overWhite = minOf(abs(r - g), abs(g - b)) <= 4,
            live = live.toSet(),
            compositions = Recomposer.runningRecomposers.value.sumOf { it.changeCount },
        )
    }

    /** Every frame from [change] until [done]. */
    private fun framesUntil(view: View, change: () -> Unit, done: (Frame) -> Boolean): List<Frame> {
        val frames = mutableListOf<Frame>()
        var finished = false
        val listener = ViewTreeObserver.OnPreDrawListener {
            if (!finished) {
                frames += frame(view)
                // The frame of the change itself may still have both surfaces to compose.
                finished = frames.size > 1 && done(frames.last())
            }
            true
        }
        instrumentation.runOnMainSync {
            view.viewTreeObserver.addOnPreDrawListener(listener)
            change()
        }
        val deadline = SystemClock.uptimeMillis() + 5000
        try {
            while (true) {
                var over = false
                instrumentation.runOnMainSync { over = finished }
                if (over) break
                check(SystemClock.uptimeMillis() < deadline) { "timed out: $frames" }
                SystemClock.sleep(10)
            }
        } finally {
            instrumentation.runOnMainSync { view.viewTreeObserver.removeOnPreDrawListener(listener) }
        }
        return frames
    }

    private companion object {
        val RED = Color.Red
        val BLUE = Color.Blue
    }
}
