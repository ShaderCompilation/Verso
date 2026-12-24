package app.versoreader

import android.content.Context
import android.os.ParcelFileDescriptor
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.AndroidVersoCore
import app.versoreader.shared.core.ImportResult
import app.versoreader.shared.core.LentPixels
import app.versoreader.shared.core.OpenReaderResult
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.reader.AndroidPageDecoder
import java.io.File
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Kotlin over the real Rust library: events reach a flow, and a lent page is read in place. */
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

    @Test
    fun aLentPageIsCopiedIntoABitmapAlsoAfterTheReaderClosed() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "lent-page-test-${System.nanoTime()}")
        val core = AndroidVersoCore(
            filesDir = File(root, "files").absolutePath,
            cacheDir = File(root, "cache").absolutePath,
            assets = context.assets,
            engineMarker = "bridge-test",
        )
        val decoder = AndroidPageDecoder(context)
        fun copy(pixels: LentPixels): IntArray {
            val bitmap = runBlocking { decoder.loadPage(pixels) }!!.bitmap!!.asAndroidBitmap()
            assertEquals(WIDTH to HEIGHT, bitmap.width to bitmap.height)
            return IntArray(WIDTH * HEIGHT).also { bitmap.getPixels(it, 0, WIDTH, 0, 0, WIDTH, HEIGHT) }
        }
        try {
            val text = File(root.apply { mkdirs() }, "lent.txt").apply { writeText("A page to lend. ".repeat(400)) }
            val fd = ParcelFileDescriptor.open(text, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
            runBlocking {
                withTimeout(60_000) {
                    core.library.librarySnapshot.filterNotNull().first()
                    val book = (core.library.importBook(fd, "lent.txt", "text/plain") as ImportResult.Imported).book
                    val opened = core.openReader(book.id, ReaderScreen(WIDTH, HEIGHT, 440)) as OpenReaderResult.Opened
                    val page = opened.session.page.filterNotNull().first()
                    val pixels = opened.session.pixels(page)!!
                    val before = copy(pixels)
                    assertTrue("text on a page", before.toSet().size > 2)
                    assertTrue("opaque", before.all { it ushr 24 == 0xFF })

                    assertTrue(opened.session.close())
                    assertNull("the reader closed", opened.session.pixels(page))
                    assertArrayEquals("still there", before, copy(pixels))
                    pixels.close()
                    assertNull("closed, so never read again", decoder.loadPage(pixels))
                }
            }
        } finally {
            core.close()
            root.deleteRecursively()
        }
    }

    private companion object {
        const val WIDTH = 1080
        const val HEIGHT = 2200
    }
}
