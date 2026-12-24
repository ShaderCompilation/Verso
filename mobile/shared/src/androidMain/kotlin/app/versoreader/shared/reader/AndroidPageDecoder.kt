package app.versoreader.shared.reader

import android.content.Context
import android.content.pm.ApplicationInfo
import android.graphics.Bitmap
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import app.versoreader.shared.core.LentPixels
import app.versoreader.shared.core.PagePixels
import app.versoreader.shared.core.ReaderImage
import app.versoreader.shared.core.VersoLog
import app.versoreader.shared.traced
import java.nio.ByteBuffer
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.withContext

/** An area's bitmaps hold this many pixels squared: 4 MiB, and at most 4096 rows from 256 across. */
private const val STRIP_SIDE = 1024
private const val STRIP_PAUSE_MS = 8L

/** Copies page pixels into bitmaps off the main thread; app-scoped and keeps no activity. */
class AndroidPageDecoder(context: Context) : PageDecoder {
    private val debug: Boolean =
        (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0

    // No cancellation cuts the copy short: withContext returns only after it, and then the caller
    // closes the pixels.
    override suspend fun loadPage(pixels: LentPixels): PageBitmap? = withContext(Dispatchers.Default) {
        try {
            traced("verso.picture.decode") {
                val image = Bitmap.createBitmap(pixels.width, pixels.height, Bitmap.Config.ARGB_8888).asImageBitmap()
                pixels.copyTo(image, 0)
                PageBitmap(image)
            }
        } catch (t: Throwable) {
            VersoLog.e("Reader", "copying a page failed: $t")
            null
        }
    }

    // Only queues the upload on RenderThread, behind the frame it is drawing, so any thread may ask.
    override fun uploadPage(bitmap: ImageBitmap) = bitmap.asAndroidBitmap().prepareToDraw()

    override suspend fun decodePreview(pixels: PagePixels): PageBitmap? =
        decode(pixels.width, pixels.height, pixels.rgba, "preview", "verso.picture.preview")

    override suspend fun decodeImage(image: ReaderImage): PageBitmap? =
        decode(image.width, image.height, image.rgba, "image", "verso.picture.image")

    private val _memoryLow = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    override val memoryLow: Flow<Unit> = _memoryLow

    fun onMemoryLow() {
        _memoryLow.tryEmit(Unit)
    }

    override suspend fun loadArea(pixels: LentPixels, reuse: AreaBitmap?): AreaBitmap? =
        withContext(Dispatchers.Default) {
            try {
                // Every strip has the same memory, which fits fewer rows of a wider area.
                val rows = STRIP_SIDE * STRIP_SIDE / pixels.width
                val spare = reuse?.strips.orEmpty()
                val strips = (0 until pixels.height step rows).mapIndexed { index, top ->
                    val image = spare.getOrNull(index)
                        ?: Bitmap.createBitmap(STRIP_SIDE, STRIP_SIDE, Bitmap.Config.ARGB_8888).asImageBitmap()
                    val bitmap = image.asAndroidBitmap()
                    bitmap.reconfigure(pixels.width, min(rows, pixels.height - top), Bitmap.Config.ARGB_8888)
                    pixels.copyTo(image, top)
                    // Uploads it as a texture between frames rather than in the one that shows it.
                    bitmap.prepareToDraw()
                    // With an area on the screen, one upload in each gap between frames.
                    if (reuse != null) delay(STRIP_PAUSE_MS)
                    image
                }
                // A narrower or shorter area needs fewer of them; the next may need them all.
                AreaBitmap(strips + spare.drop(strips.size), rows)
            } catch (e: CancellationException) {
                throw e
            } catch (t: Throwable) {
                VersoLog.e("Reader", "copying an area failed: $t")
                null
            }
        }

    private suspend fun decode(width: Int, height: Int, rgba: ByteArray, what: String, trace: String): PageBitmap? =
        withContext(Dispatchers.Default) {
            try {
                if (width <= 0 || height <= 0) return@withContext null
                val bytes = width.toLong() * height.toLong() * 4
                if (bytes > Int.MAX_VALUE || rgba.size < bytes.toInt()) return@withContext null
                traced(trace) {
                    val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                    bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(rgba))
                    PageBitmap(bitmap.asImageBitmap())
                }
            } catch (t: Throwable) {
                VersoLog.e("Reader", "decoding a $what failed: $t")
                null
            }
        }

    override fun releaseImage(bitmap: ImageBitmap?) {
        val image = bitmap ?: return
        try {
            image.asAndroidBitmap().recycle()
        } catch (t: Throwable) {
            VersoLog.e("Reader", "freeing a picture failed: $t")
        }
    }

    override fun logDebug(component: String, message: String) {
        if (!debug) return
        VersoLog.i(component, message)
    }
}
