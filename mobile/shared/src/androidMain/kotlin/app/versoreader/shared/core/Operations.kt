package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * Changes made through a UniFFI object that is only touched on the bridge dispatcher. Each call
 * returns its own outcome, or null when it was refused and changes nothing. [lost] is the outcome
 * of a request that will never be answered; its change may be saved all the same. [onEnded] lets
 * other screens refresh: it runs after the caller has its answer, and also when the caller has left.
 */
internal class Operations<H : Any, T : Any>(
    private val dispatcher: BridgeDispatcher,
    private val handle: () -> H?,
    lost: T,
    private val onEnded: () -> Unit,
) {
    private val replies = LinkReplies(lost)

    /** Sends [call], which returns the request id. */
    suspend fun request(name: String, call: (H) -> ULong): T? = suspendCancellableCoroutine { continuation ->
        fun finish(result: T?) {
            if (continuation.isActive) continuation.resume(result)
        }

        val posted = dispatcher.post {
            if (!continuation.isActive) return@post
            var accepted = false
            val send = {
                try {
                    handle()?.let(call)?.toLong().also { accepted = it != null }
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

    /** Gives the caller its answer; on the dispatcher, as [lose]. */
    fun answer(request: Long, result: T) {
        replies.answer(request, result)
        onEnded()
    }

    /** Fails the calls that will never be answered. */
    fun lose() {
        if (replies.failAll()) onEnded()
    }
}
