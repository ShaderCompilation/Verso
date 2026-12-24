package app.versoreader.shared.discovery

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportStatus
import app.versoreader.shared.imports.Importer
import app.versoreader.shared.imports.importStatus
import app.versoreader.shared.settings.DiscoverySettings
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A one-off message from choosing or unlinking a folder. */
sealed interface DiscoveryNotice {
    data class TemporaryFolder(val name: String) : DiscoveryNotice
    data object UnlinkFailed : DiscoveryNotice
}

data class DiscoveryUiState(
    val settings: DiscoverySettings = DiscoverySettings(),
    /** The import status line on Home and in Library; null when there is nothing to show. */
    val importStatus: ImportStatus? = null,
    val adding: Boolean = false,
    val unlinking: String? = null,
    /** A folder waiting for the unlink confirmation. */
    val pendingUnlink: LinkedFolder? = null,
    /** The chosen folders by the path Folders shows them under. */
    val roots: Map<String, LinkedFolder> = emptyMap(),
    val notice: DiscoveryNotice? = null,
)

/**
 * Owns the chosen folders, their scans, skipped files and unlinking for Files
 * and discovery and Home's discovery notice. The core owns the durable state.
 */
class DiscoveryViewModel(
    private val core: VersoCore,
    private val importer: Importer,
    /** A folder was unlinked; [root][DiscoveryUiState.roots] is where Folders showed it. */
    private val onUnlinked: (root: String) -> Unit = {},
) : ViewModel() {
    private val _state = MutableStateFlow(DiscoveryUiState())
    val state: StateFlow<DiscoveryUiState> = _state.asStateFlow()

    /** Picked folders whose core save is still under way, kept in every folder list until then. */
    private val pendingFolders = mutableMapOf<String, LinkedFolder>()

    private var scan: LinkedScan? = null
    private var statusVisible = false
    private var statusDelay: Job? = null

    /** The status line's parts, first one wins: a scan under way, its good result for a moment, unreadable books. */
    private var progress: ImportStatus? = null
    private var ready: ImportStatus.Done? = null
    private var unreadable: ImportStatus.Done? = null
    private var readyTimer: Job? = null
    private var readyAnnounced = false
    /** The scan [unreadable] shows, for dismissing its books. */
    private var unreadableScan: LinkedScan? = null
    /** [unreadable] came from the running or last scan, not from one before it. */
    private var unreadableIsThisScan = false

    private fun edit(transform: (DiscoveryUiState) -> DiscoveryUiState) {
        _state.update { current ->
            val next = transform(current)
            next.copy(settings = next.settings.copy(busy = next.adding || next.unlinking != null))
        }
    }

    init {
        viewModelScope.launch { refreshFolders() }
        viewModelScope.launch {
            core.linked.linkedScan.collect { next ->
                val wasRunning = _state.value.settings.scan.running
                onScan(next)
                edit { it.copy(settings = it.settings.copy(scan = next)) }
                // First launch links a folder without this model, so it is read when its scan starts too.
                if (wasRunning != next.running) refreshFolders()
            }
        }
        viewModelScope.launch {
            core.library.librarySnapshot.collect { snapshot ->
                val count: Int?
                val linked: Int?
                val managed: Int?
                if (snapshot == null) {
                    count = null
                    linked = null
                    managed = null
                } else {
                    var total = 0
                    var linkedCount = 0
                    for (book in snapshot.books) {
                        if (!book.available) continue
                        total++
                        if (book.linked) linkedCount++
                    }
                    count = total
                    linked = linkedCount
                    managed = total - linkedCount
                }
                val current = _state.value.settings
                if (current.bookCount != count || current.linkedBooks != linked || current.managedBooks != managed) {
                    edit {
                        it.copy(
                            settings = it.settings.copy(
                                bookCount = count,
                                linkedBooks = linked,
                                managedBooks = managed,
                            ),
                        )
                    }
                }
            }
        }
    }

    private fun onScan(next: LinkedScan) {
        val previous = scan
        scan = next
        if (next.running && previous?.running != true) {
            cancelStatusDelay()
            statusVisible = false
            hideReady()
            readyAnnounced = false
            core.linked.dismissedUnreadable.scanStarted(next.automatic)
            unreadableIsThisScan = false
            // An automatic scan doesn't read refused files again, so its result can't clear them.
            if (!next.automatic) unreadable = null
        }
        if (!next.automatic) {
            cancelStatusDelay()
            statusVisible = true
        }
        when (val status = next.importStatus()) {
            null -> {
                cancelStatusDelay()
                statusVisible = false
                progress = null
                hideReady()
                if (!next.running && !next.stopped && next.error == null) unreadable = null
            }
            is ImportStatus.Done -> {
                // A quick automatic rescan shows no progress or "ready", only books it couldn't read.
                cancelStatusDelay()
                progress = null
                onDone(status, next, first = previous == null)
            }
            else -> {
                hideReady()
                readyAnnounced = false
                if (statusVisible) {
                    progress = status
                } else if (statusDelay == null) {
                    statusDelay = viewModelScope.launch {
                        delay(IMPORT_STATUS_DELAY_MS)
                        statusDelay = null
                        statusVisible = true
                        progress = scan?.importStatus()
                        publishImportStatus()
                    }
                }
            }
        }
        publishImportStatus()
    }

    private fun onDone(status: ImportStatus.Done, scan: LinkedScan, first: Boolean) {
        if (status.failed > 0) {
            hideReady()
            if (!core.linked.dismissedUnreadable.covers(scan)) {
                unreadable = status
                unreadableScan = scan
                unreadableIsThisScan = true
            }
            return
        }
        if (unreadableIsThisScan) unreadable = null
        if (scan.automatic || readyAnnounced) return
        readyAnnounced = true
        // A scan that ended before this model existed was announced by the one before it.
        if (first) return
        ready = status
        readyTimer = viewModelScope.launch {
            delay(READY_SHOWN_MS)
            ready = null
            publishImportStatus()
        }
    }

    private fun cancelStatusDelay() {
        statusDelay?.cancel()
        statusDelay = null
    }

    private fun hideReady() {
        readyTimer?.cancel()
        readyTimer = null
        ready = null
    }

    private fun publishImportStatus() {
        val status = progress ?: ready ?: unreadable
        _state.update { if (it.importStatus == status) it else it.copy(importStatus = status) }
    }

    /** The reader opened or dismissed the unreadable books: only an asked-for scan shows them again. */
    fun dismissUnreadable() {
        if (unreadable == null) return
        unreadable = null
        unreadableScan?.let(core.linked.dismissedUnreadable::dismiss)
        publishImportStatus()
    }

    private suspend fun refreshFolders() {
        val folders = try {
            core.linked.linkedFolders()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Throwable) {
            return
        }
        pendingFolders.keys.retainAll { uri -> folders.none { it.uri == uri } }
        val all = folders + pendingFolders.values.filter { pending -> folders.none { it.uri == pending.uri } }
        val roots = all.mapNotNull { folder -> core.linked.linkedFolderRoot(folder.uri)?.let { it to folder } }.toMap()
        edit { it.copy(settings = it.settings.copy(folders = all), roots = roots) }
    }

    /** Opens the system folder picker and links the chosen folder. */
    fun addFolder() = pickFolder()

    /** Opens the system folder picker to give a folder access again. */
    fun reconnectFolder(folder: LinkedFolder) {
        if (folder.uri.isBlank()) return
        pickFolder()
    }

    private fun pickFolder() {
        if (_state.value.adding) return
        edit { it.copy(adding = true) }
        viewModelScope.launch {
            val pick = try {
                importer.pickFolder()
            } catch (e: CancellationException) {
                edit { it.copy(adding = false) }
                throw e
            } catch (_: Throwable) {
                null
            }
            edit { it.copy(adding = false) }
            onFolderPicked(pick)
        }
    }

    /** Handles a folder pick, including one that returned after the app restarted. */
    fun onFolderPicked(pick: FolderPick?) {
        when (pick) {
            is FolderPick.Linked -> {
                // Save the folder in the core at once; a scan's first batch may come much later.
                pendingFolders[pick.folder.uri] = pick.folder
                edit { state ->
                    val folders = if (state.settings.folders.any { it.uri == pick.folder.uri }) {
                        state.settings.folders
                    } else {
                        state.settings.folders + pick.folder
                    }
                    state.copy(settings = state.settings.copy(folders = folders))
                }
                viewModelScope.launch {
                    val saved = try {
                        core.linked.saveLinkedFolder(pick.folder)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Throwable) {
                        false
                    }
                    if (saved) refreshFolders()
                    core.linked.scanLinkedFolders(listOf(pick.folder))
                }
            }
            is FolderPick.Temporary -> edit {
                it.copy(notice = DiscoveryNotice.TemporaryFolder(pick.name))
            }
            null -> Unit
        }
    }

    /** Scans every chosen folder again. */
    fun rescan() {
        core.linked.scanLinkedFolders()
    }

    /** Stops the running scan; books found so far stay. */
    fun stop() {
        core.linked.stopLinkedScan()
    }

    fun askUnlink(folder: LinkedFolder) {
        if (_state.value.unlinking != null) return
        edit { it.copy(pendingUnlink = folder) }
    }

    fun cancelUnlink() {
        edit { it.copy(pendingUnlink = null) }
    }

    /** Unlinks after confirmation, releasing the platform grant only once the core saved it. */
    fun confirmUnlink() {
        val folder = _state.value.pendingUnlink ?: return
        if (_state.value.unlinking != null) return
        pendingFolders.remove(folder.uri)
        edit { it.copy(pendingUnlink = null, unlinking = folder.uri) }
        viewModelScope.launch {
            // Once confirmed, the unlink and its grant release must finish even if the view model goes.
            val saved = withContext(NonCancellable) {
                val ok = try {
                    core.linked.unlinkLinkedFolder(folder.uri)
                } catch (_: Throwable) {
                    false
                }
                if (ok) {
                    core.linked.linkedFolderRoot(folder.uri)?.let(onUnlinked)
                    try {
                        importer.releaseFolder(folder)
                    } catch (_: Throwable) {
                        // The unlink is saved; a grant that couldn't be released only leaves access open.
                    }
                }
                ok
            }
            if (!saved) edit { it.copy(notice = DiscoveryNotice.UnlinkFailed) }
            // The core may have saved part of the change even when the full unlink failed.
            refreshFolders()
            edit { it.copy(unlinking = null) }
        }
    }

    fun dismissNotice() {
        edit { it.copy(notice = null) }
    }

    private companion object {
        const val IMPORT_STATUS_DELAY_MS = 1_500L
        const val READY_SHOWN_MS = 4_000L
    }
}
