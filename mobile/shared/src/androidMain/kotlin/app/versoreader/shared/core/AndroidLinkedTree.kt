package app.versoreader.shared.core

import android.content.ContentProviderClient
import android.content.ContentResolver
import android.database.Cursor
import android.net.Uri
import android.os.CancellationSignal
import android.os.Process
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.FileNotFoundException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Semaphore

/**
 * [LinkedTree] over DocumentsContract. A provider's call can't be interrupted, so each runs on a
 * thread that may be left behind. A folder has [TreeWalk.CALLS] of them at most, and one left
 * behind counts until the provider answers.
 */
class AndroidLinkedTree(private val resolver: ContentResolver) : LinkedTree {
    private val calls = ConcurrentHashMap<String, Semaphore>()
    private val threads = Executors.newCachedThreadPool { work ->
        Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
            work.run()
        }, "verso-folders").apply { isDaemon = true }
    }

    override fun root(folder: LinkedFolder): String = DocumentsContract.getTreeDocumentId(Uri.parse(folder.uri))

    override suspend fun children(folder: LinkedFolder, id: String): TreeListing {
        val slots = calls.getOrPut(folder.uri) { Semaphore(TreeWalk.CALLS) }
        slots.acquire()
        return suspendCancellableCoroutine { continuation ->
            val signal = CancellationSignal()
            continuation.invokeOnCancellation { signal.cancel() }
            val work = Runnable {
                val listing = try {
                    runCatching { list(Uri.parse(folder.uri), id, signal) }
                } finally {
                    slots.release()
                }
                listing.fold(continuation::resume) { continuation.resumeWithException(it.asTreeException()) }
            }
            try {
                threads.execute(work)
            } catch (e: Throwable) {
                slots.release()
                continuation.resumeWithException(e.asTreeException())
            }
        }
    }

    private fun Throwable.asTreeException() = this as? TreeException ?: TreeException(
        when (this) {
            is SecurityException -> LinkedProblem.Access
            is FileNotFoundException, is IllegalArgumentException -> LinkedProblem.Missing
            else -> LinkedProblem.Unavailable
        },
        this,
    )

    private fun list(tree: Uri, id: String, signal: CancellationSignal): TreeListing {
        // Not resolver.query: its cursor ties this process's life to the provider's.
        val client = resolver.acquireUnstableContentProviderClient(tree) ?: throw TreeException(LinkedProblem.Unavailable)
        return client.use {
            val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
            // DocumentsProvider answers null when it doesn't find the folder.
            val listing = client.query(uri, COLUMNS, null, null, null, signal)?.use(::read)
                ?: throw TreeException(LinkedProblem.Missing)
            // An empty folder takes its books out of the library, so it must really be there.
            if (listing.entries.isEmpty() && !client.isFolder(DocumentsContract.buildDocumentUriUsingTree(tree, id), signal)) {
                throw TreeException(LinkedProblem.Missing)
            }
            listing
        }
    }

    private fun ContentProviderClient.isFolder(uri: Uri, signal: CancellationSignal): Boolean =
        query(uri, arrayOf(Document.COLUMN_MIME_TYPE), null, null, null, signal)?.use {
            it.moveToFirst() && it.getString(0) == Document.MIME_TYPE_DIR
        } ?: false

    private fun read(cursor: Cursor): TreeListing {
        val extras = cursor.extras
        var problem = when {
            extras?.getBoolean(DocumentsContract.EXTRA_LOADING) == true -> LinkedProblem.Loading
            extras?.getString(DocumentsContract.EXTRA_ERROR) != null -> LinkedProblem.Partial
            else -> null
        }
        // Providers may leave out or reorder columns.
        val (id, name, type, size, modified) = COLUMNS.map(cursor::getColumnIndex)
        fun text(column: Int) = if (column < 0) null else cursor.getString(column)
        fun number(column: Int) = if (column < 0 || cursor.isNull(column)) null else cursor.getLong(column)
        val entries = ArrayList<TreeEntry>(cursor.count)
        while (cursor.moveToNext()) {
            val mime = text(type)
            val document = text(id)
            if (document == null) {
                problem = problem ?: LinkedProblem.Partial
                continue
            }
            entries += TreeEntry(
                id = document,
                name = text(name).orEmpty(),
                folder = mime == Document.MIME_TYPE_DIR,
                mimeType = mime,
                size = number(size),
                modifiedMs = number(modified),
            )
        }
        return TreeListing(entries, problem)
    }

    private companion object {
        val COLUMNS = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
        )
    }
}
