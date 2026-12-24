package app.versoreader.shared.imports

import app.versoreader.shared.core.LinkedFolder
import kotlinx.coroutines.flow.Flow

/** A one-off import notice shown until dismissed. */
enum class ImportNotice { NothingShared }

/** A provider document an incoming file comes from. */
data class ImportDocument(val authority: String, val id: String)

/** What the folder picker returned. */
sealed interface FolderPick {
    /** The persistent read grant was taken; the folder can be linked. */
    data class Linked(val folder: LinkedFolder) : FolderPick

    /** Only temporary access was granted, so keeping books would need imported copies. */
    data class Temporary(val name: String) : FolderPick
}

/**
 * The platform side of importing books: the system picker, files shared or
 * opened with the app, and opening a chosen file off the main thread.
 */
interface Importer {
    /** Files shared or opened with the app in batches; each batch starts an import. */
    val incoming: Flow<List<ImportSource>>

    /** Notices such as a Share that arrived with no importable content URI. */
    val notices: Flow<ImportNotice>

    /** Folder picks that returned after the waiting caller was gone, such as after a restart. */
    val lateFolders: Flow<FolderPick>

    /** Opens the system document picker for books; empty if the user cancelled. */
    suspend fun pickBooks(): List<ImportSource>

    /** Opens the system folder picker; null if cancelled or unavailable. */
    suspend fun pickFolder(): FolderPick?

    /**
     * Resolves the file's display name and MIME type and opens an owned read
     * descriptor off the main thread. Null when the file can't be opened.
     */
    suspend fun open(source: ImportSource): OpenedImport?

    /** Releases any grant taken for [source] after its import finishes. */
    fun release(source: ImportSource) {}

    /** Releases the persisted grant for a folder after the core has saved its unlink. */
    suspend fun releaseFolder(folder: LinkedFolder) {}
}

/** One picked, shared or opened file, opaque to commonMain. */
interface ImportSource {
    /** A name to show until the file's real display name is resolved. */
    val displayName: String
    val mimeType: String?

    /** The provider document identity, when the platform knows it. */
    val document: ImportDocument? get() = null

    /** Whether another app shared temporary access, so keeping the book needs an imported copy. */
    val temporary: Boolean get() = false
}

/** A file descriptor opened for the core's import. */
data class OpenedImport(
    val fd: Int,
    val displayName: String,
    val mimeType: String?,
)
