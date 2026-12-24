package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.dp
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons

/** A book footnote card over its page, kept off the marker and scrollable when long. */
@Composable
internal fun ReaderFootnotePopup(
    footnote: ReaderFootnoteUi,
    viewport: ReaderViewport,
    onGoTo: () -> Unit,
    onClose: () -> Unit,
) {
    val density = LocalDensity.current
    val startInset = with(density) { viewport.startInset(LocalLayoutDirection.current).toDp() }
    val endInset = with(density) { viewport.endInset(LocalLayoutDirection.current).toDp() }
    val topInset = with(density) { viewport.top.toDp() }
    val bottomInset = with(density) { viewport.bottom.toDp() }
    val outerPx = with(density) { 10.dp.toPx() }
    val gapPx = with(density) { 8.dp.toPx() }
    val minCardPx = with(density) { 120.dp.toPx() }
    val pageHeight = viewport.screen.height.toFloat().coerceAtLeast(1f)
    val anchorY = footnote.markerY.toFloat().coerceIn(0f, pageHeight)
    val cardAtBottom = anchorY < pageHeight / 2f
    val spacePx = if (cardAtBottom) pageHeight - anchorY - outerPx - gapPx else anchorY - outerPx - gapPx
    val limitPx = (pageHeight - outerPx * 2f).coerceAtLeast(1f)
    val maxHeightPx = spacePx.coerceIn(minOf(minCardPx, limitPx), limitPx)
    val maxHeight = with(density) { maxHeightPx.toDp() }
    val title = if (footnote.footnote.label.isBlank()) {
        tr("reader-footnote-label")
    } else {
        tr("reader-footnote-title", mapOf("label" to footnote.footnote.label))
    }
    Box(
        modifier = Modifier
            .fillMaxSize()
            .padding(
                start = startInset + Space.m,
                top = topInset + Space.s,
                end = endInset + Space.m,
                bottom = bottomInset + Space.s,
            ),
    ) {
        Surface(
            modifier = Modifier
                .align(if (cardAtBottom) Alignment.BottomCenter else Alignment.TopCenter)
                .fillMaxWidth()
                .heightIn(max = maxHeight)
                .blockPointerInput(),
            shape = Layout.cardShape,
            color = MaterialTheme.colorScheme.surface,
            tonalElevation = 3.dp,
            shadowElevation = 8.dp,
        ) {
            Column(modifier = Modifier.padding(start = Space.l, end = Space.s, top = Space.s, bottom = Space.s)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = title,
                        style = MaterialTheme.typography.titleMedium,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = onClose) {
                        Icon(VersoIcons.Close, contentDescription = tr("common-close"))
                    }
                }
                val paragraphs = footnote.footnote.paragraphs
                if (paragraphs.isEmpty()) {
                    Text(
                        text = tr("reader-footnote-empty"),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(start = Space.xs, end = Space.s, bottom = Space.s),
                    )
                } else {
                    Column(
                        modifier = Modifier
                            .weight(1f, fill = false)
                            .verticalScroll(rememberScrollState())
                            .padding(start = Space.xs, end = Space.s),
                    ) {
                        paragraphs.forEachIndexed { index, paragraph ->
                            Text(
                                text = paragraph,
                                style = MaterialTheme.typography.bodyMedium,
                                modifier = Modifier.padding(bottom = if (index == paragraphs.lastIndex) 4.dp else 10.dp),
                            )
                        }
                    }
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                ) {
                    TextButton(shape = Layout.controlShape, onClick = onGoTo) {
                        Text(tr("reader-footnote-go-to"))
                    }
                }
            }
        }
    }
}
