package app.versoreader.shared.covers

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.i18n.tr
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.compose.AsyncImage
import coil3.compose.LocalPlatformContext
import coil3.decode.DataSource
import coil3.decode.ImageSource
import coil3.fetch.FetchResult
import coil3.fetch.Fetcher
import coil3.fetch.SourceFetchResult
import coil3.key.Keyer
import coil3.memory.MemoryCache
import coil3.request.CachePolicy
import coil3.request.ImageRequest
import coil3.request.Options
import coil3.request.crossfade
import coil3.size.SizeResolver
import kotlin.math.ceil
import okio.Buffer

/** The shared book cover corners, like a bound jacket. */
internal val CoverShape = RoundedCornerShape(topStart = 4.dp, topEnd = 9.dp, bottomEnd = 9.dp, bottomStart = 4.dp)

/**
 * What a cover's shadow is cast from. Android draws a shadow fast only for equal corners; from
 * [CoverShape] it builds every one again on each frame of a slide. These are its larger corners, so
 * the shadow never shows outside the cover's own.
 */
private val ShadowShape = RoundedCornerShape(9.dp)

/** A cover identified by its core cover key and size. */
private data class CoverKey(val key: String, val small: Boolean)

private class CoverKeyer : Keyer<CoverKey> {
    override fun key(data: CoverKey, options: Options): String = "verso-cover:${data.small}:${data.key}"
}

private class CoverFetcherFactory(private val loader: CoverLoader) : Fetcher.Factory<CoverKey> {
    override fun create(data: CoverKey, options: Options, imageLoader: ImageLoader): Fetcher =
        CoverFetcher(data.key, data.small, loader, options)
}

private class CoverFetcher(
    private val key: String,
    private val small: Boolean,
    private val loader: CoverLoader,
    private val options: Options,
) : Fetcher {
    override suspend fun fetch(): FetchResult? {
        val png = loader.load(key, small) ?: return null
        return SourceFetchResult(
            source = ImageSource(Buffer().apply { write(png) }, options.fileSystem),
            mimeType = "image/png",
            // Coming from the core's cache, not Coil's memory cache, so cold loads fade in.
            dataSource = DataSource.DISK,
        )
    }
}

/**
 * One ImageLoader with the core cover fetcher and a bounded memory cache.
 * Covers already live in the core's cache, so there is no second disk cache.
 * Create once in app scope and shut the old one down when the core reopens.
 */
fun versoImageLoader(context: PlatformContext, loader: CoverLoader): ImageLoader =
    ImageLoader.Builder(context)
        .components {
            add(CoverKeyer())
            add(CoverFetcherFactory(loader))
        }
        .memoryCache {
            MemoryCache.Builder().maxSizePercent(context, COVER_MEMORY_FRACTION).build()
        }
        .diskCachePolicy(CachePolicy.DISABLED)
        .build()

/** Share of the heap covers may hold in memory. */
internal const val COVER_MEMORY_FRACTION = 0.10

/** Duration for a cold cover fading in over its placeholder. */
private const val COVER_FADE_MS = 150

/** The letter drawn when a book has no cover art or its cover can't be read. */
internal fun coverPlaceholderInitial(title: String): String = title.trim().take(1).uppercase().ifEmpty { "?" }

/**
 * A drawn title cover's card and its ink, which draws the letter and the
 * outline around the card. The card is the theme's inverse surface, so it
 * stands out from the group tile a stack or mosaic draws behind it; the
 * outline keeps the cover apart from a reading page the card blends into,
 * when the app's mode and the reading theme differ.
 */
internal fun titleCoverColors(colors: ColorScheme): Pair<Color, Color> =
    colors.inverseSurface to colors.inverseOnSurface

/**
 * A book cover, or the shared placeholder when the art is absent or broken.
 * Its shadow is that of [ShadowShape]; [elevation] 0 casts none.
 */
@Composable
fun BookCover(
    coverKey: String?,
    title: String,
    imageLoader: ImageLoader,
    modifier: Modifier = Modifier,
    small: Boolean = false,
    elevation: Dp = 2.dp,
) {
    // The shadow leaves clipping to the one clip after it.
    val jacket = modifier.shadow(elevation, ShadowShape, clip = false).clip(CoverShape)
    if (coverKey.isNullOrBlank()) {
        CoverPlaceholder(title, jacket)
    } else {
        CoverArtwork(coverKey, title, imageLoader, small, jacket)
    }
}

/**
 * The cover's image, composed once: nothing here reads the load's state, so a
 * finished load only redraws. With the size already known, Coil answers from
 * its memory cache while the image attaches, before the first draw, so the
 * placeholder's letter is laid out only for a cover that isn't in memory.
 */
@Composable
private fun CoverArtwork(
    coverKey: String,
    title: String,
    imageLoader: ImageLoader,
    small: Boolean,
    modifier: Modifier,
) {
    val context = LocalPlatformContext.current
    val fadeMs = if (LocalReducedMotion.current) 0 else COVER_FADE_MS
    val request = remember(context, coverKey, small, fadeMs) {
        ImageRequest.Builder(context)
            .data(CoverKey(coverKey, small))
            .size(SizeResolver.ORIGINAL)
            // Coil doesn't fade covers from its memory cache.
            .crossfade(fadeMs)
            .build()
    }
    val placeholder = rememberTitleCoverPainter(title)
    AsyncImage(
        model = request,
        contentDescription = tr("book-cover", mapOf("title" to title)),
        imageLoader = imageLoader,
        modifier = modifier.background(MaterialTheme.colorScheme.surfaceVariant),
        placeholder = placeholder,
        error = placeholder,
        contentScale = ContentScale.Crop,
        clipToBounds = false,
    )
}

/** The title cover of a book that has no art. */
@Composable
private fun CoverPlaceholder(title: String, modifier: Modifier) {
    val description = tr("book-cover", mapOf("title" to title))
    val (card, ink) = titleCoverColors(MaterialTheme.colorScheme)
    Box(
        modifier.background(card)
            .border(1.dp, ink, CoverShape)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = coverPlaceholderInitial(title),
            style = MaterialTheme.typography.headlineMedium,
            color = ink,
        )
    }
}

private data class TitleCoverLook(
    val initial: String,
    val card: Color,
    val ink: Color,
    val style: TextStyle,
    val measurer: TextMeasurer,
)

@Composable
private fun rememberTitleCoverPainter(title: String): Painter {
    val (card, ink) = titleCoverColors(MaterialTheme.colorScheme)
    val look = rememberUpdatedState(
        TitleCoverLook(
            coverPlaceholderInitial(title), card, ink,
            MaterialTheme.typography.headlineMedium, rememberTextMeasurer(cacheSize = 1),
        ),
    )
    return remember { TitleCoverPainter(look) }
}

/**
 * Draws what [CoverPlaceholder] shows, for a cover that is loading or can't be
 * read. It reads its [look] while drawing: Coil keeps the painter it was given
 * when the load ended, so a new painter for new colors would never be drawn.
 */
private class TitleCoverPainter(private val look: State<TitleCoverLook>) : Painter() {
    private var alpha = 1f

    override val intrinsicSize: Size get() = Size.Unspecified

    override fun applyAlpha(alpha: Float): Boolean {
        this.alpha = alpha
        return true
    }

    override fun DrawScope.onDraw() {
        val look = look.value
        drawRect(look.card, alpha = alpha)
        // The cover's clip hides the outer half of this line.
        drawOutline(
            CoverShape.createOutline(size, layoutDirection, this), look.ink,
            alpha = alpha, style = Stroke(2 * ceil(1.dp.toPx())),
        )
        val letter = look.measurer.measure(
            look.initial, look.style,
            constraints = Constraints(maxWidth = ceil(size.width).toInt(), maxHeight = ceil(size.height).toInt()),
        )
        drawText(
            letter, look.ink,
            topLeft = Offset((size.width - letter.size.width) / 2, (size.height - letter.size.height) / 2),
            alpha = alpha,
        )
    }
}
