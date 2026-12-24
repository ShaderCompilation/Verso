package app.versoreader.shared

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout

/*
 * Sections for system traces, which the speed measurements read. Names are
 * constants that start with "verso." and never carry anything from a book.
 */

internal expect fun beginTrace(name: String)

internal expect fun endTrace()

internal inline fun <T> traced(name: String, block: () -> T): T {
    beginTrace(name)
    try {
        return block()
    } finally {
        endTrace()
    }
}

// Compose allows no try around composable calls. A failed composition ends the
// app, so no section is left open behind one.
@Composable
internal inline fun TracedComposition(name: String, content: @Composable () -> Unit) {
    beginTrace(name)
    content()
    endTrace()
}

/** A section around measuring the content, which is where a lazy list composes its items. */
internal fun Modifier.tracedMeasure(name: String): Modifier = layout { measurable, constraints ->
    val placeable = traced(name) { measurable.measure(constraints) }
    layout(placeable.width, placeable.height) { placeable.place(0, 0) }
}
