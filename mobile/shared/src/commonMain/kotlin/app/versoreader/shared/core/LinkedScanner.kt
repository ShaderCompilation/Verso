package app.versoreader.shared.core

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit

internal class LinkedListing(
    val folder: LinkedFolder,
    /** Whether [documents] are all there are: what it lacks leaves the library. */
    val complete: Boolean,
    val documents: List<LinkedDocument>,
    /** At the end of a walk, the folders listed with everything below them; none for a batch. */
    val directories: List<List<String>> = emptyList(),
)

internal sealed interface LinkedReply {
    class Saved(
        val failures: List<LinkedFailure>,
        val waiting: Int,
        val found: Int,
        val unread: Long = 0,
    ) : LinkedReply
    class Failed(val error: ImportError) : LinkedReply
}

/** The library's side of a scan. */
internal interface LinkedLibrary {
    suspend fun beginScan() = Unit

    /** The folders books were linked from. */
    suspend fun folders(): List<LinkedFolder>

    /** Hands over listed files and waits until they are saved. */
    suspend fun reconcile(listings: List<LinkedListing>, retry: Boolean): LinkedReply

    /** Ends the reading of books that joined by name. */
    fun stopReading()
}

/**
 * The one owner of scans of the chosen folders. A scan sends each folder's files while it walks,
 * one batch at a time, and then everything again as complete, in one call for all folders: only
 * then can a book that moved between them be told from one that is gone. A folder that couldn't be
 * listed in full is sent again too, as incomplete, for the audiobooks in the parts that were.
 *
 * [scope] must run one thing at a time; the state here has no other protection.
 */
internal class LinkedScanner(
    private val tree: LinkedTree,
    private val library: LinkedLibrary,
    private val scope: CoroutineScope,
) {
    private class Request(
        val all: Boolean,
        val folders: List<LinkedFolder>,
        val retry: Boolean,
        val automatic: Boolean,
        val waiters: MutableList<CompletableDeferred<Unit>> = mutableListOf(),
    ) {
        operator fun plus(other: Request) = Request(
            all || other.all,
            (folders + other.folders).distinctBy { it.uri },
            retry || other.retry,
            // An asked-for scan merged with an automatic one still counts as asked for.
            automatic && other.automatic,
            (waiters + other.waiters).toMutableList(),
        )

        fun without(folderUri: String) =
            Request(all, folders.filterNot { it.uri == folderUri }, retry, automatic, waiters)
    }

    private class Run(val known: List<LinkedFolder>, val retry: Boolean, var automatic: Boolean) {
        val walks = ArrayList<Pair<LinkedFolder, Walked>>()

        /** Folders whose walk hasn't begun. */
        val ahead = HashSet<String>()
        var waiting = 0

        /** Files that couldn't be read. Any may turn out to be a known book. */
        var unreadable = 0
    }

    private val stateFlow = MutableStateFlow(LinkedScan())
    val state: StateFlow<LinkedScan> = stateFlow.asStateFlow()

    private var next: Request? = null
    private var current: Run? = null
    private var job: Job? = null
    private var edits = 0

    /** Of the running or last scan, by authority and document ID. Bounded; [failedTotal] counts all. */
    private val failures = LinkedHashMap<Pair<String, String>, LinkedFailure>()
    private val failedKeys = HashSet<Pair<String, String>>()
    private var failedTotal = 0

    /** The chosen folder URIs that listed each document, so its failures follow the folder. */
    private val listedIn = HashMap<Pair<String, String>, MutableSet<String>>()
    private val listedKeys = HashMap<String, MutableSet<Pair<String, String>>>()

    /** The chosen folder URIs a shown failure came from; an unlink drops its failures. */
    private val failureFolders = HashMap<Pair<String, String>, MutableSet<String>>()

    /**
     * Scans [folders], or all known ones for null. What the running scan is still to list isn't
     * asked for twice; a folder it already began is listed again after it. With [retry], files
     * refused before are read again.
     */
    fun scan(folders: List<LinkedFolder>?, retry: Boolean, automatic: Boolean = false) {
        scope.launch {
            val run = current?.takeIf { it.retry || !retry }
            val left = folders?.filter { run == null || it.uri !in run.ahead }
            if (left != null && left.isEmpty()) {
                // The folders asked for are already being listed by an automatic run.
                if (!automatic && run != null && run.automatic) {
                    run.automatic = false
                    stateFlow.update { it.copy(automatic = false) }
                }
                return@launch
            }
            enqueue(Request(left == null, left.orEmpty(), retry, automatic))
        }
    }

    /** Lists [folders] again and suspends until that scan is over. */
    suspend fun scanAndWait(folders: List<LinkedFolder>?) {
        val waiter = CompletableDeferred<Unit>()
        val request = Request(folders == null, folders.orEmpty(), retry = false, automatic = true, waiters = mutableListOf(waiter))
        // Once the scanner is closed, nothing will scan.
        scope.launch { enqueue(request) }.invokeOnCompletion { if (it != null) waiter.complete(Unit) }
        waiter.await()
    }

    private fun enqueue(request: Request) {
        next = next?.plus(request) ?: request
        if (edits == 0 && job == null) job = scope.launch { work() }
    }

    /** Ends the scan and the reading after it. Books found so far stay. */
    fun stop() {
        scope.launch { stopInternal() }
    }

    /** Like [stop], but waits until no more batches can be handed over. */
    suspend fun stopNow() {
        val done = CompletableDeferred<Unit>()
        val command = scope.launch {
            stopInternal()
            done.complete(Unit)
        }
        command.invokeOnCompletion { done.complete(Unit) }
        done.await()
    }

    /**
     * Stops before an edit. If a scan was running or books were still being read, a scan of the
     * known folders starts again once [action] finishes, whether it succeeded or not.
     */
    suspend fun <T> stopForEdit(finished: CompletableDeferred<Unit>? = null, action: suspend () -> T): T {
        val held = CompletableDeferred<Unit>()
        val release = finished ?: CompletableDeferred()
        val command = scope.launch {
            if (edits++ == 0) {
                val state = stateFlow.value
                val active = job != null || state.unread > 0
                stopInternal()
                if (active) enqueue(Request(true, emptyList(), retry = false, automatic = state.automatic))
            }
            held.complete(Unit)
            // A file operation returns a request id before the worker touches the provider.
            release.await()
            if (--edits == 0 && job == null && next != null) job = scope.launch { work() }
        }
        command.invokeOnCompletion { held.complete(Unit) }
        return try {
            held.await()
            action()
        } finally {
            if (finished == null) release.complete(Unit)
        }
    }

    private fun stopInternal() {
        next?.waiters?.forEach { it.complete(Unit) }
        next = null
        current = null
        job?.cancel()
        job = null
        library.stopReading()
        stateFlow.update { state ->
            state.copy(
                running = false,
                stopped = true,
                folders = state.folders.map {
                    if (it.step == LinkedStep.Done) it else it.copy(step = LinkedStep.Stopped)
                },
            )
        }
    }

    /** Drops an unlinked folder and its failures from the shown state; an empty scan is cleared too. */
    fun forget(folderUri: String) {
        scope.launch {
            // A scan waiting for the unlink to end would link the folder again.
            next = next?.without(folderUri)
            listedKeys.remove(folderUri)?.forEach { key ->
                val folders = listedIn[key] ?: return@forEach
                folders.remove(folderUri)
                if (folders.isEmpty()) listedIn.remove(key)
            }
            dropFailures(setOf(folderUri), unplaced = true)
            stateFlow.update { state ->
                val left = state.folders.filterNot { it.folder.uri == folderUri }
                if (left.isEmpty()) {
                    failures.clear()
                    failedKeys.clear()
                    failedTotal = 0
                    failureFolders.clear()
                    listedIn.clear()
                    listedKeys.clear()
                    LinkedScan(unread = state.unread, automatic = state.automatic)
                } else {
                    state.copy(
                        folders = left,
                        failures = failures.values.take(LinkedScan.MAX_FAILURES),
                        failed = failedTotal,
                    )
                }
            }
        }
    }

    /** Books that had joined by name were read, or couldn't be. */
    fun onRead(remaining: Long, failed: List<LinkedFailure>, error: ImportError? = null) {
        scope.launch {
            val failuresChanged = failed.fold(false) { any, failure -> add(failure) || any }
            stateFlow.update {
                val left = remaining.coerceIn(0, Int.MAX_VALUE.toLong()).toInt()
                val total = maxOf(it.total, left)
                val shown = if (failuresChanged) currentFailures() else it.failures
                it.copy(
                    unread = remaining,
                    total = total,
                    read = (total - left).coerceIn(0, total),
                    failures = shown,
                    failed = failedTotal,
                    error = error ?: it.error,
                )
            }
        }
    }

    fun close() = scope.cancel()

    private suspend fun work() {
        while (true) {
            val request = next ?: break
            next = null
            try {
                run(request)
                // A stop may have handed over to another scan.
                currentCoroutineContext().ensureActive()
                current = null
            } finally {
                request.waiters.forEach { it.complete(Unit) }
            }
        }
        job = null
    }

    private suspend fun run(request: Request) {
        library.beginScan()
        val known = library.folders()
        val targets = (if (request.all) known + request.folders else request.folders).distinctBy { it.uri }
        if (targets.isEmpty()) return
        val run = Run(known, request.retry, request.automatic)
        current = run
        // The folders this scan leaves alone keep what their last one found.
        val listed = targets.mapTo(HashSet()) { it.uri }
        dropFailures(listed, unplaced = true)
        val others = known.mapTo(HashSet()) { it.uri } - listed
        stateFlow.update { state ->
            LinkedScan(
                running = true,
                unread = state.unread,
                automatic = request.automatic,
                folders = state.folders.filter { it.folder.uri in others },
                failures = currentFailures(),
                failed = failedTotal,
            )
        }
        walk(run, targets)
        // A file with a known book's content may be that book, moved from any other folder.
        if (run.waiting + run.unreadable > 0) {
            dropFailures(others, unplaced = false)
            walk(run, known.filter { it.uri in others })
        }
        finish(run)
    }

    private suspend fun walk(run: Run, folders: List<LinkedFolder>) = coroutineScope {
        run.ahead += folders.map { it.uri }
        stateFlow.update { state ->
            state.copy(
                folders = state.folders.filter { it.folder.uri !in run.ahead } + folders.map(::LinkedFolderScan),
                failures = currentFailures(),
                failed = failedTotal,
            )
        }
        val turns = Semaphore(FOLDERS)
        run.walks += folders.map { folder -> async { turns.withPermit { folder to walk(run, folder) } } }.awaitAll()
    }

    private suspend fun walk(run: Run, folder: LinkedFolder): Walked = coroutineScope {
        run.ahead -= folder.uri
        show(folder) { it.copy(step = LinkedStep.Listing) }
        // Not bounded: the complete listing needs all of them anyway.
        val found = Channel<List<LinkedDocument>>(Channel.UNLIMITED)
        val sending = async {
            // A new folder is remembered even if it can't be listed now.
            var saved = folder in run.known || send(run, folder, emptyList())
            for (first in found) {
                val files = first.toMutableList()
                while (files.size < BATCH) files += found.tryReceive().getOrNull() ?: break
                for (batch in files.chunked(BATCH)) saved = saved && send(run, folder, batch)
            }
            saved
        }
        val walked = TreeWalk(tree, folder).run { files ->
            show(folder) { it.copy(files = it.files + files.size) }
            found.trySend(files)
        }
        found.close()
        val problem = if (sending.await()) walked.problem else LinkedProblem.NotSaved
        show(folder) { it.copy(step = LinkedStep.Done, problem = problem) }
        walked.copy(problem = problem)
    }

    /** Whether the library took them. */
    private suspend fun send(run: Run, folder: LinkedFolder, files: List<LinkedDocument>): Boolean {
        val listing = LinkedListing(folder, false, files)
        return when (val reply = library.reconcile(listOf(listing), run.retry)) {
            is LinkedReply.Saved -> {
                remember(listOf(listing), complete = false)
                run.waiting += reply.waiting
                run.unreadable += reply.failures.count { it.error is ImportError.Io }
                val failuresChanged = reply.failures.fold(false) { any, failure -> add(failure) || any }
                stateFlow.update {
                    val left = reply.unread.coerceIn(0, Int.MAX_VALUE.toLong()).toInt()
                    val total = maxOf(it.total + reply.found, left)
                    val shown = if (failuresChanged) currentFailures() else it.failures
                    it.copy(
                        total = total,
                        unread = reply.unread,
                        read = (total - left).coerceIn(0, total),
                        failures = shown,
                        failed = failedTotal,
                    )
                }
                true
            }
            is LinkedReply.Failed -> {
                stateFlow.update { it.copy(error = reply.error) }
                false
            }
        }
    }

    private suspend fun finish(run: Run) {
        val whole = run.walks.filter { (_, walked) -> walked.problem == null }
        // A moved book would join as a new one, without its place and highlights. Wait for a scan
        // that can tell, unless the folder is gone or closed to us: that may last.
        val undecided = run.waiting > 0 && run.walks.any { (_, walked) -> walked.problem?.passing == true }
        val decides = whole.isNotEmpty() && !undecided
        val listings = run.walks.filter { (_, walked) -> walked.problem != LinkedProblem.NotSaved }
            .map { (folder, walked) ->
                LinkedListing(folder, decides && walked.problem == null, walked.documents, walked.directories)
            }
            .filter { it.complete || (it.directories.isNotEmpty() && it.documents.isNotEmpty()) }
        if (listings.isEmpty()) {
            stateFlow.update { it.copy(running = false, waiting = run.waiting) }
            return
        }
        // Files refused before were read again for the batches.
        when (val reply = library.reconcile(listings, false)) {
            is LinkedReply.Saved -> {
                var failuresChanged = false
                // What a limit left out belongs to no document. The batches told it, and may be outdated.
                if (listings.size == run.walks.size && listings.all { it.complete }) {
                    failures.keys.filter { it.first.isEmpty() }.forEach { key ->
                        failures.remove(key)
                        failureFolders.remove(key)
                        if (failedKeys.remove(key)) failedTotal = (failedTotal - 1).coerceAtLeast(0)
                        failuresChanged = true
                    }
                }
                for (listing in listings.filter { it.complete }) {
                    listing.documents.forEach {
                        val key = listing.folder.authority to it.id
                        if (failures.remove(key) != null) failuresChanged = true
                        failureFolders.remove(key)
                        if (failedKeys.remove(key)) {
                            failedTotal = (failedTotal - 1).coerceAtLeast(0)
                            failuresChanged = true
                        }
                    }
                }
                val (complete, partial) = listings.partition { it.complete }
                remember(complete, complete = true)
                remember(partial, complete = false)
                reply.failures.forEach { if (add(it)) failuresChanged = true }
                stateFlow.update {
                    val left = reply.unread.coerceIn(0, Int.MAX_VALUE.toLong()).toInt()
                    val total = maxOf(it.total, reply.found, left)
                    val shown = if (failuresChanged) currentFailures() else it.failures
                    it.copy(
                        running = false,
                        // The batches' files and the audio sent now.
                        waiting = if (decides) reply.waiting else run.waiting + reply.waiting,
                        unread = reply.unread,
                        total = total,
                        read = (total - left).coerceIn(0, total),
                        failures = shown,
                        failed = failedTotal,
                    )
                }
            }
            is LinkedReply.Failed -> stateFlow.update { it.copy(running = false, error = reply.error) }
        }
    }

    /** Remembers which chosen folders listed each document, for dropping its failures with a folder. */
    private fun remember(listings: List<LinkedListing>, complete: Boolean) {
        for (listing in listings) {
            val uri = listing.folder.uri
            if (complete) {
                listedKeys.remove(uri)?.forEach { key ->
                    val folders = listedIn[key] ?: return@forEach
                    folders.remove(uri)
                    if (folders.isEmpty()) listedIn.remove(key)
                }
            }
            for (document in listing.documents) {
                val key = listing.folder.authority to document.id
                if (listedIn.getOrPut(key) { HashSet() }.add(uri)) {
                    listedKeys.getOrPut(uri) { HashSet() }.add(key)
                }
            }
        }
    }

    /** Drops the failures that came only from [folderUris], and with [unplaced] those of no known folder. */
    private fun dropFailures(folderUris: Set<String>, unplaced: Boolean) {
        val dropped = failureFolders.mapNotNull { (key, folders) ->
            val changed = folders.removeAll(folderUris)
            key.takeIf { folders.isEmpty() && (changed || unplaced) }
        }
        for (key in dropped) {
            failureFolders.remove(key)
            failures.remove(key)
            if (failedKeys.remove(key)) failedTotal = (failedTotal - 1).coerceAtLeast(0)
        }
    }

    /** Returns whether the shown failure list or total changed. */
    private fun add(failure: LinkedFailure): Boolean {
        // Pictures, hidden files and a README aren't failed books.
        val other = failure.error == ImportError.UnsupportedFormat ||
            failure.error == ImportError.HiddenText ||
            failure.name.startsWith('.')
        if (other) return false
        val key = failure.authority to failure.id
        val origins = listedIn[key].orEmpty().toSet()
        if (!failedKeys.add(key)) {
            failureFolders.getOrPut(key) { HashSet() }.addAll(origins)
            if (failures.containsKey(key)) {
                val next = bounded(failure)
                if (failures[key] != next) {
                    failures[key] = next
                    return true
                }
            }
            return false
        }
        failedTotal += 1
        failureFolders[key] = origins.toMutableSet()
        if (failures.size < LinkedScan.MAX_FAILURES) failures[key] = bounded(failure)
        return true
    }

    private fun bounded(failure: LinkedFailure): LinkedFailure {
        val name = failure.name
        if (name.length <= MAX_NAME_CHARS) return failure
        val end = if (name[MAX_NAME_CHARS - 1].isHighSurrogate()) MAX_NAME_CHARS - 1 else MAX_NAME_CHARS
        return failure.copy(name = name.substring(0, end) + "…")
    }

    private fun currentFailures(): List<LinkedFailure> =
        if (failedTotal == 0) emptyList() else failures.values.take(LinkedScan.MAX_FAILURES)

    private fun show(folder: LinkedFolder, change: (LinkedFolderScan) -> LinkedFolderScan) = stateFlow.update { state ->
        state.copy(folders = state.folders.map { if (it.folder.uri == folder.uri) change(it) else it })
    }

    companion object {
        /** Folders walked at a time, so one that hangs doesn't hold up the others. */
        const val FOLDERS = 2

        /** Files in a batch. Those of unknown size or date are read before the batch is answered. */
        const val BATCH = 100

        /** Keeps a provider's long file name from taking over the skipped list. */
        const val MAX_NAME_CHARS = 160
    }
}
