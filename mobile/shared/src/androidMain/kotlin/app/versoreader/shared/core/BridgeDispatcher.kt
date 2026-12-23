package app.versoreader.shared.core

import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * The single bridge dispatcher: Rust threads only call [wake], and this one
 * thread runs queued actions and the wake-and-drain callback. Separate wake
 * calls coalesce; a wake arriving while draining queues another drain.
 */
internal class BridgeDispatcher(
    private val onWake: () -> Unit,
) {
    private sealed interface Task {
        data object Wake : Task
        data class Run(val block: () -> Unit) : Task
        data object Stop : Task
    }

    private val queue = LinkedBlockingQueue<Task>()
    private val wakeQueued = AtomicBoolean(false)

    /** Held to queue a task or the stop, so whatever [post] took comes before the stop and runs. */
    private val admission = Any()
    private var stopped = false

    private val thread = Thread({
        try {
            while (true) {
                val task = queue.take() ?: continue
                when (task) {
                    Task.Wake -> {
                        wakeQueued.set(false)
                        runTask(onWake)
                    }
                    is Task.Run -> runTask(task.block)
                    Task.Stop -> break
                }
            }
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
        }
    }, "verso-bridge").apply {
        isDaemon = true
        start()
    }

    val isOnDispatcherThread: Boolean
        get() = Thread.currentThread() === thread

    /** Runs [block] after everything already queued on the dispatcher; false once it is stopped. */
    fun post(block: () -> Unit): Boolean = admit(Task.Run(block))

    /** Runs [block] on the dispatcher and returns its answer; null when it failed or the dispatcher is stopped. */
    suspend fun <T> call(block: () -> T): T? = suspendCancellableCoroutine { continuation ->
        val posted = post {
            if (continuation.isActive) {
                // A caller left waiting would hang its screen.
                val result = try {
                    block()
                } catch (t: Throwable) {
                    VersoLog.e("VersoCore", "bridge call failed: $t")
                    null
                }
                continuation.resume(result)
            }
        }
        if (!posted && continuation.isActive) continuation.resume(null)
    }

    private fun admit(task: Task): Boolean = synchronized(admission) { !stopped && queue.offer(task) }

    /** Called by Rust threads; never blocks and only coalesces a pending drain. */
    fun wake() {
        if (wakeQueued.compareAndSet(false, true) && !admit(Task.Wake)) wakeQueued.set(false)
    }

    fun shutdown() {
        synchronized(admission) {
            if (!stopped) queue.offer(Task.Stop)
            stopped = true
        }
        if (!isOnDispatcherThread) {
            try {
                thread.join(2000)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
            }
        }
    }

    private fun runTask(block: () -> Unit) {
        try {
            block()
        } catch (t: Throwable) {
            // Keep the dispatcher alive; the failure goes to the log.
            VersoLog.e("BridgeDispatcher", "task failed: $t")
        }
    }
}
