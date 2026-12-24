package app.versoreader

import android.content.Context
import android.content.Intent
import android.os.SystemClock
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Test
import org.junit.runner.RunWith

/** Real touches on Library's pager inside the Home/Library/Notes pager. */
@RunWith(AndroidJUnit4::class)
class TabSwipeTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun aShortQuickSwipeLeavesLibraryAtBothEnds() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use {
                awaitSelected("Home")
                flick(toRight = false)
                awaitSelected("Library")
                awaitSelected("Books")
                flick(toRight = true)
                awaitSelected("Home")

                flick(toRight = false)
                awaitSelected("Library")
                for (tab in listOf("Folders", "Authors", "Series", "Genres", "Status", "Collections")) {
                    flick(toRight = false)
                    awaitSelected(tab)
                }
                flick(toRight = false)
                awaitSelected("Notes")
            }
        } finally {
            val normal = Intent(context, MainActivity::class.java).apply {
                putExtra(DebugHarness.EXTRA_SCENARIO, "normal")
            }
            ActivityScenario.launch<MainActivity>(normal).close()
        }
    }

    /** A quarter of the screen's width: too short to change the page without its speed. */
    private fun flick(toRight: Boolean) {
        val metrics = instrumentation.targetContext.resources.displayMetrics
        val from = metrics.widthPixels * (if (toRight) 0.4f else 0.6f)
        val travel = metrics.widthPixels * (if (toRight) 0.25f else -0.25f)
        val y = metrics.heightPixels * 0.6f
        val downTime = SystemClock.uptimeMillis()
        fun send(action: Int, x: Float, at: Long) {
            val event = MotionEvent.obtain(downTime, at, action, x, y, 0)
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
        send(MotionEvent.ACTION_DOWN, from, downTime)
        for (step in 1..STEPS) {
            val at = downTime + step * STEP_MS
            SystemClock.sleep((at - SystemClock.uptimeMillis()).coerceAtLeast(0))
            send(MotionEvent.ACTION_MOVE, from + travel * step / STEPS, at)
        }
        send(MotionEvent.ACTION_UP, from + travel, downTime + STEPS * STEP_MS)
    }

    private fun awaitSelected(label: String) {
        val deadline = SystemClock.uptimeMillis() + 10_000
        while (!selected(label)) {
            check(SystemClock.uptimeMillis() < deadline) { "timed out waiting for the $label tab" }
            SystemClock.sleep(50)
        }
        SystemClock.sleep(SETTLE_MS)
        check(selected(label)) { "$label didn't stay selected" }
    }

    /** Reads every node afresh: cached ones may still show what was there before the swipe. */
    private fun selected(label: String): Boolean {
        fun children(node: AccessibilityNodeInfo) = (0 until node.childCount).asSequence()
            .mapNotNull(node::getChild).filter { it.refresh() }
        fun named(node: AccessibilityNodeInfo): Boolean =
            node.text?.toString() == label || node.contentDescription?.toString() == label || children(node).any(::named)
        fun find(node: AccessibilityNodeInfo): Boolean =
            (node.isSelected && named(node)) || children(node).any(::find)
        val root = instrumentation.uiAutomation.rootInActiveWindow ?: return false
        return root.refresh() && find(root)
    }

    private companion object {
        const val STEPS = 8
        const val STEP_MS = 10L

        /** Longer than a page's settling. */
        const val SETTLE_MS = 600L
    }
}
