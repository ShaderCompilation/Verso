package app.versoreader.shared.covers

import app.versoreader.shared.core.VersoCore
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.withTimeoutOrNull

/** Loads cover PNG bytes from the core with a short timeout. */
class CoverLoader(private val core: VersoCore) {
    /** Loads the cached cover PNG (full or small) for [key], or null when unavailable. */
    suspend fun load(key: String, small: Boolean = false): ByteArray? =
        try {
            withTimeoutOrNull(COVER_TIMEOUT_MS) { core.library.requestCover(key, small) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            null
        }

    private companion object {
        const val COVER_TIMEOUT_MS = 15_000L
    }
}
