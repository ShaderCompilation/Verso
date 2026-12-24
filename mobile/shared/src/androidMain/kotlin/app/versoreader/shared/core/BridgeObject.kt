package app.versoreader.shared.core

import uniffi.verso_mobile.MobileException

/**
 * One feature's UniFFI object, made on first use and only touched on the bridge dispatcher.
 *
 * A panic in Rust closes such an object for good, and a dead worker ends it. [onLost] then
 * settles what it will never answer, once, and the next use makes another. The new object
 * numbers its requests from 1 again, except the dictionary, whose ids go on, so nothing may go on
 * waiting for an id of the old one.
 * After a failure in Kotlin alone, Rust hands out the same object, except for credentials: its
 * ids go on, and late answers to settled requests may still come.
 * A feature that keeps failing is made again at most once per [REST_NANOS].
 */
internal class BridgeObject<T : AutoCloseable>(
    private val name: String,
    private val make: () -> T?,
    private val nanos: () -> Long = System::nanoTime,
    private val onLost: () -> Unit,
) {
    private var handle: T? = null
    private var lost = false
    private var remadeAt: Long? = null

    /** Calls [block] with the object; null when there is none now. */
    fun <R> use(block: (T) -> R): R? = open()?.let { call(it, block) }

    /** Calls [block] only if the object was made already. */
    fun <R> ifOpen(block: (T) -> R): R? = handle?.let { call(it, block) }

    /**
     * Takes the events that are ready and hands them to [deliver]. Any failure loses the object:
     * the answers that were taken with it can't be told apart from those still to come.
     */
    fun <E> drain(take: (T) -> List<E>, deliver: (E) -> Unit) {
        val current = handle ?: return
        try {
            for (event in take(current)) {
                // [onLost] may have made another already; the rest aren't its answers.
                if (handle !== current) break
                deliver(event)
            }
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "$name drain failed: $t")
            // Its worker may have been reported as gone before the failure.
            if (handle === current) lose()
        }
    }

    /** Lets the object go and settles its requests. */
    fun lose() {
        if (handle == null) return
        close()
        lost = true
        onLost()
    }

    /** Lets the object go at the app's end; the caller settles its requests. */
    fun close() {
        lost = false
        val closing = handle ?: return
        handle = null
        try {
            closing.close()
        } catch (_: Exception) {
        }
    }

    private fun open(): T? {
        handle?.let { return it }
        if (lost) {
            val now = nanos()
            if (remadeAt?.let { now - it < REST_NANOS } == true) return null
            remadeAt = now
        }
        return make()?.also {
            handle = it
            lost = false
        }
    }

    /**
     * A call that finds only the worker dead keeps the object: the drain still has the worker's
     * last answers, and the event that ends it.
     */
    private fun <R> call(current: T, block: (T) -> R): R = try {
        block(current)
    } catch (e: MobileException) {
        if (e is MobileException.Panicked || e is MobileException.Closed) lose()
        throw e
    }

    companion object {
        const val REST_NANOS = 10_000_000_000L
    }
}
