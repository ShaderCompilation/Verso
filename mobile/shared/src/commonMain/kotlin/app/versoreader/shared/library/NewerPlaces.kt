package app.versoreader.shared.library

import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import app.versoreader.shared.core.SyncOffer
import kotlin.math.roundToInt

/** The progress of books that would open at another device's newer place, by book id in basis points. */
val LocalNewerPlaces = compositionLocalOf<Map<String, Int>> { emptyMap() }

/**
 * Home, covers and Book details show where a book will open. With [auto] (the
 * reader lets books move by themselves) that is a newer place from another
 * device, also offline. Otherwise, and for a place that is only offered, it is
 * this phone's own.
 */
internal fun newerPlaces(offers: List<SyncOffer>, auto: Boolean): Map<String, Int> {
    if (!auto) return emptyMap()
    return offers.filter { it.newest }.mapNotNull { offer ->
        offer.progress?.let { offer.bookId to (it * 10_000).roundToInt().coerceIn(0, 10_000) }
    }.toMap()
}

/** The progress to show for book [id], whose place on this phone is [own]. */
@Composable
internal fun shownProgress(id: String, own: Int): Int = LocalNewerPlaces.current[id] ?: own
