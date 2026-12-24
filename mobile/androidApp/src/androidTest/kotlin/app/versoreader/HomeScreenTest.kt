package app.versoreader

import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.os.SystemClock
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK
import android.view.accessibility.AccessibilityNodeInfo.ACTION_LONG_CLICK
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
