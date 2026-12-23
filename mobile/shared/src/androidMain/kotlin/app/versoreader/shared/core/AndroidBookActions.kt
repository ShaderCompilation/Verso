package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.BookAction as RustBookAction
import uniffi.verso_mobile.BookActionError as RustBookActionError
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle

/**
 * [BookActions] over the library's UniFFI object, which is only touched on the bridge dispatcher.
 * [AndroidVersoCore] owns and drains it, and hands the answers to [answer]. [onEnded] lets other
 * screens refresh: it runs after the caller has its answer, and also when the caller has left.
 */
internal class AndroidBookActions(
    private val dispatcher: BridgeDispatcher,
    private val library: () -> LibraryHandle?,
    private val onEnded: () -> Unit,
) : BookActions {
    private val replies =
        LinkReplies(BookActionResult(error = BookActionError.Failed("the library stopped before it answered")))

    override suspend fun applyBookAction(action: BookAction, ids: List<String>): BookActionResult? =
        request("apply_book_action") { it.applyBookAction(action.toRust(), ids) }

    override suspend fun undoBookAction(undo: Long): BookActionResult? =
        request("undo_book_action") { it.undoBookAction(undo.coerceAtLeast(0L).toULong()) }

    override suspend fun undoFinish(undo: FinishUndo): BookActionResult? =
        request("undo_finish") { it.undoFinish(undo.toRust()) }

    /** Gives the caller its answer; on the dispatcher, as all below. */
    fun answer(event: RustLibraryEvent.BookAction) {
        val request = event.requestId.toLong()
        val undo = request.takeIf { event.changed.isNotEmpty() }
        end(request, BookActionResult(event.changed, event.error?.toModel(), undo))
    }

    fun answer(event: RustLibraryEvent.Undo) =
        end(event.requestId.toLong(), BookActionResult(event.changed, event.error?.toModel()))

    /** Fails the calls that will never be answered. Their books may be saved all the same. */
    fun lose() {
        if (replies.failAll()) onEnded()
    }

    private fun end(request: Long, result: BookActionResult) {
        replies.answer(request, result)
        onEnded()
    }

    private suspend fun request(name: String, call: (LibraryHandle) -> ULong): BookActionResult? =
        suspendCancellableCoroutine { continuation ->
            fun finish(result: BookActionResult?) {
                if (continuation.isActive) continuation.resume(result)
            }

            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                var accepted = false
                val send = {
                    try {
                        library()?.let(call)?.toLong().also { accepted = it != null }
                    } catch (t: Throwable) {
                        VersoLog.e("VersoCore", "$name failed: $t")
                        null
                    }
                }
                // Not forgotten when the caller leaves: a loss must still reach the other screens.
                replies.send(send) { finish(if (accepted) it else null) }
            }
            if (!posted) finish(null)
        }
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
