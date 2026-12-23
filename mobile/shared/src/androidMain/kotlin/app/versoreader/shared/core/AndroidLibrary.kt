package app.versoreader.shared.core

import android.os.ParcelFileDescriptor
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle
import uniffi.verso_mobile.LibraryWorker
import uniffi.verso_mobile.MobileException

private fun collectionUnavailable(reason: String): CollectionResult.Failed =
    CollectionResult.Failed(CollectionError.Failed(reason))

/**
 * [Library] over the one UniFFI library object, which also serves [linkedFolders] and [bookActions].
 * It is given once with [open] and kept until [close]: its threads start again inside it, and a
 * lost one fails only its own requests, but its listings are sent again. It is only touched on the
 * bridge dispatcher, apart from [AndroidLinkedFolders] handing over listings.
 */
internal class AndroidLibrary(
    private val dispatcher: BridgeDispatcher,
    tree: LinkedTree?,
    /** Whether a book is open: the snapshot then waits. */
    private val reading: () -> Boolean,
) : Library {
    private val snapshot = MutableStateFlow<LibrarySnapshot?>(null)
    private val home = MutableStateFlow<HomeSnapshot?>(null)
    // Keep the latest invalidation of each kind. A slow collector can skip repeats,
    // but a burst of book changes cannot hide the only collection change.
    private class Change(val event: LibraryEvent)
    private val changes = MutableStateFlow<Map<kotlin.reflect.KClass<out LibraryEvent>, Change>>(emptyMap())
    override val librarySnapshot: StateFlow<LibrarySnapshot?> = snapshot.asStateFlow()
    override val homeSnapshot: StateFlow<HomeSnapshot?> = home.asStateFlow()
    override val libraryEvents: Flow<LibraryEvent> = flow {
        var seen = changes.value
        changes.collect { current ->
            for ((kind, change) in current) {
                if (change !== seen[kind]) emit(change.event)
            }
            seen = current
        }
    }

    @Volatile
    private var library: LibraryHandle? = null
    val linkedFolders = AndroidLinkedFolders(dispatcher, { library }, tree)
    val bookActions = AndroidBookActions(dispatcher, { library }) { publish(LibraryEvent.BooksEdited) }
    private val deletes = Operations<LibraryHandle, DeleteResult>(
        dispatcher,
        { library },
        DeleteResult(errors = listOf("the library stopped before it answered")),
    ) { publish(LibraryEvent.BooksDeleted) }
    private val collectionEdits = Operations<LibraryHandle, CollectionEditResult>(
        dispatcher,
        { library },
        CollectionEditResult(error = CollectionError.Failed("the library stopped before it answered")),
    ) { publish(LibraryEvent.CollectionsEdited) }

    private val pendingListings = Slots<LibraryQuerySource, LibraryListing>()
    private val pendingDetails = Slots<DetailsConsumer, BookDetails>()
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

    /** Whether a lost Home was asked for again and hasn't come: one that can't be read mustn't loop. */
    private var homeAskedAgain = false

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
            LibraryWorker.entries.forEach(::lose)
            // While a book is open the drain takes no snapshot, so none is lost.
            if (!defer) readSnapshotAgain(library)
            readHomeAgain(library)
        }
    }

    private fun readSnapshotAgain(library: LibraryHandle) {
        try {
            library.snapshot()?.let { publish(LibraryEvent.Snapshot(it.toModel())) }
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "reading the snapshot again failed: $t")
        }
    }

    private fun readHomeAgain(library: LibraryHandle) {
        if (homeAskedAgain) return
        try {
            library.reloadHome()
            homeAskedAgain = true
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "reading Home again failed: $t")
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
            is RustLibraryEvent.Listing -> pendingListings.answer(event.requestId.toLong(), event.listing.toModel())
            is RustLibraryEvent.ScopeBooks -> {
                pendingScopeBooks.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(event.books.map { book -> book.toModel() })
                }
            }
            is RustLibraryEvent.Details -> pendingDetails.answer(event.requestId.toLong(), event.details.toModel())
            is RustLibraryEvent.Collections -> answerCollections(
                pendingCollections,
                event.requestId.toLong(),
                event.collections.map { it.toModel() },
                event.error?.toModel(),
            )
            is RustLibraryEvent.CollectionsHolding -> answerCollections(
                pendingCollectionsHolding,
                event.requestId.toLong(),
                event.ids,
                event.error?.toModel(),
            )
            is RustLibraryEvent.BookAction -> bookActions.answer(event)
            is RustLibraryEvent.Undo -> bookActions.answer(event)
            is RustLibraryEvent.Deleted ->
                deletes.answer(event.requestId.toLong(), DeleteResult(event.removedBooks, event.errors))
            is RustLibraryEvent.CollectionEdited -> {
                val request = event.requestId.toLong()
                val change = event.change?.toModel()
                val undo = request.takeIf { change != null }
                collectionEdits.answer(request, CollectionEditResult(change, event.error?.toModel(), undo))
            }
            is RustLibraryEvent.CollectionUndo -> collectionEdits.answer(
                event.requestId.toLong(),
                CollectionEditResult(event.change?.toModel(), event.error?.toModel()),
            )
            is RustLibraryEvent.WorkerGone -> lose(event.worker)
            else -> if (!linkedFolders.deliver(event)) publish(event.toModel())
        }
    }

    private fun <T> answerCollections(
        pending: MutableMap<Long, CancellableContinuation<CollectionResult<T>>>,
        requestId: Long,
        value: T,
        error: CollectionError?,
    ) {
        if (error != null) VersoLog.w("VersoCore", "reading collections failed: $error")
        pending.remove(requestId)?.let {
            if (it.isActive) {
                it.resume(if (error == null) CollectionResult.Loaded(value) else CollectionResult.Failed(error))
            }
        }
    }

    /** A thread died with its unanswered requests; the others' go on. The next request starts it again. */
    private fun lose(worker: LibraryWorker) = when (worker) {
        LibraryWorker.JOB -> {
            settleLibraryJobs("the library worker stopped")
            pendingListings.sendAgain()
        }
        LibraryWorker.IMPORT -> {
            settleImports()
            linkedFolders.stopReadingCount()
        }
        LibraryWorker.CORE -> deletes.lose()
    }

    /** Fails every request the library's job thread will never answer, except for listings. */
    private fun settleLibraryJobs(why: String) {
        pendingDetails.settle()
        settle(pendingScopeBooks, null)
        settle(pendingNextBooks, null)
        settle(pendingCovers, null)
        settle(pendingCollections, collectionUnavailable(why))
        settle(pendingCollectionsHolding, collectionUnavailable(why))
        bookActions.lose()
        collectionEdits.lose()
    }

    /** Fails every request the import thread will never answer. */
    private fun settleImports() {
        settle(pendingImports, ImportResult.Failed(ImportError.WorkerGone))
        linkedFolders.settle()
    }

    /** Fails every request at the app's end. */
    fun settle() {
        settleLibraryJobs("the library is closed")
        pendingListings.settle()
        settleImports()
        deletes.lose()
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
            is LibraryEvent.Snapshot -> {
                snapshot.value = event.snapshot
                return
            }
            is LibraryEvent.Home -> {
                home.value = event.home
                homeAskedAgain = false
            }
            else -> {}
        }
        changes.value = changes.value + (event::class to Change(event))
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
        latest(pendingListings, source, "request_listing", retry = true) {
            library?.requestListing(query.toRust(), source.toRust())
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

    override suspend fun bookDetails(id: String, consumer: DetailsConsumer): BookDetails? =
        latest(pendingDetails, consumer, "request_details") {
            library?.requestDetails(id, consumer.toRust())
        }

    /**
     * Sends a query that supersedes [key]'s waiting one; null if it wasn't taken. With [retry], one
     * lost with the job thread is sent once more.
     */
    private suspend fun <K, T : Any> latest(
        pending: Slots<K, T>,
        key: K,
        what: String,
        retry: Boolean = false,
        send: () -> ULong?,
    ): T? = suspendCancellableCoroutine { continuation ->
        val trySend = {
            try {
                send()?.toLong()
            } catch (t: Throwable) {
                VersoLog.e("VersoCore", "$what failed: $t")
                null
            }
        }
        val posted = dispatcher.post {
            pending.supersede(key)
            if (continuation.isActive) pending.send(key, continuation, trySend, retry)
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

    override suspend fun deleteBooks(ids: List<String>): DeleteResult? = deletes.request("delete") { it.delete(ids) }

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

    override suspend fun createCollection(name: String, bookIds: List<String>): CollectionEditResult? =
        collectionEdits.request("create_collection") { it.createCollection(name, bookIds) }

    override suspend fun renameCollection(id: String, name: String): CollectionEditResult? =
        collectionEdits.request("rename_collection") { it.renameCollection(id, name) }

    override suspend fun deleteCollection(id: String): CollectionEditResult? =
        collectionEdits.request("delete_collection") { it.deleteCollection(id) }

    override suspend fun addToCollection(id: String, bookIds: List<String>): CollectionEditResult? =
        collectionEdits.request("add_to_collection") { it.addToCollection(id, bookIds) }

    override suspend fun removeFromCollection(id: String, bookIds: List<String>): CollectionEditResult? =
        collectionEdits.request("remove_from_collection") { it.removeFromCollection(id, bookIds) }

    override suspend fun undoCollectionEdit(undo: Long): CollectionEditResult? =
        collectionEdits.request("undo_collection_action") { it.undoCollectionAction(undo.coerceAtLeast(0L).toULong()) }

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

/** One waiting query per key: a newer one settles only its own key's older one. */
private class Slots<K, T : Any> {
    private class Waiting<T>(
        val requestId: Long,
        val continuation: CancellableContinuation<T?>,
        /** Sends it once more; null when it isn't to be, or was already. */
        val again: (() -> Long?)?,
    ) {
        fun resume(value: T?) {
            if (continuation.isActive) continuation.resume(value)
        }
    }

    private val waiting = mutableMapOf<K, Waiting<T>>()

    fun supersede(key: K) {
        waiting.remove(key)?.resume(null)
    }

    /** Waits for the request [send] makes, or answers null when it was refused. */
    fun send(key: K, continuation: CancellableContinuation<T?>, send: () -> Long?, retry: Boolean) {
        val requestId = send()
        if (requestId != null) {
            waiting[key] = Waiting(requestId, continuation, send.takeIf { retry })
        } else if (continuation.isActive) {
            continuation.resume(null)
        }
    }

    fun answer(requestId: Long, value: T) {
        val key = waiting.entries.firstOrNull { it.value.requestId == requestId }?.key ?: return
        waiting.remove(key)?.resume(value)
    }

    fun settle() {
        val all = waiting.values.toList()
        waiting.clear()
        all.forEach { it.resume(null) }
    }

    /** The waiting requests were lost: sends each once more, and settles one lost for the second time. */
    fun sendAgain() {
        val all = waiting.toMap()
        waiting.clear()
        for ((key, lost) in all) {
            if (lost.again == null) {
                lost.resume(null)
            } else if (lost.continuation.isActive) {
                send(key, lost.continuation, lost.again, retry = false)
            }
        }
    }
}

/** Gives every waiting caller [answer]. */
internal fun <T> settle(pending: MutableMap<Long, CancellableContinuation<T>>, answer: T) {
    val waiting = pending.values.toList()
    pending.clear()
    waiting.forEach { if (it.isActive) it.resume(answer) }
}
