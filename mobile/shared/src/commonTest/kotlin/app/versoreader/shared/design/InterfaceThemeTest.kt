package app.versoreader.shared.design

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import app.versoreader.shared.core.AppearancePalette
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.test.assertNotEquals

class InterfaceThemeTest {
    @Test
    fun systemFollowsNightModeWhileBlackKeepsTheDarkPaletteOnBlack() {
        for (palette in Palette.entries) {
            val light = interfaceScheme(palette, InterfaceMode.Light, systemDark = true)
            val dark = interfaceScheme(palette, InterfaceMode.Dark, systemDark = false)
            val black = interfaceScheme(palette, InterfaceMode.Black, systemDark = false)
            assertNotEquals(light.surface, dark.surface)
            assertEquals(light.surface, interfaceScheme(palette, InterfaceMode.System, false).surface)
            assertEquals(dark.surface, interfaceScheme(palette, InterfaceMode.System, true).surface)
            assertEquals(Color.Black, black.surface)
            assertEquals(dark.onSurface, black.onSurface)
            assertEquals(dark.primary, black.primary)
        }
    }

    @Test
    fun homeTonesAreStablePerBookAndCoverAllThreeFamilies() {
        val expected = mapOf(
            "the-waves" to HomeTone.Sea,
            "book-1" to HomeTone.Sea,
            "book-2" to HomeTone.Plum,
            "book-3" to HomeTone.Green,
            "book-4" to HomeTone.Sea,
            "" to HomeTone.Plum,
        )
        for ((id, tone) in expected) {
            assertEquals(tone, homeToneFor(id), "tone for \"$id\"")
            assertEquals(tone, homeToneFor(id), "same book keeps its tone")
        }
        assertEquals(
            HomeTone.entries.toSet(),
            (1..12).map { homeToneFor("book-$it") }.toSet(),
            "every palette family is reachable",
        )
    }

    @Test
    fun everyPaletteMapsToItsAppearancePaletteInBothDirections() {
        assertEquals(Palette.entries.size, AppearancePalette.entries.size)
        for (palette in Palette.entries) {
            assertEquals(palette, palette.toAppearancePalette().toPalette())
        }
        for (palette in AppearancePalette.entries) {
            assertEquals(palette, palette.toPalette().toAppearancePalette())
        }
    }

    @Test
    fun everyModernToneUsesItsPaletteFamilyAndOtherPalettesKeepOneScene() {
        val sea = sceneColors(AppearancePalette.Modern, HomeTone.Sea)
        assertEquals(Color(0xFF9CE4DE), sea.sky)
        assertEquals(Color(0xFF152D67), sea.deep)
        val green = sceneColors(AppearancePalette.Modern, HomeTone.Green)
        assertEquals(Color(0xFFBCE8CA), green.sky)
        assertEquals(Color(0xFF133D3B), green.deep)
        val plum = sceneColors(AppearancePalette.Modern, HomeTone.Plum)
        assertEquals(Color(0xFFE5C1ED), plum.sky)
        assertEquals(Color(0xFF41224E), plum.deep)
        assertEquals(3, setOf(sea.deep, green.deep, plum.deep).size)

        val warm = sceneColors(AppearancePalette.Warm, HomeTone.Sea)
        assertEquals(Color(0xFF6F3226), warm.deep)
        val single = AppearancePalette.entries.filter { it != AppearancePalette.Modern }
        for (palette in single) {
            val scene = sceneColors(palette, HomeTone.Sea)
            for (tone in HomeTone.entries) {
                assertEquals(scene, sceneColors(palette, tone), "$palette keeps one scene for every tone")
            }
        }
        assertEquals(single.size, single.map { sceneColors(it, HomeTone.Sea) }.toSet().size)
    }

    /** A dark hill fading into a light page looks gray, so Home's front hill follows the page. */
    @Test
    fun theFrontHillIsLightOnlyOnALightPage() {
        for (palette in Palette.entries) {
            val scene = sceneColors(palette.toAppearancePalette())
            assertEquals(scene.deep, frontHill(scene, page = null))
            for (mode in listOf(InterfaceMode.Light, InterfaceMode.Dark, InterfaceMode.Black)) {
                val page = interfaceScheme(palette, mode, systemDark = false).background
                val hill = frontHill(scene, page)
                if (mode == InterfaceMode.Light) {
                    assertTrue(hill.luminance() > 0.5f, "$palette light hill")
                } else {
                    assertEquals(scene.deep, hill, "$palette $mode hill")
                }
            }
        }
    }
}
