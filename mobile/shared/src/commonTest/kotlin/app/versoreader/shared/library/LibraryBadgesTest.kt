package app.versoreader.shared.library

import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.core.BookAudio
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.core.SyncOffer
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LibraryBadgesTest {
    @Test
    fun largeTextLeavesOneBookFewerInARow() {
        assertEquals(listOf(3, 3, 2), listOf(1f, 1.3f, 2f).map { booksAcross(wide = false, fontScale = it) })
        assertEquals(listOf(4, 3), listOf(1f, 2f).map { booksAcross(wide = true, fontScale = it) })
    }

    @Test
    fun onlyCertainlyNewerPlacesShowAndOnlyWhenBooksMoveByThemselves() {
        fun offer(id: String, progress: Double?, newest: Boolean) =
            SyncOffer(bookId = id, progress = progress, device = "Kindle", leftAt = 0, newest = newest)
        val offers = listOf(offer("a", 0.62, true), offer("asked", 0.5, false), offer("unknown", null, true))
        assertEquals(mapOf("a" to 6_200), newerPlaces(offers, auto = true))
        assertEquals(emptyMap(), newerPlaces(offers, auto = false))
    }

    private fun book(format: String, series: String = "", seriesNumber: String = "") = BookItem(
        id = "book",
        title = "Title",
        authors = "Author",
        series = series,
        seriesIndex = seriesNumber,
        seriesNumber = seriesNumber,
        format = format,
        coverKey = null,
        available = true,
    )

    @Test
    fun formatBadgesSkipEpubAndFollowTheSetting() {
        assertNull(bookFormatBadge(book("EPUB"), enabled = true))
        assertNull(bookFormatBadge(book("epub"), enabled = true))
        assertEquals("PDF", bookFormatBadge(book("PDF"), enabled = true))
        assertEquals("FB2", bookFormatBadge(book("FB2"), enabled = true))
        assertNull(bookFormatBadge(book("PDF"), enabled = false))
    }

    @Test
    fun audioBooksGetTheirOwnBadgeAndAnAudiobookNoFormatOne() {
        val audiobook = book("Audio").copy(audio = BookAudio(AudioKind.Audiobook))
        val readaloud = book("EPUB").copy(audio = BookAudio(AudioKind.Readaloud))
        assertEquals(AudioKind.Audiobook, bookAudioBadge(audiobook))
        assertEquals(AudioKind.Readaloud, bookAudioBadge(readaloud))
        assertNull(bookAudioBadge(book("PDF")))
        assertNull(bookFormatBadge(audiobook, enabled = true))
    }

    @Test
    fun seriesBadgesUseOnlyMetadataNumbersAndFollowTheSetting() {
        assertEquals("2", bookSeriesBadge(book("EPUB", series = "Dune", seriesNumber = "2"), enabled = true))
        assertNull(bookSeriesBadge(book("EPUB", series = "Dune", seriesNumber = ""), enabled = true))
        assertNull(bookSeriesBadge(book("EPUB", series = "", seriesNumber = "2"), enabled = true))
        assertNull(bookSeriesBadge(book("EPUB", series = "Dune", seriesNumber = "2"), enabled = false))
    }

    @Test
    fun coverProgressFollowsStatusAndClampsOutOfRangeValues() {
        assertEquals(1f, bookCoverProgress(BookStatus.Finished, 0))
        assertEquals(1f, bookCoverProgress(BookStatus.Finished, 15_000))
        assertNull(bookCoverProgress(BookStatus.DidNotFinish, 5_000))
        assertNull(bookCoverProgress(BookStatus.Unread, 0))
        assertNull(bookCoverProgress(BookStatus.Unread, -500))
        assertNull(bookCoverProgress(BookStatus.Reading, 0))
        assertEquals(0.42f, bookCoverProgress(BookStatus.Reading, 4_200))
        assertEquals(0.25f, bookCoverProgress(BookStatus.Unread, 2_500))
        assertEquals(1f, bookCoverProgress(BookStatus.Reading, 25_000))
    }

    @Test
    fun sampleIsOfferedOnlyAtTheEmptyRootForAllBooksOrAudiobooks() {
        val all = LibraryUiState(browse = LibraryBrowse.AllBooks, books = emptyList())
        val audio = all.copy(media = LibraryMediaFilter.Audiobooks)
        for (tab in LibraryBrowse.entries) {
            assertEquals(tab == LibraryBrowse.AllBooks, all.copy(browse = tab).showSampleReadaloud())
            assertTrue(audio.copy(browse = tab).showSampleReadaloud())
        }
        assertFalse(all.copy(media = LibraryMediaFilter.Books).showSampleReadaloud())
        val imported = book("EPUB").copy(audio = BookAudio(AudioKind.Readaloud))
        for (state in listOf(all, audio)) {
            assertFalse(state.copy(books = null).showSampleReadaloud())
            assertFalse(state.copy(searchActive = true).showSampleReadaloud())
            assertFalse(state.copy(books = listOf(imported)).showSampleReadaloud())
            for (tab in listOf(LibraryBrowse.Folders, LibraryBrowse.Collections)) {
                val nested = state.copy(browse = tab, path = listOf(LibrarySegment("key", "name")))
                assertFalse(nested.showSampleReadaloud())
            }
        }
    }

    @Test
    fun emptyLibrarySearchShowsSearchPromptInsteadOfNoBooks() {
        val searchEmpty = LibraryUiState(browse = LibraryBrowse.Authors, searchActive = true, query = "")
        assertEquals(EmptyLibrarySpec("library-search-placeholder"), emptyLibrarySpec(searchEmpty))
        val searchGenres = LibraryUiState(browse = LibraryBrowse.Genres, searchActive = true, query = "  ")
        assertEquals(EmptyLibrarySpec("library-search-placeholder"), emptyLibrarySpec(searchGenres))
        val searchMiss = LibraryUiState(browse = LibraryBrowse.AllBooks, searchActive = true, query = "dune")
        assertEquals(EmptyLibrarySpec("library-no-results"), emptyLibrarySpec(searchMiss))
        val emptyAll = LibraryUiState(browse = LibraryBrowse.AllBooks, searchActive = false)
        assertEquals(EmptyLibrarySpec("library-empty", showAddFolder = true, showImport = true), emptyLibrarySpec(emptyAll))
    }
}
