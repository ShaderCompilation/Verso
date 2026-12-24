package app.versoreader.shared.reader

import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderPageText
import app.versoreader.shared.core.Strings
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ReaderAccessibilityTest {
    private val strings = object : Strings {
        override val code = "en"
        override val name = "English"
        private val table = mapOf(
            "reader-position-page" to "Page {label}",
            "reader-loading" to "Loading book",
            "reader-page-text-image-only" to "Image-only page.",
            "reader-page-text-empty" to "Empty page.",
        )

        override fun t(id: String): String = table[id] ?: id
        override fun fmt(id: String, args: Map<String, String>): String =
            args.entries.fold(t(id)) { acc, (k, v) -> acc.replace("{$k}", v) }

        override fun count(id: String, count: Long): String = t(id)
    }

    private fun page(generation: Long = 1L, page: Int = 0, part: Int = 0, label: String = "1 / 10") = ReaderPage(
        generation = generation,
        revision = 1L,
        page = page,
        part = part,
        parts = 1,
        progress = 0,
        percent = 0,
        label = label,
        excluded = false,
    )

    private fun pageText(
        generation: Long = 1L,
        page: Int = 0,
        part: Int = 0,
        rtl: Boolean = false,
        text: String = "First paragraph.\nSecond paragraph.",
        hasImages: Boolean = false,
        fixed: Boolean = false,
        truncated: Boolean = false,
    ) = ReaderPageText(
        generation = generation,
        page = page,
        part = part,
        rtl = rtl,
        text = text,
        hasImages = hasImages,
        fixed = fixed,
        truncated = truncated,
    )

    @Test
    fun rejectsStalePageTextAcrossTurnsAndGenerations() {
        val current = page(generation = 2L, page = 3, part = 0)
        val staleGen = pageText(generation = 1L, page = 3, part = 0, text = "Old layout")
        val stalePage = pageText(generation = 2L, page = 2, part = 0, text = "Previous page")
        val stalePart = pageText(generation = 2L, page = 3, part = 1, text = "Other part")

        assertEquals(PageTextStatus.Loading, resolveAccessiblePageContent(current, staleGen, false).status)
        assertEquals(PageTextStatus.Loading, resolveAccessiblePageContent(current, stalePage, false).status)
        assertEquals(PageTextStatus.Loading, resolveAccessiblePageContent(current, stalePart, false).status)

        val fresh = pageText(generation = 2L, page = 3, part = 0, text = "Fresh page\nNext line")
        val resolved = resolveAccessiblePageContent(current, fresh, false)
        assertEquals(PageTextStatus.Available, resolved.status)
        assertEquals(listOf("Fresh page", "Next line"), resolved.paragraphs)
    }

    @Test
    fun preservesRtlFlagAndLogicalParagraphOrder() {
        val current = page(generation = 1L, page = 0)
        val arabic = "الفقرة الأولى\n\nالفقرة الثانية\r\nالفقرة الثالثة"
        val resolved = resolveAccessiblePageContent(
            page = current,
            pageText = pageText(rtl = true, text = arabic),
            fallbackRtl = false,
        )

        assertEquals(PageTextStatus.Available, resolved.status)
        assertTrue(resolved.rtl)
        assertEquals(listOf("الفقرة الأولى", "الفقرة الثانية", "الفقرة الثالثة"), resolved.paragraphs)
    }

    @Test
    fun disclosesImageOnlyAndEmptyPages() {
        val current = page(label = "2 / 5")
        val comic = resolveAccessiblePageContent(
            page = current,
            pageText = pageText(text = "", hasImages = true, fixed = true),
            fallbackRtl = false,
        )
        assertEquals(PageTextStatus.ImageOnly, comic.status)
        assertEquals(
            "Page 2 / 5. Image-only page.",
            accessiblePageDescription("2 / 5", comic.status, strings),
        )

        val imageEpub = resolveAccessiblePageContent(
            page = current,
            pageText = pageText(text = "   \n  ", hasImages = true, fixed = false),
            fallbackRtl = false,
        )
        assertEquals(PageTextStatus.ImageOnly, imageEpub.status)

        val blank = resolveAccessiblePageContent(
            page = current,
            pageText = pageText(text = "", hasImages = false, fixed = false),
            fallbackRtl = false,
        )
        assertEquals(PageTextStatus.NoText, blank.status)
        assertEquals(
            "Page 2 / 5. Empty page.",
            accessiblePageDescription("2 / 5", blank.status, strings),
        )
    }

    @Test
    fun excludesCoveredPageContentForOverlaysAndSearchResults() {
        val emptyAnnotations = ReaderAnnotationUi()
        val bare = ReaderUiState()
        assertFalse(pageContentExcluded(bare, emptyAnnotations))

        // Slim search bar leaves the page readable above it.
        val searchBar = bare.copy(search = ReaderSearchUi(view = ReaderSearchView.Bar))
        assertFalse(pageContentExcluded(searchBar, emptyAnnotations))

        // Full-screen search results, sheets, popups, dialogs, and viewer exclude the page.
        assertTrue(pageContentExcluded(bare.copy(search = ReaderSearchUi(view = ReaderSearchView.Results)), emptyAnnotations))
        assertTrue(pageContentExcluded(bare.copy(sheet = ReaderSheet.More), emptyAnnotations))
        assertTrue(pageContentExcluded(bare.copy(sheet = ReaderSheet.PageText), emptyAnnotations))
        assertTrue(pageContentExcluded(bare.copy(sheet = ReaderSheet.Contents), emptyAnnotations))
        assertTrue(pageContentExcluded(bare.copy(externalLink = "https://example.com"), emptyAnnotations))
        assertTrue(pageContentExcluded(bare.copy(viewer = ReaderImageViewer.Loading), emptyAnnotations))
        assertTrue(pageContentExcluded(bare, emptyAnnotations.copy(bookmarkConfirm = true)))
        assertTrue(pageContentExcluded(bare, emptyAnnotations.copy(selectionMenu = true)))
    }

    @Test
    fun groupsExcessParagraphsWithoutLosingOrder() {
        val paragraphs = (1..5).map { "P$it" }
        assertEquals(listOf("P1", "P2", "P3\nP4\nP5"), groupedParagraphs(paragraphs, maxNodes = 3))
    }
}
