package app.versoreader

import android.content.Context
import android.content.Intent
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Launches the Home debug scenario on device and verifies isolated state. */
@RunWith(AndroidJUnit4::class)
class DebugScenarioTest {
    @Test
    fun homeScenarioSeedsIsolatedLibraryWithoutTouchingUserData() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val sentinel = File(context.filesDir, "user-sentinel-${System.nanoTime()}.txt")
        sentinel.writeText("untouched")
        val launchIntent = Intent(context, MainActivity::class.java).apply {
            putExtra(DebugHarness.EXTRA_SCENARIO, "home")
            putExtra(DebugHarness.EXTRA_RESET, true)
            putExtra(DebugHarness.EXTRA_THEME, "light")
            putExtra(DebugHarness.EXTRA_REDUCED_MOTION, true)
        }
        try {
            ActivityScenario.launch<MainActivity>(launchIntent).use { scenario ->
                scenario.onActivity { activity ->
                    val app = activity.application as VersoApplication
                    val home = runBlocking {
                        withTimeout(15_000) {
                            app.core.library.homeSnapshot.filterNotNull().first { it.current != null }
                        }
                    }
                    val library = runBlocking {
                        withTimeout(15_000) {
                            app.core.library.librarySnapshot.filterNotNull().first { it.books.size == 4 }
                        }
                    }
                    assertEquals("The Waves", home.current?.book?.title)
                    assertEquals(4200, home.current?.progress)
                    assertEquals(4, library.books.size)
                    assertTrue(DebugHarness.resolveStorage(context).isolated)
                }
            }
            assertEquals("untouched", sentinel.readText())
        } finally {
            // Return the app to normal mode so subsequent tests use normal storage.
            val normalIntent = Intent(context, MainActivity::class.java).apply {
                putExtra(DebugHarness.EXTRA_SCENARIO, "normal")
            }
            ActivityScenario.launch<MainActivity>(normalIntent).close()
            sentinel.delete()
        }
    }
}
