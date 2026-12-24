package app.versoreader.shared.library

import app.versoreader.shared.core.BookDetails
import app.versoreader.shared.core.BookFolder
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookLink
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.LibraryBrowse
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class BookDetailsTest {
    private fun book() = BookItem(
        id = "dune",
        title = "Dune",
        authors = "Frank Herbert",
        series = "Dune",
        seriesIndex = "1",
        seriesNumber = "1",
        format = "EPUB",
        coverKey = null,
        available = true,
    )

    @Test
    fun minimalMetadataHasNoDetailsLinksOrEmptyRows() {
        val details = BookDetails(
            book = book(),
            status = BookStatus.Unread,
            progress = 0,
            lastOpened = 0,
            finished = false,
            synopsis = "   ",
        )
        assertNull(detailsSynopsis(details))
        assertTrue(detailsGenres(details).isEmpty())
        assertTrue(detailsGroupLinks(book(), details).isEmpty())
        assertEquals("", details.fileName)
        assertEquals(0L, details.fileSize)
        assertEquals("", details.language)
        assertEquals("", details.addedDay)
    }

    @Test
    fun detailsLinksNameTheirLibraryGroupsAndRouteToTheirPath() {
        val item = book()
        val details = BookDetails(
            book = item,
            status = BookStatus.Reading,
            progress = 5000,
            lastOpened = 10,
            finished = false,
            synopsis = "  A desert planet.  ",
            authors = listOf(BookLink("frank", "Frank Herbert"), BookLink("", "Unknown author")),
            series = BookLink("dune-series", "Dune"),
            genres = listOf(BookLink("sf", "Science fiction"), BookLink("", "")),
            folder = BookFolder(
                name = "Fiction › Science fiction",
                segments = listOf(
                    BookLink("/books/Fiction", "Fiction"),
                    BookLink("/books/Fiction/Science fiction", "Science fiction"),
                ),
            ),
            fileName = "dune.epub",
            fileSize = 2_202_009,
            language = "en",
            addedDay = "2026-12-20",
        )
        assertEquals("A desert planet.", detailsSynopsis(details))
        assertEquals(listOf("sf"), detailsGenres(details).map { it.key })
        val links = detailsGroupLinks(item, details)
        assertEquals(
            listOf(DetailsLinkKind.Author, DetailsLinkKind.Series, DetailsLinkKind.Folder),
            links.map { it.kind },
        )
        assertEquals(LibraryBrowse.Authors, links[0].browse)
        assertEquals(listOf(LibrarySegment("frank", "Frank Herbert")), links[0].path)
        assertEquals(LibraryBrowse.Series, links[1].browse)
        assertEquals(listOf(LibrarySegment("dune-series", "Dune")), links[1].path)
        assertEquals(LibraryBrowse.Folders, links[2].browse)
        assertEquals(
            listOf(
                LibrarySegment("/books/Fiction", "Fiction"),
                LibrarySegment("/books/Fiction/Science fiction", "Science fiction"),
            ),
            links[2].path,
        )
        assertEquals("2.1", fileSizeNumber(details.fileSize))
    }
}
