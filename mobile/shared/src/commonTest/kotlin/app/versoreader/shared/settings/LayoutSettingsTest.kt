package app.versoreader.shared.settings

import app.versoreader.shared.core.BarItem
import app.versoreader.shared.core.PageNumberSource
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.Theme
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LayoutSettingsTest {
    private fun fresh() = FakeVersoCore().settings.phoneSettings

    @Test
    fun freshSettingsMapToThePhoneFurnitureDefaults() {
        val settings = fresh()
        assertEquals(ReaderBarField.Nothing, settings.headerField)
        assertEquals(ReaderBarField.Chapter, settings.footerLeftField)
        assertEquals(ReaderBarField.ChapterTime, settings.footerRightField)
        assertEquals(ProgressBarStyle.Continuous, settings.progressBarStyle)
        assertEquals(ProgressScope.Book, settings.progressScope)
        assertEquals(PageNumberSource.Book, settings.pageNumbers)
        assertEquals(5, settings.pageLayout.marginsSides)
        assertEquals(3, settings.pageLayout.marginsTop)
        assertEquals(7, settings.pageLayout.marginsBottom)
        assertFalse(settings.pageLayout.twoPages)
        assertTrue(settings.pageLayout.bottom.on)
        assertFalse(settings.pageLayout.top.on)
        assertTrue(settings.hideNotes, "marked notes are left out of progress")
        assertFalse(settings.skipHidden, "page turns do not skip left-out sections until chosen")
    }

    @Test
    fun headerAndFooterSidesChangeIndependentlyAndHiddenSidesTurnBarsOff() {
        val start = fresh()
        val headed = start.withHeaderField(ReaderBarField.Title)
        assertEquals(BarItem.BookTitle, headed.pageLayout.top.center)
        assertTrue(headed.pageLayout.top.on)
        assertNull(headed.pageLayout.top.left)
        assertNull(headed.pageLayout.top.right)
        // Header changes leave the footer alone.
        assertEquals(start.pageLayout.bottom, headed.pageLayout.bottom)

        val leftHidden = headed.withFooterField(left = true, field = ReaderBarField.Nothing)
        assertNull(leftHidden.pageLayout.bottom.left)
        assertEquals(BarItem.TimeLeftChapter, leftHidden.pageLayout.bottom.right, "right stays independent")
        assertTrue(leftHidden.pageLayout.bottom.on, "the right side still shows")
        assertEquals(ReaderBarField.Nothing, leftHidden.footerLeftField)
        assertEquals(ReaderBarField.ChapterTime, leftHidden.footerRightField)

        val bothHidden = leftHidden.withFooterField(left = false, field = ReaderBarField.Nothing)
        assertNull(bothHidden.pageLayout.bottom.left)
        assertNull(bothHidden.pageLayout.bottom.right)
        assertFalse(bothHidden.pageLayout.bottom.on, "hiding both footer fields turns the bar off")

        val rightRestored = bothHidden.withFooterField(left = false, field = ReaderBarField.BookTime)
        assertNull(rightRestored.pageLayout.bottom.left, "the hidden left side stays hidden")
        assertEquals(BarItem.TimeLeftBook, rightRestored.pageLayout.bottom.right)
        assertTrue(rightRestored.pageLayout.bottom.on)

        val headerHidden = headed.withHeaderField(ReaderBarField.Nothing)
        assertFalse(headerHidden.pageLayout.top.on)
        assertNull(headerHidden.pageLayout.top.center)
        assertEquals(ReaderBarField.Nothing, headerHidden.headerField)
    }

    @Test
    fun footerCyclingFollowsThePrototypeOrderAndOnlyTouchesOneSide() {
        assertEquals(
            listOf(
                ReaderBarField.ChapterTime,
                ReaderBarField.PagesLeftInChapter,
                ReaderBarField.PageAndTotal,
                ReaderBarField.Percentage,
                ReaderBarField.BookTime,
                ReaderBarField.Chapter,
                ReaderBarField.ChapterTime,
            ),
            listOf(
                ReaderBarField.ChapterTime,
                ReaderBarField.ChapterTime.cycledForFooter(),
                ReaderBarField.ChapterTime.cycledForFooter().cycledForFooter(),
                ReaderBarField.ChapterTime.cycledForFooter().cycledForFooter().cycledForFooter(),
                ReaderBarField.ChapterTime.cycledForFooter().cycledForFooter()
                    .cycledForFooter().cycledForFooter(),
                ReaderBarField.ChapterTime.cycledForFooter().cycledForFooter()
                    .cycledForFooter().cycledForFooter().cycledForFooter(),
                ReaderBarField.Chapter.cycledForFooter(),
            ),
        )
        for (field in listOf(
            ReaderBarField.Title,
            ReaderBarField.Author,
            ReaderBarField.Clock,
            ReaderBarField.Battery,
        )) {
            assertEquals(ReaderBarField.ChapterTime, field.cycledForFooter(), "$field enters at chapter time")
        }
        assertEquals(ReaderBarField.Nothing, ReaderBarField.Nothing.cycledForFooter(), "nothing disables the tap")

        val start = fresh() // left Chapter, right Chapter time
        val leftCycled = start.withCycledFooter(left = true)
        assertEquals(ReaderBarField.ChapterTime, leftCycled.footerLeftField)
        assertEquals(ReaderBarField.ChapterTime, leftCycled.footerRightField, "the other side stays put")
        val rightCycled = leftCycled.withCycledFooter(left = false)
        assertEquals(ReaderBarField.ChapterTime, rightCycled.footerLeftField)
        assertEquals(ReaderBarField.PagesLeftInChapter, rightCycled.footerRightField)
        // Both sides can show the same field independently.
        val bothSame = leftCycled.withFooterField(left = false, field = ReaderBarField.ChapterTime)
        assertEquals(ReaderBarField.ChapterTime, bothSame.footerLeftField)
        assertEquals(ReaderBarField.ChapterTime, bothSame.footerRightField)
        val oneChanged = bothSame.withCycledFooter(left = true)
        assertEquals(ReaderBarField.PagesLeftInChapter, oneChanged.footerLeftField)
        assertEquals(ReaderBarField.ChapterTime, oneChanged.footerRightField)
    }

    @Test
    fun progressPageNumberAndMarginChoicesMapToCoreSettings() {
        val start = fresh()
        val chapters = start.withProgressStyle(ProgressBarStyle.Chapters)
        assertEquals(app.versoreader.shared.core.ProgressLineMode.Bottom, chapters.pageLayout.progress)
        assertTrue(chapters.pageLayout.chapterMarks)
        assertEquals(ProgressBarStyle.Chapters, chapters.progressBarStyle)
        val continuous = chapters.withProgressStyle(ProgressBarStyle.Continuous)
        assertEquals(app.versoreader.shared.core.ProgressLineMode.Bottom, continuous.pageLayout.progress)
        assertFalse(continuous.pageLayout.chapterMarks)
        val off = continuous.withProgressStyle(ProgressBarStyle.Off)
        assertEquals(app.versoreader.shared.core.ProgressLineMode.Off, off.pageLayout.progress)
        assertFalse(off.pageLayout.chapterMarks)
        assertEquals(ProgressBarStyle.Off, off.progressBarStyle)

        val chapterScope = start.withProgressScope(ProgressScope.Chapter)
        assertEquals(ProgressScope.Chapter, chapterScope.progressScope)
        assertEquals(start.pageLayout, chapterScope.pageLayout, "scope does not change layout settings")

        val bookPages = start.withPageNumbers(PageNumberSource.Book)
        assertEquals(PageNumberSource.Book, bookPages.pageNumbers)
        assertEquals(start.pageLayout, bookPages.pageLayout, "numbering does not relayout")

        // Each margin changes alone, down to the edge of the screen.
        val layout = start.pageLayout
        assertEquals(layout.copy(marginsSides = 0), start.withMargin(SettingIds.MarginSides, 0).pageLayout)
        assertEquals(layout.copy(marginsTop = 0), start.withMargin(SettingIds.MarginTop, -3).pageLayout)
        assertEquals(layout.copy(marginsBottom = 20), start.withMargin(SettingIds.MarginBottom, 25).pageLayout)
    }

    @Test
    fun legacyBarItemsMapToPhoneFields() {
        assertEquals(ReaderBarField.Nothing, null.toReaderBarField())
        assertEquals(ReaderBarField.Title, BarItem.BookTitle.toReaderBarField())
        assertEquals(ReaderBarField.Author, BarItem.Author.toReaderBarField())
        assertEquals(ReaderBarField.Chapter, BarItem.ChapterTitle.toReaderBarField())
        assertEquals(ReaderBarField.Page, BarItem.Page.toReaderBarField())
        assertEquals(ReaderBarField.PageAndTotal, BarItem.PageTotal.toReaderBarField())
        assertEquals(ReaderBarField.PageAndTotal, BarItem.BookPage.toReaderBarField())
        assertEquals(ReaderBarField.PageAndTotal, BarItem.PageInChapter.toReaderBarField())
        assertEquals(ReaderBarField.PagesLeftInChapter, BarItem.PagesLeft.toReaderBarField())
        assertEquals(ReaderBarField.PagesLeftInChapter, BarItem.ChapterPagesLeft.toReaderBarField())
        assertEquals(ReaderBarField.ChapterTime, BarItem.TimeLeftChapter.toReaderBarField())
        assertEquals(ReaderBarField.BookTime, BarItem.TimeLeftBook.toReaderBarField())
        assertEquals(ReaderBarField.Percentage, BarItem.Percent.toReaderBarField())
        assertEquals(ReaderBarField.Clock, BarItem.Clock24h.toReaderBarField())
        assertEquals(ReaderBarField.Clock, BarItem.Clock12h.toReaderBarField())
        assertEquals(ReaderBarField.Battery, BarItem.Battery.toReaderBarField())
    }

    @Test
    fun pageLayoutRowsKeepTheirOrderAndHideTextOnlySectionsForFixedPages() {
        val settings = fresh()
        val rows = settingsPage(SettingsPage.PageLayout, settings).rows
        assertEquals(SettingIds.LayoutPreview, rows.first().id)
        assertEquals(
            listOf(
                SettingIds.LayoutPreview,
                SettingIds.LayoutSectionHeaderFooter,
                SettingIds.LayoutHeader,
                SettingIds.LayoutFooterLeft,
                SettingIds.LayoutFooterRight,
                SettingIds.LayoutHeaderFooterNote,
                SettingIds.LayoutSectionProgress,
                SettingIds.ProgressBar,
                SettingIds.ProgressScope,
                SettingIds.NotesProgress,
                SettingIds.SkipHidden,
                SettingIds.LayoutSectionPages,
                SettingIds.PageNumbers,
                SettingIds.LayoutPageNumbersNote,
                SettingIds.TwoPages,
                SettingIds.LayoutSectionMargins,
                SettingIds.MarginSides,
                SettingIds.MarginTop,
                SettingIds.MarginBottom,
                SettingIds.LayoutNote,
            ),
            rows.map { it.id },
        )
        val notesProgress = rows.filterIsInstance<SettingSwitch>().first { it.id == SettingIds.NotesProgress }
        assertEquals(SettingText.Key("settings-layout-notes-progress"), notesProgress.name)
        assertEquals(SettingText.Key("settings-layout-notes-progress-hint"), notesProgress.hint)
        assertEquals("settings-words-layout-notes-progress", notesProgress.words)
        assertTrue(notesProgress.checked)
        val skipHidden = rows.filterIsInstance<SettingSwitch>().first { it.id == SettingIds.SkipHidden }
        assertEquals(SettingText.Key("settings-layout-skip-hidden"), skipHidden.name)
        assertEquals(SettingText.Key("settings-layout-skip-hidden-hint"), skipHidden.hint)
        assertEquals("settings-words-layout-skip-hidden", skipHidden.words)
        assertFalse(skipHidden.checked)
        assertTrue(
            rows.indexOfFirst { it.id == SettingIds.NotesProgress } >
                rows.indexOfFirst { it.id == SettingIds.ProgressScope },
            "the two switches sit under Progress after the bar rows",
        )
        val header = rows.filterIsInstance<SettingSelect>().first { it.id == SettingIds.LayoutHeader }
        assertEquals(ReaderBarField.Nothing.settingValue, header.selected)
        assertEquals(ReaderBarField.entries.size, header.options.size)

        val offRows = settingsPage(
            SettingsPage.PageLayout, settings.withProgressStyle(ProgressBarStyle.Off),
        ).rows
        assertTrue(offRows.none { it.id == SettingIds.ProgressScope }, "scope hides when the bar is off")
        assertTrue(offRows.any { it.id == SettingIds.ProgressBar })

        val chapterRows = settingsPage(
            SettingsPage.PageLayout, settings.withProgressStyle(ProgressBarStyle.Chapters),
        ).rows
        assertTrue(chapterRows.any { it.id == SettingIds.LayoutProgressMarksNote })
        assertTrue(
            chapterRows.indexOfFirst { it.id == SettingIds.LayoutProgressMarksNote } >
                chapterRows.indexOfFirst { it.id == SettingIds.ProgressScope },
        )

        val fixedRows = settingsPage(
            SettingsPage.PageLayout,
            settings,
            origin = SettingsOrigin(fromReader = true, fixedPage = true),
        ).rows
        assertEquals(SettingIds.LayoutPreview, fixedRows.first().id)
        for (hidden in listOf(
            SettingIds.NotesProgress,
            SettingIds.SkipHidden,
            SettingIds.LayoutSectionPages,
            SettingIds.PageNumbers,
            SettingIds.LayoutPageNumbersNote,
            SettingIds.LayoutSectionMargins,
            SettingIds.MarginSides,
            SettingIds.MarginTop,
            SettingIds.MarginBottom,
            SettingIds.LayoutNote,
        )) {
            assertTrue(fixedRows.none { it.id == hidden }, "$hidden is hidden for fixed pages")
        }
        assertTrue(fixedRows.any { it.id == SettingIds.LayoutHeader })
        assertTrue(fixedRows.any { it.id == SettingIds.LayoutFooterLeft })
        assertTrue(fixedRows.any { it.id == SettingIds.ProgressBar })
    }

    @Test
    fun readingRowSummarizesTheFooterFields() {
        val settings = fresh()
        val reading = settingsPage(SettingsPage.Reading, settings).rows
        val layout = reading.filterIsInstance<SettingPageRow>().first { it.id == SettingsPage.PageLayout.id }
        val value = assertIs<SettingText.Combine>(layout.value)
        assertEquals(
            listOf("settings-layout-field-chapter", "settings-layout-field-chapter-time"),
            value.parts.map { assertIs<SettingText.Key>(it).id },
        )
        val noFooter = settings.withFooterField(true, ReaderBarField.Nothing)
            .withFooterField(false, ReaderBarField.Nothing)
        assertTrue(noFooter.footerSummaryKeys().isEmpty())
        val hiddenRow = settingsPage(SettingsPage.Reading, noFooter).rows
            .filterIsInstance<SettingPageRow>().first { it.id == SettingsPage.PageLayout.id }
        assertEquals(SettingText.Key("settings-layout-no-footer"), hiddenRow.value)
    }

    private class TestStrings : Strings {
        override val code: String = "en"
        override val name: String = "English"
        override fun t(id: String): String = when (id) {
            "settings-layout-field-chapter" -> "Chapter"
            "settings-layout-field-chapter-time" -> "Chapter time"
            "reader-bar-page" -> "Page { \$page }"
            "reader-bar-time-left" -> "{ \$time } left"
            "reader-bar-battery", "reading-progress" -> "{ \$percent }%"
            "reader-book-fallback" -> "Book"
            "stats-duration-min" -> "{ \$minutes } min"
            else -> id
        }
        override fun fmt(id: String, args: Map<String, String>): String {
            var text = t(id)
            for ((key, value) in args) text = text.replace("{ \$" + key + " }", value)
            return text
        }
        override fun count(id: String, count: Long): String =
            if (id == "reader-bar-pages-left") {
                if (count == 1L) "1 page left" else "$count pages left"
            } else {
                t(id)
            }
    }

    @Test
    fun readBarItemsFormatOpenBookValuesAndPlaceholders() {
        val strings = TestStrings()
        val chrome = ReaderChrome(
            generation = 1,
            title = "The Waves",
            authors = "Virginia Woolf",
            chapter = "First chapter",
            page = 4,
            pages = 20,
            pageLabel = "12",
            pageTotalLabel = "12 / 340",
            chapterPage = 2,
            chapterPages = 8,
            pagesLeftChapter = 6,
            pagesLeftBook = 14,
            chapterMinutes = 9,
            bookMinutes = 21,
            percent = 42,
            bookProgress = 4200,
            chapterProgress = 2500,
            ticks = listOf(2500, 5000),
        )
        fun text(field: ReaderBarField, placeholder: Boolean = false): String =
            readerBarText(field, chrome, strings, clockText = "9:41", batteryPercent = 84, placeholder = placeholder)
        assertEquals("The Waves", text(ReaderBarField.Title))
        assertEquals("Virginia Woolf", text(ReaderBarField.Author))
        assertEquals("First chapter", text(ReaderBarField.Chapter))
        assertEquals("Page 12", text(ReaderBarField.Page))
        assertEquals("12 / 340", text(ReaderBarField.PageAndTotal))
        assertEquals("6 pages left", text(ReaderBarField.PagesLeftInChapter))
        assertEquals("9 min left", text(ReaderBarField.ChapterTime))
        assertEquals("21 min left", text(ReaderBarField.BookTime))
        assertEquals("42%", text(ReaderBarField.Percentage))
        assertEquals("9:41", text(ReaderBarField.Clock))
        assertEquals("84%", text(ReaderBarField.Battery))
        assertEquals("", text(ReaderBarField.Nothing))
        val excluded = chrome.copy(pageLabel = "[1]", pageTotalLabel = "[1 / 5]")
        assertEquals("Page [1]", readerBarText(ReaderBarField.Page, excluded, strings))
        assertEquals("[1 / 5]", readerBarText(ReaderBarField.PageAndTotal, excluded, strings))
        assertEquals("Chapter time", readerBarText(ReaderBarField.ChapterTime, null, strings, placeholder = true))
        assertEquals("Chapter time", readerBarText(ReaderBarField.ChapterTime, chrome, strings, placeholder = true))
        assertEquals(
            "21 min left",
            readerBarText(ReaderBarField.BookTime, chrome, strings),
        )
    }

    @Test
    fun twoPagesSwitchTogglesSettingAndHidesOnFixedPages() {
        val start = fresh()
        assertFalse(start.pageLayout.twoPages)
        val enabled = start.withTwoPages(true)
        assertTrue(enabled.pageLayout.twoPages)

        val textRows = settingsPage(
            page = SettingsPage.PageLayout,
            settings = enabled,
            origin = SettingsOrigin(fromReader = true, fixedPage = false),
        ).rows
        val row = assertIs<SettingSwitch>(textRows.firstOrNull { it.id == SettingIds.TwoPages })
        assertTrue(row.checked)

        val fixedRows = settingsPage(
            page = SettingsPage.PageLayout,
            settings = enabled,
            origin = SettingsOrigin(fromReader = true, fixedPage = true),
        ).rows
        assertNull(fixedRows.firstOrNull { it.id == SettingIds.TwoPages }, "fixed pages omit Two pages in landscape")
    }
}