package app.versoreader.shared.design

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.Dp
import app.versoreader.shared.core.AppearancePalette

/** The three scene palettes Modern Home picks from for a book. */
enum class HomeTone { Sea, Green, Plum }

/**
 * Picks a book's Home scene tone from its stable book id, so the same book has
 * the same tone on every launch and device.
 */
internal fun homeToneFor(bookId: String): HomeTone {
    var hash = 0xcbf29ce484222325UL
    for (byte in bookId.encodeToByteArray()) {
        hash = (hash xor byte.toUByte().toULong()) * 0x100000001b3UL
    }
    return when ((hash % 3UL).toInt()) {
        0 -> HomeTone.Sea
        1 -> HomeTone.Green
        else -> HomeTone.Plum
    }
}

/**
 * The original scene shared by the appearance preview, the first-launch fan, Home
 * and the finish page. The finish page draws its own check where the sun would be.
 */
@Composable
internal fun VersoScene(
    palette: AppearancePalette,
    modifier: Modifier = Modifier,
    tone: HomeTone = HomeTone.Sea,
    sun: Boolean = true,
    /** Fixed sun radius in dp; null scales a round sun to fit the scene. */
    sunRadius: Dp? = null,
    /** The page the scene fades into, whose lightness the front hill then follows; null keeps the hill dark. */
    page: Color? = null,
) {
    val colors = sceneColors(palette, tone)
    val front = frontHill(colors, page)
    val paths = remember { ScenePaths() }
    Canvas(modifier) {
        if (size.width <= 0f || size.height <= 0f) return@Canvas
        scale(size.width / 360f, size.height / 270f, pivot = Offset.Zero) {
            drawRect(colors.sky, size = Size(360f, 270f))
            if (sun) {
                val (rx, ry) = sunRadii(size.width, size.height, sunRadius?.toPx())
                drawOval(colors.sun, topLeft = Offset(268f - rx, 89f - ry), size = Size(rx * 2, ry * 2))
            }
            drawPath(paths.far, colors.far)
            drawPath(paths.mid, colors.mid)
            drawPath(paths.sea, colors.sea)
            for (index in paths.waves.indices) {
                drawPath(paths.waves[index], Color.White.copy(alpha = 0.26f), style = paths.stroke)
            }
            drawPath(paths.deep, front)
            // White lines would vanish on a light hill.
            val lines = if (front == colors.deep) Color.White else colors.sea
            clipPath(paths.deep) {
                for (index in paths.waves.indices) {
                    drawPath(paths.waves[index], lines.copy(alpha = 0.26f), style = paths.stroke)
                }
            }
        }
    }
}

/** Sun radii in scene units (`360 × 270`) that draw a circle on a canvas of [width] by [height] px. */
internal fun sunRadii(width: Float, height: Float, sunRadiusPx: Float?): Pair<Float, Float> {
    val radiusPx = sunRadiusPx ?: (48f * minOf(width / 360f, height / 270f))
    return (radiusPx * 360f / width) to (radiusPx * 270f / height)
}

/** The scene's shapes, in its own 360 by 270 units, which no size or color changes. */
private class ScenePaths {
    val far = Path().apply {
        moveTo(0f, 56f)
        quadraticTo(54f, 62f, 124f, 130f)
        quadraticTo(194f, 198f, 360f, 90f)
        lineTo(360f, 270f)
        lineTo(0f, 270f)
        close()
    }
    val mid = Path().apply {
        moveTo(0f, 78f)
        cubicTo(102f, 105f, 165f, 215f, 360f, 118f)
        lineTo(360f, 270f)
        lineTo(0f, 270f)
        close()
    }
    val sea = Path().apply {
        moveTo(0f, 186f)
        cubicTo(174f, 210f, 258f, 76f, 360f, 166f)
        lineTo(360f, 270f)
        lineTo(0f, 270f)
        close()
    }
    val deep = Path().apply {
        moveTo(0f, 147f)
        cubicTo(139f, 108f, 158f, 225f, 360f, 178f)
        lineTo(360f, 270f)
        lineTo(0f, 270f)
        close()
    }
    val waves = List(8) { i ->
        val offset = i * 6f
        Path().apply {
            moveTo(-1f, 132f + offset)
            cubicTo(122f, 87f + offset, 208f, 249f + offset, 361f, 135f + offset)
        }
    }
    val stroke = Stroke(width = 0.7f)
}

/** The front hill's color: dark, or a tint of a light [page], as a dark hill fades into one through gray. */
internal fun frontHill(colors: SceneColors, page: Color?): Color =
    if (page == null || page.luminance() < 0.5f) colors.deep else lerp(page, colors.sky, 0.6f)

internal data class SceneColors(
    val sky: Color,
    val sun: Color,
    val far: Color,
    val mid: Color,
    val sea: Color,
    val deep: Color,
)

internal fun sceneColors(palette: AppearancePalette, tone: HomeTone = HomeTone.Sea): SceneColors = when (palette) {
    AppearancePalette.Warm -> SceneColors(
        sky = Color(0xFFFFDBA7),
        sun = Color(0xFFFFF4CE),
        far = Color(0xFFFFB982),
        mid = Color(0xFFE48C63),
        sea = Color(0xFFB7603C),
        deep = Color(0xFF6F3226),
    )
    AppearancePalette.Nord -> SceneColors(
        sky = Color(0xFFECEFF4),
        sun = Color(0xFFEBCB8B),
        far = Color(0xFF8FBCBB),
        mid = Color(0xFF81A1C1),
        sea = Color(0xFF5E81AC),
        deep = Color(0xFF2E3440),
    )
    AppearancePalette.Dracula -> SceneColors(
        sky = Color(0xFFFFFBEB),
        sun = Color(0xFFFFB86C),
        far = Color(0xFFFF79C6),
        mid = Color(0xFFBD93F9),
        sea = Color(0xFF644AC9),
        deep = Color(0xFF282A36),
    )
    AppearancePalette.GitHub -> SceneColors(
        sky = Color(0xFFDDF4FF),
        sun = Color(0xFFD29922),
        far = Color(0xFF1F883D),
        mid = Color(0xFF8250DF),
        sea = Color(0xFF0969DA),
        deep = Color(0xFF0D1117),
    )
    AppearancePalette.TokyoNight -> SceneColors(
        sky = Color(0xFFE6E7ED),
        sun = Color(0xFFE0AF68),
        far = Color(0xFFBB9AF7),
        mid = Color(0xFF7AA2F7),
        sea = Color(0xFF3D59A1),
        deep = Color(0xFF1A1B26),
    )
    AppearancePalette.Modern -> when (tone) {
        HomeTone.Sea -> SceneColors(
            sky = Color(0xFF9CE4DE),
            sun = Color(0xFFFFF2BA),
            far = Color(0xFF6BCACC),
            mid = Color(0xFF2C95AF),
            sea = Color(0xFF2262A4),
            deep = Color(0xFF152D67),
        )
        HomeTone.Green -> SceneColors(
            sky = Color(0xFFBCE8CA),
            sun = Color(0xFFFDF5B3),
            far = Color(0xFF7CB697),
            mid = Color(0xFF439583),
            sea = Color(0xFF186759),
            deep = Color(0xFF133D3B),
        )
        HomeTone.Plum -> SceneColors(
            sky = Color(0xFFE5C1ED),
            sun = Color(0xFFFFE4BF),
            far = Color(0xFFC890BC),
            mid = Color(0xFFA269AA),
            sea = Color(0xFF743778),
            deep = Color(0xFF41224E),
        )
    }
}
