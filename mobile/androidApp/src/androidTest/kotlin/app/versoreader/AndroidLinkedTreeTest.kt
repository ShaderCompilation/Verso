package app.versoreader

import android.Manifest
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.core.AndroidLinkedTree
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedProblem
import app.versoreader.shared.core.TreeEntry
import app.versoreader.shared.core.TreeException
import app.versoreader.shared.core.TreeListing
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** What the walk is told about the answers of [TreeProvider]. The walk itself is tested in shared. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 29) // adoptShellPermissionIdentity
class AndroidLinkedTreeTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val tree = AndroidLinkedTree(instrumentation.targetContext.contentResolver)

    @Before
    fun holdTheGrant() = instrumentation.uiAutomation.adoptShellPermissionIdentity(Manifest.permission.MANAGE_DOCUMENTS)

    @After
    fun dropTheGrant() = instrumentation.uiAutomation.dropShellPermissionIdentity()

    private fun folder(id: String) =
        LinkedFolder(DocumentsContract.buildTreeDocumentUri(AUTHORITY, id).toString(), AUTHORITY, id)

    private suspend fun problem(id: String) = try {
        tree.children(folder("root"), id)
        null
    } catch (e: TreeException) {
        e.problem
    }

    @Test
    fun answersKeepWhatIsUnknownAndFailuresSayWhy() = runBlocking {
        val root = folder("root")
        assertEquals("root", tree.root(root))
        val listing = tree.children(root, "root")
        val entries = listOf(
            TreeEntry("sub", "Sub", true, Document.MIME_TYPE_DIR),
            TreeEntry("1", "One.epub", false, "application/epub+zip", 5, 7),
            TreeEntry("2", "Two.epub", false, null, null, null),
        )
        assertEquals(TreeListing(entries), listing)
        assertEquals(LinkedProblem.Loading, tree.children(root, "loading").problem)
        assertEquals(LinkedProblem.Partial, tree.children(root, "error").problem)
        assertEquals(TreeListing(emptyList()), tree.children(root, "empty"))
        // Listed as empty, though the folder itself isn't there.
        assertEquals(LinkedProblem.Missing, problem("gone"))
        assertEquals(LinkedProblem.Access, problem("closed"))
        assertEquals(LinkedProblem.Unavailable, problem("broken"))
    }

    @Test
    fun aHangingProviderHoldsOnlyItsOwnFolder() = runBlocking {
        val stuck = folder("stuck")
        repeat(2) { assertNull(withTimeoutOrNull(300) { tree.children(stuck, "hang") }) }
        // Both of its calls are still out, so it gets no third.
        assertNull(withTimeoutOrNull(300) { tree.children(stuck, "root") })
        withTimeout(5_000) { assertEquals(3, tree.children(folder("root"), "root").entries.size) }
        tree.children(folder("root"), "release")
        withTimeout(5_000) { assertEquals(3, tree.children(stuck, "root").entries.size) }
    }
}

private const val AUTHORITY = "app.versoreader.test.documents"
