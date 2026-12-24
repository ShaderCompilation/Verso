package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle
import uniffi.verso_mobile.LinkFailure as RustLinkFailure
import uniffi.verso_mobile.LinkedBookCheck as RustLinkedBookCheck
import uniffi.verso_mobile.LinkedDocument as RustLinkedDocument
import uniffi.verso_mobile.LinkedFileChange as RustLinkedFileChange
import uniffi.verso_mobile.LinkedFileError as RustLinkedFileError
import uniffi.verso_mobile.LinkedFileTarget as RustLinkedFileTarget
import uniffi.verso_mobile.LinkedFolder as RustLinkedFolder
import uniffi.verso_mobile.LinkedListing as RustLinkedListing
import uniffi.verso_mobile.MobileException

/**
 * [LinkedFolders] over the library's UniFFI object, which [AndroidLibrary] owns and drains; it
 * hands the answers to [deliver]. Without a [tree] nothing is scanned.
 */
internal class AndroidLinkedFolders(
    private val dispatcher: BridgeDispatcher,
    private val handle: () -> LibraryHandle?,
    tree: LinkedTree?,
) : LinkedFolders {
    private val library: LibraryHandle? get() = handle()
    private val editReplies = LinkReplies(LinkedFileResult(0, null, LinkedFileError.Failed("worker stopped")))
    private val pendingUnlinks = mutableMapOf<Long, CancellableContinuation<Boolean>>()
    private val pendingLinkedBooks = mutableMapOf<Long, CancellableContinuation<BookItem?>>()
    private val pendingLinkedChecks = mutableMapOf<Long, CancellableContinuation<LinkedBookCheck>>()
    private val pendingFolderSaves = mutableMapOf<Long, CancellableContinuation<Boolean>>()
    private val linkReplies = LinkReplies<LinkedReply>(LinkedReply.Failed(ImportError.WorkerGone))

    /** Held while a listing is handed over, so that the library isn't closed under it. */
    private val linkLock = Any()

    @Volatile
    private var stopped = false

    private val linkedLibrary = object : LinkedLibrary {
        override suspend fun beginScan() {
            dispatcher.call { library?.beginLinkedScan() }
        }

        override suspend fun folders(): List<LinkedFolder> = dispatcher.call {
            try {
                library?.linkedFolders()?.map { it.toModel() }
            } catch (e: MobileException) {
                VersoLog.w("VersoCore", "linked_folders failed: $e")
                null
            }
        }.orEmpty()

        override suspend fun reconcile(listings: List<LinkedListing>, retry: Boolean): LinkedReply {
            // Lowering a full listing (the complete one has every document) would hold up the
            // bridge dispatcher for hundreds of ms. This call only queues the job on the
            // thread-safe Library; the reply is still received and resumed on the dispatcher.
            val records = listings.map { it.toRust() }
            return suspendCancellableCoroutine { continuation ->
                val request = synchronized(linkLock) {
                    linkReplies.send({
                        try {
                            if (stopped) null else library?.reconcileLinks(records, retry)?.toLong()
                        } catch (e: MobileException) {
                            VersoLog.e("VersoCore", "reconcile_links failed: $e")
                            null
                        }
                    }) { if (continuation.isActive) continuation.resume(it) }
                }
                if (request != null) continuation.invokeOnCancellation { linkReplies.forget(request) }
            }
        }

        override fun stopReading() {
            dispatcher.post {
                try {
                    library?.stopLinking()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "stop_linking failed: $e")
                }
            }
        }
    }

    /** It lives as long as the core, so no activity starts, ends or repeats a scan. */
    private val scanner = tree?.let {
        LinkedScanner(
            tree = it,
            library = linkedLibrary,
            scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1)),
        )
    }
    override val linkedScan: StateFlow<LinkedScan> = scanner?.state ?: MutableStateFlow(LinkedScan())
    override val dismissedUnreadable = DismissedUnreadable()

    /** Whether the app's own scan was started, or there was nothing to scan. */
    private var scannedAtStart = false

    /** Hands over no more listings and ends the scans, before the library is closed; from any thread. */
    fun stop() {
        stopped = true
        scanner?.close()
    }

    /** Runs [block] while no listing is handed over. */
    fun <T> betweenListings(block: () -> T): T = synchronized(linkLock, block)

    /** Takes the events of linked folders and files; false for any other. On the dispatcher, as all below. */
    fun deliver(event: RustLibraryEvent): Boolean {
        when (event) {
            // The snapshot carries the resulting books.
            is RustLibraryEvent.Linked -> linkReplies.answer(
                event.requestId.toLong(),
                LinkedReply.Saved(
                    event.failures.map { it.toModel() },
                    event.waiting.toInt(),
                    event.found.toInt(),
                    event.unread.toLong(),
                ),
            )
            is RustLibraryEvent.LinkedBook -> pendingLinkedBooks.remove(event.requestId.toLong())?.let {
                if (it.isActive) it.resume(event.book?.toModel())
            }
            is RustLibraryEvent.LinkedCheck -> pendingLinkedChecks.remove(event.requestId.toLong())?.let {
                if (it.isActive) it.resume(event.check.toModel())
            }
            is RustLibraryEvent.LinkedFolderSaved -> pendingFolderSaves.remove(event.requestId.toLong())?.let {
                if (it.isActive) it.resume(event.error == null)
            }
            is RustLibraryEvent.LinkedFileEdited -> {
                val id = event.requestId.toLong()
                editReplies.answer(id, LinkedFileResult(id, event.change?.toModel(), event.error?.toModel()))
            }
            is RustLibraryEvent.Unlinked -> pendingUnlinks.remove(event.requestId.toLong())?.let {
                if (it.isActive) it.resume(event.error == null)
            }
            RustLibraryEvent.LinkedRescan -> scanner?.scan(null, retry = true, automatic = true)
            is RustLibraryEvent.LinkedRead ->
                scanner?.onRead(event.remaining.toLong(), event.failures.map { it.toModel() }, event.error?.toModel())
            else -> return false
        }
        return true
    }

    /** An import failed: it may have been a listing. */
    fun importFailed(request: Long, error: ImportError) = linkReplies.answer(request, LinkedReply.Failed(error))

    /** Fails every request here that the import thread will never answer. */
    fun settle() {
        settle(pendingUnlinks, false)
        settle(pendingLinkedBooks, null)
        settle(pendingLinkedChecks, LinkedBookCheck.Open)
        settle(pendingFolderSaves, false)
        editReplies.failAll()
        linkReplies.failAll()
    }

    /** Books still unread wait for the next import thread; nothing counts them down now. */
    fun stopReadingCount() {
        if (linkedScan.value.unread > 0) scanner?.onRead(0, emptyList(), ImportError.WorkerGone)
    }

    /** Lists the folders of a book whose file changed; until then it stays refused. */
    fun scanAgain(bookId: String) {
        val folders = try {
            library?.linkedFoldersOf(bookId)?.map { it.toModel() }
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "linked_folders_of failed: $e")
            null
        }
        // Any of them may have it when its own isn't known.
        scanner?.scan(folders?.takeIf { it.isNotEmpty() }, retry = false, automatic = true)
    }

    /** Called for every wake: the folders are known once the import thread has read them. */
    fun scanAtStart() {
        val library = library
        if (scannedAtStart || library == null) return
        val folders = try {
            library.linkedFolders()
        } catch (_: MobileException.NotReady) {
            return
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "linked folders can't be read: $e")
            emptyList()
        }
        scannedAtStart = true
        if (folders.isNotEmpty()) scanner?.scan(null, retry = false, automatic = true)
    }

    override suspend fun linkedFolders(): List<LinkedFolder> = linkedLibrary.folders()

    override suspend fun linkedFolderRoot(uri: String): String? = dispatcher.call {
        try {
            library?.linkedFolderRoot(uri)
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "linked_folder_root failed: $e")
            null
        }
    }

    override suspend fun saveLinkedFolder(folder: LinkedFolder): Boolean =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.addLinkedFolder(RustLinkedFolder(folder.uri, folder.authority, folder.label))?.toLong()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "add_linked_folder failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(false)
                } else {
                    pendingFolderSaves[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingFolderSaves[request] === continuation) pendingFolderSaves.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(false)
        }

    override suspend fun linkedBook(authority: String, documentId: String): BookItem? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.linkedBookFor(authority, documentId)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "linked_book_for failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingLinkedBooks[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingLinkedBooks[request] === continuation) pendingLinkedBooks.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun checkLinkedBook(bookId: String): LinkedBookCheck =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.checkLinkedBook(bookId)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "check_linked_book failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(LinkedBookCheck.Open)
                } else {
                    pendingLinkedChecks[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingLinkedChecks[request] === continuation) pendingLinkedChecks.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(LinkedBookCheck.Open)
        }

    override suspend fun rescanLinkedFolders(folders: List<LinkedFolder>) {
        scanner?.scanAndWait(folders.ifEmpty { null })
    }

    override fun scanLinkedFolders(folders: List<LinkedFolder>?, retry: Boolean, automatic: Boolean) {
        scanner?.scan(folders, retry, automatic)
    }

    override fun stopLinkedScan() {
        scanner?.stop()
    }

    override suspend fun unlinkLinkedFolder(uri: String): Boolean {
        val scanner = scanner ?: return unlinkOnDispatcher(uri)
        // Stop handing over batches before removing the folder on the import thread; a running
        // scan resumes afterwards.
        return scanner.stopForEdit {
            val ok = unlinkOnDispatcher(uri)
            if (ok) scanner.forget(uri)
            ok
        }
    }

    private suspend fun unlinkOnDispatcher(uri: String): Boolean = suspendCancellableCoroutine { continuation ->
        val posted = dispatcher.post {
            if (!continuation.isActive) return@post
            val request = try {
                library?.unlinkFolder(uri)?.toLong()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "unlink_folder failed: $e")
                null
            }
            if (request == null) {
                if (continuation.isActive) continuation.resume(false)
            } else {
                pendingUnlinks[request] = continuation
                continuation.invokeOnCancellation { dispatcher.post { pendingUnlinks.remove(request) } }
            }
        }
        if (!posted && continuation.isActive) continuation.resume(false)
    }

    private suspend fun editOriginal(action: () -> Long?): LinkedFileResult? {
        val scanner = scanner ?: return fileReply(action = action)
        val finished = CompletableDeferred<Unit>()
        var submitted = false
        return try {
            scanner.stopForEdit(finished) {
                submitted = true
                fileReply(finished, action)
            }
        } finally {
            // Cancellation while waiting for the scanner never reached fileReply.
            if (!submitted) finished.complete(Unit)
        }
    }

    private suspend fun fileReply(
        finished: CompletableDeferred<Unit>? = null,
        action: () -> Long?,
    ): LinkedFileResult? = suspendCancellableCoroutine { continuation ->
        // A throw would leave the caller and the held scans waiting for ever.
        fun request(): Long? = try {
            action()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "file operation failed to start: $t")
            null
        }

        // Once queued, the worker owns the scan hold even if the caller leaves.
        fun complete(result: LinkedFileResult?) {
            finished?.complete(Unit)
            if (continuation.isActive) continuation.resume(result)
        }
        val posted = dispatcher.post {
            if (continuation.isActive) editReplies.send(::request, ::complete) else complete(null)
        }
        if (!posted) complete(null)
    }

    override suspend fun createLinkedFolder(parent: String, name: String): LinkedFileResult? = editOriginal {
        try {
            library?.createLinkedFolder(parent, name)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_linked_folder failed: $e")
            null
        }
    }

    override suspend fun renameLinkedFolder(folder: String, name: String): LinkedFileResult? = editOriginal {
        try {
            library?.renameLinkedFolder(folder, name)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "rename_linked_folder failed: $e")
            null
        }
    }

    override suspend fun moveLinkedItems(items: List<LinkedFileTarget>, destination: String): LinkedFileResult? = editOriginal {
        try {
            library?.moveLinkedItems(items.map { it.toRust() }, destination)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "move_linked_items failed: $e")
            null
        }
    }

    override suspend fun previewLinkedDelete(items: List<LinkedFileTarget>): LinkedFileResult? = fileReply {
        try {
            library?.previewLinkedDelete(items.map { it.toRust() })?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "preview_linked_delete failed: $e")
            null
        }
    }

    override suspend fun confirmLinkedDelete(confirmation: Long): LinkedFileResult? = editOriginal {
        try {
            library?.confirmLinkedDelete(confirmation.toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "confirm_linked_delete failed: $e")
            null
        }
    }

    override suspend fun undoLinkedFileAction(actionRequestId: Long): LinkedFileResult? = editOriginal {
        try {
            library?.undoLinkedFileAction(actionRequestId.coerceAtLeast(0L).toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_linked_file_action failed: $e")
            null
        }
    }
}

private fun RustLinkedFolder.toModel() = LinkedFolder(uri = uri, authority = authority, label = label)

private fun LinkedFileTarget.toRust(): RustLinkedFileTarget = when (this) {
    is LinkedFileTarget.Folder -> RustLinkedFileTarget.Folder(path)
    is LinkedFileTarget.Book -> RustLinkedFileTarget.Book(id)
}

private fun RustLinkedFileTarget.toModel(): LinkedFileTarget = when (this) {
    is RustLinkedFileTarget.Folder -> LinkedFileTarget.Folder(path)
    is RustLinkedFileTarget.Book -> LinkedFileTarget.Book(id)
}

private fun RustLinkedFileError.toModel(): LinkedFileError = when (this) {
    RustLinkedFileError.NotLinked -> LinkedFileError.NotLinked
    RustLinkedFileError.InvalidName -> LinkedFileError.InvalidName
    RustLinkedFileError.RootProtected -> LinkedFileError.RootProtected
    RustLinkedFileError.AlreadyExists -> LinkedFileError.AlreadyExists
    RustLinkedFileError.AlreadyHere -> LinkedFileError.AlreadyHere
    RustLinkedFileError.Unsupported -> LinkedFileError.Unsupported
    RustLinkedFileError.InsideItself -> LinkedFileError.InsideItself
    RustLinkedFileError.NotFound -> LinkedFileError.NotFound
    RustLinkedFileError.Access -> LinkedFileError.Access
    RustLinkedFileError.Unverifiable -> LinkedFileError.Unverifiable
    RustLinkedFileError.Stale -> LinkedFileError.Stale
    is RustLinkedFileError.Failed -> LinkedFileError.Failed(message)
}

private fun RustLinkedFileChange.toModel() = LinkedFileChange(
    preview = preview?.let { LinkedDeletePreview(it.books.toInt(), it.folders.toInt(), it.confirmation?.toLong()) },
    deletedIds = deletedIds,
    edits = edits.map { LinkedFileEdit(it.target.toModel(), it.result.toModel()) },
    failures = failures.map { LinkedFileFailure(it.target.toModel(), it.error.toModel()) },
    undo = undo?.toLong(),
)

private fun RustLinkedBookCheck.toModel(): LinkedBookCheck = when (this) {
    RustLinkedBookCheck.Open -> LinkedBookCheck.Open
    is RustLinkedBookCheck.Changed -> LinkedBookCheck.Changed(folders.map { it.toModel() })
    is RustLinkedBookCheck.LostAccess -> LinkedBookCheck.LostAccess(folder?.toModel())
}

private fun RustLinkFailure.toModel() = LinkedFailure(authority, id, name, error.toModel())

private fun LinkedListing.toRust() = RustLinkedListing(
    folder = RustLinkedFolder(uri = folder.uri, authority = folder.authority, label = folder.label),
    complete = complete,
    directories = directories,
    documents = documents.map {
        RustLinkedDocument(it.id, it.folders, it.name, it.size?.toULong(), it.modifiedMs?.toULong(), it.mimeType)
    },
)
