package app.versoreader.shared.core

/**
 * Matches replies to listings handed over off the bridge dispatcher. Handing one over takes long
 * with many documents, and its request id is only known afterwards. The dispatcher must not wait
 * for that, as it also turns pages: a reply that comes first is kept until the id is known.
 */
internal class LinkReplies<T : Any>(private val lost: T) {
    private val lock = Any()
    private val waiting = HashMap<Long, (T) -> Unit>()

    /** Replies that came during the running [send]; null while there is none. */
    private var early: HashMap<Long, T>? = null
    private var failed = false

    /**
     * Runs [call], which returns the request id or null when it failed, and gives [onReply] the
     * reply once. One call at a time. Returns the id, for [forget].
     */
    fun send(call: () -> Long?, onReply: (T) -> Unit): Long? {
        synchronized(lock) {
            check(early == null) { "a listing is being handed over" }
            early = HashMap()
            failed = false
        }
        var request: Long? = null
        var reply: T? = null
        try {
            request = call()
        } finally {
            synchronized(lock) {
                reply = if (request == null || failed) lost else early?.get(request)
                early = null
                if (request != null && reply == null) waiting[request] = onReply
            }
        }
        reply?.let(onReply)
        return request
    }

    /** Replies of other requests may come here too; they are dropped. */
    fun answer(request: Long, reply: T) {
        val onReply = synchronized(lock) {
            waiting.remove(request).also { if (it == null) early?.put(request, reply) }
        }
        onReply?.invoke(reply)
    }

    fun forget(request: Long) {
        synchronized(lock) { waiting.remove(request) }
    }

    /** Nothing will answer any more, the running [send] included. Returns whether any was waiting. */
    fun failAll(): Boolean {
        val all = synchronized(lock) {
            failed = true
            waiting.values.toList().also { waiting.clear() }
        }
        all.forEach { it(lost) }
        return all.isNotEmpty()
    }
}
