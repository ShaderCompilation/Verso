package app.versoreader

import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Typeface
import androidx.activity.compose.setContent
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.InterfaceMode
import app.versoreader.shared.design.Palette
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.reader.ReadingPaper
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class VisualFoundationsTest {
    @Test
    fun sepiaPaperIsIndependentOfTheInterface() {
        val result = CompletableFuture<List<Color>>()
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                activity.setContent {
                    val backgrounds = mutableListOf<Color>()
                    for (palette in Palette.entries) {
                        val mode = if (palette == Palette.Modern) InterfaceMode.Light else InterfaceMode.Black
                        VersoTheme(palette, mode) {
                            backgrounds.add(MaterialTheme.colorScheme.surface)
                            ReadingPaper(Theme.Sepia) {
                                backgrounds.add(MaterialTheme.colorScheme.background)
                            }
                            backgrounds.add(MaterialTheme.colorScheme.surface)
                        }
                    }
                    result.complete(backgrounds)
                }
            }
            val light = Color(0xFFFFFFFF)
            val sepia = Color(0xFFF6ECD9)
            val expected = Palette.entries.flatMap {
                val surface = if (it == Palette.Modern) light else Color.Black
                listOf(surface, sepia, surface)
            }
            assertEquals(expected, result.get(10, TimeUnit.SECONDS))
        }
    }

    @Test
    fun fallbackInkFitsTheMeasuredLinesAtLargeScale() {
        val samples = listOf("Ёжик и Йошкар-Ола", "قِرَاءَةُ الْكُتُبِ بِاللُّغَةِ الْعَرَبِيَّةِ")
        val result = CompletableFuture<List<TextLayoutResult>>()
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val paint = Paint().apply { typeface = Typeface.createFromAsset(activity.assets, "DMSans.ttf") }
                for (letter in samples.joinToString("").filter { it.isLetter() }) {
                    assertTrue("missing $letter", paint.hasGlyph(letter.toString()))
                }
                activity.setContent {
                    VersoTheme {
                        val measurer = rememberTextMeasurer()
                        val style = MaterialTheme.typography.bodyMedium
                        result.complete(samples.map {
                            measurer.measure(
                                it, style, density = Density(2f, 2f), constraints = Constraints(maxWidth = 560),
                            )
                        })
                    }
                }
            }
            for (layout in result.get(10, TimeUnit.SECONDS)) {
                assertTrue(!layout.hasVisualOverflow)
                // Paint without a clip. Ink above or below the measured bounds would be lost.
                val (width, height) = layout.size
                val pad = 64
                val bitmap = Bitmap.createBitmap(width, height + 2 * pad, Bitmap.Config.ARGB_8888)
                val canvas = Canvas(bitmap.asImageBitmap())
                canvas.translate(0f, pad.toFloat())
                layout.multiParagraph.paint(canvas, Color.Black)
                val row = IntArray(width)
                var painted = false
                for (y in 0 until bitmap.height) {
                    bitmap.getPixels(row, 0, width, 0, y, width, 1)
                    if (row.any { it != 0 }) {
                        painted = true
                        assertTrue("ink at $y outside $height px layout", y in pad until pad + height)
                    }
                }
                assertTrue(painted)
            }
        }
    }
}
