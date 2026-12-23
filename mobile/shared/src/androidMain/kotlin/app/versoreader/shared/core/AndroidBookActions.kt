package app.versoreader.shared.core

import uniffi.verso_mobile.BookAction as RustBookAction
import uniffi.verso_mobile.BookActionError as RustBookActionError
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle

/**
 * [BookActions] over the library's UniFFI object. [AndroidLibrary] owns and drains it, and hands
 * the answers to [answer]. [onEnded] lets other screens refresh.
 */
internal class AndroidBookActions(
    dispatcher: BridgeDispatcher,
    library: () -> LibraryHandle?,
    onEnded: () -> Unit,
) : BookActions {
    private val operations = Operations(
        dispatcher,
        { call -> library()?.let(call) },
        BookActionResult(error = BookActionError.Failed("the library stopped before it answered")),
        onEnded,
    )

    override suspend fun applyBookAction(action: BookAction, ids: List<String>): BookActionResult? =
        operations.request("apply_book_action") { it.applyBookAction(action.toRust(), ids) }

    override suspend fun undoBookAction(undo: Long): BookActionResult? =
        operations.request("undo_book_action") { it.undoBookAction(undo.coerceAtLeast(0L).toULong()) }

    override suspend fun undoFinish(undo: FinishUndo): BookActionResult? =
        operations.request("undo_finish") { it.undoFinish(undo.toRust()) }

    /** Gives the caller its answer; on the dispatcher, as all below. */
    fun answer(event: RustLibraryEvent.BookAction) {
        val request = event.requestId.toLong()
        val undo = request.takeIf { event.changed.isNotEmpty() }
        operations.answer(request, BookActionResult(event.changed, event.error?.toModel(), undo))
    }

    fun answer(event: RustLibraryEvent.Undo) =
        operations.answer(event.requestId.toLong(), BookActionResult(event.changed, event.error?.toModel()))

    /** Fails the calls that will never be answered. Their books may be saved all the same. */
    fun lose() = operations.lose()
}

private fun BookAction.toRust(): RustBookAction = when (this) {
    BookAction.MarkFinished -> RustBookAction.MARK_FINISHED
    BookAction.MarkUnfinished -> RustBookAction.MARK_UNFINISHED
    BookAction.MarkDidNotFinish -> RustBookAction.MARK_DID_NOT_FINISH
    BookAction.Pin -> RustBookAction.PIN
    BookAction.Unpin -> RustBookAction.UNPIN
    BookAction.HideFromHome -> RustBookAction.HIDE_FROM_HOME
    BookAction.ShowOnHome -> RustBookAction.SHOW_ON_HOME
}

private fun RustBookActionError.toModel(): BookActionError = when (this) {
    is RustBookActionError.PinLimit -> BookActionError.PinLimit
    is RustBookActionError.Failed -> BookActionError.Failed(message)
}
