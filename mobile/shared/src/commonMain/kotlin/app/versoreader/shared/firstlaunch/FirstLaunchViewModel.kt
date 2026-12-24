package app.versoreader.shared.firstlaunch

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.FirstLaunchStep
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
    /** The screen to show while [show] is true. */
    val step: FirstLaunchStep = FirstLaunchStep.Welcome,
    /** A picked folder whose grant was only temporary, named for the explanation. */
    val temporaryFolder: String? = null,
)

/**
 * Decides whether this install still needs first launch, and walks a new one
 * through its screens. A new install has a saved step and continues from it.
 * Without one, an install with managed or linked books is never shown as new,
 * and the welcome screen is the only one. Opening a book, importing a shared
 * file or Skip ends it anywhere; choosing a folder moves on.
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
        // Books and folders may already be there by now, so a saved step goes first.
        saved.firstLaunchStep?.let { step ->
            _state.update { if (it.show != null) it else it.copy(show = true, step = step) }
            return
        }
        // A partial listing may still be empty although the install has books.
        val snapshot = core.library.librarySnapshot.filterNotNull().first { it.books.isNotEmpty() || !it.partial }
        val seen = snapshot.books.isNotEmpty() || core.linked.linkedFolders().isNotEmpty()
        if (seen) markSeen()
        // A late pick or skip may have completed while the library was being read.
        _state.update { if (it.show != null) it else it.copy(show = !seen) }
    }

    /** Leaves a page for the one after it; the last one ends first launch. */
    fun next() {
        val current = _state.value
        if (current.show != true) return
        val step = FirstLaunchStep.entries.getOrNull(current.step.ordinal + 1)
        viewModelScope.launch { if (step == null) complete() else goTo(step) }
    }

    /** Returns to the page before; the folder is behind [FirstLaunchStep.Look], so nothing is before that. */
    fun back() {
        val current = _state.value
        if (current.show != true || current.step <= FirstLaunchStep.Look) return
        viewModelScope.launch { goTo(FirstLaunchStep.entries[current.step.ordinal - 1]) }
    }

    /** Ends first launch and keeps it ended. */
    fun skip() {
        viewModelScope.launch { complete() }
    }

    /** The file picker returned files, so the welcome screen is done. */
    fun booksPicked() {
        viewModelScope.launch { complete() }
    }

    /** A book was opened or imported, also from another app; it ends first launch on any step. */
    fun bookImported() {
        viewModelScope.launch { complete() }
    }

    /** Opens the tree picker, links the chosen folder and starts its scan. */
    fun chooseFolder(onLinked: () -> Unit = {}) {
        viewModelScope.launch {
            when (val pick = importer.pickFolder()) {
                is FolderPick.Linked -> {
                    core.linked.saveLinkedFolder(pick.folder)
                    core.linked.scanLinkedFolders(listOf(pick.folder))
                    afterFolder()
                    onLinked()
                }
                is FolderPick.Temporary -> _state.update { it.copy(temporaryFolder = pick.name) }
                null -> Unit
            }
        }
    }

    /** A folder arrived from a picker whose caller was gone (for example after a restart). */
    fun folderLinked() {
        viewModelScope.launch {
            val saved = settings.load()
            when (saved?.firstLaunchStep) {
                null, FirstLaunchStep.Welcome -> afterFolder()
                // Already past the folder.
                else -> Unit
            }
        }
    }

    fun folderTemporary(name: String) {
        _state.update { it.copy(temporaryFolder = name) }
    }

    fun dismissTemporary() {
        _state.update { it.copy(temporaryFolder = null) }
    }

    /** A new install goes to the pages; any other is done. */
    private suspend fun afterFolder() {
        val saved = settings.load()
        if (saved?.firstLaunchDone == false && saved.firstLaunchStep != null) {
            goTo(FirstLaunchStep.Look)
        } else {
            complete()
        }
    }

    private suspend fun goTo(step: FirstLaunchStep) {
        _state.update { it.copy(show = true, step = step, temporaryFolder = null) }
        settings.edit { it.copy(firstLaunchStep = step) }
    }

    private suspend fun complete() {
        _state.update { it.copy(show = false, temporaryFolder = null) }
        markSeen()
    }

    private suspend fun markSeen() {
        if (settings.load()?.firstLaunchDone != true) {
            settings.edit { it.copy(firstLaunchDone = true, firstLaunchStep = null) }
        }
    }
}
