package app.versoreader.shared.library

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.SuspendingPointerInputModifierNode
import androidx.compose.ui.node.CompositionLocalConsumerModifierNode
import androidx.compose.ui.node.DelegatingNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.currentValueOf
import androidx.compose.ui.platform.InspectorInfo
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookPresses

/** Who gets pressed books ready; null does nothing. */
val LocalBookPresses = staticCompositionLocalOf<BookPresses?> { null }

/**
 * Has [book]'s file opened as soon as a finger goes down on it, for the tap that may follow. It
 * follows the finger itself: inside a scrolling list Compose reports a press only after a delay,
 * and a quick tap's not before it ends.
 *
 * Put it after the item's own clickable, so that it sees the finger before that takes it, but after
 * a button inside the item did. It takes nothing itself.
 */
internal fun Modifier.opensEarly(book: BookItem): Modifier =
    // A copy in the app's own folder opens at once.
    if (book.linked) this then OpensEarlyElement(book.id) else this

private data class OpensEarlyElement(val bookId: String) : ModifierNodeElement<OpensEarlyNode>() {
    override fun create() = OpensEarlyNode(bookId)

    override fun update(node: OpensEarlyNode) = node.update(bookId)

    override fun InspectorInfo.inspectableProperties() {
        name = "opensEarly"
        properties["bookId"] = bookId
    }
}

private class OpensEarlyNode(private var bookId: String) :
    DelegatingNode(), CompositionLocalConsumerModifierNode {
    private val finger = delegate(
        SuspendingPointerInputModifierNode {
            awaitEachGesture {
                // Already taken: by a list whose fling it stops, or by a button inside the item.
                awaitFirstDown()
                val presses = currentValueOf(LocalBookPresses) ?: return@awaitEachGesture
                val press = presses.openEarly(bookId)
                // As a clickable tells a tap from a scroll, a long press and a lost finger. When the
                // item goes away this just ends, as it may be the reader that covers it.
                val tap = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation() }
                if (tap == null) presses.cancelEarly(press)
            }
        },
    )

    fun update(bookId: String) {
        if (bookId == this.bookId) return
        this.bookId = bookId
        finger.resetPointerInputHandler()
    }
}
