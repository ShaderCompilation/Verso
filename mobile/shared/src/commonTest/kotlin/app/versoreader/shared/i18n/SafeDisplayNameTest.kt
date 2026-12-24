package app.versoreader.shared.i18n

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class SafeDisplayNameTest {
    @Test
    fun controlAndBidiCharactersAreDroppedWhitespaceCollapsesAndLengthIsBounded() {
        assertEquals("Notes epub", safeDisplayName("  Notes\n\tepub  "))
        assertEquals("abc.epub", safeDisplayName("a\u202Eb\u2066c.epub"))
        assertEquals("a b.epub", safeDisplayName("a\u0000 b.epub"))
        val long = "a".repeat(200)
        val bounded = safeDisplayName(long)
        assertEquals(121, bounded.length)
        assertTrue(bounded.endsWith("…"))
        assertFalse(bounded.contains('\n'))
        assertEquals("", safeDisplayName("\u200E\u200F\u061C"))
    }
}
