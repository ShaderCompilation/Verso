package app.versoreader.shared.reader

import kotlin.test.Test
import kotlin.test.assertEquals

/** The reader's sheets: which side a page comes in from. */
class ReaderSheetsTest {
    @Test
    fun aDeeperPageComesInFromTheEndAndBackFromTheStart() {
        assertEquals(1, sheetPageStep(ReaderSheet.Contents, ReaderSheet.GoTo), "Go to opens from Contents")
        assertEquals(1, sheetPageStep(ReaderSheet.More, ReaderSheet.PageText), "a reading setting opens from More")
        assertEquals(-1, sheetPageStep(ReaderSheet.GoTo, ReaderSheet.Contents), "back goes the other way")
        assertEquals(0, sheetPageStep(ReaderSheet.Contents, ReaderSheet.Annotations), "the same page with another tab stays put")
    }
}
