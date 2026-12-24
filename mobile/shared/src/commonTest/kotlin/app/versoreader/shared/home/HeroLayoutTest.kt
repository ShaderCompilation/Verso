package app.versoreader.shared.home

import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class HeroLayoutTest {
    @Test
    fun theCoverFillsTheCardUntilTheTextNeedsTheRoom() {
        val phone = heroLayout(width = 371.dp, height = 290.dp, fontScale = 1f)
        assertTrue(phone.beside)
        assertEquals(258f, phone.coverHeight.value, 0.5f)
        assertEquals(3, phone.titleLines)

        // A narrow card gives the text its width first.
        val narrow = heroLayout(width = 324.dp, height = 290.dp, fontScale = 1f)
        assertTrue(narrow.beside && narrow.coverHeight < phone.coverHeight)

        // Larger text drops a title line before it leaves the cover's side.
        val larger = heroLayout(width = 371.dp, height = 290.dp, fontScale = 1.3f)
        assertTrue(larger.beside)
        assertEquals(2, larger.titleLines)

        assertTrue(!heroLayout(width = 371.dp, height = 290.dp, fontScale = 2f).beside)
    }
}
