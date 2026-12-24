package app.versoreader.shared.dictionaries

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.zIndex
import app.versoreader.shared.design.VersoIcons

/**
 * Where a row dragged [offsetPx] from [from] lands among rows of [heights]
 * (pixels), clamped to [bounds]. A row swaps once the finger has moved half
 * of the next row's height past it; both lists are short, so this simple
 * rule is enough to follow the finger.
 */
internal fun reorderTarget(from: Int, offsetPx: Float, heights: Map<Int, Float>, bounds: IntRange): Int {
    if (bounds.isEmpty() || from !in bounds) return from
    var index = from
    var remaining = offsetPx
    if (remaining > 0f) {
        while (index < bounds.last) {
            val half = (heights[index + 1] ?: return index) / 2f
            if (remaining < half) break
            remaining -= half
            index++
        }
    } else {
        while (index > bounds.first) {
            val half = (heights[index - 1] ?: return index) / 2f
            if (-remaining < half) break
            remaining += half
            index--
        }
    }
    return index
}

/**
 * The drag of one reorderable list: which row is being dragged, how far it has
 * moved and where it would land. Rows report their height so the drop target
 * follows the finger; [end] returns the move to commit, if any.
 */
@Stable
internal class DragReorder {
    private val heights = mutableMapOf<Int, Float>()
    var from by mutableIntStateOf(-1)
        private set
    var offset by mutableFloatStateOf(0f)
        private set
    var target by mutableIntStateOf(-1)
        private set
    val dragging: Boolean get() = from >= 0

    /** A row's measured height in pixels. */
    fun measure(index: Int, height: Float) {
        if (height > 0f) heights[index] = height
    }

    fun start(index: Int) {
        from = index
        target = index
        offset = 0f
    }

    fun drag(deltaY: Float, bounds: IntRange) {
        if (from < 0) return
        offset += deltaY
        target = reorderTarget(from, offset, heights, bounds)
    }

    /** Ends the drag; the (from, to) move to make, or null when nothing moved. */
    fun end(): Pair<Int, Int>? {
        val move = if (from >= 0 && target >= 0 && target != from) from to target else null
        from = -1
        target = -1
        offset = 0f
        return move
    }
}

/** Keeps the dragged row over the others and moving with the finger. */
@Composable
internal fun Modifier.reorderRow(drag: DragReorder, index: Int): Modifier {
    val dragged = drag.from == index
    return this
        .onSizeChanged { drag.measure(index, it.height.toFloat()) }
        .zIndex(if (dragged) 1f else 0f)
        .then(if (dragged) Modifier.background(MaterialTheme.colorScheme.surface) else Modifier)
        .graphicsLayer { translationY = if (dragged) drag.offset else 0f }
}

/**
 * A row's drag handle: dragging moves the row, and TalkBack's actions move it
 * one place without a drag. [onMove] takes list indices within [bounds].
 */
@Composable
internal fun ReorderHandle(
    drag: DragReorder,
    index: Int,
    bounds: IntRange,
    label: String,
    moveUpLabel: String,
    moveDownLabel: String,
    onMove: (Int, Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val enabled = index in bounds
    Icon(
        imageVector = VersoIcons.Grip,
        contentDescription = label,
        modifier = modifier
            .alpha(if (enabled) 1f else .3f)
            .then(
                if (!enabled) Modifier
                else Modifier.pointerInput(index, bounds) {
                    detectDragGestures(
                        onDragStart = { drag.start(index) },
                        onDrag = { change, amount ->
                            change.consume()
                            drag.drag(amount.y, bounds)
                        },
                        onDragEnd = { drag.end()?.let { (from, to) -> onMove(from, to) } },
                        onDragCancel = { drag.end() },
                    )
                },
            )
            .semantics {
                customActions = listOf(
                    CustomAccessibilityAction(moveUpLabel) {
                        if (index > bounds.first) {
                            onMove(index, index - 1)
                            true
                        } else {
                            false
                        }
                    },
                    CustomAccessibilityAction(moveDownLabel) {
                        if (index < bounds.last) {
                            onMove(index, index + 1)
                            true
                        } else {
                            false
                        }
                    },
                )
            },
    )
}