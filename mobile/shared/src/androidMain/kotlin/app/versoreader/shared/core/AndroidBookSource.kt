package app.versoreader.shared.core

import android.content.ContentResolver
import android.content.Intent
import android.database.Cursor
import android.net.Uri
import android.os.CancellationSignal
import android.system.OsConstants
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.FileNotFoundException
import uniffi.verso_mobile.BookSource
import uniffi.verso_mobile.DocumentCapabilities
import uniffi.verso_mobile.ProviderDocument
import uniffi.verso_mobile.ProviderDocumentReply
import uniffi.verso_mobile.ProviderListing
import uniffi.verso_mobile.ProviderMutation
import uniffi.verso_mobile.ProviderProblem

/** Android owns permission persistence. App storage holds only the routes for
 * reusing these grants. The calls run on workers, away from the dispatcher. */
class AndroidBookSource(internal val resolver: ContentResolver) : BookSource {
    private val read = Intent.FLAG_GRANT_READ_URI_PERMISSION
    private val write = Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    fun persist(tree: Uri, label: String): LinkedFolder {
        require(tree.scheme == ContentResolver.SCHEME_CONTENT && DocumentsContract.isTreeUri(tree))
        val authority = requireNotNull(tree.authority)
        try {
            resolver.takePersistableUriPermission(tree, read or write)
        } catch (_: SecurityException) {
            resolver.takePersistableUriPermission(tree, read)
        }
        return LinkedFolder(tree.toString(), authority, label)
    }

    /** Releases a folder's persisted grants after the core saved its unlink. */
    fun releaseTree(tree: Uri) {
        try {
            resolver.releasePersistableUriPermission(tree, read or write)
        } catch (_: SecurityException) {
            try {
                resolver.releasePersistableUriPermission(tree, read)
            } catch (e: Exception) {
                VersoLog.w("BookSource", "releasing URI grant for $tree failed: $e")
            }
        } catch (e: Exception) {
            VersoLog.w("BookSource", "releasing URI grant for $tree failed: $e")
        }
    }

    private fun document(treeUri: String, documentId: String): Uri {
        val tree = Uri.parse(treeUri)
        require(tree.scheme == ContentResolver.SCHEME_CONTENT && DocumentsContract.isTreeUri(tree))
        return DocumentsContract.buildDocumentUriUsingTree(tree, documentId)
    }

    override fun openBook(treeUri: String, documentId: String): Int = try {
        resolver.openFileDescriptor(document(treeUri, documentId), "r")?.use { it.detachFd() } ?: -OsConstants.EIO
    } catch (_: SecurityException) {
        -OsConstants.EACCES
    } catch (_: FileNotFoundException) {
        // Android says the same when the provider itself can't be reached.
        if (reachable(treeUri)) -OsConstants.ENOENT else -OsConstants.ENODEV
    } catch (_: Exception) {
        -OsConstants.EIO
    }

    private fun reachable(treeUri: String): Boolean = try {
        resolver.acquireUnstableContentProviderClient(Uri.parse(treeUri))?.use { true } ?: false
    } catch (_: Exception) {
        false
    }

    /** Providers write an unknown date as null, and Java's file API as zero. */
    override fun modifiedMs(treeUri: String, documentId: String): ULong? = try {
        val columns = arrayOf(Document.COLUMN_LAST_MODIFIED)
        resolver.query(document(treeUri, documentId), columns, null, null, null)?.use {
            if (it.moveToFirst() && !it.isNull(0)) it.getLong(0).takeIf { ms -> ms > 0 }?.toULong() else null
        }
    } catch (_: Exception) {
        null
    }

    override fun rootDocument(treeUri: String): ProviderDocumentReply = try {
        val tree = Uri.parse(treeUri)
        require(tree.scheme == ContentResolver.SCHEME_CONTENT && DocumentsContract.isTreeUri(tree))
        val root = DocumentsContract.getTreeDocumentId(tree)
        val document = queryDocument(treeUri, root, canWrite(treeUri))
        if (document != null && document.folder) {
            ProviderDocumentReply(document, null)
        } else {
            ProviderDocumentReply(null, ProviderProblem.MISSING)
        }
    } catch (_: SecurityException) {
        ProviderDocumentReply(null, ProviderProblem.ACCESS)
    } catch (_: FileNotFoundException) {
        ProviderDocumentReply(null, ProviderProblem.MISSING)
    } catch (_: IllegalArgumentException) {
        ProviderDocumentReply(null, ProviderProblem.MISSING)
    } catch (_: UnsupportedOperationException) {
        ProviderDocumentReply(null, ProviderProblem.UNSUPPORTED)
    } catch (_: Exception) {
        ProviderDocumentReply(null, ProviderProblem.UNAVAILABLE)
    }

    private fun queryDocument(treeUri: String, documentId: String, writable: Boolean): ProviderDocument? =
        resolver.query(document(treeUri, documentId), DOCUMENT_COLUMNS, null, null, null)?.use { cursor ->
            if (cursor.count != 1 || !cursor.moveToFirst()) return null
            readDocument(cursor, documentId, writable)
        }

    override fun documentChildren(treeUri: String, documentId: String): ProviderListing = try {
        val tree = Uri.parse(treeUri)
        require(tree.scheme == ContentResolver.SCHEME_CONTENT && DocumentsContract.isTreeUri(tree))
        val client = resolver.acquireUnstableContentProviderClient(tree)
            ?: return ProviderListing(emptyList(), ProviderProblem.UNAVAILABLE)
        client.use {
            val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, documentId)
            val cursor = client.query(uri, DOCUMENT_COLUMNS, null, null, null, null)
                ?: return ProviderListing(emptyList(), ProviderProblem.MISSING)
            cursor.use {
                val extras = cursor.extras
                val problem = when {
                    extras?.getBoolean(DocumentsContract.EXTRA_LOADING) == true -> ProviderProblem.LOADING
                    extras?.getString(DocumentsContract.EXTRA_ERROR) != null -> ProviderProblem.PARTIAL
                    else -> null
                }
                val writable = canWrite(treeUri)
                val ids = HashSet<String>()
                val count = cursor.count
                if (count !in 0..MAX_CHILDREN) return ProviderListing(emptyList(), ProviderProblem.PARTIAL)
                var bytes = 0
                val documents = ArrayList<ProviderDocument>(count)
                while (cursor.moveToNext()) {
                    if (documents.size >= count) return ProviderListing(emptyList(), ProviderProblem.PARTIAL)
                    val document = readDocument(cursor, null, writable)
                    if (document == null || !ids.add(document.id)) {
                        return ProviderListing(emptyList(), ProviderProblem.PARTIAL)
                    }
                    bytes += document.id.encodeToByteArray().size + document.name.encodeToByteArray().size +
                        (document.mimeType?.encodeToByteArray()?.size ?: 0)
                    if (bytes > MAX_LIST_BYTES) return ProviderListing(emptyList(), ProviderProblem.PARTIAL)
                    documents += document
                }
                if (documents.size != count || cursor.count != count) {
                    return ProviderListing(emptyList(), ProviderProblem.PARTIAL)
                }
                // An empty folder must really be there, not a missing provider answer.
                if (documents.isEmpty() && !isFolder(client, tree, documentId)) {
                    return ProviderListing(emptyList(), ProviderProblem.MISSING)
                }
                ProviderListing(documents, problem)
            }
        }
    } catch (_: SecurityException) {
        ProviderListing(emptyList(), ProviderProblem.ACCESS)
    } catch (_: FileNotFoundException) {
        ProviderListing(emptyList(), ProviderProblem.MISSING)
    } catch (_: IllegalArgumentException) {
        ProviderListing(emptyList(), ProviderProblem.MISSING)
    } catch (_: UnsupportedOperationException) {
        ProviderListing(emptyList(), ProviderProblem.UNSUPPORTED)
    } catch (_: Exception) {
        ProviderListing(emptyList(), ProviderProblem.UNAVAILABLE)
    }

    private fun isFolder(client: android.content.ContentProviderClient, tree: Uri, documentId: String): Boolean =
        client.query(
            DocumentsContract.buildDocumentUriUsingTree(tree, documentId),
            arrayOf(Document.COLUMN_MIME_TYPE),
            null,
            null,
            null,
            null as CancellationSignal?,
        )?.use { it.moveToFirst() && it.getString(0) == Document.MIME_TYPE_DIR } ?: false

    private fun readDocument(cursor: Cursor, fallbackId: String?, writable: Boolean): ProviderDocument? {
        fun text(column: String): String? {
            val index = cursor.getColumnIndex(column)
            return if (index < 0 || cursor.isNull(index)) null else cursor.getString(index)
        }
        fun number(column: String): Long? {
            val index = cursor.getColumnIndex(column)
            return if (index < 0 || cursor.isNull(index)) null else cursor.getLong(index)
        }
        val id = text(Document.COLUMN_DOCUMENT_ID) ?: fallbackId ?: return null
        if (id.isEmpty() || id.length > MAX_ID || (fallbackId != null && id != fallbackId)) return null
        val name = text(Document.COLUMN_DISPLAY_NAME) ?: return null
        if (name.length > MAX_NAME || !validName(name)) return null
        val mime = text(Document.COLUMN_MIME_TYPE)
        if (mime != null && mime.length > MAX_MIME) return null
        val flags = number(Document.COLUMN_FLAGS)?.toInt() ?: 0
        return ProviderDocument(
            id = id,
            name = name,
            folder = mime == Document.MIME_TYPE_DIR,
            size = number(Document.COLUMN_SIZE)?.takeIf { it >= 0 }?.toULong(),
            modifiedMs = number(Document.COLUMN_LAST_MODIFIED)?.takeIf { it > 0 }?.toULong(),
            mimeType = mime,
            capabilities = capabilities(flags, writable),
        )
    }

    private fun validName(name: String): Boolean =
        name.isNotEmpty() &&
            name != "." &&
            name != ".." &&
            !name.contains('/') &&
            !name.contains('\\') &&
            name.none { it.code < 0x20 || it.code in 0x7f..0x9f }

    private fun canWrite(treeUri: String): Boolean = try {
        val tree = Uri.parse(treeUri)
        resolver.persistedUriPermissions.any { it.uri == tree && it.isWritePermission }
    } catch (_: Exception) {
        false
    }

    private fun capabilities(flags: Int, writable: Boolean) = DocumentCapabilities(
        canCreateFolder = writable && flags and Document.FLAG_DIR_SUPPORTS_CREATE != 0,
        canRename = writable && flags and Document.FLAG_SUPPORTS_RENAME != 0,
        canMove = writable && flags and Document.FLAG_SUPPORTS_MOVE != 0,
        canDelete = writable && flags and Document.FLAG_SUPPORTS_DELETE != 0,
    )

    // Never pass a directory to deleteDocument. Providers can recursively
    // delete new children between the last listing and this call.
    override fun deleteOriginalBook(treeUri: String, expected: ProviderDocument): ProviderMutation =
        mutation(treeUri) {
            val tree = Uri.parse(treeUri)
            if (expected.folder || expected.id == DocumentsContract.getTreeDocumentId(tree) ||
                expected.mimeType.isNullOrBlank() || !expected.capabilities.canDelete ||
                queryDocument(treeUri, expected.id, canWrite(treeUri)) != expected
            ) return@mutation null
            val uri = document(treeUri, expected.id)
            uri.takeIf { DocumentsContract.deleteDocument(resolver, it) }
        }

    override fun createFolder(treeUri: String, parentId: String, name: String): ProviderMutation =
        mutation(treeUri) {
            DocumentsContract.createDocument(resolver, document(treeUri, parentId), Document.MIME_TYPE_DIR, name)
        }

    override fun renameDocument(treeUri: String, documentId: String, name: String): ProviderMutation =
        mutation(treeUri) { DocumentsContract.renameDocument(resolver, document(treeUri, documentId), name) }

    override fun moveDocument(
        treeUri: String,
        documentId: String,
        fromParentId: String,
        toParentId: String,
    ): ProviderMutation = mutation(treeUri) {
        DocumentsContract.moveDocument(
            resolver,
            document(treeUri, documentId),
            document(treeUri, fromParentId),
            document(treeUri, toParentId),
        )
    }

    private fun mutation(treeUri: String, call: () -> Uri?): ProviderMutation {
        if (!canWrite(treeUri)) return ProviderMutation(null, ProviderProblem.UNSUPPORTED)
        return try {
            val uri = call()
            if (uri == null) {
                ProviderMutation(null, ProviderProblem.UNSUPPORTED)
            } else {
                val id = DocumentsContract.getDocumentId(uri)
                if (id.length in 1..MAX_ID) ProviderMutation(id, null)
                else ProviderMutation(null, ProviderProblem.PARTIAL)
            }
        } catch (_: SecurityException) {
            ProviderMutation(null, ProviderProblem.ACCESS)
        } catch (_: FileNotFoundException) {
            ProviderMutation(null, ProviderProblem.MISSING)
        } catch (_: IllegalArgumentException) {
            ProviderMutation(null, ProviderProblem.MISSING)
        } catch (_: UnsupportedOperationException) {
            ProviderMutation(null, ProviderProblem.UNSUPPORTED)
        } catch (_: Exception) {
            ProviderMutation(null, ProviderProblem.UNAVAILABLE)
        }
    }

    private companion object {
        const val MAX_ID = 8192
        const val MAX_NAME = 1024
        const val MAX_MIME = 256
        const val MAX_LIST_BYTES = 8 * 1024 * 1024
        const val MAX_CHILDREN = 10_000
        val DOCUMENT_COLUMNS = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
            Document.COLUMN_FLAGS,
        )
    }
}
