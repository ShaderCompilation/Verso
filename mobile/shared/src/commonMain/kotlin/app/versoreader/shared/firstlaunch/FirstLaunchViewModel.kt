package app.versoreader.shared.firstlaunch

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.Importer
import app.versoreader.shared.settings.SettingsStore
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class FirstLaunchState(
    /** Null while the library and saved settings are still loading. */
    val show: Boolean? = null,
    /** A picked folder whose grant was only temporary, named for the explanation. */
    val temporaryFolder: String? = null,
)

/**
 * Decides whether this install still needs the first-launch screen. A saved
 * install with managed or linked books is never shown as new; choosing a
 * folder, opening a book, importing a shared file or Skip marks it done.
 */
class FirstLaunchViewModel(
    private val core: VersoCore,
    private val importer: Importer,
    private val settings: SettingsStore,
) : ViewModel() {
    private val _state = MutableStateFlow(FirstLaunchState())
    val state: StateFlow<FirstLaunchState> = _state.asStateFlow()

    init {
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) { decide() }
    }

    private suspend fun decide() {
        // Decided from the settings alone, so later starts don't wait for the library.
        // Null is settings that can't be read: an install, not a new one.
        val saved = settings.load()
        if (saved == null || saved.firstLaunchDone) {
            _state.update { it.copy(show = false) }
            return
        }
        // A partial listing may still be empty although the install has books.
        val snapshot = core.library.librarySnapshot.filterNotNull().first { it.books.isNotEmpty() || !it.partial }
        val seen = snapshot.books.isNotEmpty() || core.linked.linkedFolders().isNotEmpty()
        if (seen) markSeen()
        // A late pick or skip may have completed while the library was being read.
        _state.update { if (it.show != null) it else it.copy(show = !seen) }
    }

    /** Skips the first-launch screen and keeps it skipped. */
    fun skip() {
        viewModelScope.launch { complete() }
    }

    /** The file picker returned files, so the welcome screen is done. */
    fun booksPicked() {
        viewModelScope.launch { complete() }
    }

    /** A file arrived from another app; opening it leaves the welcome screen. */
    fun importStarted() {
        viewModelScope.launch { complete() }
    }

    /** Opens the tree picker, links the chosen folder and starts its scan. */
    fun chooseFolder(onLinked: () -> Unit = {}) {
        viewModelScope.launch {
            when (val pick = importer.pickFolder()) {
                is FolderPick.Linked -> {
                    core.linked.saveLinkedFolder(pick.folder)
                    core.linked.scanLinkedFolders(listOf(pick.folder))
                    complete()
                    onLinked()
                }
                is FolderPick.Temporary -> _state.update { it.copy(temporaryFolder = pick.name) }
                null -> Unit
            }
        }
    }

    /** A folder arrived from a picker whose caller was gone (for example after a restart). */
    fun folderLinked() {
        viewModelScope.launch { complete() }
    }

    fun folderTemporary(name: String) {
        _state.update { it.copy(temporaryFolder = name) }
    }

    fun dismissTemporary() {
        _state.update { it.copy(temporaryFolder = null) }
    }

    private suspend fun complete() {
        markSeen()
        _state.update { it.copy(show = false, temporaryFolder = null) }
    }

    private suspend fun markSeen() {
        if (settings.load()?.firstLaunchDone != true) {
            settings.edit { it.copy(firstLaunchDone = true) }
        }
    }
}
