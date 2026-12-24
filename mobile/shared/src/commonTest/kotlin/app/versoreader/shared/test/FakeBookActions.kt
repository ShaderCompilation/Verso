package app.versoreader.shared.test

import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookActionError
import app.versoreader.shared.core.BookActionResult
import app.versoreader.shared.core.BookActions
import app.versoreader.shared.core.FinishUndo
import kotlinx.coroutines.CompletableDeferred

/** Records what was asked; each call waits until the test gives its [answer], oldest first. */
class FakeBookActions(private val onEnded: () -> Unit) : BookActions {
    val applied = mutableListOf<Pair<BookAction, List<String>>>()
    val undone = mutableListOf<Long>()
    val undoneFinishes = mutableListOf<FinishUndo>()

    /** False refuses every call. */
    var available = true
    private var lastId = 0L
    private val waiting = ArrayDeque<Waiting>()

    private class Waiting(val undo: Long?, val reply: CompletableDeferred<BookActionResult>)

    override suspend fun applyBookAction(action: BookAction, ids: List<String>): BookActionResult? {
        applied += action to ids
        return result(++lastId)
    }

    override suspend fun undoBookAction(undo: Long): BookActionResult? {
        undone += undo
        return result(null)
    }

    override suspend fun undoFinish(undo: FinishUndo): BookActionResult? {
        undoneFinishes += undo
        return result(null)
    }

    fun answer(vararg changed: String, error: BookActionError? = null) {
        val call = waiting.removeFirst()
        call.reply.complete(BookActionResult(changed.toList(), error, call.undo.takeIf { changed.isNotEmpty() }))
        onEnded()
    }

    private suspend fun result(undo: Long?): BookActionResult? {
        if (!available) return null
        return CompletableDeferred<BookActionResult>().also { waiting += Waiting(undo, it) }.await()
    }
}
