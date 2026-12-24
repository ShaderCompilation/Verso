package app.versoreader

import android.content.Intent
import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import android.provider.DocumentsContract
import app.versoreader.shared.imports.AndroidImporter
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportDocument
import app.versoreader.shared.imports.ImportNotice
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.take
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AndroidImporterTest {
    @Test
    fun onlyFreshContentUrisStartAnImport() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        fun share(uri: String) = Intent(Intent.ACTION_SEND)
            .setType("application/epub+zip")
            .putExtra(Intent.EXTRA_STREAM, Uri.parse(uri))

        importer.onIntent(share("file:///data/data/app.versoreader/files/verso/settings.json"))
        importer.onIntent(
            share("content://example/recent.epub").addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY),
        )
        importer.onIntent(share("content://example/book.epub"))

        val batch = withTimeout(5_000) { importer.incoming.first() }
        assertEquals(listOf("book.epub"), batch.map { it.displayName })
    }

    @Test
    fun temporaryAccessDocumentIdentityAndMimeFallbackAreCarried() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        val document = DocumentsContract.buildDocumentUri("app.versoreader.test.documents", "doc-1")
        val temporary = Intent(Intent.ACTION_SEND)
            .setType("application/epub+zip")
            .putExtra(Intent.EXTRA_STREAM, document)
        importer.onIntent(temporary)
        val shared = withTimeout(5_000) { importer.incoming.first().single() }
        assertEquals(ImportDocument("app.versoreader.test.documents", "doc-1"), shared.document)
        assertEquals("doc-1", shared.displayName)
        assertEquals("application/epub+zip", shared.mimeType)
        assertEquals(true, shared.temporary)

        importer.onIntent(
            Intent(Intent.ACTION_VIEW)
                .setData(document)
                .addFlags(
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
                ),
        )
        val persisted = withTimeout(5_000) { importer.incoming.first().single() }
        assertEquals(false, persisted.temporary)
    }

    @Test
    fun multipleIntentsAndDuplicateShareUrisKeepEveryBookOnce() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        val first = Uri.parse("content://example/first.epub")
        val second = Uri.parse("content://example/second.epub")
        importer.onIntent(
            Intent(Intent.ACTION_SEND_MULTIPLE)
                .setType("application/epub+zip")
                .putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(first, first, second)),
        )
        importer.onIntent(
            Intent(Intent.ACTION_SEND)
                .setType("application/epub+zip")
                .putExtra(Intent.EXTRA_STREAM, first),
        )
        val batches = withTimeout(5_000) { importer.incoming.take(2).toList() }
        assertEquals(listOf("first.epub", "second.epub"), batches[0].map { it.displayName })
        assertEquals(listOf("first.epub"), batches[1].map { it.displayName })
    }

    @Test
    fun aTemporaryFolderGrantExplainsThatItCannotBeLinked() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        val tree = DocumentsContract.buildTreeDocumentUri("app.versoreader.test.documents", "root")
        importer.attachPicker("test", launch = {}, launchFolder = { importer.onFolderResult(tree) })
        val pick = withTimeout(5_000) { importer.pickFolder() }
        assertEquals(true, pick is FolderPick.Temporary)
        assertEquals(false, pick is FolderPick.Linked)
    }

    @Test
    fun aFolderPickReturningAfterTheCallerIsGoneIsDeliveredLate() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        val tree = DocumentsContract.buildTreeDocumentUri("app.versoreader.test.documents", "late")
        importer.onFolderResult(tree)
        val pick = withTimeout(5_000) { importer.lateFolders.first() }
        assertEquals(true, pick is FolderPick.Temporary)
    }

    @Test
    fun aCancelledFolderPickReturnsNull() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        importer.attachPicker("test", launch = {}, launchFolder = { importer.onFolderResult(null) })
        assertEquals(null, withTimeout(5_000) { importer.pickFolder() })
    }

    @Test
    fun aShareWithNoContentUriReportsNothingToImport() = runBlocking {
        val importer = AndroidImporter(InstrumentationRegistry.getInstrumentation().targetContext)
        importer.onIntent(
            Intent(Intent.ACTION_SEND)
                .setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT, "https://example.com"),
        )

        val notice = withTimeout(5_000) { importer.notices.first() }
        assertEquals(ImportNotice.NothingShared, notice)
    }
}
