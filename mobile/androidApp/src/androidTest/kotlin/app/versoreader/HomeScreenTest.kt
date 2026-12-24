package app.versoreader

import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Choreographer
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK
import android.view.accessibility.AccessibilityNodeInfo.ACTION_LONG_CLICK
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.core.view.children
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.core.NotesEditResult
import app.versoreader.shared.core.NotesQuery
import app.versoreader.shared.core.NotesScope
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.VersoCore
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.time.LocalDate
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Home's and the tab bar's real Compose UI on the emulator. */
@RunWith(AndroidJUnit4::class)
class HomeScreenTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun holdingTheWeeklyCardHidesItAndUndoRestoresItWithoutLosingGoalOrHistory() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use { scenario ->
                var coreRef: VersoCore? = null
                scenario.onActivity { coreRef = (it.application as VersoApplication).core }
                val core = coreRef ?: error("core")
                val current = runBlocking {
                    withTimeout(20_000) {
                        core.library.homeSnapshot.filterNotNull().first { it.current != null }
                    }
                }.current ?: error("current book")
                awaitLabel("This week")

                runBlocking { core.stats.setGoal(StatsGoal(StatsGoalKind.Time, 30, 0)) }
                val storage = DebugHarness.resolveStorage(context)
                val settingsFile = File(storage.filesDir, "verso/settings.json")
                await("goal saved") { settingsFile.readInt("daily_reading_goal_mins") == 30 }
                val today = LocalDate.now()
                val statsFile = File(storage.filesDir, "verso/stats/${today.year}.json")
                statsFile.parentFile?.mkdirs()
                val history = """{"version":1,"sessions":[{"id":1,"book_id":"${current.book.id}","date":"${today}","secs":1200,"pages":10}]}"""
                statsFile.writeText(history)

                val card = awaitControl("This week") { it.isClickable || it.isLongClickable }
                assertTrue("long-press weekly card", card.performAction(ACTION_LONG_CLICK))
                click("Hide from Home")
                await("setting hidden") {
                    settingsFile.exists() && !settingsFile.readBool("show_reading_stats", true)
                }
                awaitAbsent("This week")
                assertEquals("history stays", history, statsFile.readText())
                assertEquals(30, settingsFile.readInt("daily_reading_goal_mins"))

                click("Undo")
                await("setting restored") {
                    settingsFile.exists() && settingsFile.readBool("show_reading_stats", false)
                }
                // The restored card refreshes from the core and still sees today's 20 minutes against the 30-minute goal.
                awaitLabel("Today")
                awaitLabel("20 / 30 min")
                assertEquals("history stays", history, statsFile.readText())
                assertEquals(30, settingsFile.readInt("daily_reading_goal_mins"))
            }
        } finally {
            resetToNormal(context)
        }
    }

    @Test
    fun homeAsksForTheWeekAgainWhenItsTabIsShown() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use { scenario ->
                var coreRef: VersoCore? = null
                scenario.onActivity { coreRef = (it.application as VersoApplication).core }
                val core = coreRef ?: error("core")
                val current = runBlocking {
                    withTimeout(20_000) {
                        core.library.homeSnapshot.filterNotNull().first { it.current != null }
                    }
                }.current ?: error("current book")
                awaitLabel("This week")
                runBlocking { core.stats.setGoal(StatsGoal(StatsGoalKind.Time, 30, 0)) }
                val settingsFile = File(DebugHarness.resolveStorage(context).filesDir, "verso/settings.json")
                await("goal saved") { settingsFile.readInt("daily_reading_goal_mins") == 30 }
                // The new goal asks for the week by itself; let that answer land first.
                SystemClock.sleep(1_000)
                awaitAbsent("20 / 30 min")

                click("Library")
                awaitLabel("Books")
                // Written behind the app's back, so only asking again can show it.
                val today = LocalDate.now()
                val statsFile = File(DebugHarness.resolveStorage(context).filesDir, "verso/stats/${today.year}.json")
                statsFile.parentFile?.mkdirs()
                statsFile.writeText(
                    """{"version":1,"sessions":[{"id":1,"book_id":"${current.book.id}","date":"${today}","secs":1200,"pages":10}]}""",
                )
                tapTab("Home")
                awaitLabel("20 / 30 min")
            }
        } finally {
            resetToNormal(context)
        }
    }

    @Test
    fun changedNotesReloadWhenTheirTabIsShown() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "notes")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use { scenario ->
                var coreRef: VersoCore? = null
                scenario.onActivity { coreRef = (it.application as VersoApplication).core }
                val core = coreRef ?: error("core")
                tapTab("Notes")
                val newest = runBlocking {
                    withTimeout(20_000) {
                        var entries = core.notes.entries(NotesQuery(NotesScope.All))
                        while (entries?.entries.isNullOrEmpty()) {
                            delay(100)
                            entries = core.notes.entries(NotesQuery(NotesScope.All))
                        }
                        // The fixtures share their chapters, so some passages are quoted twice.
                        val all = entries!!.entries
                        val once = all.indexOfFirst { entry -> all.count { it.quotation == entry.quotation } == 1 }
                        all[once] to all[once + 1]
                    }
                }
                val (removed, kept) = newest
                awaitText(removed.quotation)

                tapTab("Home")
                awaitAbsentText(removed.quotation)
                val result = runBlocking { core.notes.remove(removed.book.key, removed.id) }
                assertTrue("removed: $result", result is NotesEditResult.Edited)
                tapTab("Notes")
                awaitText(kept.quotation)
                awaitAbsentText(removed.quotation)
            }
        } finally {
            resetToNormal(context)
        }
    }

    /** From Library, the middle tab, which has a page on each side. */
    @Test
    fun theOtherTabsAreBuiltOneAtATimeWhileNothingMoves() = freshTabs { framesBack, _ ->
        var frames = framesBack(2_500) {}
        assertEquals("left alone: $frames", listOf(1, 1), frames.steps())

        // While Notes, gone to first, scrolls on after a flick.
        frames = framesBack(3_500) {
            tapTab("Notes")
            // The slide there is over and the wait begun, but not much longer than the flick lasts.
            SystemClock.sleep(600)
            touches(0.6f to 0.5f)
        }
        assertEquals("flicked: $frames", listOf(1, 1), frames.steps())
        val scrolled = frames.zipWithNext().last { (before, after) -> before.scroll != after.scroll }.second.at
        val built = frames.first { "Home" in it.built }.at
        assertTrue("Home came at $built, too soon after the scroll: $frames", built - scrolled > 400)

        // Under a finger that rests.
        frames = framesBack(1_500) { touches(0.6f to 0.5f, holdMs = 1_600) }
        assertEquals("held: $frames", emptyList<Int>(), frames.steps())
    }

    @Test
    fun aTabGoneToBeforeItIsBuiltIsThereAtOnce() = freshTabs { framesBack, rest ->
        // Coming back slides Library in from a little to the left, which isn't a tab change.
        for ((tab, moved) in listOf<Pair<String, (Float) -> Boolean>>(
            "Home" to { it > rest + 1 },
            "Notes" to { it < rest - 500 },
        )) {
            val frames = framesBack(1_000) { tapTab(tab) }
            assertTrue("$tab came late: $frames", (frames.firstOrNull { tab in it.built }?.at ?: 1_000) < 500)
            val coming = frames.filter { it.libraryLeft?.let(moved) == true }
            assertTrue("$tab came: $frames", coming.isNotEmpty())
            assertTrue("$tab came empty: $frames", coming.all { tab in it.built })
        }
    }

    /** One frame: the tabs whose pages have their content, where Library is and how far a page is scrolled. */
    private data class TabFrame(val at: Long, val built: Set<String>, val libraryLeft: Float?, val scroll: Float) {
        override fun toString() = "$at:${built.joinToString("") { it.take(1) }}@$libraryLeft/$scroll"
    }

    /** How many tabs each frame added that added any. */
    private fun List<TabFrame>.steps() = zipWithNext { a, b -> (b.built - a.built).size }.filter { it > 0 }

    /**
     * Runs with a way to come back to Library from Settings, which makes the tabs' pager anew, and
     * with where Library rests. Coming back gives the frames that changed something in the given
     * time from the first one that shows it, while the given touches run.
     */
    private fun freshTabs(test: (framesBack: (Long, () -> Unit) -> List<TabFrame>, rest: Float) -> Unit) {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "notes")
            putExtra(DebugHarness.EXTRA_RESET, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use { scenario ->
                awaitText("CONTINUE READING")
                // Home's own link to Library, which the tap may hit, moves while the page fills.
                SystemClock.sleep(1_000)
                tapTab("Library")
                awaitLabel("Books")
                SystemClock.sleep(1_000)
                var rest = 0f
                scenario.onActivity { rest = checkNotNull(tabFrame(it.window.decorView, 0).libraryLeft) }
                test({ forMs, touches ->
                    tapTab("Library")
                    SystemClock.sleep(1_000)
                    // The node found may be from before the last way back.
                    await("Settings") { findNode("Settings") { true }?.performAction(ACTION_CLICK) == true }
                    SystemClock.sleep(1_000)
                    lateinit var activity: MainActivity
                    scenario.onActivity { activity = it }
                    tabFramesBack(activity, forMs, touches)
                }, rest)
            }
        } finally {
            resetToNormal(context)
        }
    }

    private fun tabFramesBack(activity: MainActivity, forMs: Long, touches: () -> Unit): List<TabFrame> {
        val frames = mutableListOf<TabFrame>()
        val shown = CountDownLatch(1)
        val done = CountDownLatch(1)
        val handler = Handler(Looper.getMainLooper())
        var start = 0L
        fun sample(): Unit = Choreographer.getInstance().postFrameCallback {
            // Behind the frame's own layout and drawing.
            handler.postAtFrontOfQueue {
                val now = SystemClock.uptimeMillis()
                val frame = tabFrame(activity.window.decorView, now - start)
                if (start == 0L && frame.libraryLeft != null) {
                    start = now
                    shown.countDown()
                }
                if (start != 0L) frames += frame.copy(at = now - start)
                if (start == 0L || now - start < forMs) sample() else done.countDown()
            }
        }
        instrumentation.runOnMainSync {
            activity.onBackPressedDispatcher.onBackPressed()
            sample()
        }
        check(shown.await(10, TimeUnit.SECONDS)) { "Library didn't come back" }
        touches()
        check(done.await(forMs + 10_000, TimeUnit.MILLISECONDS)) { "no frames" }
        return frames.filterIndexed { index, frame ->
            index == 0 || frame.copy(at = 0) != frames[index - 1].copy(at = 0)
        }
    }

    private fun tabFrame(root: View, at: Long): TabFrame {
        fun composeRoot(view: View): RootForTest? = view as? RootForTest
            ?: (view as? ViewGroup)?.children?.firstNotNullOfOrNull(::composeRoot)
        val texts = mutableMapOf<String, SemanticsNode>()
        var scrolled = 0f
        fun read(node: SemanticsNode) {
            node.config.getOrNull(SemanticsProperties.Text)?.forEach { texts[it.text] = node }
            node.config.getOrNull(SemanticsProperties.VerticalScrollAxisRange)?.let { scrolled = maxOf(scrolled, it.value()) }
            node.children.forEach(::read)
        }
        read(checkNotNull(composeRoot(root)).semanticsOwner.unmergedRootSemanticsNode)
        // One text that only this tab's page has.
        val built = mapOf("Home" to "CONTINUE READING", "Library" to "Folders", "Notes" to "Highlights").filterValues { it in texts }.keys
        return TabFrame(at, built, texts["Folders"]?.positionInRoot?.x, scrolled)
    }

    /** One finger in the middle, moving between two parts of the screen's height in 80 ms. */
    private fun touches(move: Pair<Float, Float>, holdMs: Long = 0) {
        val metrics = instrumentation.targetContext.resources.displayMetrics
        val downTime = SystemClock.uptimeMillis()
        // On time by its own clock, however late the emulator takes it, so a flick keeps its speed.
        fun send(action: Int, y: Float, after: Long) {
            SystemClock.sleep((downTime + after - SystemClock.uptimeMillis()).coerceAtLeast(0))
            val event = MotionEvent.obtain(
                downTime, downTime + after, action, metrics.widthPixels * 0.5f, metrics.heightPixels * y, 0,
            )
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
        send(MotionEvent.ACTION_DOWN, move.first, 0)
        for (step in 1..8) {
            send(MotionEvent.ACTION_MOVE, move.first + (move.second - move.first) * step / 8, step * 10L)
        }
        send(MotionEvent.ACTION_UP, move.second, 80 + holdMs)
    }

    /** Taps a tab's label. Read afresh: a cached tab may still say it is the selected one. */
    private fun tapTab(label: String) {
        val bounds = Rect()
        await("tab $label") {
            fun find(node: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
                node?.takeIf { it.refresh() } ?: return null
                if (node.text?.toString() == label) return node
                return (0 until node.childCount).firstNotNullOfOrNull { find(node.getChild(it)) }
            }
            find(instrumentation.uiAutomation.rootInActiveWindow)?.getBoundsInScreen(bounds) != null
        }
        val downTime = SystemClock.uptimeMillis()
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val event = MotionEvent.obtain(downTime, SystemClock.uptimeMillis(), action, bounds.exactCenterX(), bounds.exactCenterY(), 0)
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }

    private fun showsText(text: String): Boolean {
        fun walk(node: AccessibilityNodeInfo?): Boolean {
            node ?: return false
            if (node.text?.contains(text) == true || node.contentDescription?.contains(text) == true) return true
            return (0 until node.childCount).any { walk(node.getChild(it)) }
        }
        return walk(instrumentation.uiAutomation.rootInActiveWindow)
    }

    private fun awaitText(text: String) = await("showing $text") { showsText(text) }

    private fun awaitAbsentText(text: String) = await("gone: $text") { !showsText(text) }

    @Test
    fun tappingTheDisplayedHeroOpensThatBook() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launch = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launch).use { scenario ->
                var coreRef: VersoCore? = null
                scenario.onActivity { coreRef = (it.application as VersoApplication).core }
                val core = coreRef ?: error("core")
                val current = runBlocking {
                    withTimeout(20_000) {
                        core.library.homeSnapshot.filterNotNull().first { it.current != null }
                    }
                }.current ?: error("current book")
                val node = awaitControl(current.book.title) { it.isClickable || it.isLongClickable }
                assertTrue("tap hero", node.performAction(ACTION_CLICK))
                val session = runBlocking {
                    withTimeout(20_000) {
                        core.reader.filterNotNull().first { it.bookId == current.book.id }
                    }
                }
                assertEquals(current.book.id, session.bookId)
            }
        } finally {
            resetToNormal(context)
        }
    }

    private fun resetToNormal(context: Context) {
        val normal = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "normal")
        }
        ActivityScenario.launch<MainActivity>(normal).close()
    }

    private fun findNode(label: String, ready: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo? {
        fun walk(node: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
            node ?: return null
            if (node.text?.toString() == label || node.contentDescription?.toString() == label) {
                var parent: AccessibilityNodeInfo? = node
                while (parent != null) {
                    if ((parent.isClickable || parent.isCheckable || parent.isLongClickable) && ready(parent)) {
                        return parent
                    }
                    parent = parent.parent
                }
                if (ready(node)) return node
            }
            for (index in 0 until node.childCount) {
                walk(node.getChild(index))?.let { return it }
            }
            return null
        }
        return walk(instrumentation.uiAutomation.rootInActiveWindow)
    }

    private fun awaitControl(
        label: String,
        timeoutMs: Long = 20_000,
        ready: (AccessibilityNodeInfo) -> Boolean = { true },
    ): AccessibilityNodeInfo {
        val deadline = SystemClock.uptimeMillis() + timeoutMs
        do {
            findNode(label, ready)?.let { return it }
            SystemClock.sleep(100)
        } while (SystemClock.uptimeMillis() < deadline)
        error("Control unavailable: $label")
    }

    private fun awaitLabel(label: String, timeoutMs: Long = 20_000) {
        awaitControl(label, timeoutMs)
    }

    private fun awaitAbsent(label: String, timeoutMs: Long = 20_000) {
        val deadline = SystemClock.uptimeMillis() + timeoutMs
        while (SystemClock.uptimeMillis() < deadline) {
            if (findNode(label) { true } == null) return
            SystemClock.sleep(100)
        }
        error("Control still present: $label")
    }

    private fun click(label: String) {
        val node = awaitControl(label)
        assertTrue("click $label", node.performAction(ACTION_CLICK))
    }

    private fun await(message: String, timeoutMs: Long = 20_000, condition: () -> Boolean) {
        val deadline = SystemClock.uptimeMillis() + timeoutMs
        do {
            if (condition()) return
            SystemClock.sleep(100)
        } while (SystemClock.uptimeMillis() < deadline)
        error("Timed out: $message")
    }

    private fun File.readBool(key: String, default: Boolean): Boolean =
        runCatching { JSONObject(readText()).optBoolean(key, default) }.getOrDefault(default)

    private fun File.readInt(key: String, default: Int = 0): Int =
        runCatching { JSONObject(readText()).optInt(key, default) }.getOrDefault(default)
}
