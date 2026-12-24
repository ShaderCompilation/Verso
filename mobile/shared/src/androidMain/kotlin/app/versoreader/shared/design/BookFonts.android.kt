package app.versoreader.shared.design

import android.graphics.Typeface
import androidx.compose.ui.text.font.FontFamily
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private val familyCache = mutableMapOf<String, FontFamily?>()
private val familyLock = Any()

internal actual fun cachedBookFontFamily(file: String, index: Int): FontFamily? {
    val key = "$file#$index"
    return synchronized(familyLock) { familyCache[key] }
}

internal actual suspend fun loadBookFontFamily(file: String, index: Int): FontFamily? {
    val key = "$file#$index"
    synchronized(familyLock) {
        if (familyCache.containsKey(key)) return familyCache[key]
    }
    val loaded = withContext(Dispatchers.IO) {
        try {
            val source = File(file)
            if (!source.isFile) {
                null
            } else {
                Typeface.Builder(source).setTtcIndex(index).build()?.let { FontFamily(it) }
            }
        } catch (_: Exception) {
            null
        }
    }
    synchronized(familyLock) { familyCache[key] = loaded }
    return loaded
}
