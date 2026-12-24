package app.versoreader.shared.settings

import app.versoreader.shared.core.BookFont
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class TypefacePageTest {
    @Test
    fun textPageLinksToTheTypefacePageAndChoicesKeepTheirFace() {
        val core = FakeVersoCore()
        val settings = core.settings.phoneSettings.copy(typography = core.settings.phoneSettings.typography.copy(font = "Literata"))
        val text = settingsPage(SettingsPage.Text, settings, limits = core.settings.textLimits)
        val row = text.rows.filterIsInstance<SettingPageRow>().single { it.id == SettingIds.Typeface }
        assertEquals(SettingsPage.Typeface, (row.target as SettingsTarget.Page).page)
        assertEquals("Literata", (row.value as SettingText.Raw).value)
        assertEquals("reader-settings-font", (settingsPage(SettingsPage.Typeface, settings).title as SettingText.Key).id)

        val fonts = listOf(
            BookFont("Noto Serif", "/system/fonts/NotoSerif.ttc", 2),
            BookFont("Literata", "/fonts/Literata.ttf"),
        )
        val choices = typefaceChoices(fonts, "Lora")
        assertEquals(listOf("Literata", "Lora", "Noto Serif"), choices.map { it.name })
        val lora = choices.first { it.name == "Lora" }
        assertNull(lora.file, "a chosen font the phone didn't list keeps the app's typeface")
        val noto = choices.first { it.name == "Noto Serif" }
        assertEquals("/system/fonts/NotoSerif.ttc", noto.file)
        assertEquals(2, noto.index)

        // A chosen registered font is listed once with its own file and face.
        val chosen = typefaceChoices(fonts, "Noto Serif")
        assertEquals(listOf("Literata", "Noto Serif"), chosen.map { it.name })
        assertEquals("/system/fonts/NotoSerif.ttc", chosen.first { it.name == "Noto Serif" }.file)
        assertEquals("Literata", typefaceChoices(emptyList(), "  ").single().name)
    }

    @Test
    fun publisherFontAppearsOnlyForABookWithItsOwnFonts() {
        assertEquals("Publisher font", PUBLISHER_FONT)
        assertEquals("Literata", effectiveTypeface(PUBLISHER_FONT, publisherFonts = false))
        assertEquals(PUBLISHER_FONT, effectiveTypeface(PUBLISHER_FONT, publisherFonts = true))
        assertEquals("Noto Serif", effectiveTypeface("Noto Serif", publisherFonts = false))
        assertEquals("Literata", effectiveTypeface("  ", publisherFonts = false))
        assertEquals("Noto Serif", effectiveTypeface("", publisherFonts = false, defaultFont = "Noto Serif"))

        assertTrue(publisherTypefaceOffered(publisherFonts = true, query = "", label = "Publisher font"))
        assertTrue(publisherTypefaceOffered(publisherFonts = true, query = "pub", label = "Publisher font"))
        assertFalse(publisherTypefaceOffered(publisherFonts = true, query = "noto", label = "Publisher font"))
        assertFalse(publisherTypefaceOffered(publisherFonts = false, query = "", label = "Publisher font"))

        // The Text page's Typeface row shows the face the reader really uses,
        // while the saved Publisher font stays saved.
        val core = FakeVersoCore()
        val saved = core.settings.phoneSettings.copy(typography = core.settings.phoneSettings.typography.copy(font = PUBLISHER_FONT))
        fun typefaceRow(publisherFonts: Boolean): SettingText? {
            val row = settingsPage(
                SettingsPage.Text,
                saved,
                origin = SettingsOrigin(fromReader = true, publisherFonts = publisherFonts),
                limits = core.settings.textLimits,
            ).rows.filterIsInstance<SettingPageRow>().single { it.id == SettingIds.Typeface }
            return row.value
        }
        assertEquals(SettingText.Key("reader-settings-publisher-font"), typefaceRow(publisherFonts = true))
        assertEquals(SettingText.Raw(PUBLISHER_FALLBACK_TYPEFACE), typefaceRow(publisherFonts = false))
        assertEquals(PUBLISHER_FONT, saved.typography.font, "the saved setting stays")
    }

    @Test
    fun searchFiltersTypefacesByNameAndShowsAnEmptyResult() {
        val choices = typefaceChoices(
            listOf(BookFont("Noto Serif", "/system/fonts/NotoSerif.ttc"), BookFont("Literata", "/fonts/Literata.ttf")),
            "Lora",
        )
        assertEquals(listOf("Noto Serif"), filterTypefaces(choices, "noto").map { it.name })
        assertEquals(listOf("Noto Serif"), filterTypefaces(choices, "  SERIF ").map { it.name })
        assertEquals(choices, filterTypefaces(choices, "  "))
        assertEquals(emptyList(), filterTypefaces(choices, "missing font"))
    }
}
