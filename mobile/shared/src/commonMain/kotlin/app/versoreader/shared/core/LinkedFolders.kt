package app.versoreader.shared.core

import kotlinx.coroutines.flow.StateFlow

/** A folder the user chose, whose books are read where they are. */
data class LinkedFolder(
    /** The platform's address of the folder, opaque to shared code. */
    val uri: String,
    /** The app that provides it. */
    val authority: String,
    val label: String,
)

/** Whether a matched linked book can open now, and what to do first if it can't. */
sealed interface LinkedBookCheck {
    data object Open : LinkedBookCheck

    /** Its file changed since the last scan: list these folders again before opening it. */
    data class Changed(val folders: List<LinkedFolder>) : LinkedBookCheck

    /** Access to the folder that shows it was lost: reconnect it before opening the book. */
    data class LostAccess(val folder: LinkedFolder?) : LinkedBookCheck
}

/** Looking through the chosen folders for books: the running scan, or the last one. */
data class LinkedScan(
    val running: Boolean = false,
    val folders: List<LinkedFolderScan> = emptyList(),
    /** Books already in the library by file name whose contents are still to be read. */
    val unread: Long = 0,
    /**
     * Files left out for now: they hold a known book's content, and a folder that couldn't be
     * listed may tell whether that book moved. The next scan decides.
     */
    val waiting: Int = 0,
    /** Books that couldn't be added or read, at most [MAX_FAILURES]. Other kinds of files aren't listed. */
    val failures: List<LinkedFailure> = emptyList(),
    /** How many failed in all. */
    val failed: Int = 0,
    /** Books found so far in the running scan, or in the last one. Never goes down as batches join. */
    val total: Int = 0,
    /** Books among [total] whose contents have been read. */
    val read: Int = 0,
    /** True when the running or last scan was started automatically rather than asked for. */
    val automatic: Boolean = true,
    /** The last scan was stopped before it finished. */
    val stopped: Boolean = false,
    /** Why the result couldn't be saved. */
    val error: ImportError? = null,
) {
    companion object {
        const val MAX_FAILURES = 200
    }
}

/**
 * What the reader dismissed of the unreadable books. It stays beside [LinkedScan] for the life of
 * the process, so a new screen model doesn't show them again; nothing is saved. Main thread only.
 */
class DismissedUnreadable {
    private val books = HashSet<Pair<String, String>>()
    private var count = 0
    private var thisScan = false

    fun dismiss(scan: LinkedScan) {
        thisScan = true
        scan.failures.forEach { books += it.authority to it.id }
        count = maxOf(count, scan.failed)
    }

    /** A scan began. One asked for shows every book again. */
    fun scanStarted(automatic: Boolean) {
        thisScan = false
        if (automatic) return
        books.clear()
        count = 0
    }

    /** Whether [scan]'s unreadable books should stay hidden: an automatic scan shows only new ones. */
    fun covers(scan: LinkedScan): Boolean {
        if (thisScan) return true
        if (!scan.automatic) return false
        // Past the listed ones, only the count can tell.
        if (scan.failures.size < scan.failed) return scan.failed <= count
        return scan.failures.all { it.authority to it.id in books }
    }
}

data class LinkedFolderScan(
    val folder: LinkedFolder,
    val step: LinkedStep = LinkedStep.Waiting,
    /** Files seen so far, books or not. */
    val files: Int = 0,
    /** Why the list may lack files. Known books stay. */
    val problem: LinkedProblem? = null,
)

enum class LinkedStep { Waiting, Listing, Done, Stopped }

/** Why a chosen folder wasn't listed completely. */
enum class LinkedProblem {
    /** The permission to read it is gone. */
    Access,

    /** It isn't there any more, or its storage isn't. */
    Missing,

    /** The app that provides it failed. */
    Unavailable,

    /** The app that provides it didn't answer. */
    TimedOut,

    /** It is still being loaded by the app that provides it. */
    Loading,

    /** Some folders in it couldn't be read. */
    Partial,

    /** The library couldn't save what was found. */
    NotSaved,
    ;

    /** Whether scanning again may well work, without the user doing anything. */
    internal val passing: Boolean get() = this != Access && this != Missing
}

/** A file in a chosen folder that couldn't be added, or a known book that can't be read now. */
data class LinkedFailure(
    val authority: String,
    val id: String,
    val name: String,
    val error: ImportError,
)

/** One original folder or linked book selected for a linked file operation. */
sealed interface LinkedFileTarget {
    /** A folder's library path below its chosen folder, never the root itself. */
    data class Folder(val path: String) : LinkedFileTarget
    /** A linked book's library id. */
    data class Book(val id: String) : LinkedFileTarget
}

/** Why a linked file operation, an item in it or its Undo didn't apply. */
sealed interface LinkedFileError {
    data object NotLinked : LinkedFileError
    data object InvalidName : LinkedFileError
    data object RootProtected : LinkedFileError
    data object AlreadyExists : LinkedFileError
    data object AlreadyHere : LinkedFileError
    data object Unsupported : LinkedFileError
    data object InsideItself : LinkedFileError
    data object NotFound : LinkedFileError
    data object Access : LinkedFileError
    data object Unverifiable : LinkedFileError
    data object Stale : LinkedFileError
    data class Failed(val message: String) : LinkedFileError
}

/** One item that failed in a batch. */
data class LinkedFileFailure(val target: LinkedFileTarget, val error: LinkedFileError)

/** The reply to one operation on originals, or to its Undo. */
data class LinkedFileResult(val requestId: Long, val change: LinkedFileChange?, val error: LinkedFileError?)

/** Where one item started and where it actually ended up. */
data class LinkedFileEdit(val target: LinkedFileTarget, val result: LinkedFileTarget)

/** A null confirmation means the selection cannot be deleted safely. */
data class LinkedDeletePreview(val books: Int, val folders: Int, val confirmation: Long?)

/** What a linked file operation actually changed. */
data class LinkedFileChange(
    val preview: LinkedDeletePreview?,
    val deletedIds: List<String>,
    val edits: List<LinkedFileEdit>,
    val failures: List<LinkedFileFailure>,
    /** The operation's request id while Undo is available for it. */
    val undo: Long?,
)

/** The chosen folders whose books are read in place: scanning them, their books and their original files. */
interface LinkedFolders {
    /** The running or last scan of the chosen folders. */
    val linkedScan: StateFlow<LinkedScan>

    val dismissedUnreadable: DismissedUnreadable

    /** The folders books were linked from; empty until the library is ready. */
    suspend fun linkedFolders(): List<LinkedFolder>

    /** The path Folders shows the chosen folder [uri] under, its group's key; null until the library is ready. */
    suspend fun linkedFolderRoot(uri: String): String?

    /** Saves a newly picked folder in the core at once, before its first scan batch. */
    suspend fun saveLinkedFolder(folder: LinkedFolder): Boolean

    /** The available linked book that shows the provider document, if any. */
    suspend fun linkedBook(authority: String, documentId: String): BookItem?

    /** Checks off the bridge dispatcher whether a matched linked book can open now. */
    suspend fun checkLinkedBook(bookId: String): LinkedBookCheck

    /** Lists the folders again and waits until the scan has finished. */
    suspend fun rescanLinkedFolders(folders: List<LinkedFolder>)

    /**
     * Scans [folders] for books, or every known one for null; a folder not known yet is added.
     * Its platform permission must be held already. Scans also start by themselves with the app,
     * and for the folder of a book that changed since it was listed; those pass [automatic].
     * With [retry], files refused before are read again.
     */
    fun scanLinkedFolders(
        folders: List<LinkedFolder>? = null,
        retry: Boolean = false,
        automatic: Boolean = false,
    )

    /** Stops scanning and reading what was found. The next scan or app start goes on. */
    fun stopLinkedScan()

    /**
     * Unlinks the chosen folder [uri] without touching its files. Its books leave the library;
     * their reading state, annotations and history stay and come back if it is linked again.
     * True once the core has saved the unlink.
     */
    suspend fun unlinkLinkedFolder(uri: String): Boolean

    /**
     * Creates an empty folder in a chosen folder. This and the operations below wait for the
     * library worker, which finishes even when the caller leaves; null when it wasn't asked.
     */
    suspend fun createLinkedFolder(parent: String, name: String): LinkedFileResult?

    /** Renames an original folder in a chosen folder. */
    suspend fun renameLinkedFolder(folder: String, name: String): LinkedFileResult?

    /** Moves original folders and linked books within one chosen folder. */
    suspend fun moveLinkedItems(items: List<LinkedFileTarget>, destination: String): LinkedFileResult?

    suspend fun previewLinkedDelete(items: List<LinkedFileTarget>): LinkedFileResult?
    suspend fun confirmLinkedDelete(confirmation: Long): LinkedFileResult?

    /** Undoes the last linked rename or move if still latest. */
    suspend fun undoLinkedFileAction(actionRequestId: Long): LinkedFileResult?
}
