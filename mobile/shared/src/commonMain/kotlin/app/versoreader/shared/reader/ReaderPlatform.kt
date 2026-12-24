package app.versoreader.shared.reader

import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.unit.LayoutDirection
import app.versoreader.shared.core.LentPixels
import app.versoreader.shared.core.PagePixels
import app.versoreader.shared.core.ReaderImage
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.Rotation
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow

/** A decoded page or picture; the bitmap is null only in tests without a graphics backend. */
class PageBitmap(val bitmap: ImageBitmap?)

/**
 * A drawn area's bitmaps, one below the other and [rows] rows tall each (the last may be shorter), so
 * that none is taller than a texture may be or takes long to upload.
 */
class AreaBitmap(val strips: List<ImageBitmap>, val rows: Int)

/** Turns RGBA pixels into bitmaps off the main thread and frees pictures on close. */
interface PageDecoder {
    /** Emits when the system is short of memory. */
    val memoryLow: Flow<Unit>
        get() = emptyFlow()

    /** Copies a drawn page into a bitmap of its own; the caller closes [pixels] after it. */
    suspend fun loadPage(pixels: LentPixels): PageBitmap?

    /**
     * Asks for a page's bitmap to be uploaded as a texture before a frame needs it. Returns at once;
     * the upload can delay a frame, so ask while the page rests.
     */
    fun uploadPage(bitmap: ImageBitmap)
    suspend fun decodePreview(pixels: PagePixels): PageBitmap?
    suspend fun decodeImage(image: ReaderImage): PageBitmap?

    /** Copies a drawn area into [reuse]'s bitmaps, and new ones where those are missing. */
    suspend fun loadArea(pixels: LentPixels, reuse: AreaBitmap?): AreaBitmap?

    /** Frees the bitmap of a closed image viewer. */
    fun releaseImage(bitmap: ImageBitmap?)
    fun logDebug(component: String, message: String)
}

/** Opens an external link in another app; true when an app handled it. */
fun interface LinkOpener {
    fun open(url: String): Boolean
}

/** The camera in the strip above the page: its sides from the window's left edge, and the screen's corner radius. */
data class TopCamera(val left: Int, val right: Int, val corner: Int = 0)

/** The page area in device pixels with the cutout insets it sits inside. */
data class ReaderViewport(
    val screen: ReaderScreen,
    val left: Int = 0,
    val top: Int = 0,
    val right: Int = 0,
    val bottom: Int = 0,
    /** Null without a cutout at the top, or where the status bar may stay in that strip. */
    val camera: TopCamera? = null,
) {
    // The cutout insets are physical; in a right-to-left interface the start is on the right.
    fun startInset(direction: LayoutDirection): Int = if (direction == LayoutDirection.Rtl) right else left

    fun endInset(direction: LayoutDirection): Int = if (direction == LayoutDirection.Rtl) left else right

    /**
     * This area of the whole window, seen from content that starts that far in from the window's
     * edges. In split screen the system keeps the content below the status bar, and that room
     * already covers the cutout there.
     */
    fun insideContent(left: Int, top: Int, right: Int, bottom: Int): ReaderViewport = copy(
        screen = screen.copy(
            width = (screen.width - (left - this.left).coerceAtLeast(0) - (right - this.right).coerceAtLeast(0))
                .coerceAtLeast(1),
            height = (screen.height - (top - this.top).coerceAtLeast(0) - (bottom - this.bottom).coerceAtLeast(0))
                .coerceAtLeast(1),
        ),
        left = (this.left - left).coerceAtLeast(0),
        top = (this.top - top).coerceAtLeast(0),
        right = (this.right - right).coerceAtLeast(0),
        bottom = (this.bottom - bottom).coerceAtLeast(0),
    )
}

/** What the reader's rotation button switches to: the way the screen isn't turned now. */
internal fun ReaderViewport.otherRotation(): Rotation =
    if (screen.width > screen.height) Rotation.Portrait else Rotation.Landscape

/** A screen rectangle in pixels that should not start the system edge back gesture. */
data class ReaderGestureRect(val left: Int, val top: Int, val right: Int, val bottom: Int)

/** Platform pieces the reader screen needs that commonMain can't touch. */
interface ReaderDisplay {
    /** The current page area and cutouts; recomposes when the screen changes. */
    @Composable
    fun viewport(): ReaderViewport

    /** Keeps the system bars hidden while [active], restoring them afterwards. */
    @Composable
    fun immersive(active: Boolean)

    /** Matches the system bars to a light or dark background; called once, for the screen on top. */
    @Composable
    fun systemBarAppearance(lightBackground: Boolean) {}

    /** Keeps the system edge back gesture out of small touch targets, such as selection handles. */
    @Composable
    fun excludeSystemGestures(rects: List<ReaderGestureRect>) {}

    /** Whether Android turns the screen when [readingEffects] asks for a rotation. */
    @Composable
    fun rotates(): Boolean = true

    /**
     * Applies the reader's screen and button behaviour while [active]: rotation,
     * keeping the screen awake and turning pages with the volume keys.
     */
    @Composable
    fun readingEffects(
        active: Boolean,
        rotation: Rotation,
        keepScreenOn: Boolean,
        volumeButtons: Boolean,
        onTurn: (forward: Boolean) -> Unit,
    ) {}

    /** The device's current time in its 12/24-hour format, such as "9:41". */
    @Composable
    fun clockText(): String = ""

    /** The device's battery percentage, or null when it is not known. */
    @Composable
    fun batteryPercent(): Int? = null
}

