package app.versoreader.shared.test

import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.imports.FolderPick
import app.versoreader.shared.imports.ImportDocument
import app.versoreader.shared.imports.ImportNotice
import app.versoreader.shared.imports.ImportSource
import app.versoreader.shared.imports.Importer
import app.versoreader.shared.imports.OpenedImport
import kotlinx.coroutines.flow.MutableSharedFlow

class FakeImportSource(
    override val displayName: String,
    override val mimeType: String? = null,
    override val document: ImportDocument? = null,
    override val temporary: Boolean = false,
) : ImportSource

/** In-memory [Importer] for common view-model tests. */
class FakeImporter : Importer {
    override val incoming = MutableSharedFlow<List<ImportSource>>(extraBufferCapacity = 16)
    override val notices = MutableSharedFlow<ImportNotice>(extraBufferCapacity = 16)
    override val lateFolders = MutableSharedFlow<FolderPick>(extraBufferCapacity = 16)
    var picked: List<ImportSource> = emptyList()
    var folderPick: FolderPick? = null
    val folderPickQueue = ArrayDeque<FolderPick?>()
    var folderPicksRequested = 0
    val unreadable = mutableSetOf<String>()
    val opened = mutableListOf<ImportSource>()
    val released = mutableListOf<ImportSource>()
    val releasedFolders = mutableListOf<LinkedFolder>()
    private var nextFd = 10

    override suspend fun pickBooks(): List<ImportSource> = picked

    override suspend fun pickFolder(): FolderPick? {
        folderPicksRequested += 1
        return if (folderPickQueue.isNotEmpty()) folderPickQueue.removeFirst() else folderPick
    }

    override suspend fun releaseFolder(folder: LinkedFolder) {
        releasedFolders += folder
    }

    override suspend fun open(source: ImportSource): OpenedImport? {
        opened += source
        return if (source.displayName in unreadable) {
            null
        } else {
            OpenedImport(fd = nextFd++, displayName = source.displayName, mimeType = source.mimeType)
        }
    }

    override fun release(source: ImportSource) {
        released += source
    }
}
