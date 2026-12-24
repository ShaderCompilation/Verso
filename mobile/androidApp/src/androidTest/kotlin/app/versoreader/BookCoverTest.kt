package app.versoreader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.view.View
import android.view.ViewTreeObserver
import android.view.accessibility.AccessibilityNodeInfo
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.Strings
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.design.InterfaceMode
import app.versoreader.shared.design.Palette
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.i18n.LocalStrings
import coil3.ImageLoader
import coil3.asImage
import coil3.decode.DataSource
import coil3.fetch.Fetcher
import coil3.fetch.ImageFetchResult
import coil3.key.Keyer
import kotlinx.coroutines.CompletableDeferred
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** What a book cover draws, frame by frame, while its image loads and after. */
@RunWith(AndroidJUnit4::class)
class BookCoverTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private var fetches = 0
    private var gate = CompletableDeferred(Unit)
    private var card = 0
    private var ink = 0
    private val frames = mutableListOf<Bitmap>()

    /** Answers any key with a red or blue cover once the gate opens, except a broken one. */
    private val loader = ImageLoader.Builder(instrumentation.targetContext).components {
        add(Keyer<Any> { data, _ -> data.toString() })
        add(
            Fetcher.Factory<Any> { data, _, _ ->
                Fetcher {
                    fetches += 1
                    gate.await()
                    check("broken" !in data.toString()) { "no such cover" }
                    // A software bitmap, which the frames below can be drawn with.
                    val art = Bitmap.createBitmap(20, 30, Bitmap.Config.ARGB_8888).apply {
                        eraseColor(if ("blue" in data.toString()) BLUE else RED)
                    }
                    ImageFetchResult(art.asImage(), isSampled = false, dataSource = DataSource.DISK)
                }
            },
        )
    }.build()

    @After
    fun shutDown() = loader.shutdown()

    @Test
    fun aCoverInMemoryNeverShowsItsLetter() {
        var visit by mutableStateOf(0)
        show({ key(visit) { Cover("art") } }) {
            await("the first load") { lastFrame()?.background() == RED }
            instrumentation.runOnMainSync {
                frames.clear()
                visit += 1
            }
            await("the second visit") { lastFrame() != null }
            SystemClock.sleep(SETTLE_MS)
            assertTrue("every frame shows the art", snapshot().all { it.background() == RED })
            assertEquals("loads", 1, fetches)
            assertEquals("descriptions", 1, descriptions())
        }
    }

    @Test
    fun aMissingOrFailedCoverShowsItsLetterInTheCurrentColors() {
        for (coverKey in listOf(null, "broken")) {
            var mode by mutableStateOf(InterfaceMode.Light)
            show({ Cover(coverKey) }, { mode }) {
                for (next in listOf(InterfaceMode.Light, InterfaceMode.Dark)) {
                    instrumentation.runOnMainSync { mode = next }
                    await("the letter for $coverKey in $next") {
                        lastFrame()?.let { it.background() == card && it.hasLetter() } == true
                    }
                    assertEquals("descriptions for $coverKey", 1, descriptions())
                }
            }
        }
    }

    @Test
    fun aCoverFollowsItsKey() {
        var coverKey by mutableStateOf<String?>("red")
        show({ Cover(coverKey) }) {
            for (next in listOf("red", "blue", "broken", "red", null, "blue")) {
                instrumentation.runOnMainSync { coverKey = next }
                await("the cover for $next") {
                    val expected = when (next) {
                        "red" -> RED
                        "blue" -> BLUE
                        else -> card
                    }
                    lastFrame()?.background() == expected
                }
            }
        }
    }

    @Test
    fun aColdCoverFadesInUnlessMotionIsReduced() {
        for (reduced in listOf(false, true)) {
            gate = CompletableDeferred()
            show({ CompositionLocalProvider(LocalReducedMotion provides reduced) { Cover("art-$reduced") } }) {
                await("the letter") { lastFrame()?.hasLetter() == true }
                gate.complete(Unit)
                await("the art") { lastFrame()?.background() == RED }
                val between = snapshot().map { it.background() }.filter { it != card && it != RED }
                assertEquals("reduced motion $reduced fades", !reduced, between.isNotEmpty())
            }
        }
    }

    @Composable
    private fun Cover(coverKey: String?) =
        BookCover(coverKey, "Dune", loader, Modifier.size(90.dp, 135.dp))

    /** Shows [content] in the window's corner and keeps every frame it draws while [check] runs. */
    private fun show(
        content: @Composable () -> Unit,
        mode: () -> InterfaceMode = { InterfaceMode.Light },
        check: () -> Unit,
    ) {
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                activity.setContent {
                    CompositionLocalProvider(LocalStrings provides strings) {
                        VersoTheme(Palette.entries.first(), mode()) {
                            card = MaterialTheme.colorScheme.inverseSurface.toArgb()
                            ink = MaterialTheme.colorScheme.inverseOnSurface.toArgb()
                            content()
                        }
                    }
                }
                frames.clear()
                val root = activity.findViewById<View>(android.R.id.content)
                val density = activity.resources.displayMetrics.density
                root.viewTreeObserver.addOnPreDrawListener(
                    ViewTreeObserver.OnPreDrawListener {
                        val frame = Bitmap.createBitmap(
                            (90 * density).toInt(), (135 * density).toInt(), Bitmap.Config.ARGB_8888,
                        )
                        root.draw(Canvas(frame))
                        frames += frame
                        true
                    },
                )
            }
            check()
        }
    }

    private fun snapshot(): List<Bitmap> {
        var copy = emptyList<Bitmap>()
        instrumentation.runOnMainSync { copy = frames.toList() }
        return copy
    }

    private fun lastFrame() = snapshot().lastOrNull()

    /** The cover's color away from the letter and the edge. */
    private fun Bitmap.background() = getPixel(width / 4, height / 4)

    private fun Bitmap.hasLetter() =
        (width / 3 until width * 2 / 3).any { x -> (height / 3 until height * 2 / 3).any { y -> getPixel(x, y) == ink } }

    private fun descriptions(): Int {
        fun count(node: AccessibilityNodeInfo?): Int = if (node == null) {
            0
        } else {
            (if (node.contentDescription?.toString() == "Cover of Dune") 1 else 0) +
                (0 until node.childCount).sumOf { count(node.getChild(it)) }
        }
        await("a description") { count(instrumentation.uiAutomation.rootInActiveWindow) > 0 }
        return count(instrumentation.uiAutomation.rootInActiveWindow)
    }

    private fun await(what: String, done: () -> Boolean) {
        val deadline = SystemClock.uptimeMillis() + 15_000
        while (!done()) {
            check(SystemClock.uptimeMillis() < deadline) { "timed out: $what" }
            SystemClock.sleep(50)
        }
    }

    private val strings = object : Strings {
        override val code = "en"
        override val name = "English"
        override fun t(id: String): String = id
        override fun fmt(id: String, args: Map<String, String>): String =
            if (id == "book-cover") "Cover of ${args["title"]}" else id
        override fun count(id: String, count: Long): String = id
    }

    private companion object {
        const val RED = 0xFFFF0000.toInt()
        const val BLUE = 0xFF0000FF.toInt()

        /** Longer than a cover's fade. */
        const val SETTLE_MS = 400L
    }
}
