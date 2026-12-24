package app.versoreader.shared.imports

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.DetailsConsumer
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.ImportResult
import app.versoreader.shared.core.LinkedBookCheck
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.VersoCore
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** How far a batch of imports is; done counts files that have finished. */
data class ImportProgress(
    val done: Int,
    val total: Int,
    val currentFile: String,
    val cancelling: Boolean = false,
)

/** Why one file in an import batch failed. */
sealed interface ImportFailure {
    /** The core refused the book. */
    data class Refused(val error: ImportError) : ImportFailure

    /** The platform couldn't open the file. */
    data object Unreadable : ImportFailure
}

data class ImportFailureItem(
    val fileName: String,
    val reason: ImportFailure,
)

/** What a finished batch did, shown until the user dismisses it. */
data class ImportSummary(
    val imported: Int,
    val total: Int,
    val failures: List<ImportFailureItem>,
    /** Files left unprocessed because the batch was cancelled. */
    val skipped: Int = 0,
    /** A new copy was saved because another app only granted temporary access. */
    val copiedFromTemporary: Boolean = false,
)

/** A matched linked book whose folder lost access; it opens after the folder is reconnected. */
data class ImportReconnect(
    val book: BookItem,
    val folder: LinkedFolder?,
)

data class ImportUiState(
    val progress: ImportProgress? = null,
    val summary: ImportSummary? = null,
    val notice: ImportNotice? = null,
    /** A matched linked book waiting for its folder to be reconnected, or null. */
    val reconnect: ImportReconnect? = null,
    val reconnecting: Boolean = false,
    /** Set after a single successful import (or duplicate) so the UI opens the book. */
    val openBook: BookItem? = null,
    val externalEntry: Boolean = false,
) {
    /** Whether the finished batch brought a book; a file that failed or was cancelled didn't. */
    val broughtBook: Boolean get() = openBook != null || (summary?.imported ?: 0) > 0
}

/**
 * Imports picked, shared and opened files one at a time through the core,
 * reporting the batch's progress and a summary with each failure's reason.
 */
class ImportViewModel(
    private val core: VersoCore,
    private val importer: Importer,
) : ViewModel() {
    private val _state = MutableStateFlow(ImportUiState())
    val state: StateFlow<ImportUiState> = _state.asStateFlow()

    private data class Batch(val sources: List<ImportSource>, val external: Boolean)

    private val batches = Channel<Batch>(Channel.UNLIMITED)
    private val summaryDismissed = Channel<Unit>(Channel.CONFLATED)
    private var cancelRequested = false

    /** Waits for the scan of a changed book's folders; cancelling it leaves the scan running. */
    private var rescanWait: Job? = null
    private var reconnectJob: Job? = null

    init {
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            importer.incoming.collect { sources ->
                if (sources.isNotEmpty()) batches.trySend(Batch(sources, external = true))
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            importer.notices.collect { notice ->
                _state.value = _state.value.copy(notice = notice)
            }
        }
        viewModelScope.launch {
            for (batch in batches) {
                if (batch.sources.isNotEmpty()) {
                    runBatch(batch)
                    summaryDismissed.receive()
                }
            }
        }
    }

    /** Runs the file picker and, when files were chosen, reports it before importing them. */
    fun importFromPicker(onPicked: () -> Unit = {}) {
        viewModelScope.launch {
            val picked = importer.pickBooks()
            if (picked.isNotEmpty()) {
                onPicked()
                batches.send(Batch(picked, external = false))
            }
        }
    }

    /** Stops the current batch after the file already being imported. */
    fun cancelBatch() {
        if (cancelRequested || _state.value.progress == null) return
        cancelRequested = true
        rescanWait?.cancel()
        _state.value = _state.value.copy(
            progress = _state.value.progress?.copy(cancelling = true),
        )
    }

    fun dismissSummary() {
        if (_state.value.summary == null) return
        _state.value = _state.value.copy(summary = null)
        summaryDismissed.trySend(Unit)
    }

    /** The reconnect dialog's Cancel: drop the matched book and close the hidden summary. */
    fun cancelReconnect() {
        val current = _state.value
        if (current.reconnect == null) return
        reconnectJob?.cancel()
        _state.value = current.copy(reconnect = null, reconnecting = false, summary = null)
        if (current.summary != null) summaryDismissed.trySend(Unit)
    }

    /** Reconnects the lost folder by picking it again, then opens the matched book. */
    fun reconnect() {
        val request = _state.value.reconnect ?: return
        if (_state.value.reconnecting) return
        _state.update { it.copy(reconnecting = true) }
        reconnectJob = viewModelScope.launch {
            try {
                val pick = try {
                    importer.pickFolder()
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                    null
                }
                if (pick !is FolderPick.Linked) return@launch
                try {
                    core.linked.saveLinkedFolder(pick.folder)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                }
                var outcome = linkedOpen(request.book, document = null)
                if (outcome is OpenOutcome.Reconnect) {
                    // Another folder that holds the book can open it only once it's listed.
                    core.linked.rescanLinkedFolders(listOf(pick.folder))
                    outcome = linkedOpen(request.book, document = null)
                } else {
                    core.linked.scanLinkedFolders(listOf(pick.folder))
                }
                when (outcome) {
                    null -> Unit
                    is OpenOutcome.Open -> finishReconnect(outcome.book)
                    is OpenOutcome.Reconnect -> _state.update {
                        it.copy(reconnect = ImportReconnect(outcome.book, outcome.folder ?: request.folder))
                    }
                }
            } finally {
                _state.update { it.copy(reconnecting = false) }
            }
        }
    }

    private sealed interface OpenOutcome {
        data class Open(val book: BookItem) : OpenOutcome
        data class Reconnect(val book: BookItem, val folder: LinkedFolder?) : OpenOutcome
    }

    /**
     * Checks off the dispatcher; a changed file is scanned again before opening it. Null when the
     * wait for that scan was cancelled.
     */
    private suspend fun linkedOpen(book: BookItem, document: ImportDocument?): OpenOutcome? {
        var current = book
        var rescanned = false
        while (true) {
            when (val check = core.linked.checkLinkedBook(current.id)) {
                LinkedBookCheck.Open -> return OpenOutcome.Open(current)
                is LinkedBookCheck.LostAccess -> return OpenOutcome.Reconnect(current, check.folder)
                is LinkedBookCheck.Changed -> {
                    if (rescanned) return OpenOutcome.Open(current)
                    rescanned = true
                    val wait = viewModelScope.launch { core.linked.rescanLinkedFolders(check.folders) }
                    rescanWait = wait
                    wait.join()
                    rescanWait = null
                    if (wait.isCancelled) return null
                    val refreshed = if (document != null) {
                        core.linked.linkedBook(document.authority, document.id)
                    } else {
                        core.library.bookDetails(current.id, DetailsConsumer.Import)?.book
                    }
                    if (refreshed == null) return OpenOutcome.Open(current)
                    current = refreshed
                }
            }
        }
    }

    private fun finishReconnect(book: BookItem) {
        val hadSummary = _state.value.summary != null
        _state.update { state ->
            state.copy(
                reconnect = null,
                openBook = book,
                summary = if (hadSummary) null else state.summary,
            )
        }
        if (hadSummary) summaryDismissed.trySend(Unit)
    }

    fun noticeShown() {
        _state.value = _state.value.copy(notice = null)
    }

    fun openBookHandled() {
        _state.value = _state.value.copy(openBook = null)
    }

    private suspend fun runBatch(batch: Batch) {
        val sources = batch.sources
        cancelRequested = false
        val total = sources.size
        var done = 0
        var skipped = 0
        var copiedFromTemporary = false
        var linkedBook: BookItem? = null
        var linkedDocument: ImportDocument? = null
        val importedBooks = mutableListOf<BookItem>()
        val failures = mutableListOf<ImportFailureItem>()
        _state.value = _state.value.copy(
            progress = ImportProgress(done = 0, total = total, currentFile = sources.first().displayName),
            summary = null,
            reconnect = null,
            openBook = null,
        )
        for ((index, source) in sources.withIndex()) {
            if (cancelRequested) {
                skipped = total - index
                break
            }
            _state.value = _state.value.copy(
                progress = ImportProgress(done = done, total = total, currentFile = source.displayName),
            )
            var displayName = source.displayName
            var failure: ImportFailure? = null
            var imported: BookItem? = null
            val alreadyLinked = source.document?.let { document -> core.linked.linkedBook(document.authority, document.id) }
            if (alreadyLinked != null) {
                linkedBook = linkedBook ?: alreadyLinked
                linkedDocument = linkedDocument ?: source.document
                failure = ImportFailure.Refused(ImportError.Duplicate(alreadyLinked.id))
            } else {
                try {
                    val opened = importer.open(source)
                    if (opened == null) {
                        failure = ImportFailure.Unreadable
                    } else {
                        displayName = opened.displayName
                        _state.value = _state.value.copy(
                            progress = _state.value.progress?.copy(currentFile = opened.displayName),
                        )
                        when (val result = core.library.importBook(opened.fd, opened.displayName, opened.mimeType)) {
                            is ImportResult.Imported -> {
                                imported = result.book
                                if (source.temporary) copiedFromTemporary = true
                            }
                            is ImportResult.Failed -> failure = ImportFailure.Refused(result.error)
                        }
                    }
                } finally {
                    importer.release(source)
                }
            }
            val book = imported
            if (book != null) {
                importedBooks += book
            } else {
                failures += ImportFailureItem(
                    fileName = displayName,
                    reason = failure ?: ImportFailure.Refused(ImportError.WorkerGone),
                )
            }
            done++
            _state.value = _state.value.copy(
                progress = _state.value.progress?.copy(done = done),
            )
        }
        val duplicateBookId = if (total == 1 && importedBooks.isEmpty()) {
            (failures.singleOrNull()?.reason as? ImportFailure.Refused)
                ?.error
                ?.let { it as? ImportError.Duplicate }
                ?.bookId
        } else {
            null
        }
        val candidate = when {
            total == 1 && importedBooks.size == 1 -> importedBooks.single()
            total == 1 && linkedBook != null -> linkedBook
            duplicateBookId != null -> core.library.bookDetails(duplicateBookId, DetailsConsumer.Import)?.book
            else -> null
        }
        val matchedByIdentity = total == 1 && candidate != null && linkedBook?.id == candidate.id
        val mustCheck = candidate != null && (matchedByIdentity || duplicateBookId != null)
        var openBook: BookItem? = null
        var reconnect: ImportReconnect? = null
        if (candidate != null) {
            if (mustCheck) {
                when (val outcome = linkedOpen(candidate, if (matchedByIdentity) linkedDocument else null)) {
                    null -> Unit
                    is OpenOutcome.Open -> openBook = outcome.book
                    is OpenOutcome.Reconnect -> reconnect = ImportReconnect(outcome.book, outcome.folder)
                }
            } else {
                openBook = candidate
            }
        }
        _state.value = _state.value.copy(
            progress = null,
            summary = ImportSummary(
                imported = importedBooks.size,
                total = total,
                failures = failures.toList(),
                skipped = skipped,
                copiedFromTemporary = copiedFromTemporary,
            ),
            reconnect = reconnect,
            openBook = openBook,
            externalEntry = batch.external,
        )
    }
}
