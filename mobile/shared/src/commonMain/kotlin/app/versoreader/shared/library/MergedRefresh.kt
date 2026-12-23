package app.versoreader.shared.library

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Runs [refresh] once for library changes that arrive together. One action sends a quick Home and
 * its own event, a moment apart and on another thread, so [request] waits [WINDOW_MS] for the rest.
 * Later requests don't extend the wait: a scan that goes on changing things can't hold it back.
 */
internal class MergedRefresh(private val scope: CoroutineScope, private val refresh: () -> Unit) {
    private var waiting: Job? = null

    fun request() {
        if (waiting?.isActive == true) return
        waiting = scope.launch {
            delay(WINDOW_MS)
            waiting = null
            refresh()
        }
    }

    companion object {
        const val WINDOW_MS = 50L
    }
}
