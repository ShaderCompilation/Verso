package app.versoreader

import android.content.Context
import android.content.Intent
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookActionResult
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Shared Home actions and Undo cross the real Android bridge into Rust. */
@RunWith(AndroidJUnit4::class)
class HomeBridgeTest {
    @Test
    fun statusPinAndUndoActionsReachHomeThroughTheBridge() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val launchIntent = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launchIntent).use { scenario ->
                scenario.onActivity { activity ->
                    val core = (activity.application as VersoApplication).core
                    val initial = runBlocking {
                        withTimeout(15_000) {
                            core.library.homeSnapshot.filterNotNull().first { it.current != null && it.others.size >= 2 }
                        }
                    }
                    assertEquals(true, initial.current?.started)
                    val target = initial.others.first().book
                    assertNotEquals(initial.current?.book?.id, target.id)

                    fun apply(action: BookAction): BookActionResult = runBlocking {
                        withTimeout(15_000) { core.bookActions.applyBookAction(action, listOf(target.id)) }
                    } ?: error("$action was refused")

                    fun undo(result: BookActionResult) {
                        val undone = runBlocking {
                            withTimeout(15_000) { core.bookActions.undoBookAction(result.undo!!) }
                        }
                        assertEquals(BookActionResult(listOf(target.id)), undone)
                    }

                    assertEquals(listOf(target.id), apply(BookAction.Pin).changed)
                    val pinned = runBlocking {
                        withTimeout(15_000) {
                            core.library.homeSnapshot.filterNotNull().first { home ->
                                home.others.any { it.book.id == target.id && it.pinned }
                            }
                        }
                    }
                    assertEquals(1, pinned.others.count { it.book.id == target.id })

                    val finish = apply(BookAction.MarkFinished)
                    runBlocking {
                        withTimeout(15_000) {
                            core.library.homeSnapshot.filterNotNull().first { home ->
                                home.others.any { it.book.id == target.id && it.pinned && it.finished }
                            }
                        }
                    }

                    undo(finish)
                    runBlocking {
                        withTimeout(15_000) {
                            core.library.homeSnapshot.filterNotNull().first { home ->
                                home.others.any { it.book.id == target.id && it.pinned && !it.finished }
                            }
                        }
                    }

                    val hide = apply(BookAction.HideFromHome)
                    runBlocking {
                        withTimeout(15_000) {
                            core.library.homeSnapshot.filterNotNull().first { home ->
                                home.others.none { it.book.id == target.id } &&
                                    home.current?.book?.id != target.id
                            }
                        }
                    }

                    undo(hide)
                    runBlocking {
                        withTimeout(15_000) {
                            core.library.homeSnapshot.filterNotNull().first { home ->
                                home.others.any { it.book.id == target.id && it.pinned && !it.finished }
                            }
                        }
                    }
                }
            }
        } finally {
            val normalIntent = Intent(context, MainActivity::class.java).apply {
                putExtra(DebugHarness.EXTRA_SCENARIO, "normal")
            }
            ActivityScenario.launch<MainActivity>(normalIntent).close()
        }
    }
}
