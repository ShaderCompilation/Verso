package app.versoreader.shared.covers

import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class BookCoverTest {
    @Test
    fun missingOrBlankTitleUsesTheFirstLetterOrQuestionMark() {
        assertEquals("D", coverPlaceholderInitial("Dune"))
        assertEquals("D", coverPlaceholderInitial("  dune"))
        assertEquals("Ж", coverPlaceholderInitial("Жизнь"))
        assertEquals("?", coverPlaceholderInitial(""))
        assertEquals("?", coverPlaceholderInitial("   "))
    }

    @Test
    fun missingArtworkLoadsAsNullSoThePlaceholderStays() = runTest {
        val loader = CoverLoader(FakeVersoCore())
        assertNull(loader.load("no-such-cover"))
        assertNull(loader.load("no-such-cover", small = true))
    }
}
