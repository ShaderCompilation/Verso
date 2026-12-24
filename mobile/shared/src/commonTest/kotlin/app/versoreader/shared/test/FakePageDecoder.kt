package app.versoreader.shared.test

import androidx.compose.ui.graphics.ImageBitmap
import app.versoreader.shared.core.LentPixels
import app.versoreader.shared.core.PagePixels
import app.versoreader.shared.core.ReaderImage
import app.versoreader.shared.reader.AreaBitmap
import app.versoreader.shared.reader.PageBitmap
import app.versoreader.shared.reader.PageDecoder
import kotlinx.coroutines.flow.MutableSharedFlow

/** A page decoder with no graphics backend that records debug log lines. */
class FakePageDecoder : PageDecoder {
    val logs = mutableListOf<String>()
    var imageDecodeResult: PageBitmap? = PageBitmap(null)
    var imageDecodes = 0
    var releasedImages = 0

    /** What a page's copy does; [pageCopies] counts those begun. */
    var pageCopy: suspend () -> PageBitmap? = { PageBitmap(null) }
    var pageCopies = 0

    override suspend fun loadPage(pixels: LentPixels): PageBitmap? {
        pageCopies += 1
        return pageCopy()
    }

    /** The page bitmaps whose upload was asked for, in order. */
    val uploads = mutableListOf<ImageBitmap>()

    override fun uploadPage(bitmap: ImageBitmap) {
        uploads += bitmap
    }

    override suspend fun decodePreview(pixels: PagePixels): PageBitmap? = PageBitmap(null)

    override suspend fun decodeImage(image: ReaderImage): PageBitmap? {
        imageDecodes += 1
        return imageDecodeResult
    }

    /** The bitmaps areas were copied into, in order, and which of them were reused. */
    val areaBitmaps = mutableListOf<AreaBitmap>()
    var areaReuses = 0
    /** How many of the next copies fail, as when memory runs out. */
    var areaFailures = 0
    override val memoryLow = MutableSharedFlow<Unit>()

    override suspend fun loadArea(pixels: LentPixels, reuse: AreaBitmap?): AreaBitmap? {
        if (reuse != null) areaReuses += 1
        if (areaFailures > 0) {
            areaFailures -= 1
            return null
        }
        return (reuse ?: AreaBitmap(listOf(FakeImageBitmap()), pixels.height)).also { areaBitmaps += it }
    }

    override fun releaseImage(bitmap: ImageBitmap?) {
        releasedImages += 1
    }

    override fun logDebug(component: String, message: String) {
        logs += "$component: $message"
    }
}
