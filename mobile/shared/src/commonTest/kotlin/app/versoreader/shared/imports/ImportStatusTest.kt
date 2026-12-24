package app.versoreader.shared.imports

import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.LinkedScan
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class ImportStatusTest {
    @Test
    fun listingReadingDoneAndUnreadableMapFromTheScannerState() {
        assertEquals(ImportStatus.Listing, LinkedScan(running = true, total = 4).importStatus())
        assertEquals(
            ImportStatus.Reading(read = 120, total = 800),
            LinkedScan(running = false, total = 800, read = 120, unread = 680).importStatus(),
        )
        assertEquals(
            ImportStatus.Done(ready = 800, failed = 0),
            LinkedScan(running = false, total = 800, read = 800).importStatus(),
        )
        assertEquals(
            ImportStatus.Done(ready = 797, failed = 3),
            LinkedScan(running = false, total = 797, read = 797, failed = 3).importStatus(),
        )
        assertNull(LinkedScan().importStatus())
    }

    @Test
    fun aFinishedListingIsNotDoneWhileBooksAreUnread() {
        val status = LinkedScan(running = false, total = 10, read = 4, unread = 6).importStatus()
        assertEquals(ImportStatus.Reading(read = 4, total = 10), status)
    }

    @Test
    fun aStoppedScanOrAnErrorShowsNoStatusLine() {
        assertNull(LinkedScan(running = false, stopped = true, total = 10, read = 4, unread = 6).importStatus())
        assertNull(
            LinkedScan(
                running = false,
                total = 10,
                read = 10,
                error = ImportError.Io("disk"),
            ).importStatus(),
        )
    }
}
