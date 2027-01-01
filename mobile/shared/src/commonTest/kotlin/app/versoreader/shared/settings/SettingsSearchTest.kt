package app.versoreader.shared.settings

import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.LinkedFailure
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedFolderScan
import app.versoreader.shared.core.LinkedProblem
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.LinkedStep
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StorytellerSetup
import app.versoreader.shared.core.Strings
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class SettingsSearchTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private class TestStrings : Strings {
        private val messages = mapOf(
            "settings-title" to "Settings",
            "settings-reading" to "Reading",
            "settings-reading-hint" to "Text, page layout, page turns and screen",
            "settings-dictionaries-hint" to "Download and manage dictionaries",
            "settings-text" to "Text",
            "settings-page-layout" to "Page layout",
            "settings-page-turns" to "Page turns",
            "settings-page-screen" to "Screen",
            "settings-tap-zones" to "Tap zones",
            "settings-tap-zones-edges" to "Edges",
            "settings-tap-zones-left-handed" to "Left-handed",
            "settings-tap-zones-halves" to "Halves",
            "settings-tap-zones-swipe-only" to "Swipe only",
            "settings-tap-zones-edges-note" to "Tap the left side to go back and the right side to go forward. Tap the middle to show controls.",
            "settings-tap-zones-left-handed-note" to "Tap the right side to go back and the left side to go forward. Tap the middle to show controls.",
            "settings-tap-zones-halves-note" to "Tap the left half to go back and the right half to go forward. Tap the middle to show controls.",
            "settings-tap-zones-swipe-only-note" to "Swipe left or right to turn pages. Tap anywhere to show controls.",
            "settings-bookmark-corner" to "Tap the top-right corner to bookmark",
            "settings-volume-buttons" to "Turn pages with the volume buttons",
            "settings-page-animation" to "Page-turn animation",
            "settings-keep-screen-on" to "Keep the screen on while reading",
            "settings-rotation" to "Rotation",
            "settings-rotation-follow-phone" to "Follow phone",
            "settings-rotation-portrait" to "Portrait",
            "settings-rotation-landscape" to "Landscape",
            "settings-screen-stays-on" to "Stays on while reading",
            "settings-page-animation-hint" to "Slides the page in the reading direction.",
            "settings-reading-direction" to "Reading direction",
            "settings-direction-automatic" to "Automatic",
            "settings-direction-automatic-ltr" to "Left to right for this book",
            "settings-direction-automatic-rtl" to "Right to left for this book",
            "settings-direction-left-to-right" to "Left to right",
            "settings-direction-right-to-left" to "Right to left",
            "settings-direction-note" to "Changes page turns and progress in this book only.",
            "settings-reading-text-value" to "{ \$font } · { \$size }",
            "settings-section-page" to "Page",
            "settings-brightness" to "Brightness",
            "settings-brightness-value" to "{ \$percent }%",
            "settings-section-letters" to "Letters",
            "settings-weight" to "Weight",
            "settings-weight-value" to "{ \$weight }",
            "settings-section-lines" to "Lines",
            "settings-alignment" to "Alignment",
            "settings-alignment-book" to "As in book",
            "settings-alignment-left" to "Left",
            "settings-alignment-both-margins" to "Both margins",
            "settings-word-spacing" to "Word spacing",
            "settings-word-spacing-value" to "{ \$percent }%",
            "settings-hyphenation" to "Hyphenation",
            "settings-hyphenation-hint" to "Splits long words at the end of a line.",
            "settings-section-paragraphs" to "Paragraphs",
            "settings-paragraph-style" to "Paragraph style",
            "settings-paragraphs-book" to "As in book",
            "settings-paragraphs-indent" to "Indent",
            "settings-paragraphs-space-between" to "Space between",
            "settings-paragraphs-both" to "Both",
            "settings-paragraph-spacing" to "Space between paragraphs",
            "settings-paragraph-spacing-value" to "{ \$percent }%",
            "settings-section-book-formatting" to "The book’s own formatting",
            "settings-book-styles" to "Use book styles",
            "settings-book-styles-hint" to "Headings, alignment and spacing chosen by the publisher.",
            "settings-book-margins" to "Use book margins",
            "settings-book-margins-hint" to "Some books add page margins to yours.",
            "settings-book-margins-disabled" to "Needs book styles.",
            "settings-reset-reading" to "Reset reading settings",
            "settings-reset-reading-hint" to "Choices you made for one book stay.",
            "settings-words-brightness" to "light, dim, dimmer, screen, night",
            "settings-words-weight" to "bold, thickness, font weight, light",
            "settings-words-alignment" to "justify, ragged, align, left, margins",
            "settings-words-word-spacing" to "gaps, words, spacing, spread",
            "settings-words-hyphenation" to "hyphens, break words, split, syllables",
            "settings-words-paragraphs" to "indent, paragraphs, spacing, layout",
            "settings-words-paragraph-spacing" to "paragraph spacing, gap, distance, space between",
            "settings-words-book-styles" to "css, publisher, formatting, headings, publisher styles",
            "settings-words-book-margins" to "css, publisher, borders, margins, page margins",
            "settings-words-reset-reading" to "defaults, restore, reset, original",
            "settings-section-margins" to "Margins",
            "settings-text-note" to "These settings apply to every book except PDFs and comics.",
            "settings-layout-note" to "PDFs and comics have their own margins.",
            "dictionaries-page-title" to "Dictionaries and translation",
            "reader-settings-size" to "Text size",
            "reader-settings-size-value" to "{ \$size } pt",
            "reader-settings-theme" to "Paper",
            "settings-paper-when-light" to "When the app is light",
            "settings-paper-when-dark" to "When the app is dark",
            "reader-theme-light" to "Light",
            "reader-theme-sepia" to "Sepia",
            "reader-theme-dark" to "Dark",
            "reader-theme-black" to "Black",
            "reader-theme-github-dark" to "GitHub Dark",
            "reader-settings-font" to "Typeface",
            "reader-settings-line-spacing" to "Line spacing",
            "reader-settings-line-spacing-value" to "{ \$percent }%",
            "reader-settings-publisher-font" to "Publisher font",
            "settings-words-reading" to "book, text, layout, font, paper, spacing, reading, screen, rotation, orientation, volume, buttons, wake, sleep",
            "settings-words-dictionaries" to
                "lookup, dictionary, dictionaries, definitions, language, " +
                "translation, target language, google, deepl, api key",
            "settings-words-text" to "font, size, spacing, typography, book styles",
            "settings-reading-theme" to "Reading theme",
            "settings-app-theme" to "App theme",
            "settings-words-reading-theme" to "paper, background, colors, theme, dark, night",
            "settings-words-layout" to "margins, header, footer, page layout, spacing",
            "settings-words-page-turns" to "page turns, tap, swipe, gestures, touch, direction",
            "settings-words-tap-zones" to "standard, touch, turn pages, left-handed, halves, swipe, gestures",
            "settings-words-bookmark-corner" to "corner, ribbon, save page, remove bookmark",
            "settings-words-volume-buttons" to "keys, buttons, page up, page down, keyboard",
            "settings-words-page-animation" to "motion, slide, transition, animate",
            "settings-words-screen" to "display, wake, sleep, rotation, orientation, portrait, landscape",
            "settings-words-keep-screen-on" to "awake, sleep, timeout, display",
            "settings-words-rotation" to "orientation, lock, portrait, landscape, rotate",
            "settings-words-reading-direction" to "direction, right to left, left to right, rtl, arabic, book",
            "settings-words-size" to "font size, bigger, smaller, text",
            "settings-words-paper" to "background, color, theme, paper, dark, night",
            "settings-words-typeface" to "font, typeface, serif, sans, letters",
            "settings-words-line-spacing" to "leading, line height, spacing, lines",
            "settings-layout-field-nothing" to "Nothing",
            "settings-layout-field-title" to "Title",
            "settings-layout-field-author" to "Author",
            "settings-layout-field-chapter" to "Chapter",
            "settings-layout-field-page" to "Page",
            "settings-layout-field-page-total" to "Page and total",
            "settings-layout-field-pages-left" to "Pages left in chapter",
            "settings-layout-field-chapter-time" to "Chapter time",
            "settings-layout-field-book-time" to "Book time",
            "settings-layout-field-percentage" to "Percentage",
            "settings-layout-field-clock" to "Clock",
            "settings-layout-field-battery" to "Battery",
            "settings-section-header-footer" to "Header and footer",
            "settings-section-progress" to "Progress",
            "settings-section-pages" to "Pages",
            "settings-layout-header" to "Header",
            "settings-layout-footer-left" to "Footer left",
            "settings-layout-footer-right" to "Footer right",
            "settings-layout-fields-note" to "While reading, tap a footer item to change it. Hold it to open this page.",
            "settings-layout-progress-bar" to "Progress bar",
            "settings-layout-progress-off" to "Off",
            "settings-layout-progress-continuous" to "Continuous",
            "settings-layout-progress-chapters" to "Chapters",
            "settings-layout-progress-scope" to "Show progress in",
            "settings-layout-scope-book" to "Book",
            "settings-layout-scope-chapter" to "Chapter",
            "settings-layout-marks-note" to "Chapter marks appear on the whole book bar.",
            "settings-layout-notes-progress" to "Leave notes out of progress",
            "settings-layout-notes-progress-hint" to "Used until you choose for a book in its Contents.",
            "settings-words-layout-notes-progress" to "endnotes, footnotes, percentage",
            "settings-layout-skip-hidden" to "Skip left-out sections",
            "settings-layout-skip-hidden-hint" to "Page turns jump over sections left out of progress.",
            "settings-words-layout-skip-hidden" to "hidden, notes, endnotes, sections, skip",
            "settings-layout-page-numbers" to "Page numbers",
            "settings-layout-page-numbers-screen" to "Screen pages",
            "settings-layout-page-numbers-book" to "Book pages",
            "settings-layout-page-numbers-note" to "Book pages are the publisher’s numbers when a book has them.",
            "settings-layout-two-pages" to "Two pages in landscape",
            "settings-layout-two-pages-hint" to "Text books show two pages side by side when there is room. Right-to-left books and PDFs stay single.",
            "settings-layout-margin-sides" to "Sides",
            "settings-layout-margin-top" to "Top",
            "settings-layout-margin-bottom" to "Bottom",
            "settings-layout-margin-value" to "{ \$mm } mm",
            "settings-words-layout-margin-sides" to "margins, page width, borders, edges, left, right, narrow, wide",
            "settings-words-layout-margin-top" to "margins, space at the top, borders, edges, header",
            "settings-words-layout-margin-bottom" to "margins, space at the bottom, borders, edges, footer",
            "settings-layout-no-footer" to "No footer items",
            "settings-words-layout-header" to "header, top, running title, title",
            "settings-words-layout-footer-left" to "footer, bottom, left, chapter, clock, battery, page, time left, percentage",
            "settings-words-layout-footer-right" to "footer, bottom, right, chapter, clock, battery, page, time left, percentage",
            "settings-words-layout-progress-bar" to "progress bar, line, chapter marks",
            "settings-words-layout-progress-scope" to "progress bar, whole book, chapter",
            "settings-words-layout-page-numbers" to "page numbers, publisher, generated, screen pages, book pages",
            "settings-words-layout-two-pages" to "spread, gutter, side by side, tablet, wide, two pages, landscape",
            "settings-switch-on" to "On",
            "settings-switch-off" to "Off",
            "settings-appearance" to "Appearance",
            "settings-theme" to "Theme",
            "settings-theme-modern" to "Modern",
            "settings-theme-warm" to "Warm and literary",
            "settings-theme-github" to "GitHub",
            "settings-mode" to "Light or dark",
            "settings-mode-light" to "Light",
            "settings-mode-dark" to "Dark",
            "settings-mode-black" to "Black",
            "settings-mode-system" to "System",
            "settings-animations" to "Animations",
            "settings-animations-follow-phone" to "Follow phone",
            "settings-animations-off" to "Off",
            "settings-words-animations" to "motion, movement, transitions, effects, reduce motion, remove animations",
            "settings-language" to "Language",
            "settings-language-follow" to "Follow phone",
            "settings-language-unsupported" to "Verso isn’t available in { \$name }. Using English.",
            "settings-language-note" to "Changes Verso’s menus and messages.",
            "settings-words-appearance" to "interface, colors, appearance, theme, dark, night, language",
            "settings-words-app-theme" to "style, colors, look, modern, warm",
            "settings-words-mode" to "night, day, oled, dark mode, light, dark, black, follow system",
            "settings-words-language" to "interface, menus, phone, translation, english, spanish, russian",
            "settings-advanced" to "Advanced",
            "settings-advanced-hint" to "Experimental hardware options",
            "settings-words-advanced" to "advanced, experimental, hardware, audio, offload, dsp, battery",
            "settings-advanced-audio-offload" to "Hardware audio offload",
            "settings-advanced-audio-offload-hint" to "Lets the phone’s audio chip decode audiobooks while the screen is off to save battery (when skip silence, volume boost and the sleep timer are off). Some phones advertise offload but go silent, stutter or lose your place; turn this off if playback misbehaves.",
            "settings-words-audio-offload" to "offload, dsp, hardware, battery, screen off, audio, playback, silent, experimental",
            "settings-help-about" to "Help and About",
            "settings-help-about-hint" to "User guide, version, feedback, crash reports, licenses and credits",
            "settings-feedback" to "Send feedback",
            "settings-words-feedback" to "feedback, contact, problem, bug",
            "settings-crash-reports" to "Send crash reports",
            "settings-words-crash-reports" to "crash, report, privacy",
            "settings-words-help-about" to "version, support, credits, licenses, guide, help, about",
            "settings-guide" to "User guide",
            "settings-guide-hint" to "How to read and find your way around Verso.",
            "settings-words-guide" to "manual, help, instructions, guide",
            "settings-version" to "Version",
            "settings-words-version" to "build, release, update, version",
            "settings-license" to "License",
            "settings-words-license" to "licenses, open source, agpl, fonts, icons, license",
            "settings-credits" to "Credits",
            "settings-words-credits" to "fonts, lora, dm sans, literata, lucide, credits",
            "settings-license-source" to "Source code",
            "settings-words-source" to "source code, agpl, github, repository, license",
            "settings-home-library" to "Home and Library",
            "settings-home-library-hint" to "Statistics, daily goal, covers and files",
            "settings-words-home-library" to "statistics, daily goal, covers, files, folders, books, storage, library",
            "discovery-title" to "Files and discovery",
            "settings-words-files-discovery" to "import, scan, add books, folder, storage, files, discovery, skipped, unlink, reconnect, originals, copies",
            "storyteller-title" to "Storyteller",
            "storyteller-not-set" to "Not set",
            "storyteller-connected" to "Connected",
            "storyteller-auth-mode" to "Sign-in method",
            "storyteller-auth-token" to "API token",
            "storyteller-auth-password" to "Username and password",
            "storyteller-address" to "Server address",
            "storyteller-token" to "API token",
            "storyteller-sign-in" to "Sign in",
            "storyteller-sync-label" to "Sync reading and listening position",
            "settings-words-storyteller" to "storyteller, server, readaloud, audiobook, sync, library, token, self-hosted",
            "settings-words-storyteller-auth" to "login, sign in, token, api token, password, username, sso, oidc",
            "settings-words-storyteller-address" to "server, url, address, host, storyteller",
            "settings-words-storyteller-token" to "api token, key, secret, credentials, full access",
            "settings-words-storyteller-sync" to "position, place, progress, sync, storyteller",
            "settings-words-storyteller-sign-out" to "account, login, log out, disconnect, remove",
            "settings-words-storyteller-test" to "check, login, connect, test, storyteller",
            "discovery-finding" to "Finding books · { \$count } found",
            "discovery-add-folder" to "Add a folder",
            "discovery-rescan" to "Scan folders again",
            "discovery-stop" to "Stop discovery",
            "discovery-words-add-folder" to "add, folder, choose, storage, import, link, scan",
            "discovery-words-rescan" to "rescan, scan, refresh, update, find books, folder",
            "discovery-words-stop" to "stop, cancel, discovery, scan",
            "discovery-section-folders" to "Folders",
            "discovery-section-books" to "Books",
            "discovery-no-folders" to "No folders added yet.",
            "discovery-folder-actions" to "Folder actions",
            "discovery-folder-reconnect" to "Reconnect",
            "discovery-folder-unlink" to "Unlink folder…",
            "discovery-folder-unnamed" to "Chosen folder",
            "discovery-folder-not-scanned" to "Not scanned yet",
            "discovery-folder-waiting" to "Waiting to scan",
            "discovery-folder-listing" to "Checking files… { \$count }",
            "discovery-folder-stopped" to "Stopped",
            "discovery-folder-done" to "Ready",
            "discovery-folder-access" to "Needs reconnecting",
            "discovery-folder-missing" to "Folder not found",
            "discovery-folder-unavailable" to "Couldn't read this folder",
            "discovery-folder-timed-out" to "Took too long to answer",
            "discovery-folder-loading" to "Still loading",
            "discovery-folder-partial" to "Some folders couldn't be read",
            "discovery-folder-not-saved" to "Couldn't save the scan",
            "discovery-words-folder" to "folder, unlink, reconnect, original, storage, link",
            "discovery-skipped-title" to "Skipped files",
            "discovery-skipped-none" to "No files were skipped.",
            "discovery-skipped-more" to "Showing the first { \$shown } of { \$total } skipped files.",
            "discovery-words-skipped" to "skipped, failed, refused, errors, files, discovery",
            "discovery-scan-error" to "Verso couldn't save the scan results.",
            "discovery-originals" to "Originals in folders",
            "discovery-originals-file-actions" to "Verso reads books in the folders you chose. Moving or deleting an original changes the files in those folders.",
            "discovery-copies" to "Copies in Verso",
            "discovery-copies-hint" to "Books you opened from another app or picked as single files. Verso keeps its own copy of each.",
            "discovery-words-originals" to "original, linked, folder, in place, file",
            "discovery-words-copies" to "copy, copies, managed, imported, library, saved",
            "discovery-unlink-title" to "Unlink folder?",
            "discovery-unlink-body" to "“{ \$name }” leaves your library.",
            "discovery-unlink-confirm" to "Unlink",
            "discovery-unlink-failed" to "Couldn't unlink that folder. Try again.",
            "home-discovery-error" to "Couldn't finish discovery",
            "discovery-unnamed-file" to "Unnamed file",
            "stats-daily-goal" to "Daily goal",
            "settings-words-daily-goal" to "target, streak, time, pages, minutes, reading, goal",
            "stats-goal-off" to "Off",
            "stats-duration-min" to "{ \$minutes } min",
            "stats-duration-hours" to "{ \$hours } h",
            "stats-duration-hours-min" to "{ \$hours } h { \$minutes } min",
        )

        override val code: String = "en"
        override val name: String = "English"
        override fun t(id: String): String = messages[id] ?: id
        override fun fmt(id: String, args: Map<String, String>): String {
            var text = t(id)
            for ((key, value) in args) {
                text = text.replace("{ \$" + key + " }", value)
                text = text.replace("\$" + key, value)
            }
            return text
        }
        override fun count(id: String, count: Long): String {
            val plural = when (id) {
                "discovery-books" -> "1 book" to "{ \$count } books"
                "discovery-skipped-count" -> "One file" to "{ \$count } files"
                "stats-pages" -> "1 page" to "{ \$count } pages"
                else -> return t(id).replace("\$count", count.toString())
            }
            val text = if (count == 1L) plural.first else plural.second
            return text.replace("{ \$count }", count.toString()).replace("\$count", count.toString())
        }
    }

    @Test
    fun searchableEntriesFollowShownRowsAndLocalizeNamesValuesAndWords() {
        val core = FakeVersoCore()
        val settings = core.settings.phoneSettings
        val entries = settingsSearchEntries(
            TestStrings(), settings, fonts = listOf(BookFont("Literata"), BookFont("Noto Serif")), version = "0.6.2",
            limits = core.settings.textLimits,
        )
        assertEquals(
            listOf(
                "reading|", "text|", "text|text-size", "text|brightness",
                "typeface|", "text|weight", "text|alignment", "text|line-spacing", "text|word-spacing",
                "text|hyphenation", "text|paragraph-style", "text|paragraph-spacing", "text|book-styles",
                "text|book-margins",
                "reading-theme|", "reading-theme|paper", "reading-theme|paper-dark", "layout|",
                "layout|field-header", "layout|field-left", "layout|field-right",
                "layout|progress-bar", "layout|progress-scope", "layout|notes-progress", "layout|skip-hidden",
                "layout|page-numbers",
                "layout|two-pages",
                "layout|margin-sides", "layout|margin-top", "layout|margin-bottom",
                "turns|", "turns|tap-zones", "turns|bookmark-corner", "turns|volume-buttons", "turns|page-animation",
                "highlights|", "highlights|highlight-color", "highlights|highlight-style",
                "screen|", "screen|keep-screen-on", "screen|rotation",
                "fixed-defaults|", "fixed-defaults|fixed-fit", "fixed-defaults|fixed-layout",
                "fixed-defaults|fixed-trim",
                "fixed-defaults|fixed-contrast", "fixed-defaults|fixed-invert", "fixed-defaults|fixed-reset",
                "reading|reset-reading",
                "appearance|", "appearance|mode", "appearance|theme", "appearance|animations",
                "language|", "language|app-language",
                "audio|", "audio|playback-speed", "audio|skip-silence", "audio|volume-boost", "audio|auto-rewind",
                "audio|skip-back", "audio|skip-forward", "audio|shake-extend", "audio|player-cover-color",
                "audio|readaloud-highlight", "audio|readaloud-color", "audio|readaloud-motion", "audio|readaloud-motion-time",
                "audio|readaloud-double-tap",
                "home-library|", "home-library|show-reading-stats", "home-library|daily-goal",
                "home-library|count-listening", "home-library|collection-previews", "home-library|stretch-covers",
                "home-library|series-badges", "home-library|format-badges", "storage|",
                "storage|discovery-add-folder",
                "storage|discovery-originals", "storage|discovery-copies",
                "dictionaries|", "sync|", "sync-server|", "sync-server|sync-service",
                "storyteller|",
                "advanced|", "advanced|audio-offload",
                "about|", "guide|", "about|version", "feedback|", "about|crash-reports", "license|", "license|source",
                "credits|", "credits|source",
            ),
            entries.map { it.key },
        )

        val size = entries.first { it.key == "text|text-size" }
        assertEquals("Text size", size.name)
        assertEquals("7 pt", size.value)
        assertEquals("Reading › Text · 7 pt", size.subtitle)
        val paper = entries.first { it.key == "reading-theme|paper" }
        assertEquals("When the app is light", paper.name)
        assertEquals("Light", paper.value)
        assertTrue(paper.keywords.contains("Dark"), "choice names are searchable")
        assertTrue(paper.keywords.any { it.contains("night") }, "the words message is resolved")
        val paperDark = entries.first { it.key == "reading-theme|paper-dark" }
        assertEquals("When the app is dark", paperDark.name)
        assertEquals("GitHub Dark", paperDark.value)
        assertEquals("Literata · 7", entries.first { it.key == "text|" }.value)
        assertEquals("Reading · Literata · 7", entries.first { it.key == "text|" }.subtitle)
        assertEquals("3 mm", entries.first { it.key == "layout|margin-sides" }.value)
        val margins = searchSettings(entries, "margins").map { it.key }
        assertTrue(margins.containsAll(listOf("layout|margin-sides", "layout|margin-top", "layout|margin-bottom")))
        assertEquals("layout|margin-sides", searchSettings(entries, "page width").first().key)
        assertEquals("layout|margin-top", searchSettings(entries, "space at the top").first().key)
        assertEquals("Nothing", entries.first { it.key == "layout|field-header" }.value)
        assertEquals("Chapter", entries.first { it.key == "layout|field-left" }.value)
        assertEquals("Chapter time", entries.first { it.key == "layout|field-right" }.value)
        assertEquals("Continuous", entries.first { it.key == "layout|progress-bar" }.value)
        assertEquals("Book", entries.first { it.key == "layout|progress-scope" }.value)
        assertEquals("Book pages", entries.first { it.key == "layout|page-numbers" }.value)
        assertEquals("On", entries.first { it.key == "layout|notes-progress" }.value)
        assertEquals("Off", entries.first { it.key == "layout|skip-hidden" }.value)
        assertTrue(
            "layout|notes-progress" in searchSettings(entries, "endnotes").map { it.key },
            "the marked-notes switch is searchable by its words",
        )
        assertTrue("layout|skip-hidden" in searchSettings(entries, "skip").map { it.key })
        assertEquals(SettingsTarget.Dictionaries, entries.first { it.key == "dictionaries|" }.target)
        assertEquals("Dictionaries and translation", entries.first { it.key == "dictionaries|" }.name)
        assertEquals(SettingIcon.BookOpen, entries.first { it.key == "text|text-size" }.icon)
        assertEquals(SettingIcon.BookA, entries.first { it.key == "dictionaries|" }.icon)
        assertEquals(SettingIcon.Palette, entries.first { it.key == "appearance|" }.icon)
        assertEquals("Follow phone · English", entries.first { it.key == "language|" }.value)
        assertEquals("0.6.2", entries.first { it.key == "about|version" }.value)

        // Switch rows carry a model and search value; the Home statistics switch starts on.
        assertEquals("On", SettingSwitch("toggle", SettingText.Raw("Test"), checked = true).searchValue(TestStrings()))
        assertEquals("Off", SettingSwitch("toggle", SettingText.Raw("Test"), checked = false).searchValue(TestStrings()))
        // A value between the choices reads as itself.
        val between = SettingChoice("motion", SettingText.Raw("Test"), emptyList(), "330", unmatched = SettingText.Raw("330 ms"))
        assertEquals("330 ms", between.searchValue(TestStrings()))
        assertEquals("On", entries.first { it.key == "home-library|show-reading-stats" }.value)
        assertTrue("home-library|show-reading-stats" in searchSettings(entries, "reading").map { it.key })

        // Data pages built from settings are empty while settings load; pages with static rows stay.
        val loading = settingsSearchEntries(TestStrings(), settings = null)
        assertEquals(
            listOf(
                "reading|", "appearance|", "audio|", "home-library|", "home-library|show-reading-stats",
                "home-library|daily-goal",
                "home-library|count-listening", "home-library|collection-previews", "home-library|stretch-covers", "home-library|series-badges",
                "home-library|format-badges",
                "storage|", "storage|discovery-add-folder", "storage|discovery-originals",
                "storage|discovery-copies",
                "dictionaries|", "sync|", "sync-server|", "sync-server|sync-service",
                "storyteller|",
                "advanced|",
                "about|", "guide|", "about|version", "feedback|",
                "license|", "license|source", "credits|", "credits|source",
            ),
            loading.map { it.key },
        )
        assertTrue(searchSettings(loading, "size").isEmpty())
        assertEquals("about|crash-reports", searchSettings(entries, "crash").first().key)

        // Storyteller settings entries are searchable both signed out and signed in.
        val storytellerSignedOut = settingsSearchEntries(
            TestStrings(), settings, limits = core.settings.textLimits,
            storyteller = StorytellerPageData(setup = StorytellerSetup()),
        )
        assertTrue("storyteller|" in searchSettings(storytellerSignedOut, "storyteller").map { it.key })
        assertTrue("storyteller|storyteller-auth-mode" in searchSettings(storytellerSignedOut, "api token").map { it.key })
        val storytellerSignedIn = settingsSearchEntries(
            TestStrings(), settings, limits = core.settings.textLimits,
            storyteller = StorytellerPageData(
                setup = StorytellerSetup(address = "https://st.example", signedIn = true, syncEnabled = true),
            ),
        )
        assertTrue("storyteller|storyteller-sync-on" in searchSettings(storytellerSignedIn, "storyteller").map { it.key })
        assertTrue("storyteller|storyteller-sign-out" in searchSettings(storytellerSignedIn, "disconnect").map { it.key })
    }

    @Test
    fun filesAndDiscoveryRowsAndFolderStatesAreSearchable() {
        val folder = LinkedFolder(
            uri = "content://books/tree/a", authority = "books", label = "Novels",
        )
        val scan = LinkedScan(
            folders = listOf(
                LinkedFolderScan(
                    folder = folder,
                    step = LinkedStep.Done,
                    problem = LinkedProblem.Access,
                ),
            ),
            failed = 2,
            failures = listOf(
                LinkedFailure("books", "bad", "bad.epub", ImportError.InvalidBook("zip")),
            ),
        )
        val discovery = DiscoverySettings(
            folders = listOf(folder), scan = scan, bookCount = 3, linkedBooks = 2, managedBooks = 1,
        )
        val core = FakeVersoCore()
        val entries = settingsSearchEntries(
            TestStrings(), core.settings.phoneSettings, discovery = discovery, limits = core.settings.textLimits,
        )
        val keys = entries.map { it.key }
        assertTrue("storage|discovery-folder:content://books/tree/a" in keys)
        assertTrue("skipped|" in keys)
        assertEquals("Needs reconnecting", entries.first { it.key.endsWith("discovery-folder:content://books/tree/a") }.value)
        assertEquals("2 files", entries.first { it.key == "skipped|" }.value)
        assertEquals("2 books", entries.first { it.key == "storage|discovery-originals" }.value)
        assertEquals("1 book", entries.first { it.key == "storage|discovery-copies" }.value)
        assertTrue("skipped|" in searchSettings(entries, "skipped").map { it.key })
        assertTrue("storage|discovery-folder:content://books/tree/a" in searchSettings(entries, "unlink").map { it.key })
        assertTrue("storage|discovery-originals" in searchSettings(entries, "original").map { it.key })
    }

    @Test
    fun readingDirectionRowsAppearOnlyWhenOpenedFromReader() {
        val core = FakeVersoCore()
        val settings = core.settings.phoneSettings
        val app = settingsSearchEntries(
            TestStrings(), settings, origin = SettingsOrigin(), limits = core.settings.textLimits,
        )
        val reader = settingsSearchEntries(
            TestStrings(),
            settings,
            origin = SettingsOrigin(fromReader = true, fixedPage = true),
            limits = core.settings.textLimits,
        )
        assertTrue("turns|" in app.map { it.key }, "Page turns is reachable from the app too")
        assertTrue(app.none { it.key.startsWith("reading-direction|") })
        assertEquals(
            listOf("reading-direction|", "reading-direction|reading-direction"),
            reader.map { it.key }.filter { it.startsWith("reading-direction|") },
        )
        assertEquals("Automatic · Left to right", reader.first { it.key == "reading-direction|" }.value)

        val automaticRtl = settingsSearchEntries(
            TestStrings(),
            settings,
            origin = SettingsOrigin(fromReader = true, automaticRtl = true),
            limits = core.settings.textLimits,
        )
        assertEquals("Automatic · Right to left", automaticRtl.first { it.key == "reading-direction|" }.value)
        val chosen = settingsSearchEntries(
            TestStrings(),
            settings,
            origin = SettingsOrigin(fromReader = true, readingDirection = ReadingDirection.RightToLeft),
            limits = core.settings.textLimits,
        )
        assertEquals("Right to left", chosen.first { it.key == "reading-direction|" }.value)
        assertTrue("turns|tap-zones" in searchSettings(reader, "tap zones").map { it.key })
        assertTrue("turns|" in searchSettings(reader, "swipe").map { it.key })
    }

    @Test
    fun foldingIgnoresCaseAccentsAndMatchesWholeHyphenatedWords() {
        assertEquals("cafe strasse aesir lodz елка istanbul oeuvre naive", searchFold("Café Straße Æsir Łódź Ёлка İstanbul Œuvre naïve"))
        assertEquals("e", searchFold("e\u0301"))
        assertEquals(listOf("cafe", "au", "lait"), searchTokens("Café au lait!"))
        assertEquals(listOf("lineheight", "line", "height"), searchWords("line-height"))
        assertEquals(listOf("line", "height"), searchWords("line height"))
    }

    @Test
    fun matchingRanksNameStartsBeforeKeywordMatchesAndFindsOptions() {
        val core = FakeVersoCore()
        val settings = core.settings.phoneSettings
        val entries = settingsSearchEntries(
            TestStrings(),
            settings,
            fonts = listOf(BookFont("Literata"), BookFont("Noto Serif")),
            limits = core.settings.textLimits,
        )

        val text = searchSettings(entries, "TEXT").map { it.key }
        assertEquals(listOf("text|", "text|text-size"), text.take(2))
        assertTrue("reading|" in text, "a keyword match comes after name matches")

        assertEquals(listOf("typeface|"), searchSettings(entries, "typ").take(1).map { it.key })
        assertTrue(searchSettings(entries, "night").any { it.key == "reading-theme|paper" })
        assertEquals(
            setOf("reading-theme|paper-dark", "appearance|mode"),
            searchSettings(entries, "dark").take(2).map { it.key }.toSet(),
            "name matches rank before keywords",
        )
        assertEquals("reading-theme|", searchSettings(entries, "reading theme").first().key)
        assertTrue(searchSettings(entries, "paper").any { it.key == "reading-theme|" })
        assertEquals("typeface|", searchSettings(entries, "noto").first().key)
        assertEquals("appearance|theme", searchSettings(entries, "warm").first().key)
        val lang = searchSettings(entries, "Spanish").map { it.key }
        assertTrue("language|app-language" in lang)
        assertEquals("guide|", searchSettings(entries, "instructions").first().key)
        assertTrue(searchSettings(entries, "rotation").any { it.key == "screen|rotation" })
        assertTrue(searchSettings(entries, "keys").any { it.key == "turns|volume-buttons" })
        assertTrue(searchSettings(entries, "awake").any { it.key == "screen|keep-screen-on" })
        assertTrue("about|version" in searchSettings(entries, "version").map { it.key })
        assertTrue("license|source" in searchSettings(entries, "github").map { it.key })
        assertTrue("credits|" in searchSettings(entries, "credits").map { it.key })
        assertTrue(
            "dictionaries|" in searchSettings(entries, "translation").map { it.key },
            "the dictionaries page is found by its translation words",
        )
        assertTrue("dictionaries|" in searchSettings(entries, "target language").map { it.key })
        assertTrue("dictionaries|" in searchSettings(entries, "deepl").map { it.key })
        assertTrue("dictionaries|" in searchSettings(entries, "api key").map { it.key })

        val custom = listOf(
            SettingsSearchEntry(
                target = SettingsTarget.Page(SettingsPage.Text), rowId = "cafe",
                name = "Café", keywords = listOf("naïve crème"),
            ),
            SettingsSearchEntry(
                target = SettingsTarget.Page(SettingsPage.Text), rowId = "plain",
                name = "Plain", keywords = listOf("cafe"),
            ),
        )
        assertEquals(
            listOf("cafe", "plain"),
            searchSettings(custom, "CAFÉ").map { it.rowId },
        )
        assertEquals(listOf("cafe"), searchSettings(custom, "naive").map { it.rowId })
    }

    @Test
    fun emptyQueryShowsOnlyExistingPopularChoicesAndUnknownQueriesHaveNoResults() {
        val core = FakeVersoCore()
        val entries = settingsSearchEntries(TestStrings(), core.settings.phoneSettings, limits = core.settings.textLimits)
        assertEquals(
            listOf("text|text-size", "appearance|mode", "turns|tap-zones", "home-library|daily-goal", "sync|"),
            popularSettings(entries).map { it.key },
        )
        assertTrue(searchSettings(entries, "").isEmpty())
        assertTrue(searchSettings(entries, "   ").isEmpty())
        assertTrue(searchSettings(entries, "!!!").isEmpty())
        assertTrue(searchSettings(entries, "xyz").isEmpty())
        assertEquals("text|text-size", searchSettings(entries, "size").first().key)
    }

    @Test
    fun highlightMarksTheLongestTokenPrefixOfEachWord() {
        val parts = searchHighlight("Text size", searchTokens("te si"))
        assertEquals(
            listOf("Te" to true, "xt" to false, " " to false, "si" to true, "ze" to false),
            parts.map { it.text to it.matched },
        )
        assertEquals(
            listOf("Pap" to true, "er" to false),
            searchHighlight("Paper", listOf("pa", "pap")).map { it.text to it.matched },
        )
        assertEquals(
            listOf("Caf" to true, "é" to false),
            searchHighlight("Café", searchTokens("caf")).map { it.text to it.matched },
        )
    }

    @Test
    fun resultsShowLiveValuesAfterAChange() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = SettingsViewModel(core)
        viewModel.openRoot()
        advanceUntilIdle()
        fun valueOf(query: String, key: String, goal: StatsGoal? = null): String {
            val entries = settingsSearchEntries(
                TestStrings(),
                viewModel.settings.value,
                viewModel.fonts.value,
                limits = core.settings.textLimits,
                goal = goal,
            )
            return searchSettings(entries, query).first { it.key == key }.value
        }
        assertEquals("7 pt", valueOf("size", "text|text-size"))
        assertEquals("Light", valueOf("paper", "reading-theme|paper"))

        viewModel.onRange(SettingIds.TextSize, 21)
        viewModel.onChoice(SettingIds.Paper, "dark")
        advanceUntilIdle()
        assertEquals("10.5 pt", valueOf("size", "text|text-size"))
        assertEquals("Dark", valueOf("paper", "reading-theme|paper"))

        // The Daily goal row shows the saved goal as it stands, with no reopen.
        assertEquals("Off", valueOf("goal", "home-library|daily-goal", goal = StatsGoal(StatsGoalKind.Time, 0, 0)))
        assertEquals(
            "30 min",
            valueOf("goal", "home-library|daily-goal", goal = StatsGoal(StatsGoalKind.Time, 30, 0)),
        )
        assertEquals(
            "1 h 30 min",
            valueOf("goal", "home-library|daily-goal", goal = StatsGoal(StatsGoalKind.Time, 90, 0)),
        )
        assertEquals(
            "50 pages",
            valueOf("goal", "home-library|daily-goal", goal = StatsGoal(StatsGoalKind.Pages, 30, 50)),
        )

        val offloadEntries = settingsSearchEntries(
            TestStrings(),
            viewModel.settings.value,
            viewModel.fonts.value,
            limits = core.settings.textLimits,
        )
        val offloadHit = searchSettings(offloadEntries, "offload").first { it.rowId == SettingIds.AudioOffload }
        assertEquals(SettingsTarget.Page(SettingsPage.Advanced), offloadHit.target)
        viewModel.onToggle(SettingIds.AudioOffload, true)
        advanceUntilIdle()
        assertTrue(viewModel.settings.value?.audioOffload == true)
    }

    @Test
    fun aSwitchGreyedOutOnItsPageIsGreyedOutInSearch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(
            typography = core.settings.phoneSettings.typography.copy(bookStyles = false),
        )
        val viewModel = SettingsViewModel(core)
        viewModel.openRoot()
        advanceUntilIdle()
        val entries = settingsSearchEntries(TestStrings(), viewModel.settings.value, limits = core.settings.textLimits)
        assertFalse(searchSettings(entries, "book margins").first { it.rowId == SettingIds.BookMargins }.enabled)
    }
}
