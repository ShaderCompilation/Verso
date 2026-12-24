package app.versoreader.shared.design

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.Theme
import app.versoreader.shared.covers.titleCoverColors
import app.versoreader.shared.home.heroColors
import app.versoreader.shared.library.groupTileColors
import app.versoreader.shared.reader.barAlpha
import app.versoreader.shared.reader.syncCardSurface
import app.versoreader.shared.reader.readerColorScheme
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

class ThemeContrastTest {
    private fun linear(channel: Float): Double {
        val value = channel.toDouble()
        return if (value <= 0.04045) value / 12.92 else ((value + 0.055) / 1.055).pow(2.4)
    }

    private fun luminance(color: Color): Double =
        0.2126 * linear(color.red) + 0.7152 * linear(color.green) + 0.0722 * linear(color.blue)

    private fun contrast(foreground: Color, background: Color): Double {
        val first = luminance(foreground)
        val second = luminance(background)
        return (max(first, second) + 0.05) / (min(first, second) + 0.05)
    }

    private fun assertContrast(foreground: Color, background: Color, minimum: Double, label: String) {
        val ratio = contrast(foreground, background)
        assertTrue(ratio >= minimum, "$label contrast is $ratio, below $minimum")
    }

    @Test
    fun everyReadingThemeMeetsReadableContrast() {
        for (theme in Theme.entries) {
            val colors = paperPreviewColors(theme)
            assertContrast(colors.text, colors.background, 7.0, "$theme text")
            if (theme != Theme.Light && theme != Theme.Sepia) {
                assertNotNull(colors.link, "$theme sets a link colour")
            }
            colors.link?.let { assertContrast(it, colors.background, 4.5, "$theme link") }
        }
    }

    /** A theme left out of the rows could not be picked. */
    @Test
    fun thePickersListEveryReadingThemeOnceAsLightOrDark() {
        assertEquals(Theme.entries.sortedBy { it.ordinal }, paperRows.flatten().sortedBy { it.ordinal })
        val (light, dark) = paperRows
        for (theme in light) assertTrue(luminance(paperPreviewColors(theme).background) > 0.5, "$theme is light")
        for (theme in dark) assertTrue(luminance(paperPreviewColors(theme).background) < 0.5, "$theme is dark")
    }

    /** The sync card asks over the page in every reading paper, and its pill is its inverse. */
    @Test
    fun syncOverlayStaysReadableInEveryReadingTheme() {
        for (theme in Theme.entries) {
            val paper = paperPreviewColors(theme)
            val ink = if (theme == Theme.Light) Color(0xFF191922) else paper.text
            val card = syncCardSurface(paper.background, ink)
            assertContrast(ink, card, 4.5, "$theme sync card text")
            assertContrast(paper.background, ink, 4.5, "$theme sync pill text")
        }
    }

    /** Black and white are the worst a page can put behind a bar: every other color falls between. */
    @Test
    fun readerBarsStayReadableOverAnyPageInEveryTheme() {
        for (palette in Palette.entries) {
            for (mode in listOf(InterfaceMode.Light, InterfaceMode.Dark, InterfaceMode.Black)) {
                for (theme in Theme.entries) {
                    val scheme = readerColorScheme(theme, interfaceScheme(palette, mode, systemDark = false))
                    val bar = scheme.surface.copy(alpha = barAlpha(scheme))
                    for (page in listOf(Color.Black, Color.White)) {
                        val behind = bar.compositeOver(page)
                        assertContrast(scheme.onSurface, behind, 4.5, "$palette $mode $theme bar text")
                        assertContrast(scheme.onSurfaceVariant, behind, 4.5, "$palette $mode $theme quiet bar text")
                    }
                }
            }
        }
        val modern = interfaceScheme(Palette.Modern, InterfaceMode.Light, systemDark = false)
        assertTrue(barAlpha(modern) < 1f, "a theme with contrast to spare is see-through")
        assertEquals(1f, barAlpha(modern.copy(onSurfaceVariant = Color(0xFF747474))), "one without stays opaque")
    }

    /**
     * The drawn title cover sits on the tile behind it, so both must separate in
     * every theme; on a reading page the card or its outline must, whichever
     * holds when the app's mode and the reading theme differ.
     */
    @Test
    fun drawnTitleCoversStandOutFromEveryGroupTile() {
        for (palette in Palette.entries) {
            for (mode in listOf(InterfaceMode.Light, InterfaceMode.Dark, InterfaceMode.Black)) {
                val scheme = interfaceScheme(palette, mode, systemDark = false)
                val (card, ink) = titleCoverColors(scheme)
                assertContrast(ink, card, 4.5, "$palette $mode title cover letter")
                for (previews in CollectionPreviews.entries) {
                    for (tile in groupTileColors(previews, scheme)) {
                        assertContrast(card, tile, 4.5, "$palette $mode title cover against a $previews tile")
                    }
                }
                // Black and white are the worst a page can put behind the cover.
                for (page in listOf(Color.Black, Color.White)) {
                    assertTrue(
                        contrast(card, page) >= 4.5 || contrast(ink, page) >= 4.5,
                        "$palette $mode title cover neither card nor outline separates from $page",
                    )
                }
            }
        }
    }

    /** Home's card is the app's own background, so its parts must read on that. */
    @Test
    fun homeCardReadsOnTheAppBackgroundInEveryTheme() {
        for (palette in Palette.entries) {
            for (mode in listOf(InterfaceMode.Light, InterfaceMode.Dark, InterfaceMode.Black)) {
                val scheme = interfaceScheme(palette, mode, systemDark = false)
                val hero = heroColors(scheme)
                val label = "$palette $mode Home card"
                assertEquals(scheme.background, hero.card, "$label color")
                assertContrast(hero.accent, hero.card, 4.5, "$label label and pin")
                assertContrast(hero.title, hero.card, 4.5, "$label title and percent")
                assertContrast(hero.author, hero.card, 4.5, "$label author")
                assertContrast(hero.accent, hero.track, 3.0, "$label progress bar")
            }
        }
    }

    @Test
    fun everyAppPaletteMeetsReadableContrastInEveryMode() {
        for (palette in Palette.entries) {
            for (mode in listOf(InterfaceMode.Light, InterfaceMode.Dark, InterfaceMode.Black)) {
                val scheme = interfaceScheme(palette, mode, systemDark = false)
                val label = "$palette $mode"
                // A filled control has no outline, so the fill itself must show its shape.
                assertContrast(scheme.primaryContainer, scheme.surface, 1.14, "$label fill/surface")
                assertContrast(scheme.onSurface, scheme.surface, 4.5, "$label onSurface/surface")
                assertContrast(scheme.onSurface, scheme.surfaceVariant, 4.5, "$label onSurface/surfaceVariant")
                assertContrast(scheme.onSurfaceVariant, scheme.surface, 4.5, "$label onSurfaceVariant/surface")
                assertContrast(scheme.onSurfaceVariant, scheme.surfaceVariant, 4.5, "$label onSurfaceVariant/surfaceVariant")
                assertContrast(scheme.primary, scheme.surface, 4.5, "$label primary/surface")
                assertContrast(scheme.primary, scheme.primaryContainer, 4.5, "$label primary/primaryContainer")
                assertContrast(scheme.onPrimary, scheme.primary, 4.5, "$label onPrimary/primary")
                assertContrast(scheme.onPrimaryContainer, scheme.primaryContainer, 4.5, "$label onPrimaryContainer/primaryContainer")
                assertContrast(scheme.inverseOnSurface, scheme.inverseSurface, 4.5, "$label inverseOnSurface/inverseSurface")
            }
        }
    }
}
