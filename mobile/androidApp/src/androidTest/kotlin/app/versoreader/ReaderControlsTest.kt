package app.versoreader

import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** The reader's bottom controls: their height, touch areas and text at normal and large system text. */
@RunWith(AndroidJUnit4::class)
class ReaderControlsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = ApplicationProvider.getApplicationContext<Context>()

    private fun node(what: String, matches: (String) -> Boolean): AccessibilityNodeInfo {
        fun find(node: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
            node ?: return null
            val label = node.text?.toString() ?: node.contentDescription?.toString()
            if (label != null && matches(label)) {
                var parent: AccessibilityNodeInfo? = node
                while (parent != null) {
                    if (parent.isClickable) return parent
                    parent = parent.parent
                }
            }
            for (index in 0 until node.childCount) find(node.getChild(index))?.let { return it }
            return null
        }
        val deadline = SystemClock.uptimeMillis() + 10_000
        do {
            find(instrumentation.uiAutomation.rootInActiveWindow)?.let { return it }
            SystemClock.sleep(100)
        } while (SystemClock.uptimeMillis() < deadline)
        error("Control unavailable: $what")
    }

    private fun bounds(label: String) = bounds(label) { it == label }

    private fun bounds(what: String, matches: (String) -> Boolean) =
        Rect().also { node(what, matches).getBoundsInScreen(it) }

    private fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command))
            .bufferedReader().use { it.readText().trim() }

    private fun launch(scenario: String) = ActivityScenario.launch<MainActivity>(
        Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, scenario)
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        },
    )

    private fun checkControls(fontScale: Float) {
        shell("settings put system font_scale $fontScale")
        launch("home").use {
            assertTrue(node("Continue reading") { it == "CONTINUE READING" }.performAction(ACTION_CLICK))
            assertTrue(node("Show controls") { it == "Show controls" }.performAction(ACTION_CLICK))
            val metrics = context.resources.displayMetrics
            val screen = Rect(0, 0, metrics.widthPixels, metrics.heightPixels)
            val touch = (48 * metrics.density).toInt()
            val page = bounds("the page") { it.startsWith("Page ") && it.contains("/") }
            val chapter = bounds("Chapter 1")
            val more = bounds("More")
            val targets = listOf(
                page, chapter, bounds("Previous chapter"), bounds("Next chapter"),
                bounds("Contents"), bounds("Saved passages"), more,
            )
            for (target in targets) {
                assertTrue("$target is on the screen at $fontScale", screen.contains(target))
                assertTrue("$target is 48 dp at $fontScale", target.width() >= touch - 1 && target.height() >= touch - 1)
            }
            assertFalse("the page and the chapter overlap at $fontScale", Rect.intersects(page, chapter))
            assertTrue("the chapter keeps room at $fontScale", chapter.width() >= 2 * touch)
            if (fontScale == 1f) {
                val height = (more.bottom - minOf(page.top, chapter.top)) / metrics.density
                assertTrue("the controls are $height dp tall", height + CONTROLS_PADDING <= 160f)
            }
        }
    }

    @Test
    fun controlsStayLowAndReadableAtNormalAndLargeText() {
        val before = shell("settings get system font_scale").toFloatOrNull() ?: 1f
        try {
            checkControls(1f)
            checkControls(2f)
        } finally {
            shell("settings put system font_scale $before")
            launch("normal").close()
        }
    }

    private companion object {
        /** The bar's own space above and below its rows, in dp. */
        const val CONTROLS_PADDING = 16f
    }
}
