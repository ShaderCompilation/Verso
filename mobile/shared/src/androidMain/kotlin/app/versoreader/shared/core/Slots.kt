package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * Queries through a UniFFI object that is only touched on the bridge dispatcher, one waiting per
 * key: a newer one settles only its own key's older one, with null. [answer], [settle] and
 * [sendAgain] run on the dispatcher.
 */
internal class Slots<K, T : Any>(private val dispatcher: BridgeDispatcher) {
    private class Waiting<T>(
        val requestId: Long,
        val continuation: CancellableContinuation<T?>,
        /** Sends it once more; null when it isn't to be, or was already. */
        val again: (() -> Long?)?,
    ) {
        fun resume(value: T?) {
            if (continuation.isActive) continuation.resume(value)
        }
    }

    private val waiting = mutableMapOf<K, Waiting<T>>()

    /**
     * Sends a query that supersedes [key]'s waiting one; null if it wasn't taken. With [retry], one
     * lost with its worker is sent once more by [sendAgain].
     */
    suspend fun latest(key: K, what: String, retry: Boolean = false, send: () -> ULong?): T? =
        suspendCancellableCoroutine { continuation ->
            val trySend = {
                try {
                    send()?.toLong()
                } catch (t: Throwable) {
                    VersoLog.e("VersoCore", "$what failed: $t")
                    null
                }
            }
            val posted = dispatcher.post {
                waiting.remove(key)?.resume(null)
                if (continuation.isActive) send(key, continuation, trySend, retry)
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    /** Waits for the request [send] makes, or answers null when it was refused. */
    private fun send(key: K, continuation: CancellableContinuation<T?>, send: () -> Long?, retry: Boolean) {
        val requestId = send()
        if (requestId != null) {
            waiting[key] = Waiting(requestId, continuation, send.takeIf { retry })
        } else if (continuation.isActive) {
            continuation.resume(null)
        }
    }

    fun answer(requestId: Long, value: T) {
        val key = waiting.entries.firstOrNull { it.value.requestId == requestId }?.key ?: return
        waiting.remove(key)?.resume(value)
    }

    fun settle() {
        val all = waiting.values.toList()
        waiting.clear()
        all.forEach { it.resume(null) }
    }

    /** The waiting requests were lost: sends each once more, and settles one lost for the second time. */
    fun sendAgain() {
        val all = waiting.toMap()
        waiting.clear()
        for ((key, lost) in all) {
            if (lost.again == null) {
                lost.resume(null)
            } else if (lost.continuation.isActive) {
                send(key, lost.continuation, lost.again, retry = false)
            }
        }
    }
}
