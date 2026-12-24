package app.versoreader

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Verifies deterministic scenario seeding, repeatable reset, and user-data isolation. */
class DebugScenarioSeederTest {
    private val fixturesDir = File("src/debug/assets/debug-fixtures")

    @Test
    fun repeatableResetRestoresCleanStateWithoutTouchingUserData() {
        val tempRoot = Files.createTempDirectory("verso-debug-seeder-test").toFile()
        try {
            val userFiles = File(tempRoot, "user-files").apply { mkdirs() }
            val userCache = File(tempRoot, "user-cache").apply { mkdirs() }
            val userBook = File(userFiles, "books/my-book.epub").apply {
                parentFile?.mkdirs()
                writeText("user-book-bytes")
            }
            val userState = File(userFiles, "verso/settings.json").apply {
                parentFile?.mkdirs()
                writeText("""{"language":"en"}""")
            }
            val userCacheFile = File(userCache, "cache.bin").apply { writeText("cached") }

            val scenarioRoot = File(tempRoot, "no-backup/verso-debug/scenarios/home")
            val seeder = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = scenarioRoot,
            )

            val firstIds = seeder.seed(DebugScenario.Home)
            assertEquals(4, firstIds.size)
            val firstSnapshot = snapshotTree(scenarioRoot)

            // Dirty the isolated scenario directory as a user or test session would.
            File(scenarioRoot, "files/books/extra.epub").writeText("stray")
            File(scenarioRoot, "files/verso/books/${firstIds.first()}.json").writeText("""{"progress":9999}""")
            File(scenarioRoot, "files/books/Fiction/the-waves.epub").delete()

            val secondIds = seeder.seed(DebugScenario.Home)
            assertEquals(firstIds, secondIds)
            val secondSnapshot = snapshotTree(scenarioRoot)

            assertEquals(firstSnapshot.keys, secondSnapshot.keys)
            for ((path, bytes) in firstSnapshot) {
                assertArrayEquals("reset file $path differs", bytes, secondSnapshot[path])
            }
            assertFalse(File(scenarioRoot, "files/books/extra.epub").exists())

            // User directories remain completely untouched.
            assertEquals("user-book-bytes", userBook.readText())
            assertEquals("""{"language":"en"}""", userState.readText())
            assertEquals("cached", userCacheFile.readText())
            assertEquals(setOf("books/my-book.epub", "verso/settings.json"), snapshotTree(userFiles).keys)
            assertEquals(setOf("cache.bin"), snapshotTree(userCache).keys)
        } finally {
            tempRoot.deleteRecursively()
        }
    }

    @Test
    fun scenarioAliasesAndBookCountsAreDeterministic() {
        assertEquals(DebugScenario.Home, parseScenario("home"))
        assertEquals(DebugScenario.Home, parseScenario("default"))
        assertEquals(DebugScenario.Empty, parseScenario("empty"))
        assertEquals(DebugScenario.Single, parseScenario("single"))
        assertEquals(DebugScenario.FirstLaunch, parseScenario("first-launch"))
        assertEquals(DebugScenario.Notes, parseScenario("notes"))
        assertEquals(DebugScenario.LastPages, parseScenario("last-pages"))
        assertEquals(DebugScenario.LastPages, parseScenario("finish"))
        assertEquals(DebugScenario.Folders, parseScenario("folders"))
        assertEquals(DebugScenario.Stats, parseScenario("stats"))
        assertNull(parseScenario("unknown"))
        assertTrue(DebugHarness.isScenarioControlAvailable)

        val tempRoot = Files.createTempDirectory("verso-debug-scenarios-test").toFile()
        try {
            val emptyRoot = File(tempRoot, "empty")
            val emptyIds = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = emptyRoot,
            ).seed(DebugScenario.Empty)
            assertTrue(emptyIds.isEmpty())

            val singleRoot = File(tempRoot, "single")
            val singleIds = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = singleRoot,
            ).seed(DebugScenario.Single)
            assertEquals(1, singleIds.size)

            // Notes seeds the same four books plus their saved passages, one deleted book's too.
            val notesRoot = File(tempRoot, "notes")
            val notesIds = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = notesRoot,
            ).seed(DebugScenario.Notes)
            assertEquals(4, notesIds.size)
            val annotations = File(notesRoot, "files/verso/annotations")
            assertTrue(File(annotations, "book-${notesIds.first()}.json").isFile)
            assertTrue(File(annotations, "waves-2.json").isFile)
            assertTrue(File(annotations, "book-persuasion-removed.json").isFile)

            // Last pages: Dune near its end, and its later volumes unread beside it.
            val lastPagesRoot = File(tempRoot, "last-pages")
            val lastPagesIds = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = lastPagesRoot,
            ).seed(DebugScenario.LastPages)
            assertEquals(3, lastPagesIds.size)
            assertTrue(
                File(lastPagesRoot, "files/verso/books/${lastPagesIds.first()}.json")
                    .readText().contains("\"progress\":9700"),
            )
            assertFalse(File(lastPagesRoot, "files/verso/books/${lastPagesIds[1]}.json").exists())
            assertFalse(File(lastPagesRoot, "files/verso/books/${lastPagesIds.last()}.json").exists())
            val reading = File(lastPagesRoot, "files/verso/stats/2026.json")
            assertTrue(reading.isFile)
            assertTrue("the read's first sitting is seeded", reading.readText().contains("\"secs\":2760"))

            // Stats: the Home books with a year of sessions and finish dates
            // the statistics model really reads.
            val statsRoot = File(tempRoot, "stats")
            val statsIds = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = statsRoot,
            ).seed(DebugScenario.Stats)
            assertEquals(4, statsIds.size)
            val statsDir = File(statsRoot, "files/verso/stats")
            val years = statsDir.listFiles().orEmpty().filter { it.name.endsWith(".json") && it.name != "books.json" }
            assertTrue("the history spans at least a year", years.size >= 2)
            assertTrue("sessions are seeded", years.any { it.readText().contains("\"sessions\":[") })
            assertTrue("finish dates are seeded", File(statsDir, "books.json").readText().contains("\"finished_dates\""))
            // A deleted book: its statistics stay, its reading state doesn't.
            assertTrue(
                "the removed book is named",
                File(statsDir, "books.json").readText().contains("The Vanished Volume"),
            )
            assertFalse(File(statsRoot, "files/verso/books/gone-book.json").exists())
            assertTrue(
                "a finished book's state agrees with its record",
                File(statsRoot, "files/verso/books/${statsIds[1]}.json").readText().contains("\"finished\":true"),
            )

            // Folders: an empty folder, one, two and three books, and Plain
            // mixing two books without cover art with one that has it.
            val foldersRoot = File(tempRoot, "folders")
            val foldersIds = DebugScenarioSeeder(
                assetOpener = { asset -> File(fixturesDir, asset).inputStream() },
                scenarioRoot = foldersRoot,
            ).seed(DebugScenario.Folders)
            assertEquals(9, foldersIds.size)
            assertEquals(9, foldersIds.toSet().size)
            assertTrue(File(foldersRoot, "files/books/Empty").isDirectory)
            assertEquals(0, File(foldersRoot, "files/books/Empty").listFiles()!!.size)
            assertEquals(1, File(foldersRoot, "files/books/One").listFiles()!!.size)
            assertEquals(2, File(foldersRoot, "files/books/Two").listFiles()!!.size)
            assertEquals(3, File(foldersRoot, "files/books/Many").listFiles()!!.size)
            assertTrue(File(foldersRoot, "files/books/Plain/Field Notes.epub").isFile)
        } finally {
            tempRoot.deleteRecursively()
        }
    }

    private fun snapshotTree(root: File): Map<String, ByteArray> =
        root.walkTopDown()
            .filter { it.isFile }
            .associate { file -> file.relativeTo(root).invariantSeparatorsPath to file.readBytes() }
}
