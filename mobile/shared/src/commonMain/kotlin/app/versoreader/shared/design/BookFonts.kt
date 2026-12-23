package app.versoreader.shared.design

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.text.font.FontFamily
import app.versoreader.shared.core.BookFont

/**
 * The family for [font]'s file and face index, or null when the phone can't load it
 * (no file, a missing file or a load error). Callers then keep the app's typeface.
 */
@Composable
internal fun rememberBookFontFamily(font: BookFont?): FontFamily? {
    val file = font?.file
    val index = font?.index ?: 0
    if (file.isNullOrBlank()) return null
    val cached = remember(file, index) { cachedBookFontFamily(file, index) }
    if (cached != null) return cached
    val loaded by produceState<FontFamily?>(initialValue = null, key1 = file, key2 = index) {
        value = loadBookFontFamily(file, index)
    }
    return loaded
}

/**
 * The reading serif (Literata), a new install's book typeface: used where the
 * interface quotes a book outside the page, like a saved passage.
 */
@Composable
internal expect fun readingFont(): FontFamily

/** Returns an already-cached book font family without disk I/O, or null on a miss. */
internal expect fun cachedBookFontFamily(file: String, index: Int): FontFamily?

/** Loads and caches a book font face off the UI thread; null when the file can't be loaded. */
internal expect suspend fun loadBookFontFamily(file: String, index: Int): FontFamily?
