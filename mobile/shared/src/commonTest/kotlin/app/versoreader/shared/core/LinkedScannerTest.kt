package app.versoreader.shared.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest

@OptIn(ExperimentalCoroutinesApi::class)
class LinkedScannerTest {
    private val a = folder("a")
    private val b = folder("b")
    private val tree = FakeTree()
    private val library = FakeLinkedLibrary()

    private fun folder(name: String) = LinkedFolder("content://books/tree/$name", "books", name)
    private fun file(id: String, name: String = "$id.epub") = TreeEntry(id, name, folder = false, size = 5, modifiedMs = 7)
    private fun dir(id: String, name: String = id) = TreeEntry(id, name, folder = true)

    private fun TestScope.scanner() =
        LinkedScanner(tree, library, CoroutineScope(StandardTestDispatcher(testScheduler) + Job()))

    @Test
    fun filesArriveWhileTheWalkGoesOnAndTheWholeFolderFollowsOnce() = runTest {
        library.known += a
        val gate = CompletableDeferred<Unit>()
        tree.put("a", dir("slow"), dir("h", ".hidden"), dir("s", "Book.SDR"), file("1").copy(size = null, modifiedMs = 0))
        tree.put("slow", file("2"))
        tree.gates["slow"] = gate
        val scanner = scanner()
        scanner.scan(null, retry = false)
        runCurrent()

        val first = library.calls.single().single()
        assertFalse(first.complete)
        assertEquals(LinkedDocument("1", emptyList(), "1.epub", null, null, null), first.documents.single())
        assertTrue(scanner.state.value.running)

        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(listOf("1"), listOf("2"), listOf("1", "2")), library.calls.map { it.ids() })
        assertEquals(listOf(false, false, true), library.calls.map { it.single().complete })
        assertEquals(listOf("slow"), library.calls.last().single().documents.last().folders)
        assertEquals(listOf("a", "slow"), tree.asked)
        val state = scanner.state.value
        assertFalse(state.running)
        assertEquals(LinkedFolderScan(a, LinkedStep.Done, files = 2), state.folders.single())
    }

    @Test
    fun cyclesAndDuplicatesAreTakenOnceAndAnEndlessTreeEnds() = runTest {
        library.known += listOf(a, b)
        tree.put("a", dir("x"), dir("y"), file("1"))
        tree.put("x", dir("a"), dir("y"), file("2"))
        tree.put("y", dir("x"), file("2"))
        tree.put("b", dir("deep"))
        tree.endless = "deep"
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()

        assertEquals(listOf(a), library.completed())
        val whole = library.calls.last().first()
        assertEquals(listOf(emptyList(), listOf("x"), listOf("y")), whole.directories)
        val documents = whole.documents
        assertEquals(listOf("1" to emptyList(), "2" to listOf("x")), documents.map { it.id to it.folders })
        assertEquals(LinkedProblem.Partial, scanner.state.value.folders.last().problem)
    }

    @Test
    fun onlyAFolderReadToTheEndIsSentAsComplete() = runTest {
        library.known += listOf(a, b)
        tree.put("a", file("1"))
        val broken = mapOf<LinkedProblem, () -> Unit>(
            LinkedProblem.Loading to { tree.put("b", file("2")).also { tree.problems["b"] = LinkedProblem.Loading } },
            LinkedProblem.Partial to { tree.put("b", file("2"), dir("closed")) },
            LinkedProblem.Access to { tree.throws["b"] = LinkedProblem.Access },
            LinkedProblem.TimedOut to { tree.gates["b"] = CompletableDeferred() },
        )
        tree.throws["closed"] = LinkedProblem.Access
        for ((problem, break_) in broken) {
            tree.problems.clear()
            library.calls.clear()
            break_()
            val scanner = scanner()
            scanner.scan(null, retry = false)
            runCurrent()
            // The other folder's files never wait for it.
            assertEquals(listOf("1"), library.calls.first().ids(), "$problem")
            val from = currentTime
            advanceUntilIdle()
            assertTrue(currentTime - from <= TreeWalk.ANSWER_MS, "$problem")
            assertEquals(listOf(a), library.completed(), "$problem")
            assertEquals(listOf(null, problem), scanner.state.value.folders.map { it.problem })
            assertFalse(scanner.state.value.running)
        }
    }

    @Test
    fun aFolderThatCantBeListedLeavesTheOthersListedToTheirEnd() = runTest {
        library.known += a
        tree.put("a", dir("good"), dir("bad"), file("1"))
        tree.put("good", dir("below"), file("2"))
        tree.put("below", file("3"))
        tree.put("bad", dir("closed"), dir("fine"), file("4"))
        tree.put("fine", file("5"))
        tree.throws["closed"] = LinkedProblem.Access
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()

        val last = library.calls.last().single()
        assertFalse(last.complete)
        assertEquals(setOf(listOf("good"), listOf("good", "below"), listOf("bad", "fine")), last.directories.toSet())
        assertEquals(setOf("1", "2", "3", "4", "5"), library.calls.last().ids().toSet())
    }

    @Test
    fun aLimitThatLeftFilesOutIsToldOnceAndOnlyWhileItDoes() = runTest {
        library.known += a
        tree.put("a", *Array(250) { file("$it") })
        val scanner = scanner()
        for ((always, told) in listOf(true to 1, false to 0)) {
            library.leavesOut = { complete -> always || !complete }
            scanner.scan(null, retry = false)
            advanceUntilIdle()
            assertEquals(told, scanner.state.value.failed)
            assertEquals(told, scanner.state.value.failures.size)
        }
    }

    @Test
    fun aLargeFolderGoesInBoundedBatches() = runTest {
        library.known += a
        tree.put("a", *Array(250) { file("$it") })
        scanner().scan(null, retry = true)
        advanceUntilIdle()
        assertEquals(listOf(100, 100, 50, 250), library.calls.map { it.ids().size })
        // Refused files are read again once, not for the complete listing too.
        assertEquals(listOf(true, true, true, false), library.retries)
    }

    @Test
    fun theTotalNeverGoesBackAsBatchesJoin() = runTest {
        library.known += a
        tree.put("a", *Array(250) { file("$it") })
        library.reportedFound = { listings, complete ->
            if (complete) 5 else listings.sumOf { it.documents.size }
        }
        val scanner = scanner()
        val totals = mutableListOf<Int>()
        val collector = launch { scanner.state.collect { totals += it.total } }
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        collector.cancel()
        assertTrue(totals.zipWithNext().all { (before, after) -> after >= before }, "totals went back: $totals")
        assertEquals(250, scanner.state.value.total)
    }

    @Test
    fun readCountRisesAsContentsAreReadAndStaysShortWhileBooksAreUnread() = runTest {
        library.known += a
        tree.put("a", file("1"), file("2"), file("3"))
        library.reportedUnread = 3
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(3, scanner.state.value.total)
        assertEquals(0, scanner.state.value.read)
        assertEquals(3L, scanner.state.value.unread)
        assertFalse(scanner.state.value.running)

        scanner.onRead(2, emptyList())
        advanceUntilIdle()
        assertEquals(1, scanner.state.value.read)
        assertEquals(3, scanner.state.value.total)

        scanner.onRead(0, emptyList())
        advanceUntilIdle()
        assertEquals(3, scanner.state.value.read)
        assertEquals(0L, scanner.state.value.unread)
    }

    @Test
    fun aFileThatMayHaveMovedIsDecidedWithEveryFolderListed() = runTest {
        library.known += listOf(a, b)
        tree.put("a", file("new"))
        tree.put("b", file("other"))
        val scanner = scanner()
        scanner.scan(listOf(a), retry = false)
        advanceUntilIdle()
        assertEquals(listOf(a), library.completed())

        library.calls.clear()
        library.waits += "new"
        scanner.scan(listOf(a), retry = false)
        advanceUntilIdle()
        assertEquals(listOf(a, b), library.completed())
        assertEquals(0, scanner.state.value.waiting)

        // The other folder can't tell now: deciding would detach the reading state.
        library.calls.clear()
        tree.problems["b"] = LinkedProblem.Loading
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(emptyList(), library.completed())
        assertEquals(1, scanner.state.value.waiting)

        // Gone for good, it would hold the file back for ever.
        tree.throws["b"] = LinkedProblem.Access
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(listOf(a), library.completed())
    }

    @Test
    fun aStopSendsNothingMoreAndTheNextScanWorks() = runTest {
        library.known += a
        tree.put("a", dir("slow"), file("1"))
        tree.put("slow", file("2"))
        tree.gates["slow"] = CompletableDeferred()
        val scanner = scanner()
        scanner.scan(null, retry = false)
        scanner.scan(null, retry = false)
        runCurrent()
        scanner.stop()
        advanceUntilIdle()
        assertEquals(1, library.calls.size)
        assertEquals(1, library.stops)
        assertEquals(LinkedStep.Stopped, scanner.state.value.folders.single().step)
        assertFalse(scanner.state.value.running)
        assertTrue(scanner.state.value.stopped)

        tree.gates.clear()
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(listOf("1", "2"), library.calls.last().ids())
        assertTrue(library.calls.last().single().complete)
        assertFalse(scanner.state.value.stopped)
    }

    @Test
    fun requestsDuringAScanBecomeOneMore() = runTest {
        val c = folder("c")
        library.known += listOf(a, b, c)
        listOf("a", "b", "c").forEach { tree.put(it, file("in-$it")) }
        val gate = CompletableDeferred<Unit>()
        tree.gates["a"] = gate
        tree.gates["b"] = gate
        val scanner = scanner()
        scanner.scan(null, retry = false)
        runCurrent()
        // c's turn is still to come; a was begun and may have passed the change.
        scanner.scan(listOf(c), retry = false)
        repeat(3) { scanner.scan(listOf(a), retry = false) }
        runCurrent()
        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf("a", "b", "c", "a"), tree.asked)
    }

    @Test
    fun withoutFoldersNothingHappensAndANewOneIsRemembered() = runTest {
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(LinkedScan(), scanner.state.value)
        assertTrue(library.calls.isEmpty())

        tree.throws["a"] = LinkedProblem.Unavailable
        scanner.scan(listOf(a), retry = false)
        advanceUntilIdle()
        assertEquals(a, library.calls.single().single().folder)
        assertFalse(library.calls.single().single().complete)
    }

    @Test
    fun aSaveErrorFromReadingIsKeptUntilTheNextScan() = runTest {
        library.known += a
        tree.put("a", file("1"))
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()

        scanner.onRead(2, emptyList(), ImportError.NoSpace)
        advanceUntilIdle()
        assertEquals(ImportError.NoSpace, scanner.state.value.error)
        assertEquals(2, scanner.state.value.unread)

        scanner.onRead(0, emptyList())
        advanceUntilIdle()
        assertEquals(ImportError.NoSpace, scanner.state.value.error)
        assertEquals(0, scanner.state.value.unread)

        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(null, scanner.state.value.error)
    }

    @Test
    fun failuresOfBooksAreKeptUntilTheNextScanAndOtherFilesAreNot() = runTest {
        library.known += a
        tree.put("a", file("bad"), file("late"), file("photo", "photo.jpg"), file("dot", ".nomedia"))
        library.refuses["bad"] = ImportError.InvalidBook("zip")
        library.refuses["photo"] = ImportError.UnsupportedFormat
        library.refuses["dot"] = ImportError.InvalidName
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        scanner.onRead(3, listOf(LinkedFailure("books", "late", "late.epub", ImportError.Io("gone"))))
        advanceUntilIdle()
        var state = scanner.state.value
        assertEquals(listOf("bad", "late"), state.failures.map { it.id })
        assertEquals(2, state.failed)
        assertEquals(3, state.unread)

        library.refuses.clear()
        scanner.scan(null, retry = true)
        advanceUntilIdle()
        assertEquals(0, scanner.state.value.failed)

        library.fails = ImportError.Io("disk")
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        state = scanner.state.value
        assertEquals(ImportError.Io("disk"), state.error)
        assertEquals(LinkedProblem.NotSaved, state.folders.single().problem)
        assertFalse(state.running)
        assertFalse(library.calls.last().single().complete)
    }

    @Test
    fun stoppingForAnUnlinkRestartsAScanWhenOneWasRunningOrReading() = runTest {
        library.known += a
        tree.put("a", file("1"))
        val gate = CompletableDeferred<Unit>()
        tree.gates["a"] = gate
        val scanner = scanner()
        scanner.scan(null, retry = false, automatic = true)
        runCurrent()
        assertTrue(scanner.state.value.running)
        val before = library.calls.size
        val failure = runCatching { scanner.stopForEdit { error("unlink failed") } }
        assertTrue(failure.isFailure)
        assertFalse(scanner.state.value.running)
        gate.complete(Unit)
        advanceUntilIdle()
        assertTrue(library.calls.size > before, "a running scan restarts after an unlink")
        assertEquals(true, scanner.state.value.automatic, "a resumed automatic scan stays automatic")

        scanner.onRead(2, emptyList())
        advanceUntilIdle()
        assertEquals(2, scanner.state.value.unread)
        val afterRead = library.calls.size
        scanner.stopForEdit { }
        advanceUntilIdle()
        assertTrue(library.calls.size > afterRead, "reading restarts with a scan after an unlink")

        scanner.onRead(0, emptyList())
        advanceUntilIdle()
        val idle = library.calls.size
        scanner.stopForEdit { }
        advanceUntilIdle()
        assertEquals(idle, library.calls.size, "an idle scanner doesn't start one")
    }

    @Test
    fun aWalkInFlightRestartsOnlyAfterTheEditReply() = runTest {
        library.known += a
        tree.put("a", dir("old"))
        tree.gates["old"] = CompletableDeferred()
        val scanner = scanner()
        scanner.scan(null, retry = false)
        runCurrent()
        val reply = CompletableDeferred<Unit>()
        scanner.stopForEdit(reply) { 42 }
        tree.gates.getValue("old").complete(Unit)
        runCurrent()
        assertEquals(listOf("a", "old"), tree.asked)
        assertTrue(library.calls.isEmpty())
        tree.put("a", dir("new"), dir("bad", "a/b"))
        tree.put("new")
        reply.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(emptyList(), listOf("new")), library.calls.single().single().directories)
    }

    @Test
    fun aScanAskedDuringAnUnlinkWaitsUntilTheUnlinkEnds() = runTest {
        library.known += listOf(a, b)
        tree.put("a", file("1"))
        tree.put("b", file("2"))
        val scanner = scanner()
        scanner.stopForEdit {
            scanner.scan(null, retry = false)
            runCurrent()
            assertTrue(library.calls.isEmpty(), "nothing is listed while the unlink runs")
            library.known.remove(a)
        }
        advanceUntilIdle()
        assertEquals(listOf(b), library.completed())
        assertEquals(listOf("2"), library.calls.last().ids())
    }

    @Test
    fun aScanOfTheUnlinkedFolderAskedMeanwhileDoesNotLinkItAgain() = runTest {
        library.known += listOf(a, b)
        tree.put("a", file("1"))
        tree.put("b", file("2"))
        val scanner = scanner()
        scanner.stopForEdit {
            scanner.scan(listOf(a, b), retry = false, automatic = true)
            runCurrent()
            library.known.remove(a)
            scanner.forget(a.uri)
        }
        advanceUntilIdle()
        assertEquals(listOf(b), library.completed())
        assertTrue(a !in library.known)
    }

    @Test
    fun aScanOfOneFolderKeepsWhatTheOthersFound() = runTest {
        library.known += a
        tree.put("a", file("bad"))
        tree.put("b", file("worse"))
        library.refuses["bad"] = ImportError.InvalidBook("zip")
        library.refuses["worse"] = ImportError.InvalidBook("zip")
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()

        // Twice: its own results are replaced, not added to.
        repeat(2) {
            tree.asked.clear()
            scanner.scan(listOf(b), retry = true)
            advanceUntilIdle()
            val state = scanner.state.value
            assertEquals(listOf("b"), tree.asked)
            assertEquals(listOf(a, b).map { LinkedFolderScan(it, LinkedStep.Done, files = 1) }, state.folders)
            assertEquals(listOf("bad", "worse"), state.failures.map { it.id })
            assertEquals(2, state.failed)
        }
    }

    @Test
    fun forgettingAnUnlinkedFolderDropsItsSkippedFiles() = runTest {
        library.known += listOf(a, b)
        tree.put("a", file("bad"))
        tree.put("b", file("good"))
        library.refuses["bad"] = ImportError.InvalidBook("zip")
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        assertEquals(listOf("bad"), scanner.state.value.failures.map { it.id })
        assertEquals(1, scanner.state.value.failed)

        scanner.forget(a.uri)
        advanceUntilIdle()
        val state = scanner.state.value
        assertEquals(listOf(b.uri), state.folders.map { it.folder.uri })
        assertTrue(state.failures.isEmpty())
        assertEquals(0, state.failed)
    }

    @Test
    fun anAskedForScanQueuedBehindAnAutomaticOneCountsAsAskedFor() = runTest {
        library.known += a
        tree.put("a", file("1"))
        val gate = CompletableDeferred<Unit>()
        tree.gates["a"] = gate
        val scanner = scanner()
        scanner.scan(null, retry = false, automatic = true)
        runCurrent()
        scanner.scan(listOf(a), retry = false, automatic = false)
        runCurrent()
        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(false, scanner.state.value.automatic)
    }

    @Test
    fun anAskedForScanMergedWithAnAutomaticOneCountsAsAskedFor() = runTest {
        val c = folder("c")
        library.known += listOf(a, b, c)
        listOf(a, b, c).forEach { tree.put(it.label, file("in-${it.label}")) }
        val gate = CompletableDeferred<Unit>()
        tree.gates["a"] = gate
        tree.gates["b"] = gate
        val scanner = scanner()
        scanner.scan(null, retry = false, automatic = true)
        runCurrent()
        assertEquals(true, scanner.state.value.automatic)
        // c is still waiting for a folder slot, so asking for it merges into the running scan.
        scanner.scan(listOf(c), retry = false, automatic = false)
        runCurrent()
        assertEquals(false, scanner.state.value.automatic)
        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(false, scanner.state.value.automatic)
    }

    @Test
    fun stopNowWaitsForTheStopAndForgetDropsTheUnlinkedFolder() = runTest {
        library.known += listOf(a, b)
        tree.put("a", file("1"))
        tree.put("b", file("2"))
        val scanner = scanner()
        scanner.scan(null, retry = false)
        runCurrent()
        scanner.stopNow()
        assertEquals(1, library.stops)
        assertFalse(scanner.state.value.running)
        val calls = library.calls.size
        scanner.forget(a.uri)
        advanceUntilIdle()
        assertEquals(calls, library.calls.size)
        assertEquals(listOf(b.uri), scanner.state.value.folders.map { it.folder.uri })
    }

    @Test
    fun skippedFilesAreBoundedCountedInAllAndLongNamesAreCut() = runTest {
        library.known += a
        val entries = Array(250) { file("bad$it") } + arrayOf(file("0long", "x".repeat(300)))
        tree.put("a", *entries)
        for (entry in entries) library.refuses[entry.id] = ImportError.InvalidBook("zip")
        val scanner = scanner()
        scanner.scan(null, retry = false)
        advanceUntilIdle()
        val state = scanner.state.value
        assertEquals(251, state.failed)
        assertEquals(LinkedScan.MAX_FAILURES, state.failures.size)
        assertTrue(state.failures.all { it.name.length <= LinkedScanner.MAX_NAME_CHARS + 1 })
        val long = state.failures.first { it.id == "0long" }
        assertTrue(long.name.endsWith("…"))
        assertEquals(251, state.total)
    }
}

private fun List<LinkedListing>.ids() = flatMap { listing -> listing.documents.map { it.id } }

/** Folders by document ID; a chosen folder's own is its label. */
private class FakeTree : LinkedTree {
    private val folders = mutableMapOf<String, List<TreeEntry>>()
    val problems = mutableMapOf<String, LinkedProblem>()
    val throws = mutableMapOf<String, LinkedProblem>()

    /** Folders that answer once theirs completes. */
    val gates = mutableMapOf<String, CompletableDeferred<Unit>>()
    val asked = mutableListOf<String>()

    /** A folder that always holds another one. */
    var endless: String? = null

    fun put(id: String, vararg entries: TreeEntry) {
        folders[id] = entries.toList()
    }

    override fun root(folder: LinkedFolder) = folder.label

    override suspend fun children(folder: LinkedFolder, id: String): TreeListing {
        asked += id
        gates[id]?.await()
        throws[id]?.let { throw TreeException(it) }
        endless?.takeIf { id.startsWith(it) }?.let { return TreeListing(listOf(TreeEntry("$id+", "more", true))) }
        return TreeListing(folders[id] ?: awaitCancellation(), problems[id])
    }
}

private class FakeLinkedLibrary : LinkedLibrary {
    val known = mutableListOf<LinkedFolder>()
    val calls = mutableListOf<List<LinkedListing>>()
    val retries = mutableListOf<Boolean>()
    val refuses = mutableMapOf<String, ImportError>()

    /** Documents that only a complete listing decides. */
    val waits = mutableSetOf<String>()
    var fails: ImportError? = null

    /** Whether a limit of linked audio leaves something out of a batch, or of the complete listing. */
    var leavesOut: (Boolean) -> Boolean = { false }
    var stops = 0
    var reportedFound: (List<LinkedListing>, Boolean) -> Int =
        { listings, _ -> listings.sumOf { it.documents.size } }
    var reportedUnread: Long = 0

    fun completed() = calls.flatten().filter { it.complete }.map { it.folder }

    override suspend fun folders() = known.toList()

    override suspend fun reconcile(listings: List<LinkedListing>, retry: Boolean): LinkedReply {
        calls += listings
        retries += retry
        fails?.let { return LinkedReply.Failed(it) }
        val failures = listings.flatMap { it.documents }.mapNotNull { document ->
            refuses[document.id]?.let { LinkedFailure("books", document.id, document.name, it) }
        }
        val leftOut = LinkedFailure("", "Files", "${calls.size}.m4b", ImportError.AudioLeftOut(AudioLimit.Files))
            .takeIf { leavesOut(listings.any { it.complete }) }
        val waiting = listings.filter { !it.complete && it.directories.isEmpty() }.flatMap { it.documents }.count { it.id in waits }
        return LinkedReply.Saved(
            failures + listOfNotNull(leftOut),
            waiting,
            reportedFound(listings, listings.any { it.complete }),
            reportedUnread,
        )
    }

    override fun stopReading() {
        stops++
    }
}
