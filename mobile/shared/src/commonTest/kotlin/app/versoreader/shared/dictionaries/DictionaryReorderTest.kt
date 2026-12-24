package app.versoreader.shared.dictionaries

import kotlin.test.Test
import kotlin.test.assertEquals

class DictionaryReorderTest {
    private val heights = mapOf(0 to 100f, 1 to 100f, 2 to 100f)
    private val bounds = 0..2

    @Test
    fun aRowSwapsOnceTheFingerPassesHalfOfTheNextRow() {
        assertEquals(0, reorderTarget(0, 0f, heights, bounds))
        assertEquals(0, reorderTarget(0, 40f, heights, bounds))
        assertEquals(1, reorderTarget(0, 60f, heights, bounds))
        assertEquals(2, reorderTarget(0, 160f, heights, bounds))
        assertEquals(1, reorderTarget(2, -60f, heights, bounds))
        assertEquals(0, reorderTarget(1, -60f, heights, bounds))
    }

    @Test
    fun aDragStopsAtTheListsEnds() {
        assertEquals(0, reorderTarget(0, -500f, heights, bounds))
        assertEquals(2, reorderTarget(2, 500f, heights, bounds))
        assertEquals(0, reorderTarget(0, 500f, mapOf(0 to 100f, 1 to 100f), 0..0))
    }
}