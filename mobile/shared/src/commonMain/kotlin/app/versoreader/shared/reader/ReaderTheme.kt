package app.versoreader.shared.reader

import androidx.compose.foundation.LocalIndication
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.PressIndication
import app.versoreader.shared.design.paperPreviewColors

/**
 * A reader colour scheme: the app's interface palette (base, ink, accent, dye, shade)
 * stays in place for overlays and sheets, while the page background and ink follow
 * the book's reading paper.
 */
internal fun readerColorScheme(theme: Theme, chrome: ColorScheme): ColorScheme {
    val paper = paperPreviewColors(theme)
    val ink = if (theme == Theme.Light) Color(0xFF191922) else paper.text
    return chrome.copy(background = paper.background, onBackground = ink)
}

/** Book colors and reader chrome are scoped to the reader and never leak to the app. */
@Composable
fun ReadingPaper(theme: Theme, content: @Composable () -> Unit) {
    val chrome = MaterialTheme.colorScheme
    MaterialTheme(colorScheme = remember(theme, chrome) { readerColorScheme(theme, chrome) }) {
        // Every MaterialTheme brings its own ripple back, which shows no press with animations off.
        CompositionLocalProvider(LocalIndication provides PressIndication, content = content)
    }
}
