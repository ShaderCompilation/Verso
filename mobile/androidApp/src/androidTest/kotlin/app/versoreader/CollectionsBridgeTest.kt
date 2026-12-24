package app.versoreader

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.AndroidVersoCore
import app.versoreader.shared.core.CollectionAction
import app.versoreader.shared.core.CollectionError
import app.versoreader.shared.core.CollectionResult
import app.versoreader.shared.core.CollectionSummary
import java.io.File
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Collection edits, queries, Undo and persistence cross the real Android bridge. */
@RunWith(AndroidJUnit4::class)
class CollectionsBridgeTest {
    private fun core(root: File, context: Context) = AndroidVersoCore(
        filesDir = File(root, "files").absolutePath,
        cacheDir = File(root, "cache").absolutePath,
        assets = context.assets,
        engineMarker = "collections-bridge-test",
    )

    @Test
    fun collectionEditsUndoAndQueriesReachRustAndSurviveRestart() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "collections-bridge-${System.nanoTime()}")
        var first = core(root, context)
        try {
            runBlocking {
                withTimeout(15_000) { first.library.librarySnapshot.filterNotNull().first() }
                val created = withTimeout(15_000) { first.library.createCollection("  Favorites  ", emptyList()) }
                    ?: error("create refused")
                assertNull(created.error)
                assertEquals(CollectionAction.Create, created.change?.action)
                assertEquals("Favorites", created.change?.name)
                val id = created.change!!.id

                val renamed = withTimeout(15_000) { first.library.renameCollection(id, "Stories") }
                    ?: error("rename refused")
                assertEquals(CollectionAction.Rename, renamed.change?.action)
                assertEquals("Stories", renamed.change?.name)

                val undone = withTimeout(15_000) { first.library.undoCollectionEdit(renamed.undo!!) }
                    ?: error("undo refused")
                assertNull(undone.error)
                assertEquals(CollectionAction.Undo, undone.change?.action)
                assertEquals("Favorites", undone.change?.collections?.firstOrNull()?.name)

                assertEquals(
                    CollectionResult.Loaded(emptyList<String>()),
                    first.library.collectionsHolding(emptyList()),
                )
                val listedResult = first.library.collections()
                val listed = (listedResult as? CollectionResult.Loaded)?.value ?: error("collection list: $listedResult")
                assertEquals(listOf("Favorites"), listed.map(CollectionSummary::name))
                assertEquals(0, listed.single().availableCount)
            }
        } finally {
            first.close()
        }
        // A new core on the same folders reads the saved collection after restart.
        val second = core(root, context)
        try {
            runBlocking {
                withTimeout(15_000) { second.library.librarySnapshot.filterNotNull().first() }
                val listedResult = second.library.collections()
                val listed =
                    (listedResult as? CollectionResult.Loaded)?.value ?: error("collection list after restart: $listedResult")
                assertEquals(listOf("Favorites"), listed.map(CollectionSummary::name))
            }
        } finally {
            second.close()
            root.deleteRecursively()
        }
    }

    @Test
    fun aNewerCollectionsFileReturnsItsErrorAndIsNotOverwritten() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val root = File(context.cacheDir, "collections-bridge-bad-${System.nanoTime()}")
        val data = File(root, "files/verso")
        data.mkdirs()
        val file = File(data, "collections.json")
        val newer = """{"version":2,"collections":[]}"""
        file.writeText(newer)
        val core = core(root, context)
        try {
            runBlocking {
                withTimeout(15_000) { core.library.librarySnapshot.filterNotNull().first() }
                val listed = withTimeout(15_000) { core.library.collections() }
                val failed = listed as? CollectionResult.Failed ?: error("expected a failure: $listed")
                assertTrue(failed.error is CollectionError.Failed)
                val holding = withTimeout(15_000) { core.library.collectionsHolding(emptyList()) }
                val holdingFailed = holding as? CollectionResult.Failed ?: error("expected a failure: $holding")
                assertTrue(holdingFailed.error is CollectionError.Failed)
                assertEquals(newer, file.readText())
                assertFalse(File(data, "collections.json.bad").exists())
            }
        } finally {
            core.close()
            root.deleteRecursively()
        }
    }
}
