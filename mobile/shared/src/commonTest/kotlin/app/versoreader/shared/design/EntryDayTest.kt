package app.versoreader.shared.design

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class EntryDayTest {
    @Test
    fun entryDaysParseTheCoresLocalTimesAndRefuseAnythingElse() {
        assertEquals(EntryDay(2026, 12, 18), entryDay("2026-12-18 19:15"))
        assertEquals(EntryDay(2026, 12, 18), entryDay("2026-12-18 19:15:00"))
        assertEquals(EntryDay(2026, 11, 1), entryDay("2026-11-01"))
        assertNull(entryDay(""))
        assertNull(entryDay("yesterday"))
    }

    @Test
    fun aShortDateShowsTheYearOnlyOutsideTheCurrentOne() {
        val day = EntryDay(2026, 12, 18)!!
        assertFalse(shortDateNeedsYear(day, 2026))
        assertTrue(shortDateNeedsYear(day, 2027))
        assertTrue(shortDateNeedsYear(day, 2025))
    }
}