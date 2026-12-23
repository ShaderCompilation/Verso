package app.versoreader

import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlin.math.roundToInt
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Page layout on a phone: footer cycling, hold to open, live select and Back to the reader. */
@RunWith(AndroidJUnit4::class)
class PageLayoutTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    /**
     * The footer's chapter time. The minutes are estimated from the pages left,
     * so they depend on the screen, the margins and the font.
     */
    private val chapterTime = Regex("""\d+ min left""")

    private fun findNode(label: String, clickable: Boolean): AccessibilityNodeInfo? =
        findNode(Regex.fromLiteral(label), clickable)

    private fun findNode(label: Regex, clickable: Boolean): AccessibilityNodeInfo? {
        fun walk(node: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
            node ?: return null
            if (node.text?.let(label::matches) == true) {
                if (!clickable) return node
                var parent: AccessibilityNodeInfo? = node
                while (parent != null) {
                    if (parent.isClickable) return parent
                    parent = parent.parent
                }
            }
            if (node.contentDescription?.let(label::matches) == true) {
                if (!clickable) return node
                var parent: AccessibilityNodeInfo? = node
                while (parent != null) {
                    if (parent.isClickable) return parent
                    parent = parent.parent
                }
            }
            for (index in 0 until node.childCount) walk(node.getChild(index))?.let { return it }
            return null
        }
        val deadline = SystemClock.uptimeMillis() + 10_000
        do {
            walk(instrumentation.uiAutomation.rootInActiveWindow)?.let { return it }
            SystemClock.sleep(100)
        } while (SystemClock.uptimeMillis() < deadline)
        return null
    }

    private fun waitFor(label: String) = waitFor(Regex.fromLiteral(label))

    private fun waitFor(label: Regex) {
        checkNotNull(findNode(label, clickable = false)) { "Missing control or text: $label" }
    }

    private fun clickNode(label: String) {
        val node = checkNotNull(findNode(label, clickable = true)) { "Control unavailable: $label" }
        assertTrue(label, node.performAction(ACTION_CLICK))
    }

    private fun fullBounds(label: String): Rect = fullBounds(Regex.fromLiteral(label))

    private fun fullBounds(label: Regex): Rect {
        val node = checkNotNull(findNode(label, clickable = false)) { "Control unavailable: $label" }
        return Rect().also { node.getBoundsInScreen(it) }
    }

    private fun touch(bounds: Rect, holdMs: Long = 0) {
        val x = bounds.exactCenterX()
        val y = bounds.exactCenterY()
        val downTime = SystemClock.uptimeMillis()
        val down = MotionEvent.obtain(downTime, downTime, MotionEvent.ACTION_DOWN, x, y, 0)
        instrumentation.sendPointerSync(down)
        down.recycle()
        if (holdMs > 0) SystemClock.sleep(holdMs)
        val upTime = SystemClock.uptimeMillis()
        val up = MotionEvent.obtain(downTime, upTime, MotionEvent.ACTION_UP, x, y, 0)
        instrumentation.sendPointerSync(up)
        up.recycle()
    }

    @Test
    fun footerHoldOpensMarkedLayoutSelectHidesFieldTapCyclesAndBackReturnsToReader() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val intent = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_THEME, "light")
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(intent).use {
                clickNode("CONTINUE READING")
                val density = context.resources.displayMetrics.density
                val touchTarget = (48f * density).roundToInt()
                val leftBounds = fullBounds("Chapter 1")
                val rightBounds = fullBounds(chapterTime)
                assertTrue("footer left is 48 dp", leftBounds.height() >= touchTarget)
                assertTrue("footer right is 48 dp", rightBounds.height() >= touchTarget)
                waitFor("Show controls")

                // Holding a footer field opens Page layout on that row.
                touch(rightBounds, holdMs = 700)
                waitFor("Page layout")
                waitFor("Footer right")

                // Choosing Nothing for the held field hides it and updates the row.
                clickNode("Chapter time")
                clickNode("Nothing")
                waitFor("Footer right")
                check(findNode("Chapter time", clickable = false) == null) {
                    "Footer right still shows Chapter time after choosing Nothing"
                }

                // Back returns to the reader with the right field hidden.
                instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
                waitFor("Chapter 1")
                check(findNode(chapterTime, clickable = false) == null) {
                    "Hidden footer right is still shown in the reader"
                }

                // Tapping the remaining footer field cycles Chapter to Chapter time.
                touch(fullBounds("Chapter 1"))
                waitFor(chapterTime)
                check(findNode("Chapter 1", clickable = false) == null) {
                    "Chapter title stayed after cycling the footer field"
                }
            }
        } finally {
            val normal = Intent(context, MainActivity::class.java).apply {
                putExtra(DebugHarness.EXTRA_SCENARIO, "normal")
            }
            ActivityScenario.launch<MainActivity>(normal).close()
        }
    }
}
