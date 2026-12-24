package app.versoreader.shared.reader

import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.VersoCore
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** The requests of one online tool: only the newest one's answer is taken. */
internal class ReaderOnlineRequests<R : Any>(
    private val core: VersoCore,
    private val scope: CoroutineScope,
    private val tool: OnlineTool,
    private val logDebug: (String) -> Unit,
) {
    /** Bumped by each request and by cancelling, so an older call's reply is dropped. */
    private var token = 0L
    private var job: Job? = null

    /** The core's id of the request on its way; null while the call is going out. */
    private var requestId: Long? = null

    /** An answer that arrived before its call returned the id. */
    private var early: Pair<Long, R>? = null
    private var onAnswer: (R) -> Unit = {}

    /**
     * Replaces the request on its way. [ask] makes the call and returns its id;
     * it checks `current` after anything it suspends on before touching state.
     * [unavailable] is for a request that couldn't be made at all.
     */
    fun send(ask: suspend (current: () -> Boolean) -> Long?, unavailable: () -> Unit, answered: (R) -> Unit) {
        job?.cancel()
        val mine = ++token
        requestId = null
        early = null
        onAnswer = answered
        job = scope.launch {
            val id = attempt("asking") { ask { mine == token } }
            if (mine != token) return@launch
            if (id == null) {
                unavailable()
                return@launch
            }
            requestId = id
            early?.takeIf { it.first == id }?.let { onAnswer(it.second) }
            early = null
        }
    }

    fun answer(id: Long, result: R) {
        val expected = requestId
        if (expected == null) {
            if (id >= (early?.first ?: 0)) early = id to result
        } else if (id == expected) {
            onAnswer(result)
        }
    }

    /** Drops the request on its way; its answer never shows. */
    fun stop() {
        token++
        job?.cancel()
        job = null
        requestId = null
        early = null
        onAnswer = {}
        scope.launch { attempt("cancelling") { core.online.cancel(tool) } }
    }

    /** [block]'s value, or null when it failed. */
    suspend fun <T> attempt(what: String, block: suspend () -> T): T? = try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        logDebug("$tool: $what failed: $e")
        null
    }
}
