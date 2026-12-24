package app.versoreader.shared.i18n

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import app.versoreader.shared.core.Strings

/** The current language's strings, provided at the app root. */
val LocalStrings = staticCompositionLocalOf<Strings> { error("LocalStrings is not provided") }

/** Formats a Fluent message with no arguments. */
@Composable
fun tr(id: String): String {
    val strings = LocalStrings.current
    return remember(strings, id) { strings.t(id) }
}

/** Formats a Fluent message with arguments. */
@Composable
fun tr(id: String, args: Map<String, String>): String {
    val strings = LocalStrings.current
    return remember(strings, id, args) { strings.fmt(id, args) }
}

/** Formats a plural Fluent message with `count`. */
@Composable
fun tr(id: String, count: Long): String {
    val strings = LocalStrings.current
    return remember(strings, id, count) { strings.count(id, count) }
}

/**
 * The strings for text that is only shown. In a right-to-left layout English
 * text would otherwise show "10 h 15 min" as "h 15 min 10". Not for all of
 * [LocalStrings]: Settings search compares its messages, and an isolate
 * character before a word would hide it from the search.
 */
@Composable
internal fun displayStrings(): Strings {
    val strings = LocalStrings.current
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    return remember(strings, rtl) { if (rtl) IsolatedStrings(strings) else strings }
}

/** Gives [content] the [displayStrings], for `tr` too. */
@Composable
internal fun DisplayStrings(content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalStrings provides displayStrings(), content = content)
}

internal class IsolatedStrings(private val strings: Strings) : Strings by strings {
    override fun t(id: String): String = isolateLtr(strings.t(id))
    override fun fmt(id: String, args: Map<String, String>): String = isolateLtr(strings.fmt(id, args))
    override fun count(id: String, count: Long): String = isolateLtr(strings.count(id, count))
}

/** Wraps [text] in LRI…PDI unless it has right-to-left letters of its own, outside an isolated name. */
private fun isolateLtr(text: String): String {
    var depth = 0
    for (ch in text) {
        when (ch) {
            in '\u2066'..'\u2068' -> depth++
            '\u2069' -> depth--
            in '\u0590'..'\u08FF', in '\uFB1D'..'\uFDFF', in '\uFE70'..'\uFEFC' -> if (depth <= 0) return text
        }
    }
    return if (text.isEmpty()) text else "\u2066$text\u2069"
}

/** Wraps untrusted text (a file name or book title) in FSI…PDI for a Fluent argument. */
internal fun isolateBidi(text: String): String = "\u2068$text\u2069"

/**
 * Makes a provider's file or folder name safe to show: drops control and bidi override
 * characters, collapses whitespace and bounds the length. Wrap the result in [isolateBidi].
 */
internal fun safeDisplayName(text: String, maxChars: Int = 120): String {
    val cleaned = buildString {
        var space = false
        for (ch in text) {
            val spaceLike = ch.isWhitespace() || ch == '\u2028' || ch == '\u2029'
            val drop = ch.isISOControl() || ch == '\u200E' || ch == '\u200F' || ch == '\u061C' ||
                ch in '\u202A'..'\u202E' || ch in '\u2066'..'\u2069' || ch == '\uFEFF'
            if (spaceLike || drop) {
                if (spaceLike && isNotEmpty()) space = true
            } else {
                if (space) {
                    append(' ')
                    space = false
                }
                append(ch)
            }
        }
    }
    if (cleaned.length <= maxChars) return cleaned
    val end = if (cleaned[maxChars - 1].isHighSurrogate()) maxChars - 1 else maxChars
    return cleaned.substring(0, end).trimEnd() + "…"
}
