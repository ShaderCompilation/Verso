package app.versoreader

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.AndroidVersoCore
import java.io.File
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** The real Rust library worker wakes Kotlin's dispatcher and reaches a flow. */
@RunWith(AndroidJUnit4::class)
class BridgeTest {
    @Test
    fun eventsFromABackgroundRustThreadReachAStateFlow() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "bridge-test-${System.nanoTime()}")
        val core = AndroidVersoCore(
            filesDir = File(root, "files").absolutePath,
            cacheDir = File(root, "cache").absolutePath,
            assets = context.assets,
            engineMarker = "bridge-test",
        )
        try {
            val snapshot = runBlocking {
                withTimeout(15_000) { core.library.librarySnapshot.filterNotNull().first() }
            }
            assertTrue("an empty library snapshot reaches the StateFlow", snapshot.books.isEmpty())
        } finally {
            core.close()
            root.deleteRecursively()
        }
    }
}
