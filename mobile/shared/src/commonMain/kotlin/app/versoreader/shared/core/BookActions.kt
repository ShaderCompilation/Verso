package app.versoreader.shared.core

/** A shared book menu action, applied by the same rules on Home, Library and search. */
enum class BookAction {
    MarkFinished, MarkUnfinished, MarkDidNotFinish, Pin, Unpin, HideFromHome, ShowOnHome,
}

/** Why a shared book action or its Undo didn't apply. */
sealed interface BookActionError {
    /** All three pins are already used. */
    data object PinLimit : BookActionError
    data class Failed(val message: String) : BookActionError
}

/** How an accepted action or Undo ended. */
data class BookActionResult(
    /** The books it saved, also when [error] stopped it before the others. */
    val changed: List<String> = emptyList(),
    /** Without an answer, as when the library's thread died, more than [changed] may be saved. */
    val error: BookActionError? = null,
    /** Takes exactly [changed] back through [BookActions.undoBookAction]; null when there is nothing to. */
    val undo: Long? = null,
)

/**
 * Changes a book's status, pin and place on Home, and takes that back. Each call returns once the
 * change is saved or failed; null means it was refused and changes nothing. A caller that leaves
 * after the request went out doesn't stop it. Other screens hear [LibraryEvent.BooksEdited].
 */
interface BookActions {
    suspend fun applyBookAction(action: BookAction, ids: List<String>): BookActionResult?

    /** Takes back the action with this [BookActionResult.undo]; does nothing when a newer one is latest. */
    suspend fun undoBookAction(undo: Long): BookActionResult?

    /**
     * Takes back a finish made in the reader, once its book is closed ([ReaderSession.undoFinish]
     * while it is open). Does nothing if the book's status changed since.
     */
    suspend fun undoFinish(undo: FinishUndo): BookActionResult?
}
