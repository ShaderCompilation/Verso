package app.versoreader.shared.reader

import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.SelectionHandleGeometry
import app.versoreader.shared.core.SelectionRect

/** A selection on the page, as the engine reports one. */
internal fun testSelection(text: String = "word", canSave: Boolean = true): ReaderSelection {
    val rect = SelectionRect(x = 40, y = 60, width = 80, height = 24)
    return ReaderSelection(
        generation = 1,
        page = 0,
        text = text,
        rects = listOf(rect),
        startVisible = true,
        endVisible = true,
        startRtl = false,
        endRtl = false,
        startPosition = "/p/1",
        endPosition = "/p/5",
        startPage = 0,
        startHandle = SelectionHandleGeometry(
            anchorX = 41,
            anchorY = 72,
            edgeX = 40,
            edgeY = 60,
            above = true,
            visible = true,
            rtl = false,
        ),
        endHandle = SelectionHandleGeometry(
            anchorX = 119,
            anchorY = 72,
            edgeX = 120,
            edgeY = 84,
            above = false,
            visible = true,
            rtl = false,
        ),
        canSave = canSave,
    )
}
