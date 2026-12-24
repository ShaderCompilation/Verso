package app.versoreader

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.content.Intent
import android.graphics.Rect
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
    fun aShortQuickSwipeLeavesLibraryAtBothEnds() = app(reduced = false) {
        goToBooks()
        flick(toRight = true)
        awaitSelected("Home")

        goToBooks()
        for (tab in listOf("Folders", "Authors", "Series", "Genres", "Status", "Collections")) {
            flick(toRight = false)
            awaitSelected(tab)
        }
        flick(toRight = false)
        awaitSelected("Notes")
    }

    /** Library's own pager hands the drag over, which doesn't count as scrolling in the tabs' pager. */
    @Test
    fun aHeldSwipeChoosesNoTabUntilItIsReleased() {
        for (reduced in listOf(false, true)) {
            app(reduced) {
                goToBooks()
                drag {
                    moveTo(0.85f)
                    SystemClock.sleep(SETTLE_MS)
                    check(selected("Library")) { "a tab was chosen under the finger" }
                    moveTo(0.25f)
                    SystemClock.sleep(SETTLE_MS)
                    up()
                }
                awaitSelected("Library")
                awaitSelected("Books")

                // Slowly past halfway, which leaves no fling to finish it.
                drag {
                    moveTo(0.85f)
                    SystemClock.sleep(SETTLE_MS)
                    up()
                }
                awaitSelected("Home")

                // Taken away by the system, the pager settles, and the next swipe still counts.
                goToBooks()
                drag {
                    moveTo(0.85f)
                    up(MotionEvent.ACTION_CANCEL)
                }
                awaitSelected("Home")
                goToBooks()
            }
        }
    }

    @Test
    fun aSwipeCutOffByASheetLeavesTheTabWhole() = app(reduced = false) {
        goToBooks()
        val place = left("Books")
        drag {
            moveTo(0.5f)
            check(left("Books") > place) { "the page follows the finger" }
            // The sheet turns both pagers' swiping off, so nothing settles this drag.
            check(longClickABook()) { "no book to hold" }
            SystemClock.sleep(SETTLE_MS)
            up()
        }
        SystemClock.sleep(SETTLE_MS)
        instrumentation.uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        awaitSelected("Library")
        awaitSelected("Books")
        check(left("Books") == place) { "the page stayed at ${left("Books")}, not $place" }
        flick(toRight = true)
        awaitSelected("Home")
    }

    @Test
    fun aTapOnATabCountsWhileTheRowOrThePagesMove() = app(reduced = false) {
        goToBooks()
        val (folders, y) = center("Folders")
        val (books, _) = center("Books")

        // The swipe is still leaving Books.
        flick(toRight = false)
        tap(books, y)
        awaitSelected("Books")

        // Genres is at the row's edge, so choosing it slides the row.
        tap(center("Genres").first, y)
        SystemClock.sleep(50)
        tap(folders, y)
        SystemClock.sleep(SETTLE_MS)
        check(!selected("Genres")) { "the tap on the moving row was lost" }
    }

    private fun goToBooks() {
        flick(toRight = false)
        awaitSelected("Library")
        awaitSelected("Books")
    }

    /** The home scenario from its start, on Home. */
    private fun app(reduced: Boolean, test: () -> Unit) {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, reduced)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use {
                awaitSelected("Home")
                test()
            }
        } finally {
            val normal = Intent(context, MainActivity::class.java).apply {
                putExtra(DebugHarness.EXTRA_SCENARIO, "normal")
            }
            ActivityScenario.launch<MainActivity>(normal).close()
        }
    }

    /** Lifts the finger also when [moves] fails: held, it can keep the app from ever being idle. */
    private fun drag(moves: Drag.() -> Unit) {
        val drag = Drag()
        try {
            drag.moves()
        } finally {
            if (drag.down) drag.up(MotionEvent.ACTION_CANCEL)
        }
    }

    /** A finger put down near the left edge. Places are parts of the screen's width. */
    private inner class Drag {
        private val metrics = instrumentation.targetContext.resources.displayMetrics
        private val downTime = SystemClock.uptimeMillis()
        private var at = 0.2f
        var down = true
            private set

        init {
            send(MotionEvent.ACTION_DOWN)
        }

        fun moveTo(to: Float) {
            val from = at
            for (step in 1..20) {
                SystemClock.sleep(STEP_MS)
                at = from + (to - from) * step / 20
                send(MotionEvent.ACTION_MOVE)
            }
        }

        fun up(action: Int = MotionEvent.ACTION_UP) {
            down = false
            send(action)
        }

        private fun send(action: Int) {
            val event = MotionEvent.obtain(
                downTime, SystemClock.uptimeMillis(), action, metrics.widthPixels * at, metrics.heightPixels * 0.6f, 0,
            )
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }

    private fun nodes(): Sequence<AccessibilityNodeInfo> {
        fun below(node: AccessibilityNodeInfo): Sequence<AccessibilityNodeInfo> = sequenceOf(node) +
            (0 until node.childCount).asSequence().mapNotNull(node::getChild).filter { it.refresh() }.flatMap(::below)
        return instrumentation.uiAutomation.rootInActiveWindow?.takeIf { it.refresh() }?.let(::below).orEmpty()
    }

    private fun left(text: String): Int =
        Rect().also { nodes().first { it.text?.toString() == text }.getBoundsInScreen(it) }.left

    private fun center(text: String): Pair<Float, Float> = Rect()
        .also { nodes().first { node -> node.text?.toString() == text }.getBoundsInScreen(it) }
        .let { it.exactCenterX() to it.exactCenterY() }

    private fun tap(x: Float, y: Float) {
        val downTime = SystemClock.uptimeMillis()
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val event = MotionEvent.obtain(downTime, SystemClock.uptimeMillis(), action, x, y, 0)
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }

    private fun longClickABook(): Boolean = nodes()
        .first { it.isLongClickable && it.isVisibleToUser }.performAction(AccessibilityNodeInfo.ACTION_LONG_CLICK)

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
