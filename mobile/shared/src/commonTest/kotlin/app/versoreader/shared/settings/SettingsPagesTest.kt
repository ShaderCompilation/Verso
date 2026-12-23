package app.versoreader.shared.settings

import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.FixedCrop
import app.versoreader.shared.core.FixedFit
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightMark
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.LinkedFailure
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedFolderScan
import app.versoreader.shared.core.LinkedProblem
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.LinkedStep
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.SettingLimits
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.next
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SettingsPagesTest {
    @Test
    fun themeAndPaletteChoicesListEveryVariantAndIgnoreUnknownValues() {
        val core = FakeVersoCore()
        val settings = core.settings.phoneSettings
        val text = settingsPage(SettingsPage.ReadingTheme, settings)
        val paper = text.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.Paper }
        assertEquals(Theme.entries.map { it.settingValue() }, paper.options.map { it.value })
        assertEquals(Theme.entries.map { it.nameKey() }, paper.options.map { (it.name as SettingText.Key).id })
        val paperDark = text.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.PaperDark }
        assertEquals(Theme.entries.map { it.settingValue() }, paperDark.options.map { it.value })

        val appearance = settingsPage(SettingsPage.Appearance, settings)
        assertEquals(listOf(SettingIds.AppMode, SettingsPage.ReadingTheme.id), appearance.rows.take(2).map { it.id })
        val palette = appearance.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.AppTheme }
        assertEquals(AppearancePalette.entries.map { it.settingValue() }, palette.options.map { it.value })
        assertEquals(AppearancePalette.entries, palette.options.map { it.themeSample })
        val animations = appearance.rows.filterIsInstance<SettingChoice>().first { it.id == SettingIds.Animations }
        assertEquals(listOf("follow_phone", "off"), animations.options.map { it.value })
        assertEquals("follow_phone", animations.selected)

        for (theme in Theme.entries) assertEquals(theme, themeFromSettingValue(theme.settingValue()))
        for (palette in AppearancePalette.entries) {
            assertEquals(palette, appPaletteFromSettingValue(palette.settingValue()))
        }
        assertEquals(null, themeFromSettingValue("future_theme"))
        assertEquals(null, appPaletteFromSettingValue("future_palette"))
    }

    @Test
    fun helpPagesCarryTheRealVersionAndSourceLink() {
        val about = settingsPage(SettingsPage.HelpAndAbout, settings = null, version = "1.2.3")
        val version = about.rows.filterIsInstance<SettingInfo>().single { it.id == SettingIds.Version }
        assertEquals("1.2.3", (version.value as SettingText.Raw).value)

        for (page in listOf(SettingsPage.License, SettingsPage.Credits)) {
            val data = settingsPage(page, settings = null)
            assertTrue(data.rows.any { it is SettingParagraph }, "$page explains the license")
            val link = data.rows.filterIsInstance<SettingLink>().single()
            assertEquals(SOURCE_URL, link.url)
            assertEquals("https://github.com/ShaderCompilation/Verso", link.url)
        }
        val guide = settingsPage(SettingsPage.Guide, settings = null)
        assertTrue(guide.rows.count { it is SettingHeading } >= 3)
        assertTrue(guide.rows.count { it is SettingParagraph } >= 3)
    }

    @Test
    fun pageTurnsShowsTapZoneChoicesAndANoteForTheChosenZone() {
        val settings = FakeVersoCore().settings.phoneSettings
        val page = settingsPage(SettingsPage.Turns, settings)
        assertEquals("settings-page-turns", (page.title as SettingText.Key).id)
        val choice = page.rows.filterIsInstance<SettingChoice>().single()
        assertEquals(SettingIds.TapZones, choice.id)
        assertEquals(ChoiceLook.TapZones, choice.look)
        assertEquals(listOf("standard", "mirrored", "halves", "swipe_only"), choice.options.map { it.value })
        assertEquals(
            listOf(
                "settings-tap-zones-edges",
                "settings-tap-zones-left-handed",
                "settings-tap-zones-halves",
                "settings-tap-zones-swipe-only",
            ),
            choice.options.map { (it.name as SettingText.Key).id },
        )
        assertEquals("standard", choice.selected)
        val noteId = (page.rows.filterIsInstance<SettingNote>().single().name as SettingText.Key).id
        assertEquals("settings-tap-zones-edges-note", noteId)
        val switches = page.rows.filterIsInstance<SettingSwitch>()
        assertEquals(
            listOf(SettingIds.BookmarkCorner, SettingIds.VolumeButtons, SettingIds.PageAnimation),
            switches.map { it.id },
        )
        assertEquals(
            listOf("settings-bookmark-corner", "settings-volume-buttons", "settings-page-animation"),
            switches.map { (it.name as SettingText.Key).id },
        )
        assertEquals("settings-page-animation-hint", (switches[2].hint as SettingText.Key).id)
        assertTrue(switches[0].checked && switches[2].checked, "new users start with corner bookmark and animation on")
        assertTrue(switches[1].checked, "new users turn pages with the volume keys")

        val quiet = settingsPage(
            SettingsPage.Turns,
            settings.copy(bookmarkCorner = false, volumeButtons = false, pageAnimation = false),
        ).rows.filterIsInstance<SettingSwitch>()
        assertTrue(quiet.none { it.checked })

        for ((zone, key) in listOf(
            TapZone.Mirrored to "settings-tap-zones-left-handed-note",
            TapZone.Halves to "settings-tap-zones-halves-note",
            TapZone.SwipeOnly to "settings-tap-zones-swipe-only-note",
        )) {
            val chosen = settingsPage(SettingsPage.Turns, settings.copy(tapZones = zone))
            val selected = chosen.rows.filterIsInstance<SettingChoice>().single().selected
            assertEquals(zone.settingValue(), selected)
            assertEquals(key, (chosen.rows.filterIsInstance<SettingNote>().single().name as SettingText.Key).id)
        }
        // An older Reversed value loads as Left-handed.
        assertEquals(TapZone.Mirrored, tapZoneFromSettingValue("reversed"))
        assertEquals(TapZone.SwipeOnly, tapZoneFromSettingValue("swipe_only"))
    }

    @Test
    fun readingPageAddsTurnsAndBookDirectionRows() {
        val settings = FakeVersoCore().settings.phoneSettings.copy(tapZones = TapZone.Mirrored)
        val app = settingsPage(SettingsPage.Reading, settings)
        val appRows = app.rows.filterIsInstance<SettingPageRow>()
        assertEquals(
            listOf(
                SettingsPage.Text.id,
                SettingsPage.ReadingTheme.id,
                SettingsPage.PageLayout.id,
                SettingsPage.Turns.id,
                SettingsPage.Highlights.id,
                SettingsPage.Screen.id,
                SettingsPage.FixedDefaults.id,
            ),
            appRows.map { it.id },
        )
        val turns = appRows.first { it.id == SettingsPage.Turns.id }
        assertEquals(SettingsPage.Turns, (turns.target as SettingsTarget.Page).page)
        assertEquals(SettingIcon.ArrowRight, turns.icon)
        assertEquals("settings-tap-zones-left-handed", (turns.value as SettingText.Key).id)
        val highlights = appRows.single { it.id == SettingsPage.Highlights.id }
        assertEquals(SettingsPage.Highlights, (highlights.target as SettingsTarget.Page).page)
        assertEquals(SettingIcon.Highlighter, highlights.icon)
        assertEquals(
            listOf("reader-highlight-style-highlight", "reader-highlight-color-yellow"),
            (highlights.value as SettingText.Combine).parts.map { (it as SettingText.Key).id },
        )
        val screen = appRows.single { it.id == SettingsPage.Screen.id }
        assertEquals(SettingsPage.Screen, (screen.target as SettingsTarget.Page).page)
        assertEquals(SettingIcon.Smartphone, screen.icon)
        assertEquals("settings-page-screen", (screen.name as SettingText.Key).id)
        val screenValue = screen.value as SettingText.Combine
        assertEquals(
            listOf("settings-rotation-follow-phone", "settings-screen-stays-on"),
            screenValue.parts.map { (it as SettingText.Key).id },
        )
        assertTrue(app.rows.none { it.id == SettingIds.ReadingDirection })

        val screenWithoutWake = settingsPage(
            SettingsPage.Reading,
            settings.copy(rotation = Rotation.Landscape, keepScreenOn = false),
        ).rows.filterIsInstance<SettingPageRow>().single { it.id == SettingsPage.Screen.id }
        assertEquals("settings-rotation-landscape", (screenWithoutWake.value as SettingText.Key).id)

        val reader = settingsPage(
            SettingsPage.Reading,
            settings,
            origin = SettingsOrigin(fromReader = true, automaticRtl = true),
        ).rows.filterIsInstance<SettingPageRow>()
        val direction = reader.single { it.id == SettingIds.ReadingDirection }
        assertEquals(SettingIcon.ArrowDownUp, direction.icon)
        assertEquals(SettingsPage.ReadingDirection, (direction.target as SettingsTarget.Page).page)
        val value = direction.value as SettingText.Combine
        assertEquals(
            listOf("settings-direction-automatic", "settings-direction-right-to-left"),
            value.parts.map { (it as SettingText.Key).id },
        )
    }


    @Test
    fun highlightsPageCarriesThePreviewColorAndStyleRows() {
        val settings = FakeVersoCore().settings.phoneSettings.copy(
            highlight = HighlightMark(HighlightStyle.Underline, HighlightColor.Green),
        )
        val page = settingsPage(SettingsPage.Highlights, settings)
        assertEquals("settings-highlights", (page.title as SettingText.Key).id)
        assertEquals(
            SettingKind.Preview,
            page.rows.single { it.id == SettingIds.HighlightPreview }.kind,
        )
        val color = page.rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.HighlightColor }
        assertEquals(HighlightColor.entries.map { it.settingValue() }, color.options.map { it.value })
        assertEquals(HighlightColor.entries, color.options.map { it.swatch })
        assertEquals("green", color.selected)
        assertEquals(ChoiceLook.HighlightColors, color.look)
        val style = page.rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.HighlightStyle }
        assertEquals(HighlightStyle.entries.map { it.settingValue() }, style.options.map { it.value })
        assertEquals("underline", style.selected)
        assertEquals(
            "settings-highlight-note",
            (page.rows.filterIsInstance<SettingNote>().single().name as SettingText.Key).id,
        )
        for (entry in HighlightColor.entries) {
            assertEquals(entry, highlightColorFromSettingValue(entry.settingValue()))
        }
        for (entry in HighlightStyle.entries) {
            assertEquals(entry, highlightStyleFromSettingValue(entry.settingValue()))
        }
        assertNull(highlightColorFromSettingValue("bogus"))
        assertNull(highlightStyleFromSettingValue("bogus"))
    }

    @Test
    fun screenPageShowsKeepAwakeAndRotationChoices() {
        val settings = FakeVersoCore().settings.phoneSettings
        val page = settingsPage(SettingsPage.Screen, settings)
        assertEquals("settings-page-screen", (page.title as SettingText.Key).id)
        val toggle = page.rows.filterIsInstance<SettingSwitch>().single()
        assertEquals(SettingIds.KeepScreenOn, toggle.id)
        assertEquals("settings-keep-screen-on", (toggle.name as SettingText.Key).id)
        assertEquals("settings-words-keep-screen-on", toggle.words)
        assertTrue(toggle.checked, "new users keep the screen on while reading")
        val choice = page.rows.filterIsInstance<SettingChoice>().single()
        assertEquals(SettingIds.Rotation, choice.id)
        assertEquals("settings-rotation", (choice.name as SettingText.Key).id)
        assertEquals("settings-words-rotation", choice.words)
        assertEquals(ChoiceLook.Chips, choice.look)
        assertEquals(listOf("follow_phone", "portrait", "landscape"), choice.options.map { it.value })
        assertEquals(
            listOf(
                "settings-rotation-follow-phone",
                "settings-rotation-portrait",
                "settings-rotation-landscape",
            ),
            choice.options.map { (it.name as SettingText.Key).id },
        )
        assertEquals("follow_phone", choice.selected)
        assertTrue(settingsPage(SettingsPage.Screen, settings = null).rows.isEmpty())

        val changed = settingsPage(
            SettingsPage.Screen,
            settings.copy(rotation = Rotation.Portrait, keepScreenOn = false),
        )
        assertEquals(false, changed.rows.filterIsInstance<SettingSwitch>().single().checked)
        assertEquals("portrait", changed.rows.filterIsInstance<SettingChoice>().single().selected)
        assertEquals(Rotation.Landscape, rotationFromSettingValue("landscape"))
        assertEquals(Rotation.FollowPhone, rotationFromSettingValue("follow_phone"))
        assertEquals(null, rotationFromSettingValue("sideways"))

        // Where Android ignores the orientation, nothing offers or names it.
        val fixed = SettingsOrigin(rotates = false)
        val kept = settingsPage(SettingsPage.Screen, settings, origin = fixed).rows
        assertEquals(listOf(SettingIds.KeepScreenOn), kept.map { it.id })
        fun screenValue(keepOn: Boolean) = settingsPage(
            SettingsPage.Reading, settings.copy(keepScreenOn = keepOn), origin = fixed,
        ).rows.filterIsInstance<SettingPageRow>().single { it.id == SettingsPage.Screen.id }.value
        assertEquals("settings-screen-stays-on", (screenValue(keepOn = true) as SettingText.Key).id)
        assertEquals(null, screenValue(keepOn = false))
    }

    @Test
    fun readingDirectionPageListsAutomaticHintAndBothDirections() {
        val page = settingsPage(
            SettingsPage.ReadingDirection,
            settings = null,
            origin = SettingsOrigin(fromReader = true, readingDirection = ReadingDirection.Automatic, automaticRtl = true),
        )
        assertEquals("settings-reading-direction", (page.title as SettingText.Key).id)
        val choice = page.rows.filterIsInstance<SettingChoice>().single()
        assertEquals(ChoiceLook.List, choice.look)
        assertTrue(choice.bare)
        assertEquals("automatic", choice.selected)
        assertEquals(listOf("automatic", "ltr", "rtl"), choice.options.map { it.value })
        assertEquals(
            listOf(
                "settings-direction-automatic",
                "settings-direction-left-to-right",
                "settings-direction-right-to-left",
            ),
            choice.options.map { (it.name as SettingText.Key).id },
        )
        assertEquals(
            "settings-direction-automatic-rtl",
            (choice.options.first().hint as SettingText.Key).id,
        )
        assertEquals(
            "settings-direction-note",
            (page.rows.filterIsInstance<SettingNote>().single().name as SettingText.Key).id,
        )
        val ltr = settingsPage(
            SettingsPage.ReadingDirection,
            settings = null,
            origin = SettingsOrigin(fromReader = true, readingDirection = ReadingDirection.LeftToRight),
        )
        val ltrChoice = ltr.rows.filterIsInstance<SettingChoice>().single()
        assertEquals("ltr", ltrChoice.selected)
        assertEquals(
            "settings-direction-automatic-ltr",
            (ltrChoice.options.first().hint as SettingText.Key).id,
        )
        assertEquals(ReadingDirection.RightToLeft, readingDirectionFromSettingValue("rtl"))
    }

    @Test
    fun homeAndLibraryShowsTheHomeStatisticsSwitchUnderStatistics() {
        val settings = FakeVersoCore().settings.phoneSettings.copy(showReadingStats = false)
        val page = settingsPage(SettingsPage.HomeAndLibrary, settings = settings)
        val heading = page.rows.filterIsInstance<SettingHeading>().first()
        assertEquals("settings-home-statistics", (heading.name as SettingText.Key).id)
        val toggle = page.rows.filterIsInstance<SettingSwitch>().first { it.id == SettingIds.ShowReadingStats }
        assertEquals(false, toggle.checked)
        assertEquals(SettingIcon.Chart, toggle.icon)
        assertEquals("settings-show-reading-stats", (toggle.name as SettingText.Key).id)
        assertEquals("settings-show-reading-stats-hint", (toggle.hint as SettingText.Key).id)
        val previews = page.rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.CollectionPreviews }
        assertEquals("mosaics", previews.selected)
        assertEquals(listOf("mosaics", "stacks"), previews.options.map { it.value })
        val seriess = page.rows.filterIsInstance<SettingSwitch>().first { it.id == SettingIds.SeriesBadges }
        val formats = page.rows.filterIsInstance<SettingSwitch>().first { it.id == SettingIds.FormatBadges }
        assertTrue(seriess.checked && formats.checked)
        assertEquals(SettingIcon.Library, seriess.icon)
        assertEquals(SettingIcon.File, formats.icon)
    }

    @Test
    fun filesAndDiscoveryShowsFolderStatesSkipsAndExplainsOriginalsAndCopies() {
        val folder = LinkedFolder(
            uri = "content://books/tree/a", authority = "books", label = "Novels",
        )
        val scan = LinkedScan(
            running = true,
            total = 4,
            folders = listOf(
                LinkedFolderScan(
                    folder = folder,
                    step = LinkedStep.Done,
                    problem = LinkedProblem.Access,
                ),
            ),
            failed = 3,
            failures = listOf(
                LinkedFailure("books", "bad", "bad.epub", ImportError.InvalidBook("zip")),
            ),
        )
        val discovery = DiscoverySettings(
            folders = listOf(folder),
            scan = scan,
            bookCount = 5,
            linkedBooks = 4,
            managedBooks = 1,
        )
        val page = settingsPage(SettingsPage.FilesAndDiscovery, settings = null, discovery = discovery)
        val headingValue = page.rows.filterIsInstance<SettingHeading>().first().name as SettingText.Key
        assertEquals("discovery-finding", headingValue.id)
        assertEquals("4", headingValue.args["count"])
        val actions = page.rows.filterIsInstance<SettingAction>()
        assertEquals(listOf(SettingIds.DiscoveryStop, SettingIds.DiscoveryAddFolder), actions.map { it.id })
        val folderRow = page.rows.filterIsInstance<SettingFolder>().single()
        assertEquals("books", folderRow.folder.authority)
        assertTrue(folderRow.canReconnect)
        assertEquals("discovery-folder-access", (folderRow.hint as SettingText.Key).id)
        val skipped = page.rows.filterIsInstance<SettingPageRow>().single { it.id == SettingIds.DiscoverySkipped }
        assertEquals(SettingsPage.SkippedFiles, (skipped.target as SettingsTarget.Page).page)
        val skippedValue = skipped.value as SettingText.Count
        assertEquals("discovery-skipped-count", skippedValue.id)
        assertEquals(3, skippedValue.count)
        val originals = page.rows.filterIsInstance<SettingInfo>().first { it.id == SettingIds.DiscoveryOriginals }
        val copies = page.rows.filterIsInstance<SettingInfo>().first { it.id == SettingIds.DiscoveryCopies }
        val originalValue = originals.value as SettingText.Count
        assertEquals("discovery-books", originalValue.id)
        assertEquals(4, originalValue.count)
        assertEquals("discovery-originals-file-actions", (originals.hint as SettingText.Key).id)
        assertEquals("discovery-copies-hint", (copies.hint as SettingText.Key).id)
        val copiesValue = copies.value as SettingText.Count
        assertEquals("discovery-books", copiesValue.id)
        assertEquals(1, copiesValue.count)

        // A healthy folder offers reconnect only when the scan has a problem; unlink is in its sheet.
        val healthy = settingsPage(
            SettingsPage.FilesAndDiscovery,
            settings = null,
            discovery = DiscoverySettings(folders = listOf(folder)),
        ).rows.filterIsInstance<SettingFolder>().single()
        assertTrue(!healthy.canReconnect)
        assertEquals("discovery-folder-not-scanned", (healthy.hint as SettingText.Key).id)
    }

    @Test
    fun filesAndDiscoveryShowsReadingProgressStopAndWaitingFiles() {
        val folder = LinkedFolder("content://books/tree/a", "books", "Novels")
        val scan = LinkedScan(
            running = false,
            unread = 3,
            waiting = 2,
            folders = listOf(LinkedFolderScan(folder, LinkedStep.Done)),
        )
        val page = settingsPage(
            SettingsPage.FilesAndDiscovery,
            settings = null,
            discovery = DiscoverySettings(folders = listOf(folder), scan = scan, bookCount = 8),
        )
        val heading = page.rows.filterIsInstance<SettingHeading>().first().name as SettingText.Key
        assertEquals("discovery-reading", heading.id)
        assertEquals("3", heading.args["count"])
        val actions = page.rows.filterIsInstance<SettingAction>()
        assertEquals(listOf(SettingIds.DiscoveryStop, SettingIds.DiscoveryAddFolder), actions.map { it.id })
        val waiting = page.rows.filterIsInstance<SettingNote>().single { it.id == SettingIds.DiscoveryWaiting }
        val waitingValue = waiting.name as SettingText.Count
        assertEquals("discovery-waiting", waitingValue.id)
        assertEquals(2, waitingValue.count)
    }

    @Test
    fun textPageFollowsThePrototypeOrderAndDisablesWhatDoesNothing() {
        val core = FakeVersoCore()
        val settings = core.settings.phoneSettings
        val rows = settingsPage(SettingsPage.Text, settings, limits = core.settings.textLimits).rows
        // The pinned preview is first, then Page, Letters, Lines, Paragraphs and book formatting.
        assertEquals(
            listOf(
                SettingIds.TextPreview, SettingIds.TextSectionPage, SettingIds.TextSize, SettingIds.Brightness, SettingIds.TextSectionLetters, SettingIds.Typeface,
                SettingIds.Weight, SettingIds.TextSectionLines, SettingIds.Alignment, SettingIds.LineSpacing,
                SettingIds.WordSpacing, SettingIds.Hyphenation, SettingIds.TextSectionParagraphs,
                SettingIds.ParagraphStyle, SettingIds.ParagraphSpacing, SettingIds.TextSectionBookFormatting,
                SettingIds.BookStyles, SettingIds.BookMargins, SettingIds.TextNote,
            ),
            rows.map { it.id },
        )

        // The four paragraph choices map to the bridge's mode and spaced indent.
        val paragraphs = rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.ParagraphStyle }
        assertEquals(listOf("book", "indent", "spaced", "both"), paragraphs.options.map { it.value })
        assertEquals("book", paragraphs.selected)
        for ((value, expected) in listOf(
            "book" to (ParagraphsMode.Book to false),
            "indent" to (ParagraphsMode.Indented to false),
            "spaced" to (ParagraphsMode.Spaced to false),
            "both" to (ParagraphsMode.Spaced to true),
        )) {
            assertEquals(expected, paragraphsFromSettingValue(value))
            assertEquals(value, paragraphStyleValue(expected.first, expected.second))
        }
        assertNull(paragraphsFromSettingValue("future"))

        // Space between paragraphs does nothing unless paragraphs have space between.
        fun paragraphSpacingRow(chosen: PhoneSettings): SettingRange = settingsPage(
            SettingsPage.Text, chosen, limits = core.settings.textLimits,
        ).rows.filterIsInstance<SettingRange>().single { it.id == SettingIds.ParagraphSpacing }
        assertFalse(paragraphSpacingRow(settings).enabled, "As in book keeps it disabled")
        assertFalse(
            paragraphSpacingRow(settings.copy(typography = settings.typography.copy(paragraphs = ParagraphsMode.Indented))).enabled,
        )
        assertTrue(
            paragraphSpacingRow(settings.copy(typography = settings.typography.copy(paragraphs = ParagraphsMode.Spaced))).enabled,
        )

        // Use book margins is off and disabled without book styles, with the hint that says why.
        fun bookMarginsRow(chosen: PhoneSettings): SettingSwitch = settingsPage(
            SettingsPage.Text, chosen, limits = core.settings.textLimits,
        ).rows.filterIsInstance<SettingSwitch>().single { it.id == SettingIds.BookMargins }
        val stylesOff = settings.copy(typography = settings.typography.copy(bookStyles = false, bookMargins = true))
        val off = bookMarginsRow(stylesOff)
        assertFalse(off.enabled)
        assertFalse(off.checked)
        assertEquals("settings-book-margins-disabled", (off.hint as SettingText.Key).id)
        val on = bookMarginsRow(settings.copy(typography = settings.typography.copy(bookMargins = true)))
        assertTrue(on.enabled)
        assertTrue(on.checked)
        assertEquals("settings-book-margins-hint", (on.hint as SettingText.Key).id)
        assertTrue(rows.filterIsInstance<SettingSwitch>().single { it.id == SettingIds.BookStyles }.checked)
    }

    @Test
    fun textPageTakesEveryRangeStepAndDefaultFromTheLimits() {
        val core = FakeVersoCore()
        core.settings.textLimits = TextSettingsLimits(
            size = SettingLimits(8, 40, 2, 24, 4, 12),
            weight = SettingLimits(100, 500, 50, 500, 50, 300),
            lineSpacing = SettingLimits(100, 150, 10, 150, 10, 110),
            wordSpacing = SettingLimits(60, 140, 20, 140, 20, 80),
            paragraphSpacing = SettingLimits(30, 90, 30, 90, 30, 30),
            brightness = SettingLimits(30, 90, 5, 90, 5, 55),
            defaultFont = "Noto Serif",
        )
        val settings = core.settings.phoneSettings
        val rows = settingsPage(SettingsPage.Text, settings, limits = core.settings.textLimits).rows
        val stepper = rows.filterIsInstance<SettingStepper>().single { it.id == SettingIds.TextSize }
        assertEquals(8, stepper.min)
        assertEquals(40, stepper.max)
        assertEquals(2, stepper.step)
        fun range(id: String): SettingRange = rows.filterIsInstance<SettingRange>().single { it.id == id }
        for ((id, expected) in listOf(
            SettingIds.Brightness to Triple(30, 90, 5),
            SettingIds.Weight to Triple(100, 500, 50),
            SettingIds.LineSpacing to Triple(100, 150, 10),
            SettingIds.WordSpacing to Triple(60, 140, 20),
            SettingIds.ParagraphSpacing to Triple(30, 90, 30),
        )) {
            val row = range(id)
            assertEquals(expected, Triple(row.min, row.max, row.step), id)
        }

        // The engine's coarse step takes over from the coarse value up.
        assertEquals(22, core.settings.textLimits.size.next(20, more = true))
        assertEquals(28, core.settings.textLimits.size.next(24, more = true))
        assertEquals(22, core.settings.textLimits.size.next(24, more = false), "down from the coarse value is still one step")
        assertEquals(40, core.settings.textLimits.size.next(39, more = true), "clamped at the top")

        // The fresh install's typeface comes from the limits too.
        val blank = settings.copy(typography = settings.typography.copy(font = " "))
        val typeface = settingsPage(SettingsPage.Text, blank, limits = core.settings.textLimits).rows
            .filterIsInstance<SettingPageRow>().single { it.id == SettingIds.Typeface }
        assertEquals("Noto Serif", (typeface.value as SettingText.Raw).value)
    }

    @Test
    fun textPageHidesTextOnlyRowsOnFixedPages() {
        val core = FakeVersoCore()
        val rows = settingsPage(
            SettingsPage.Text,
            core.settings.phoneSettings,
            origin = SettingsOrigin(fromReader = true, fixedPage = true),
            limits = core.settings.textLimits,
        ).rows
        // Only brightness reaches PDFs and comics; the note says so.
        assertEquals(listOf(SettingIds.Brightness, SettingIds.TextNote), rows.map { it.id })
    }

    @Test
    fun fixedDefaultsAndViewRowsShareControlsAndToggleManualTrims() {
        val core = FakeVersoCore()
        val offRows = settingsPage(SettingsPage.FixedDefaults, core.settings.phoneSettings).rows
        assertEquals(
            listOf(
                SettingIds.FixedFit,
                SettingIds.FixedLayout,
                SettingIds.FixedTrim,
                SettingIds.FixedContrast,
                SettingIds.FixedInvert,
                SettingIds.FixedReset,
                SettingIds.FixedDefaultsNote,
            ),
            offRows.map { it.id },
        )
        val manual = FixedPageView(fit = FixedFit.Width, crop = FixedCrop.Manual, contrast = 140, invert = true)
        val manualRows = fixedViewRows(manual, defaults = false, resetEnabled = false)
        assertEquals(
            listOf(
                SettingIds.FixedFit,
                SettingIds.FixedLayout,
                SettingIds.FixedTrim,
                SettingIds.FixedTrimLeft,
                SettingIds.FixedTrimRight,
                SettingIds.FixedTrimTop,
                SettingIds.FixedTrimBottom,
                SettingIds.FixedContrast,
                SettingIds.FixedInvert,
                SettingIds.FixedReset,
            ),
            manualRows.map { it.id },
        )
        val reset = manualRows.filterIsInstance<SettingAction>().single { it.id == SettingIds.FixedReset }
        assertEquals("settings-fixed-reset-book", (reset.name as SettingText.Key).id)
        assertEquals(false, reset.enabled)

        // Zoom fit adds the Zoom slider and gesture note right below Fit.
        val zoomRows = fixedViewRows(FixedPageView(fit = FixedFit.Zoom, zoom = 220), defaults = false)
        assertEquals(
            listOf(
                SettingIds.FixedFit,
                SettingIds.FixedZoom,
                "fixed-zoom-note",
                SettingIds.FixedLayout,
                SettingIds.FixedTrim,
                SettingIds.FixedContrast,
                SettingIds.FixedInvert,
                SettingIds.FixedReset,
            ),
            zoomRows.map { it.id },
        )
        // None of the text-only controls appear on the fixed view sheet or defaults page.
        val forbidden = setOf(
            SettingIds.TextSize,
            SettingIds.Paper,
            SettingIds.PaperDark,
            SettingIds.Typeface,
            SettingIds.Weight,
            SettingIds.Alignment,
            SettingIds.LineSpacing,
            SettingIds.WordSpacing,
            SettingIds.Hyphenation,
            SettingIds.ParagraphStyle,
            SettingIds.ParagraphSpacing,
            SettingIds.BookStyles,
            SettingIds.BookMargins,
        )
        assertTrue(manualRows.none { it.id in forbidden })
        assertTrue(offRows.none { it.id in forbidden })
    }
}
