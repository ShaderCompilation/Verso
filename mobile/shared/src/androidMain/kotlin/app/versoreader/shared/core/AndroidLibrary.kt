package app.versoreader.shared.core

import android.os.ParcelFileDescriptor
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle
import uniffi.verso_mobile.MobileException

private fun collectionUnavailable(reason: String): CollectionResult.Failed =
    CollectionResult.Failed(CollectionError.Failed(reason))

/**
 * [Library] over the one UniFFI library object, which also serves [linkedFolders] and [bookActions].
 * It is given once with [open] and kept until [close]: its threads start again inside it, and a
 * lost one fails only its own requests. It is only touched on the bridge dispatcher, apart from
 * [AndroidLinkedFolders] handing over listings.
 */
internal class AndroidLibrary(
    private val dispatcher: BridgeDispatcher,
    tree: LinkedTree?,
    /** Whether a book is open: the snapshot then waits. */
    private val reading: () -> Boolean,
) : Library {
    private val snapshot = MutableStateFlow<LibrarySnapshot?>(null)
    private val status = MutableStateFlow<LibraryStatus?>(null)
    private val home = MutableStateFlow<HomeSnapshot?>(null)
    private val events = MutableSharedFlow<LibraryEvent>(extraBufferCapacity = 64)
    override val librarySnapshot: StateFlow<LibrarySnapshot?> = snapshot.asStateFlow()
    override val libraryStatus: StateFlow<LibraryStatus?> = status.asStateFlow()
    override val homeSnapshot: StateFlow<HomeSnapshot?> = home.asStateFlow()
    override val libraryEvents: SharedFlow<LibraryEvent> = events.asSharedFlow()

    @Volatile
    private var library: LibraryHandle? = null
    val linkedFolders = AndroidLinkedFolders(dispatcher, { library }, tree)
    val bookActions = AndroidBookActions(dispatcher, { library }) { publish(LibraryEvent.BooksEdited) }

    private val pendingListings =
        mutableMapOf<LibraryQuerySource, MutableMap<Long, CancellableContinuation<LibraryListing?>>>()
    private val pendingDetails = mutableMapOf<Long, CancellableContinuation<BookDetails?>>()
    private val pendingScopeBooks = mutableMapOf<Long, CancellableContinuation<List<BookItem>?>>()
    private val pendingNextBooks = mutableMapOf<Long, CancellableContinuation<NextBook?>>()
    private val pendingCovers = mutableMapOf<Long, CancellableContinuation<ByteArray?>>()
    private val pendingImports = mutableMapOf<Long, CancellableContinuation<ImportResult>>()
    private val pendingCollections =
        mutableMapOf<Long, CancellableContinuation<CollectionResult<List<CollectionSummary>>>>()
    private val pendingCollectionsHolding =
        mutableMapOf<Long, CancellableContinuation<CollectionResult<List<String>>>>()

    /** Whether a drain left a snapshot behind because a book was open. */
    var deferringSnapshot = false
        private set

    /** Takes the app's library object; on the dispatcher, as all below up to [close]. */
    fun open(handle: LibraryHandle) {
        library = handle
    }

    /** Hands out the answers that are ready. */
    fun drain() {
        val library = library ?: return
        val defer = reading()
        deferringSnapshot = defer
        try {
            (if (defer) library.drainWhileReading() else library.drain()).forEach(::deliver)
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "library drain failed: $t")
            // The answers taken with the failure are lost, whichever worker gave them.
            LibraryWorker.entries.forEach { publish(LibraryEvent.WorkerGone(it)) }
        }
    }

    private fun deliver(event: RustLibraryEvent) {
        when (event) {
            is RustLibraryEvent.Cover -> {
                pendingCovers.remove(event.requestId.toLong())?.let { if (it.isActive) it.resume(event.png) }
            }
            is RustLibraryEvent.Imported -> {
                pendingImports.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(ImportResult.Imported(event.book.toModel()))
                }
            }
            is RustLibraryEvent.ImportFailed -> {
                pendingImports.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(ImportResult.Failed(event.error.toModel()))
                }
                linkedFolders.importFailed(event.requestId.toLong(), event.error.toModel())
            }
            is RustLibraryEvent.NextBook -> {
                pendingNextBooks.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(event.next.toModel())
                }
            }
            is RustLibraryEvent.BookAction -> bookActions.answer(event)
            is RustLibraryEvent.Undo -> bookActions.answer(event)
            else -> if (!linkedFolders.deliver(event)) publish(event.toModel())
        }
    }

    /** Fails every request the library's job thread will never answer. */
    private fun settleLibraryJobs(why: String) {
        resumeAllListings()
        settle(pendingDetails, null)
        settle(pendingScopeBooks, null)
        settle(pendingNextBooks, null)
        settle(pendingCovers, null)
        settle(pendingCollections, collectionUnavailable(why))
        settle(pendingCollectionsHolding, collectionUnavailable(why))
        bookActions.lose()
    }

    /** Fails every request the import thread will never answer. */
    private fun settleImports() {
        settle(pendingImports, ImportResult.Failed(ImportError.WorkerGone))
        linkedFolders.settle()
    }

    /** Fails every request at the app's end. */
    fun settle() {
        settleLibraryJobs("the library is closed")
        settleImports()
    }

    /** Lets the object go; the caller settles its requests first. */
    fun close() {
        linkedFolders.betweenListings {
            try {
                library?.close()
            } finally {
                library = null
            }
        }
        home.value = null
    }

    private fun publish(event: LibraryEvent) {
        when (event) {
            is LibraryEvent.Snapshot -> snapshot.value = event.snapshot
            is LibraryEvent.Status -> status.value = event.status
            is LibraryEvent.Home -> home.value = event.home
            is LibraryEvent.Listing -> {
                takePendingListing(event.requestId)?.let { if (it.isActive) it.resume(event.listing) }
            }
            is LibraryEvent.ScopeBooks -> {
                pendingScopeBooks.remove(event.requestId)?.let { if (it.isActive) it.resume(event.books) }
            }
            is LibraryEvent.Details -> {
                pendingDetails.remove(event.requestId)?.let { if (it.isActive) it.resume(event.details) }
            }
            is LibraryEvent.Collections -> {
                if (event.error != null) VersoLog.w("VersoCore", "reading collections failed: ${event.error}")
                pendingCollections.remove(event.requestId)?.let {
                    if (it.isActive) {
                        val result = if (event.error == null) {
                            CollectionResult.Loaded(event.collections)
                        } else {
                            CollectionResult.Failed(event.error)
                        }
                        it.resume(result)
                    }
                }
            }
            is LibraryEvent.CollectionsHolding -> {
                if (event.error != null) VersoLog.w("VersoCore", "reading collections failed: ${event.error}")
                pendingCollectionsHolding.remove(event.requestId)?.let {
                    if (it.isActive) {
                        val result = if (event.error == null) {
                            CollectionResult.Loaded(event.ids)
                        } else {
                            CollectionResult.Failed(event.error)
                        }
                        it.resume(result)
                    }
                }
            }
            is LibraryEvent.WorkerGone -> when (event.worker) {
                LibraryWorker.Job -> settleLibraryJobs("the library worker stopped")
                LibraryWorker.Import -> {
                    settleImports()
                    linkedFolders.stopReadingCount()
                }
                // Nothing waits on it here: a delete's answer is an event.
                LibraryWorker.Core -> Unit
            }
            else -> {}
        }
        if (!events.tryEmit(event)) {
            VersoLog.w("VersoCore", "library event dropped: a collector is behind")
        }
    }

    override fun rescan() {
        dispatcher.post {
            try {
                library?.rescan()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "rescan failed: $e")
            }
        }
    }

    override suspend fun requestCover(key: String, small: Boolean): ByteArray? =
        suspendCancellableCoroutine { continuation ->
            val requestId = java.util.concurrent.atomic.AtomicLong(0L)
            continuation.invokeOnCancellation {
                val id = requestId.get()
                if (id != 0L) {
                    dispatcher.post {
                        pendingCovers.remove(id)
                        cancelCover(id)
                    }
                }
            }
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestCover(key, small)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_cover failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    requestId.set(request)
                    pendingCovers[request] = continuation
                    if (!continuation.isActive) {
                        pendingCovers.remove(request)
                        cancelCover(request)
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    private fun cancelCover(requestId: Long) {
        try {
            library?.cancelCover(requestId.toULong())
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "cancel_cover failed: $e")
        }
    }

    override suspend fun libraryListing(query: LibraryQuery, source: LibraryQuerySource): LibraryListing? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                val pending = pendingListings.getOrPut(source) { mutableMapOf() }
                pending.values.forEach { if (it.isActive) it.resume(null) }
                pending.clear()
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestListing(query.toRust(), source.toRust())?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_listing failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pending[request] = continuation
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    private fun resumeAllListings() {
        pendingListings.values.forEach { pending ->
            pending.values.forEach { if (it.isActive) it.resume(null) }
        }
        pendingListings.clear()
    }

    private fun takePendingListing(requestId: Long): CancellableContinuation<LibraryListing?>? {
        for (pending in pendingListings.values) {
            pending.remove(requestId)?.let { return it }
        }
        return null
    }

    override suspend fun scopeBooks(query: LibraryQuery): List<BookItem>? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestScopeBooks(query.toRust())?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_scope_books failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingScopeBooks[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { pendingScopeBooks.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun bookDetails(id: String): BookDetails? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                pendingDetails.values.forEach { if (it.isActive) it.resume(null) }
                pendingDetails.clear()
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestDetails(id)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_details failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingDetails[request] = continuation
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun nextBook(bookId: String): NextBook? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                pendingNextBooks.values.forEach { if (it.isActive) it.resume(null) }
                pendingNextBooks.clear()
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestNextBook(bookId)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_next_book failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingNextBooks[request] = continuation
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun deleteBooks(ids: List<String>): Long? = dispatcher.call {
        try {
            library?.delete(ids)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "delete failed: $e")
            null
        }
    }

    override suspend fun collections(): CollectionResult<List<CollectionSummary>> =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestCollections()?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_collections failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
                } else {
                    pendingCollections[request] = continuation
                    continuation.invokeOnCancellation { dispatcher.post { pendingCollections.remove(request) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
        }

    override suspend fun collectionsHolding(bookIds: List<String>): CollectionResult<List<String>> =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestCollectionsHolding(bookIds)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_collections_holding failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
                } else {
                    pendingCollectionsHolding[request] = continuation
                    continuation.invokeOnCancellation { dispatcher.post { pendingCollectionsHolding.remove(request) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
        }

    override suspend fun createCollection(name: String, bookIds: List<String>): Long? = dispatcher.call {
        try {
            library?.createCollection(name, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_collection failed: $e")
            null
        }
    }

    override suspend fun renameCollection(id: String, name: String): Long? = dispatcher.call {
        try {
            library?.renameCollection(id, name)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "rename_collection failed: $e")
            null
        }
    }

    override suspend fun deleteCollection(id: String): Long? = dispatcher.call {
        try {
            library?.deleteCollection(id)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "delete_collection failed: $e")
            null
        }
    }

    override suspend fun addToCollection(id: String, bookIds: List<String>): Long? = dispatcher.call {
        try {
            library?.addToCollection(id, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "add_to_collection failed: $e")
            null
        }
    }

    override suspend fun removeFromCollection(id: String, bookIds: List<String>): Long? = dispatcher.call {
        try {
            library?.removeFromCollection(id, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "remove_from_collection failed: $e")
            null
        }
    }

    override suspend fun moveToCollection(fromId: String, toId: String, bookIds: List<String>): Long? = dispatcher.call {
        try {
            library?.moveToCollection(fromId, toId, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "move_to_collection failed: $e")
            null
        }
    }

    override suspend fun undoCollectionAction(actionRequestId: Long): Long? = dispatcher.call {
        try {
            library?.undoCollectionAction(actionRequestId.coerceAtLeast(0L).toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_collection_action failed: $e")
            null
        }
    }

    override suspend fun importBook(fd: Int, displayName: String, mimeType: String?): ImportResult =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) {
                    closeFd(fd)
                    return@post
                }
                val handle = library
                if (handle == null) {
                    closeFd(fd)
                    if (continuation.isActive) continuation.resume(ImportResult.Failed(ImportError.WorkerGone))
                    return@post
                }
                val request = try {
                    handle.`import`(fd, displayName, mimeType).toLong()
                } catch (e: MobileException) {
                    // Rust takes ownership of the descriptor before it can fail.
                    VersoLog.e("VersoCore", "import failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(ImportResult.Failed(ImportError.WorkerGone))
                } else {
                    pendingImports[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingImports[request] === continuation) pendingImports.remove(request) }
                    }
                }
            }
            if (!posted) {
                closeFd(fd)
                if (continuation.isActive) continuation.resume(ImportResult.Failed(ImportError.WorkerGone))
            }
        }

    private fun closeFd(fd: Int) {
        if (fd < 0) return
        try {
            ParcelFileDescriptor.adoptFd(fd).close()
        } catch (e: Exception) {
            VersoLog.w("VersoCore", "closing import descriptor $fd failed: $e")
        }
    }
}

/** Gives every waiting caller [answer]. */
internal fun <T> settle(pending: MutableMap<Long, CancellableContinuation<T>>, answer: T) {
    val waiting = pending.values.toList()
    pending.clear()
    waiting.forEach { if (it.isActive) it.resume(answer) }
}
