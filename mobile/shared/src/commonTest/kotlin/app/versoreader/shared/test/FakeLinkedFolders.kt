package app.versoreader.shared.test

import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.DismissedUnreadable
import app.versoreader.shared.core.LinkedBookCheck
import app.versoreader.shared.core.LinkedFileResult
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedFolders
import app.versoreader.shared.core.LinkedScan
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow

/** In-memory [LinkedFolders]; an operation on files waits for [answerFile]. */
class FakeLinkedFolders : LinkedFolders {
    private var nextRequest = 100L
    override val linkedScan = MutableStateFlow(LinkedScan())
    override val dismissedUnreadable = DismissedUnreadable()
    val linkedFoldersList = mutableListOf<LinkedFolder>()
    val savedFolders = mutableListOf<LinkedFolder>()
    var saveFolderGate: CompletableDeferred<Unit>? = null
    var saveFolderResult = true
    val linkedBooks = mutableMapOf<Pair<String, String>, BookItem>()
    val linkedBookQueries = mutableListOf<Pair<String, String>>()
    val linkedChecks = mutableMapOf<String, LinkedBookCheck>()
    val linkedCheckCalls = mutableListOf<String>()
    val linkedRescans = mutableListOf<List<LinkedFolder>>()
    var onLinkedRescan: suspend () -> Unit = {}
    val linkedScans = mutableListOf<List<LinkedFolder>?>()
    val linkedScanAutomatic = mutableListOf<Boolean>()
    var stopLinkedScans = 0
    val unlinkCalls = mutableListOf<String>()
    var unlinkResult = true
    var unlinkGate: CompletableDeferred<Unit>? = null
    val linkedFolderCreates = mutableListOf<Pair<String, String>>()
    val linkedFolderRenames = mutableListOf<Pair<String, String>>()
    val linkedItemMoves = mutableListOf<Pair<List<LinkedFileTarget>, String>>()
    val linkedDeletePreviews = mutableListOf<List<LinkedFileTarget>>()
    val linkedDeleteConfirms = mutableListOf<Long>()
    val linkedFileUndos = mutableListOf<Long>()
    var linkedFileRequestsAvailable = true
    var lastLinkedCreateRequest: Long? = null
    var lastLinkedRenameRequest: Long? = null
    var lastLinkedMoveRequest: Long? = null
    var lastLinkedPreviewRequest: Long? = null
    var lastLinkedConfirmRequest: Long? = null
    var lastLinkedUndoRequest: Long? = null

    override suspend fun linkedFolders(): List<LinkedFolder> = linkedFoldersList.toList()

    override suspend fun saveLinkedFolder(folder: LinkedFolder): Boolean {
        saveFolderGate?.await()
        savedFolders += folder
        if (!saveFolderResult) return false
        val index = linkedFoldersList.indexOfFirst { it.uri == folder.uri }
        if (index >= 0) {
            linkedFoldersList[index] = folder
        } else {
            linkedFoldersList += folder
        }
        return true
    }

    override suspend fun linkedBook(authority: String, documentId: String): BookItem? {
        linkedBookQueries += authority to documentId
        return linkedBooks[authority to documentId]
    }

    override suspend fun checkLinkedBook(bookId: String): LinkedBookCheck {
        linkedCheckCalls += bookId
        return linkedChecks[bookId] ?: LinkedBookCheck.Open
    }

    override suspend fun rescanLinkedFolders(folders: List<LinkedFolder>) {
        linkedRescans += folders
        onLinkedRescan()
    }

    override fun scanLinkedFolders(folders: List<LinkedFolder>?, retry: Boolean, automatic: Boolean) {
        linkedScans += folders
        linkedScanAutomatic += automatic
    }

    override fun stopLinkedScan() {
        stopLinkedScans += 1
    }

    override suspend fun linkedFolderRoot(uri: String): String? = "/verso-linked/s/" + uri.substringAfterLast('/')

    override suspend fun unlinkLinkedFolder(uri: String): Boolean {
        unlinkCalls += uri
        unlinkGate?.await()
        if (unlinkResult) linkedFoldersList.removeAll { it.uri == uri }
        return unlinkResult
    }

    private val fileReplies = mutableMapOf<Long, CompletableDeferred<LinkedFileResult>>()

    private suspend fun awaitFileReply(id: Long): LinkedFileResult =
        CompletableDeferred<LinkedFileResult>().also { fileReplies[id] = it }.await()

    fun answerFile(result: LinkedFileResult) {
        fileReplies.remove(result.requestId)!!.complete(result)
    }

    override suspend fun createLinkedFolder(parent: String, name: String): LinkedFileResult? {
        linkedFolderCreates += parent to name
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedCreateRequest = it })
    }

    override suspend fun renameLinkedFolder(folder: String, name: String): LinkedFileResult? {
        linkedFolderRenames += folder to name
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedRenameRequest = it })
    }

    override suspend fun moveLinkedItems(items: List<LinkedFileTarget>, destination: String): LinkedFileResult? {
        linkedItemMoves += items to destination
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedMoveRequest = it })
    }

    override suspend fun previewLinkedDelete(items: List<LinkedFileTarget>): LinkedFileResult? {
        linkedDeletePreviews += items
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedPreviewRequest = it })
    }

    override suspend fun confirmLinkedDelete(confirmation: Long): LinkedFileResult? {
        linkedDeleteConfirms += confirmation
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedConfirmRequest = it })
    }

    override suspend fun undoLinkedFileAction(actionRequestId: Long): LinkedFileResult? {
        linkedFileUndos += actionRequestId
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedUndoRequest = it })
    }
}
