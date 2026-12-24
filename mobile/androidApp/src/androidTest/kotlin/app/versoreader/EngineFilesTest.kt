package app.versoreader

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.EngineFiles
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Engine assets extract on first run and again only when the version changes. */
@RunWith(AndroidJUnit4::class)
class EngineFilesTest {
    @Test
    fun engineFilesExtractOncePerVersion() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "engine-test-${System.nanoTime()}")
        val data = File(root, "verso")
        try {
            val first = EngineFiles(context.assets, data, "1.0")
            assertTrue("first run extracts", first.extractIfNeeded())
            assertTrue(File(data, "cre/epub.css").isFile)
            assertTrue(File(data, "cre/html5.css").isFile)
            assertTrue(File(data, "cre/fb2.css").isFile)
            assertTrue(File(data, "cre/hyph/English_US.pattern").isFile)
            assertTrue(File(data, "fonts/Literata-Regular.ttf").isFile)
            assertTrue(File(data, "fonts/Literata-SemiBoldItalic.ttf").isFile)

            val probe = File(data, "cre/epub.css")
            probe.writeText("kept")
            assertFalse("same version skips extraction", first.extractIfNeeded())
            assertEquals("kept", probe.readText())

            // Font packs are subfolders of the fonts folder and must survive
            // re-extraction; top-level book fonts are refreshed.
            val pack = File(data, "fonts/serif/Charis-Regular.ttf")
            pack.parentFile?.mkdirs()
            pack.writeText("pack")
            assertTrue("a new version extracts again", EngineFiles(context.assets, data, "2.0").extractIfNeeded())
            assertNotEquals("kept", probe.readText())
            assertTrue(File(data, "fonts/serif/Charis-Regular.ttf").isFile)
            assertEquals("pack", pack.readText())

            // A restored marker alone is not enough: missing required files
            // trigger extraction again.
            val epub = File(data, "cre/epub.css")
            assertTrue("delete test file", epub.delete())
            val sameVersion = EngineFiles(context.assets, data, "2.0")
            assertTrue("missing engine CSS extracts again", sameVersion.extractIfNeeded())
            assertTrue(epub.isFile)
            val font = File(data, "fonts/Lora-Regular.ttf")
            assertTrue("delete test file", font.delete())
            assertTrue("missing engine font extracts again", sameVersion.extractIfNeeded())
            assertTrue(font.isFile)
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun wordFormsAreRestoredBesideOtherPacks() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "wordforms-test-${System.nanoTime()}")
        val data = File(root, "verso")
        try {
            val first = EngineFiles(context.assets, data, "1.0")
            assertTrue("first run extracts", first.extractWordForms())
            val pack = File(data, "wordforms/ru.vwf")
            val bytes = pack.length()
            assertTrue(bytes > 1_000_000)
            assertFalse("same version skips extraction", first.extractWordForms())

            val other = File(data, "wordforms/de.vwf")
            other.writeText("kept")
            assertTrue("delete test file", pack.delete())
            assertTrue("a missing pack is restored", first.extractWordForms())
            assertEquals(bytes, pack.length())
            pack.writeText("old")
            assertTrue("a new version replaces the pack", EngineFiles(context.assets, data, "2.0").extractWordForms())
            assertEquals(bytes, pack.length())
            assertEquals("kept", other.readText())
        } finally {
            root.deleteRecursively()
        }
    }
}
