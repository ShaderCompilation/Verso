package app.versoreader.shared.test

import app.versoreader.shared.core.BookDetails
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.CollectionError
import app.versoreader.shared.core.CollectionResult
import app.versoreader.shared.core.CollectionSummary
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.ImportResult
import app.versoreader.shared.core.Library
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryListing
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LibraryStatus
import app.versoreader.shared.core.NextBook
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine

/** An in-memory [Library]: records what was asked and answers from what the test set. */
class FakeLibrary : Library {
    override val librarySnapshot = MutableStateFlow<LibrarySnapshot?>(null)
    override val libraryStatus = MutableStateFlow<LibraryStatus?>(null)
    override val homeSnapshot = MutableStateFlow<HomeSnapshot?>(null)
    override val libraryEvents = MutableSharedFlow<LibraryEvent>(extraBufferCapacity = 64)

    val rescans = MutableStateFlow(0)
    var nextCoverRequest = 0L
    var groups: List<LibraryGroup> = emptyList()
    var listingSeriesOrder = false
    /** Optional query-dependent listing reply for navigation and lazy-loading tests. */
    var onLibraryListing: (suspend (LibraryQuery, LibraryQuerySource) -> LibraryListing?)? = null
    val listingQueries = mutableListOf<LibraryQuery>()
    val listingSources = mutableListOf<LibraryQuerySource>()
    val deletedBatches = mutableListOf<List<String>>()
    var collectionList: List<CollectionSummary> = emptyList()
    var collectionError: CollectionError? = null
    var collectionsHoldingResult: List<String> = emptyList()
    var collectionsHoldingError: CollectionError? = null
    val collectionQueries = mutableListOf<List<String>>()
    val collectionCreates = mutableListOf<Pair<String, List<String>>>()
    val collectionRenames = mutableListOf<Pair<String, String>>()
    val collectionDeletes = mutableListOf<String>()
    val collectionAdds = mutableListOf<Pair<String, List<String>>>()
    val collectionRemoves = mutableListOf<Pair<String, List<String>>>()
    val collectionMoves = mutableListOf<Triple<String, String, List<String>>>()
    val collectionUndoRequests = mutableListOf<Long>()
    var lastDeleteRequest: Long? = null
    var lastCollectionRequest: Long? = null
    val importCalls = mutableListOf<ImportCall>()
    var importStarts = true
    val detailsById = mutableMapOf<String, BookDetails>()
    private var nextRequest = 100L
    private var nextImport = 0L
    private val pendingImports = mutableMapOf<Long, CancellableContinuation<ImportResult>>()

    override fun rescan() {
        rescans.value += 1
    }

    override suspend fun requestCover(key: String, small: Boolean): ByteArray? {
        nextCoverRequest += 1
        return null
    }

    override suspend fun libraryListing(query: LibraryQuery, source: LibraryQuerySource): LibraryListing? {
        listingQueries += query
        listingSources += source
        onLibraryListing?.let { return it(query, source) }
        return LibraryListing(
            books = librarySnapshot.value?.books.orEmpty(),
            groups = groups,
            seriesOrder = listingSeriesOrder,
        )
    }

    var onScopeBooks: (suspend (LibraryQuery) -> List<BookItem>?)? = null
    val scopeBookQueries = mutableListOf<LibraryQuery>()

    override suspend fun scopeBooks(query: LibraryQuery): List<BookItem>? {
        scopeBookQueries += query
        onScopeBooks?.let { return it(query) }
        return librarySnapshot.value?.books.orEmpty()
    }

    override suspend fun bookDetails(id: String): BookDetails? =
        detailsById[id] ?: librarySnapshot.value?.books?.firstOrNull { it.id == id }?.let { book ->
            BookDetails(
                book = book,
                status = BookStatus.Unread,
                progress = 0,
                lastOpened = 0,
                finished = false,
            )
        }

    /** Optional reply for [nextBook]; the default answers nothing. */
    var onNextBook: (suspend (String) -> NextBook?)? = null
    val nextBookIds = mutableListOf<String>()

    override suspend fun nextBook(bookId: String): NextBook? {
        nextBookIds += bookId
        return onNextBook?.let { it(bookId) }
    }

    override suspend fun deleteBooks(ids: List<String>): Long? {
        deletedBatches += ids
        val request = ++nextRequest
        lastDeleteRequest = request
        return request
    }

    override suspend fun collections(): CollectionResult<List<CollectionSummary>> =
        collectionError?.let { CollectionResult.Failed(it) }
            ?: CollectionResult.Loaded(collectionList.toList())

    override suspend fun collectionsHolding(bookIds: List<String>): CollectionResult<List<String>> {
        collectionQueries += bookIds
        return collectionsHoldingError?.let { CollectionResult.Failed(it) }
            ?: CollectionResult.Loaded(collectionsHoldingResult)
    }

    override suspend fun createCollection(name: String, bookIds: List<String>): Long? {
        collectionCreates += name to bookIds
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun renameCollection(id: String, name: String): Long? {
        collectionRenames += id to name
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun deleteCollection(id: String): Long? {
        collectionDeletes += id
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun addToCollection(id: String, bookIds: List<String>): Long? {
        collectionAdds += id to bookIds
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun removeFromCollection(id: String, bookIds: List<String>): Long? {
        collectionRemoves += id to bookIds
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun moveToCollection(fromId: String, toId: String, bookIds: List<String>): Long? {
        collectionMoves += Triple(fromId, toId, bookIds)
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun undoCollectionAction(actionRequestId: Long): Long? {
        collectionUndoRequests += actionRequestId
        return ++nextRequest
    }

    override suspend fun importBook(fd: Int, displayName: String, mimeType: String?): ImportResult {
        val requestId = ++nextImport
        importCalls += ImportCall(fd, displayName, mimeType, requestId)
        if (!importStarts) return ImportResult.Failed(ImportError.WorkerGone)
        return suspendCancellableCoroutine { continuation ->
            pendingImports[requestId] = continuation
            continuation.invokeOnCancellation {
                if (pendingImports[requestId] === continuation) pendingImports.remove(requestId)
            }
        }
    }

    fun completeImport(requestId: Long, result: ImportResult) {
        pendingImports.remove(requestId)?.let { if (it.isActive) it.resume(result) }
    }
}

data class ImportCall(
    val fd: Int,
    val displayName: String,
    val mimeType: String?,
    val requestId: Long,
)
