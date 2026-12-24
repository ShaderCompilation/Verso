package app.versoreader.shared.reader

import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import app.versoreader.shared.core.SelectionRect
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ReaderSearchTest {
    @Test
    fun theFoldedSearchBarNeverCoversTheMatch() {
        val area = IntRect(10, 0, 390, 780)
        val pill = IntSize(140, 52)
        val barTop = 740
        assertFalse(matchUnderBar(listOf(SelectionRect(10, 700, 80, 40)), barTop))
        assertFalse(matchUnderBar(emptyList(), barTop))

        val left = SelectionRect(20, 740, 80, 30)
        val right = SelectionRect(300, 740, 80, 30)
        val whole = SelectionRect(10, 740, 380, 30)
        val cases = listOf(
            listOf(left) to IntOffset(250, 728),
            listOf(right) to IntOffset(10, 728),
            // No end is free: just above the line.
            listOf(whole) to IntOffset(10, 740 - 6 - 52),
            // A match that wraps from the end of one line to the start of the next.
            listOf(SelectionRect(300, 700, 90, 30), left) to IntOffset(10, 740 - 6 - 52),
        )
        for ((match, spot) in cases) {
            assertTrue(matchUnderBar(match, barTop), "$match folds the bar")
            assertEquals(spot, foldedBarSpot(match, area, pill, gap = 6), "$match")
        }
    }

    @Test
    fun aSearchFromSelectionDropsThePunctuationAroundTheQuote() {
        assertEquals("gull", searchQueryForSelection("“gull”"))
        assertEquals("A gull", searchQueryForSelection("“A gull.”"))
        assertEquals("the sea", searchQueryForSelection("  the sea, "))
        assertEquals("Mercury", searchQueryForSelection("(Mercury)"))
        assertEquals("…", searchQueryForSelection("…"), "a quote with nothing to search keeps its text")
    }
}
