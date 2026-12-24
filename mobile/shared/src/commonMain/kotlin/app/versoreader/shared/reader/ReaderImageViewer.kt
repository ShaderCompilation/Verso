package app.versoreader.shared.reader

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Space
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * A book picture full screen on black. Rust decodes pictures opaque onto
 * white paper, so there is no transparency to show the theme through.
 */
@Composable
internal fun ReaderImageViewerOverlay(
    viewer: ReaderImageViewer,
    viewport: ReaderViewport,
    onClose: () -> Unit,
    onImageDisposed: (ImageBitmap) -> Unit,
) {
    val density = LocalDensity.current
    val topInset = with(density) { viewport.top.toDp() }
    val endInset = with(density) { viewport.endInset(LocalLayoutDirection.current).toDp() }
    val loadingLabel = tr("reader-image-loading")
    Box(modifier = Modifier.fillMaxSize().background(Color.Black).blockPointerInput()) {
        val bitmap = (viewer as? ReaderImageViewer.Shown)?.bitmap
        if (bitmap == null) {
            CircularProgressIndicator(
                color = Color.White,
                modifier = Modifier
                    .align(Alignment.Center)
                    .semantics { contentDescription = loadingLabel },
            )
        } else {
            ZoomableBookImage(bitmap)
            // The bitmap is recycled only once nothing draws it any more.
            val latestDisposed = rememberUpdatedState(onImageDisposed)
            DisposableEffect(bitmap) {
                onDispose { latestDisposed.value(bitmap) }
            }
        }
        IconButton(
            onClick = onClose,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = topInset + Space.s, end = endInset + Space.s),
        ) {
            Icon(VersoIcons.Close, contentDescription = tr("reader-image-close"), tint = Color.White)
        }
    }
}

@Composable
private fun ZoomableBookImage(bitmap: ImageBitmap) {
    val imageWidth = bitmap.width.toFloat().coerceAtLeast(1f)
    val imageHeight = bitmap.height.toFloat().coerceAtLeast(1f)
    var scale by remember(bitmap) { mutableFloatStateOf(1f) }
    var offset by remember(bitmap) { mutableStateOf(Offset.Zero) }
    Canvas(
        modifier = Modifier
            .fillMaxSize()
            .pointerInput(bitmap) {
                detectTapGestures(
                    onDoubleTap = { position ->
                        if (scale > 1.05f) {
                            scale = 1f
                            offset = Offset.Zero
                        } else {
                            val next = 2f
                            val center = Offset(size.width / 2f, size.height / 2f)
                            scale = next
                            offset = clampImageOffset(center - position, next, size, imageWidth, imageHeight)
                        }
                    },
                )
            }
            .pointerInput(bitmap) {
                detectTransformGestures { centroid, pan, zoom, _ ->
                    val old = scale
                    val next = (old * zoom).coerceIn(1f, 5f)
                    val center = Offset(size.width / 2f, size.height / 2f)
                    val adjusted = offset + pan + (centroid - center - offset) * (1f - next / old)
                    scale = next
                    offset = clampImageOffset(adjusted, next, size, imageWidth, imageHeight)
                }
            },
    ) {
        val fit = min(size.width / imageWidth, size.height / imageHeight)
        val baseWidth = imageWidth * fit
        val baseHeight = imageHeight * fit
        val dstWidth = (baseWidth * scale).roundToInt().coerceAtLeast(1)
        val dstHeight = (baseHeight * scale).roundToInt().coerceAtLeast(1)
        val left = ((size.width - dstWidth) / 2f + offset.x).roundToInt()
        val top = ((size.height - dstHeight) / 2f + offset.y).roundToInt()
        drawImage(
            image = bitmap,
            srcOffset = IntOffset.Zero,
            srcSize = IntSize(bitmap.width, bitmap.height),
            dstOffset = IntOffset(left, top),
            dstSize = IntSize(dstWidth, dstHeight),
            filterQuality = FilterQuality.Medium,
        )
    }
}

/** Keeps a zoomed picture inside the screen: its edges never come inside the viewport. */
private fun clampImageOffset(
    offset: Offset,
    scale: Float,
    size: IntSize,
    imageWidth: Float,
    imageHeight: Float,
): Offset {
    val viewWidth = size.width.toFloat()
    val viewHeight = size.height.toFloat()
    if (viewWidth <= 0f || viewHeight <= 0f) return Offset.Zero
    val fit = min(viewWidth / imageWidth, viewHeight / imageHeight)
    val maxX = ((imageWidth * fit * scale - viewWidth) / 2f).coerceAtLeast(0f)
    val maxY = ((imageHeight * fit * scale - viewHeight) / 2f).coerceAtLeast(0f)
    return Offset(offset.x.coerceIn(-maxX, maxX), offset.y.coerceIn(-maxY, maxY))
}
