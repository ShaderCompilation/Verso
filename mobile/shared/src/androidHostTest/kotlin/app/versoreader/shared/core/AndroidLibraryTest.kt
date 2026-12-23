package app.versoreader.shared.core

import java.util.concurrent.CountDownLatch
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.flow.take
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import uniffi.verso_mobile.BookAction as RustBookAction
import uniffi.verso_mobile.BookDetails as RustBookDetails
import uniffi.verso_mobile.BookItem as RustBookItem
import uniffi.verso_mobile.BookStatus as RustBookStatus
import uniffi.verso_mobile.CollectionAction as RustCollectionAction
import uniffi.verso_mobile.CollectionChange as RustCollectionChange
import uniffi.verso_mobile.DetailsConsumer as RustDetailsConsumer
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle
import uniffi.verso_mobile.LibraryListing as RustLibraryListing
import uniffi.verso_mobile.LibraryQuery as RustLibraryQuery
import uniffi.verso_mobile.LibraryQuerySource as RustLibraryQuerySource
import uniffi.verso_mobile.LibraryWorker as RustLibraryWorker
import uniffi.verso_mobile.LinkedFolder as RustLinkedFolder
import uniffi.verso_mobile.NoHandle

class AndroidLibraryTest {
    private class FakeLibrary : LibraryHandle(NoHandle) {
        var requests = 0uL
        var take: () -> List<RustLibraryEvent> = { emptyList() }

        override fun requestListing(query: RustLibraryQuery, source: RustLibraryQuerySource): ULong = ++requests
        override fun requestDetails(id: String, consumer: RustDetailsConsumer): ULong = ++requests
        override fun requestScopeBooks(query: RustLibraryQuery): ULong = ++requests
        override fun requestNextBook(finishedId: String): ULong = ++requests
        override fun requestCover(key: String, small: Boolean): ULong = ++requests
        override fun requestCollections(): ULong = ++requests
        override fun requestCollectionsHolding(ids: List<String>): ULong = ++requests
        override fun applyBookAction(action: RustBookAction, ids: List<String>): ULong = ++requests
        override fun `import`(fd: Int, displayName: String, mimeType: String?): ULong = ++requests
        override fun addLinkedFolder(folder: RustLinkedFolder): ULong = ++requests
        override fun unlinkFolder(uri: String): ULong = ++requests
        override fun linkedBookFor(authority: String, documentId: String): ULong = ++requests
        override fun checkLinkedBook(bookId: String): ULong = ++requests
        override fun createLinkedFolder(parent: String, name: String): ULong = ++requests
        override fun drain(): List<RustLibraryEvent> = take()

        /** Runs inside the calls below, before their id is known. */
        var during: (request: ULong) -> Unit = {}

        override fun delete(ids: List<String>): ULong = (++requests).also { during(it) }
        override fun createCollection(name: String, books: List<String>): ULong = (++requests).also { during(it) }
        override fun undoCollectionAction(actionRequestId: ULong): ULong = (++requests).also { during(it) }
    }

    private val rust = FakeLibrary()
    private val dispatcher = BridgeDispatcher {}
    private val library = AndroidLibrary(dispatcher, tree = null) { false }.apply { open(rust) }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private fun test(block: suspend CoroutineScope.() -> Unit) = runBlocking {
        withTimeout(5_000) {
            block()
            coroutineContext.cancelChildren()
        }
    }

    /** Starts [call]; its request is out when this returns. */
    private fun <T> CoroutineScope.ask(call: suspend () -> T): Deferred<T> =
        async(start = CoroutineStart.UNDISPATCHED) { call() }.also { onDispatcher {} }

    private fun onDispatcher(block: () -> Unit) {
        val done = CountDownLatch(1)
        dispatcher.post { block().also { done.countDown() } }
        done.await()
    }

    private fun drain(take: () -> List<RustLibraryEvent>) {
        rust.take = take
        onDispatcher { library.drain() }
    }

    private fun drain(vararg events: RustLibraryEvent) = drain { events.toList() }

    private class Waiters(
        val job: List<Deferred<Any?>>,
        val import: List<Deferred<Any?>>,
        val delete: Deferred<DeleteResult?>,
    )

    private fun CoroutineScope.askEach() = Waiters(
        job = listOf(
            ask { library.libraryListing(LibraryQuery()) },
            ask { library.bookDetails("a", DetailsConsumer.Library) },
            ask { library.scopeBooks(LibraryQuery()) },
            ask { library.nextBook("a") },
            ask { library.requestCover("a", small = true) },
            ask { library.collections() },
            ask { library.collectionsHolding(listOf("a")) },
            ask { library.createCollection("New", emptyList()) },
            ask { library.bookActions.applyBookAction(BookAction.Pin, listOf("a")) },
        ),
        import = listOf(
            ask { library.importBook(-1, "a.epub", null) },
            ask { library.linkedFolders.saveLinkedFolder(LinkedFolder("uri", "authority", "Books")) },
            ask { library.linkedFolders.unlinkLinkedFolder("uri") },
            ask { library.linkedFolders.linkedBook("authority", "document") },
            ask { library.linkedFolders.checkLinkedBook("a") },
            ask { library.linkedFolders.createLinkedFolder("Books", "New") },
        ),
        delete = ask { library.deleteBooks(listOf("a")) },
    )

    private suspend fun assertJobsFailed(waiters: Waiters) {
        val answers = waiters.job.map { it.await() }
        assertEquals(List(5) { null }, answers.take(5))
        assertTrue(answers.subList(5, 7).all { it is CollectionResult.Failed })
        assertTrue((answers[7] as CollectionEditResult).error is CollectionError.Failed)
        assertTrue((answers.last() as BookActionResult).error is BookActionError.Failed)
    }

    private suspend fun assertImportsFailed(waiters: Waiters) {
        val answers = waiters.import.map { it.await() }
        assertEquals(
            listOf(ImportResult.Failed(ImportError.WorkerGone), false, false, null, LinkedBookCheck.Open),
            answers.dropLast(1),
        )
        assertTrue((answers.last() as LinkedFileResult).error is LinkedFileError.Failed)
    }

    private suspend fun assertDeleteFailed(waiters: Waiters) {
        val answer = waiters.delete.await()!!
        assertTrue(answer.removed.isEmpty() && answer.errors.isNotEmpty())
    }

    private suspend fun assertWaiting(requests: List<Deferred<Any?>>, message: String) {
        yield() // Lets a request that was answered end.
        assertTrue(requests.all { it.isActive }, message)
    }

    @Test
    fun aLostThreadFailsOnlyItsOwnRequests() = test {
        val first = askEach()
        drain(RustLibraryEvent.WorkerGone(RustLibraryWorker.CORE))
        assertDeleteFailed(first)
        assertWaiting(first.job + first.import, "only scans and deletes ended")

        drain(RustLibraryEvent.WorkerGone(RustLibraryWorker.IMPORT))
        assertImportsFailed(first)
        assertWaiting(first.job, "listings go on")

        val second = askEach()
        drain(RustLibraryEvent.WorkerGone(RustLibraryWorker.JOB))
        assertJobsFailed(second)
        assertWaiting(second.import + second.delete, "imports and deletes go on")
    }

    @Test
    fun aFailedDrainFailsEveryRequestAndReportsEveryThread() = test {
        val waiters = askEach()
        val events = ask { library.libraryEvents.filterIsInstance<LibraryEvent.WorkerGone>().take(LibraryWorker.entries.size).toList() }
        drain { throw IllegalStateException("an answer that can't be read") }
        assertJobsFailed(waiters)
        assertImportsFailed(waiters)
        assertDeleteFailed(waiters)
        assertEquals(LibraryWorker.entries.map { LibraryEvent.WorkerGone(it) }, events.await())
    }

    @Test
    fun aChangeAnsweredBeforeItsCallReturnsKeepsItsOutcomeAndRefreshesTheScreens() = test {
        val refreshes = ask { library.libraryEvents.take(3).toList() }
        fun answerWith(event: (ULong) -> RustLibraryEvent) {
            rust.during = { request ->
                rust.take = { listOf(event(request)) }
                library.drain()
            }
        }

        val created = RustCollectionChange(RustCollectionAction.CREATE, "c1", "New", listOf("a"), emptyList())
        answerWith { RustLibraryEvent.CollectionEdited(it, created, null) }
        val change = CollectionChange(CollectionAction.Create, "c1", "New", listOf("a"), emptyList())
        assertEquals(CollectionEditResult(change, undo = 1), library.createCollection("New", listOf("a")))

        answerWith { RustLibraryEvent.CollectionUndo(it, null, null) }
        assertEquals(CollectionEditResult(), library.undoCollectionEdit(1), "a newer edit is latest")

        answerWith { RustLibraryEvent.Deleted(it, 1uL, listOf("a"), listOf("b is in use")) }
        assertEquals(DeleteResult(listOf("a"), listOf("b is in use")), library.deleteBooks(listOf("a", "b")))

        assertEquals(
            listOf(LibraryEvent.CollectionsEdited, LibraryEvent.CollectionsEdited, LibraryEvent.BooksDeleted),
            refreshes.await(),
        )
    }

    @Test
    fun aNewerListingSettlesTheOlderOneOfItsSourceOnly() = test {
        val home = ask { library.libraryListing(LibraryQuery("a"), LibraryQuerySource.Home) }
        val older = ask { library.libraryListing(LibraryQuery("a"), LibraryQuerySource.Library) }
        val newer = ask { library.libraryListing(LibraryQuery("ab"), LibraryQuerySource.Library) }
        assertNull(older.await())
        assertWaiting(listOf(home), "another source's listing goes on")

        fun listing(request: Int, folder: String) = RustLibraryEvent.Listing(
            request.toULong(),
            RustLibraryListing(books = emptyList(), groups = emptyList(), seriesOrder = false, folder = folder),
        )
        drain(listing(2, "older"), listing(3, "newer"), listing(1, "home"))
        assertEquals("newer", newer.await()?.folder)
        assertEquals("home", home.await()?.folder)
    }

    @Test
    fun aNewerDetailsRequestSettlesTheOlderOneOfItsConsumerOnly() = test {
        val import = ask { library.bookDetails("a", DetailsConsumer.Import) }
        val older = ask { library.bookDetails("a", DetailsConsumer.Library) }
        val newer = ask { library.bookDetails("b", DetailsConsumer.Library) }
        assertNull(older.await())
        assertWaiting(listOf(import, newer), "another consumer's request goes on")

        fun details(request: Int, id: String) = RustLibraryEvent.Details(
            request.toULong(),
            RustBookDetails(
                book = RustBookItem(
                    id = id, title = id, authors = "", series = "", seriesIndex = "", seriesNumber = "",
                    format = "epub", coverKey = null, available = true, status = RustBookStatus.UNREAD,
                    progress = 0u, linked = false, pinned = false, hidden = false,
                ),
                status = RustBookStatus.UNREAD, progress = 0u, lastOpened = 0uL, finished = false,
                pinned = false, hidden = false, synopsis = null, annotations = 0u, authors = emptyList(),
                series = null, genres = emptyList(), folder = null, fileName = "", fileSize = 0uL,
                language = "", addedDay = "",
            ),
        )
        drain(details(3, "b"), details(1, "a"))
        assertEquals("b", newer.await()?.book?.id)
        assertEquals("a", import.await()?.book?.id)
    }
}
