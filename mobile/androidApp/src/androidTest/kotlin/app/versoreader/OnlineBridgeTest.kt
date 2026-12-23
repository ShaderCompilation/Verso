package app.versoreader

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.AndroidVersoCore
import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.OnlineEvent
import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.WikipediaResult
import java.io.File
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** A refused query crosses the real bridge both ways; nothing goes to the network. */
@RunWith(AndroidJUnit4::class)
class OnlineBridgeTest {
    @Test
    fun aQueryOverTheLimitIsRefusedThroughTheBridge() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "online-bridge-test-${System.nanoTime()}")
        val core = AndroidVersoCore(
            filesDir = File(root, "files").absolutePath,
            cacheDir = File(root, "cache").absolutePath,
            assets = context.assets,
            engineMarker = "online-bridge-test",
        )
        try {
            runBlocking {
                withTimeout(15_000) {
                    core.library.librarySnapshot.filterNotNull().first()
                    val answer = async(start = CoroutineStart.UNDISPATCHED) { core.online.events.first() }
                    val id = core.online.wikipedia("𝄞".repeat(301), "en")
                    val refused = WikipediaResult.Failed(OnlineError.TooLong(301, 300), retryable = false)
                    assertEquals(OnlineEvent.Wikipedia(id!!, refused), answer.await())
                    assertEquals("𝄞".repeat(300), core.online.shorten("𝄞".repeat(301), OnlineTool.Wikipedia))
                }
            }
        } finally {
            core.close()
            root.deleteRecursively()
        }
    }
}
