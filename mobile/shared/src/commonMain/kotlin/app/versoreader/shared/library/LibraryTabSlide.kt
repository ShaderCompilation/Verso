package app.versoreader.shared.library

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import app.versoreader.shared.STANDARD_MS
import kotlin.math.min
import kotlinx.coroutines.currentCoroutineContext

/** Where the page left and the page opened are drawn, from their own places, in pixels. */
internal data class TabSlideOffsets(val leaving: Float, val arriving: Float)

/** The two pages side by side at [progress]; a later tab ([forward]) comes from the end side. */
internal fun tabSlideOffsets(progress: Float, width: Float, forward: Boolean, rtl: Boolean): TabSlideOffsets {
    val side = if (forward != rtl) width else -width
    return TabSlideOffsets(leaving = -side * progress, arriving = side * (1f - progress))
}

/** The most one frame moves a tab jump on. */
private const val MAX_STEP_NANOS = 20_000_000L

/**
 * Runs a tab jump's motion from 0 to 1. Building the page jumped to holds up
 * frames for longer than the whole motion lasts, so a late frame counts as one
 * step here; an ordinary animation would be over before it was seen.
 */
internal suspend fun animateTabJump(onProgress: (Float) -> Unit) {
    val scale = currentCoroutineContext()[MotionDurationScale]?.scaleFactor ?: 1f
    val duration = STANDARD_MS * 1_000_000f * scale
    var last = withFrameNanos { it }
    var played = 0L
    while (played < duration) {
        withFrameNanos { now ->
            played += min(now - last, MAX_STEP_NANOS)
            last = now
            onProgress(FastOutSlowInEasing.transform((played / duration).coerceAtMost(1f)))
        }
    }
    onProgress(1f)
}

/**
 * Slides straight from one Library tab to a distant one. The pager can't: it
 * would show the tabs in between. So it jumps, and only the drawing moves: a
 * picture of the page left goes out while the pager, already at rest on the
 * new page, comes in beside it.
 */
internal class LibraryTabSlide(private val layer: GraphicsLayer) {
    private class Leaving(val picture: ImageBitmap, val forward: Boolean) {
        var progress by mutableFloatStateOf(0f)
    }

    private var leaving by mutableStateOf<Leaving?>(null)
    val running: Boolean get() = leaving != null

    /**
     * Pictures what is on screen, a slide still under way included. The pager
     * has to jump right after, before the next frame.
     */
    suspend fun start(forward: Boolean) {
        if (layer.size == IntSize.Zero) return
        leaving = Leaving(layer.toImageBitmap(), forward)
    }

    /** Runs the slides that [start] begins. */
    @Composable
    fun Run() {
        val current = leaving
        LaunchedEffect(current) {
            if (current == null) return@LaunchedEffect
            animateTabJump { current.progress = it }
            leaving = null
        }
    }

    /** Draws the slide over the pager, and keeps what was drawn for the next picture. */
    fun modifier(): Modifier = Modifier.drawWithContent {
        layer.record {
            val current = leaving
            if (current == null) {
                this@drawWithContent.drawContent()
            } else {
                val rtl = layoutDirection == LayoutDirection.Rtl
                val at = tabSlideOffsets(current.progress, size.width, current.forward, rtl)
                clipRect {
                    translate(left = at.arriving) { this@drawWithContent.drawContent() }
                    drawImage(current.picture, topLeft = Offset(at.leaving, 0f))
                }
            }
        }
        drawLayer(layer)
    }
}

@Composable
internal fun rememberLibraryTabSlide(): LibraryTabSlide {
    val layer = rememberGraphicsLayer()
    return remember(layer) { LibraryTabSlide(layer) }
}
