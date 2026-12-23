package app.versoreader.shared.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextIndent
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import app.versoreader.shared.core.PageLayoutSettings
import app.versoreader.shared.core.ProgressLineMode
import app.versoreader.shared.reader.FURNITURE_TEXT_HALF_DP
import app.versoreader.shared.reader.HeaderBeside
import app.versoreader.shared.reader.HeaderBesideCamera
import app.versoreader.shared.reader.ReaderViewport
import app.versoreader.shared.reader.furniturePlacement
import app.versoreader.shared.reader.headerBesideCamera
import app.versoreader.shared.reader.MM_TO_DP
import app.versoreader.shared.reader.BAR_MM
import app.versoreader.shared.reader.BAR_PAD_MM
import kotlin.math.roundToInt
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.TextAlignment
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.TypographySettings
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.dimAlpha
import app.versoreader.shared.design.highlightFill
import app.versoreader.shared.design.highlightLine
import app.versoreader.shared.design.paperPreviewColors
import app.versoreader.shared.design.rememberBookFontFamily
import app.versoreader.shared.i18n.LocalStrings

/** The open book's page and furniture for the Page layout preview, when opened from the reader. */
data class PageLayoutPreviewData(
    val bitmap: ImageBitmap?,
    val chrome: ReaderChrome?,
    val paper: Theme,
    val title: String,
    val authors: String,
    val rtl: Boolean = false,
    /** Whether the book's lines start at the right, whichever way its pages turn. */
    val linesRtl: Boolean = false,
    /** A PDF or comic, which the text margins don't move. */
    val fixed: Boolean = false,
)

/**
 * The open book's page for the Text page's pinned preview; null when no book
 * with real text is open, and the preview then draws the sample text instead.
 */
data class TextPreviewData(val bitmap: ImageBitmap?)

/**
 * The paper card both pinned previews share: rounded corners, the paper's
 * colour and a hairline border.
 */
@Composable
private fun PreviewCard(
    background: Color,
    border: Color,
    minHeight: androidx.compose.ui.unit.Dp,
    /** The reading brightness's black layer over the card. */
    dim: Float = 0f,
    padding: androidx.compose.ui.unit.Dp = 6.dp,
    content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = minHeight)
            .clip(Layout.cardShape)
            .drawWithContent {
                drawContent()
                if (dim > 0f) drawRect(Color.Black.copy(alpha = dim))
            }
            .background(background)
            .border(1.dp, border, Layout.cardShape)
            .padding(vertical = padding),
        verticalArrangement = Arrangement.spacedBy(Space.xs),
        content = content,
    )
}

/** The last page the Page layout preview drew, and the layout it was laid out with. */
private class DrawnPage {
    var bitmap: ImageBitmap? = null
    var layout: PageLayoutSettings? = null
}

/** The margins the engine lays text out with: a side with a bar or line keeps room for it (core `text_margins`). */
private fun PageLayoutSettings.textMargins(): Triple<Int, Int, Int> {
    val topTaken = top.on || progress == ProgressLineMode.Top
    val bottomTaken = bottom.on || progress == ProgressLineMode.Bottom
    return Triple(
        marginsSides,
        if (topTaken) maxOf(marginsTop, BAR_PAD_MM) else marginsTop,
        if (bottomTaken) maxOf(marginsBottom, BAR_PAD_MM) else marginsBottom,
    )
}

/**
 * The Page layout page's pinned preview: the top of the open page, or the
 * sample text without a book, at near its real size, with the header over it
 * or above it beside the camera, and the bottom margin, footer and bar under
 * it. While a margin slider moves ([draft]), the page already drawn is only
 * shifted and cropped; its new layout comes when the slider is let go.
 */
@Composable
internal fun PageLayoutPreview(
    settings: PhoneSettings,
    draft: PageLayoutSettings?,
    preview: PageLayoutPreviewData?,
    fonts: List<BookFont>,
    appDark: Boolean,
    viewport: ReaderViewport?,
    clockText: String,
    batteryPercent: Int?,
    modifier: Modifier = Modifier,
) {
    val strings = LocalStrings.current
    val layout = draft ?: settings.pageLayout
    val shown = settings.copy(pageLayout = layout)
    // The page is laid out without a header that goes beside the camera.
    val headerOutside = viewport?.screen?.headerOutside == true
    val onPage = { it: PageLayoutSettings -> if (headerOutside) it.copy(top = it.top.copy(on = false)) else it }
    val paper = preview?.paper ?: settings.readingTheme(appDark)
    val colors = paperPreviewColors(paper)
    val ink = colors.text
    val chrome = preview?.chrome
    val fieldText = { field: ReaderBarField ->
        if (field == ReaderBarField.Nothing) {
            ""
        } else {
            readerBarText(
                field = field,
                chrome = chrome,
                strings = strings,
                clockText = clockText,
                batteryPercent = batteryPercent,
                placeholder = chrome == null,
            )
        }
    }
    // A relayout leaves the preview without a page for a moment: keep the old one, moved.
    val drawn = remember { DrawnPage() }
    preview?.bitmap?.let {
        if (it !== drawn.bitmap) {
            drawn.bitmap = it
            drawn.layout = onPage(settings.pageLayout)
        }
    }
    val bitmap = drawn.bitmap.takeIf { preview != null }
    val fixed = preview?.fixed == true
    val window = LocalWindowInfo.current.containerDpSize
    val height = (window.height * 0.3f).coerceIn(140.dp, 260.dp)
    BoxWithConstraints(modifier.fillMaxWidth().padding(top = Space.xs, bottom = Space.xs)) {
        val density = LocalDensity.current
        val pageWidth = bitmap?.let { with(density) { it.width.toDp() } } ?: window.width
        val scale = (maxWidth / pageWidth).coerceAtMost(1f)
        PreviewCard(colors.background, ink.copy(alpha = 0.16f), 0.dp, dimAlpha(settings.brightness), padding = 0.dp) {
            // Everything inside is sized as on the reader's page, then scaled with it.
            CompositionLocalProvider(
                LocalDensity provides Density(density.density * scale, density.fontScale),
                LocalLayoutDirection provides LayoutDirection.Ltr,
            ) {
                val pageDensity = LocalDensity.current
                val place = furniturePlacement(layout, fixed)
                val textSize = (12f * pageDensity.fontScale.coerceAtMost(1.3f) / pageDensity.fontScale).sp
                val lineHeight = with(pageDensity) { (FURNITURE_TEXT_HALF_DP * 2f).dp.toSp() }
                val total = height / scale
                val headerText = fieldText(shown.headerField)
                val beside = viewport?.takeIf { headerOutside }
                    ?.let { headerBesideCamera(it, place.side, preview?.linesRtl == true) }
                Column(Modifier.fillMaxWidth().height(total)) {
                    if (beside != null) {
                        CameraStrip(viewport, beside, ink) {
                            val align = if (beside.alignRight) TextAlign.Right else TextAlign.Left
                            FurnitureText(headerText, ink, textSize, lineHeight, align, Modifier.fillMaxWidth())
                        }
                    }
                    Box(Modifier.fillMaxWidth().weight(1f).clipToBounds()) {
                        PreviewPage(shown.copy(pageLayout = onPage(layout)), preview, bitmap, drawn.layout, fonts, ink, colors.background)
                        if (beside == null && headerText.isNotEmpty()) {
                            Box(
                                Modifier
                                    .align(Alignment.TopCenter)
                                    .fillMaxWidth()
                                    .padding(horizontal = place.side.dp)
                                    .height((place.headerCenter * 2f).dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                FurnitureText(headerText, ink, textSize, lineHeight, TextAlign.Center, Modifier.fillMaxWidth())
                            }
                        }
                    }
                    Box(Modifier.fillMaxWidth().height(minOf(place.footerRoom.dp, total * 0.6f))) {
                        val style = shown.progressBarStyle
                        if (style != ProgressBarStyle.Off) {
                            val book = settings.progressScope == ProgressScope.Book
                            val fraction = if (chrome != null) {
                                if (book) chrome.bookProgress else chrome.chapterProgress
                            } else {
                                if (book) PREVIEW_BOOK_PROGRESS else PREVIEW_CHAPTER_PROGRESS
                            }
                            val ticks = chrome?.ticks ?: PREVIEW_TICKS
                            Box(
                                Modifier
                                    .align(Alignment.BottomCenter)
                                    .fillMaxWidth()
                                    .padding(horizontal = place.side.dp)
                                    .height((place.lineCenter * 2f).dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                ProgressTrack(
                                    fraction = fraction / 10_000f,
                                    ticks = if (book && style == ProgressBarStyle.Chapters) ticks else emptyList(),
                                    trackColor = ink.copy(alpha = 0.18f),
                                    fillColor = ink.copy(alpha = 0.80f),
                                    rtl = preview?.rtl ?: false,
                                )
                            }
                        }
                        val leftText = fieldText(shown.footerLeftField)
                        val rightText = fieldText(shown.footerRightField)
                        if (leftText.isNotEmpty() || rightText.isNotEmpty()) {
                            Row(
                                Modifier
                                    .align(Alignment.BottomCenter)
                                    .fillMaxWidth()
                                    .padding(
                                        start = place.side.dp,
                                        end = place.side.dp,
                                        bottom = (place.footerCenter - FURNITURE_TEXT_HALF_DP).coerceAtLeast(0f).dp,
                                    )
                                    .height((FURNITURE_TEXT_HALF_DP * 2f).dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                FurnitureText(leftText, ink, textSize, lineHeight, TextAlign.Start, Modifier.weight(1f))
                                FurnitureText(rightText, ink, textSize, lineHeight, TextAlign.End, Modifier.weight(1f))
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The strip above the page, with the camera marked and the header beside it. */
@Composable
private fun CameraStrip(viewport: ReaderViewport, place: HeaderBeside, ink: Color, header: @Composable () -> Unit) {
    val dp = 160f / viewport.screen.dpi.coerceAtLeast(1)
    Box(Modifier.fillMaxWidth().height(place.height.dp).clipToBounds()) {
        viewport.camera?.let { camera ->
            val room = (camera.right - camera.left) * dp
            val side = minOf(room, place.height * 0.6f)
            // Its bounds reach up to the screen's edge: a camera narrower than that is drawn round.
            val width = if (room > place.height) room else side
            Box(
                Modifier
                    .offset(x = (camera.left * dp + (room - width) / 2f).dp)
                    .align(Alignment.CenterStart)
                    .size(width.dp, side.dp)
                    .background(ink.copy(alpha = 0.16f), RoundedCornerShape(50)),
            )
        }
        HeaderBesideCamera(place, header)
    }
}

@Composable
private fun FurnitureText(
    text: String,
    ink: Color,
    size: TextUnit,
    lineHeight: TextUnit,
    align: TextAlign,
    modifier: Modifier,
) {
    Text(
        text = text,
        color = ink.copy(alpha = 0.75f),
        fontSize = size,
        lineHeight = lineHeight,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        textAlign = align,
        modifier = modifier,
    )
}

/** The page itself, above the footer's room: the open book's, moved by a margin change, or the sample. */
@Composable
private fun BoxScope.PreviewPage(
    settings: PhoneSettings,
    preview: PageLayoutPreviewData?,
    bitmap: ImageBitmap?,
    drawnLayout: PageLayoutSettings?,
    fonts: List<BookFont>,
    ink: Color,
    background: Color,
) {
    val (sides, top, _) = settings.pageLayout.textMargins()
    // The sample has no engine to keep the header's room under the margin.
    val headerRoom = if (settings.pageLayout.top.on) BAR_MM else 0f
    val margins = PaddingValues(
        start = (sides * MM_TO_DP).dp,
        end = (sides * MM_TO_DP).dp,
        top = ((top + headerRoom) * MM_TO_DP).dp,
    )
    when {
        bitmap != null -> {
            // PDFs and comics ignore the text margins.
            val drawnMargins = drawnLayout?.textMargins()?.takeIf { preview?.fixed != true }
            Canvas(Modifier.fillMaxSize()) {
                val mm = MM_TO_DP.dp.toPx()
                val pageSize = IntSize(size.width.roundToInt(), (bitmap.height * size.width / bitmap.width).roundToInt())
                val dx = drawnMargins?.let { (sides - it.first) * mm } ?: 0f
                val dy = drawnMargins?.let { (top - it.second) * mm } ?: 0f
                if (dx == 0f && dy == 0f) {
                    drawImage(bitmap, dstSize = pageSize)
                } else {
                    clipRect(left = sides * mm, top = top * mm, right = size.width - sides * mm) {
                        translate(dx, dy) { drawImage(bitmap, dstSize = pageSize) }
                    }
                }
            }
        }
        preview != null -> PlaceholderLines(ink.copy(alpha = 0.16f))
        else -> {
            val columns = if (settings.pageLayout.twoPages && LocalWindowInfo.current.containerDpSize.let {
                    it.width > it.height && it.width >= 560.dp
                }
            ) {
                2
            } else {
                1
            }
            Row(Modifier.fillMaxSize()) {
                repeat(columns) {
                    TextSample(settings.typography, ink, fonts, Modifier.weight(1f).fillMaxHeight(), margins, scrolls = false)
                }
            }
        }
    }
    // The page is cut here: fade it out rather than slice a line in half.
    Box(
        Modifier
            .align(Alignment.BottomCenter)
            .fillMaxWidth()
            .height(16.dp)
            .background(Brush.verticalGradient(listOf(background.copy(alpha = 0f), background))),
    )
}

/**
 * The Text page's pinned preview. With a real book open it shows that book's
 * page (or, while a control is dragged, the passage laid out with the unsaved
 * settings). Without one, it draws the sample text with the chosen settings.
 * The preview is dimmed by the reading brightness, as the reader page is.
 */
@Composable
internal fun TextPreview(
    settings: PhoneSettings,
    draft: TextDraft?,
    preview: TextPreviewData?,
    fonts: List<BookFont>,
    appDark: Boolean,
    modifier: Modifier = Modifier,
) {
    val typography = draft?.typography ?: settings.typography
    val brightness = draft?.brightness ?: settings.brightness
    val colors = paperPreviewColors(settings.readingTheme(appDark))
    val height = (LocalWindowInfo.current.containerDpSize.height * 0.28f).coerceIn(110.dp, 240.dp)
    Box(modifier.fillMaxWidth().padding(top = Space.xs, bottom = Space.xs)) {
        PreviewCard(colors.background, colors.text.copy(alpha = 0.16f), 0.dp, dimAlpha(brightness)) {
            Box(Modifier.fillMaxWidth().height(height).clipToBounds()) {
                if (preview != null) {
                    if (preview.bitmap != null) {
                        Image(
                            bitmap = preview.bitmap,
                            contentDescription = null,
                            // The top of the page at nearly its real size: a
                            // whole page would be too small to judge.
                            contentScale = ContentScale.FillWidth,
                            alignment = Alignment.TopCenter,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        PlaceholderLines(colors.text.copy(alpha = 0.16f))
                    }
                } else {
                    TextSample(
                        typography = typography,
                        ink = colors.text,
                        fonts = fonts,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        }
    }
}

/**
 * The sample the Text page shows with no book, or with a PDF or comic: a
 * heading, a paragraph and a quotation drawn with the chosen settings. It
 * needn't match the engine exactly; word spacing and hyphenation have no
 * Compose equivalent and stay out.
 */
@Composable
private fun TextSample(
    typography: TypographySettings,
    ink: Color,
    fonts: List<BookFont>,
    modifier: Modifier = Modifier,
    padding: PaddingValues = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
    scrolls: Boolean = true,
) {
    val strings = LocalStrings.current
    val family = rememberBookFontFamily(fonts.firstOrNull { it.name == effectiveTypeface(typography.font, false) })
    // The engine's points are physical: 72 to an inch of 160 dp, whatever the system's font size.
    val sizeDp = (typography.sizePt * 160f / 72f).dp
    val size = with(LocalDensity.current) { sizeDp.toSp() }
    val lineHeight = size * (typography.lineSpacing / 100f)
    val weight = FontWeight(typography.weight.coerceIn(1, 1000))
    val align = when (typography.alignment) {
        TextAlignment.Book, TextAlignment.Justify -> TextAlign.Justify
        TextAlignment.Left -> TextAlign.Start
    }
    val spaced = typography.paragraphs == ParagraphsMode.Spaced
    val indent = when {
        typography.paragraphs == ParagraphsMode.Indented -> 1.2f
        spaced && typography.spacedIndent -> 1.2f
        else -> 0f
    }
    val gap = if (spaced) sizeDp * (typography.paragraphSpacing / 100f) else 0.dp
    Column(
        modifier = modifier
            .then(
                if (scrolls) {
                    Modifier.verticalScroll(rememberScrollState())
                } else {
                    Modifier.wrapContentHeight(Alignment.Top, unbounded = true)
                },
            )
            .padding(padding),
        verticalArrangement = Arrangement.spacedBy(gap),
    ) {
        Text(
            text = strings.t("settings-preview-heading"),
            color = ink,
            fontFamily = family,
            fontSize = size * 1.2f,
            lineHeight = lineHeight * 1.2f,
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth(),
        )
        Text(
            text = strings.t("settings-preview-paragraph"),
            color = ink,
            fontFamily = family,
            fontSize = size,
            lineHeight = lineHeight,
            fontWeight = weight,
            textAlign = align,
            style = TextStyle(textIndent = TextIndent(firstLine = indent.em)),
        )
        Text(
            text = strings.t("settings-preview-quote"),
            color = ink,
            fontFamily = family,
            fontSize = size,
            lineHeight = lineHeight,
            fontWeight = weight,
            modifier = Modifier.padding(start = 16.dp, end = 16.dp),
        )
    }
}

@Composable
private fun PlaceholderLines(color: Color, twoColumns: Boolean = false) {
    if (!twoColumns) {
        PlaceholderColumn(color, Modifier.fillMaxSize())
        return
    }
    Row(
        modifier = Modifier.fillMaxSize(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PlaceholderColumn(color, Modifier.weight(1f).fillMaxSize())
        Box(Modifier.width(1.dp).height(46.dp).background(color))
        PlaceholderColumn(color, Modifier.weight(1f).fillMaxSize())
    }
}

@Composable
private fun PlaceholderColumn(color: Color, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
    ) {
        listOf(1f, 0.86f, 0.72f).forEach { share ->
            Box(
                Modifier
                    .fillMaxWidth(share)
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(color),
            )
        }
    }
}

/**
 * The Highlights page's live preview: the sample sentence on the reading
 * paper with its phrase drawn in the chosen style and colour, as the page
 * draws it (verso-core's tints).
 */
@Composable
internal fun HighlightsPreview(
    settings: PhoneSettings,
    fonts: List<BookFont>,
    appDark: Boolean,
    modifier: Modifier = Modifier,
) {
    val strings = LocalStrings.current
    val colors = paperPreviewColors(settings.readingTheme(appDark))
    val dark = colors.background.luminance() < 0.5f
    val typography = settings.typography
    val family = rememberBookFontFamily(fonts.firstOrNull { it.name == effectiveTypeface(typography.font, false) })
    val sizeDp = (typography.sizePt * 160f / 72f).dp
    val size = with(LocalDensity.current) { sizeDp.toSp() }
    val mark = settings.highlight
    val before = strings.t("settings-highlight-preview-before") + " "
    val text = buildAnnotatedString {
        append(before)
        val fill = if (mark.style == HighlightStyle.Highlight) highlightFill(mark.color, dark) else Color.Unspecified
        withStyle(SpanStyle(background = fill)) { append(strings.t("settings-highlight-preview-mark")) }
    }
    val line = highlightLine(mark.color, dark)
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    Box(modifier.fillMaxWidth().padding(top = Space.xs, bottom = Space.xs)) {
        PreviewCard(colors.background, colors.text.copy(alpha = 0.16f), 88.dp, dimAlpha(settings.brightness)) {
            Text(
                text = text,
                color = colors.text,
                fontFamily = family,
                fontSize = size,
                lineHeight = size * (typography.lineSpacing / 100f),
                onTextLayout = { layout = it },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 12.dp)
                    .drawWithContent {
                        drawContent()
                        val laid = layout ?: return@drawWithContent
                        if (mark.style == HighlightStyle.Highlight) return@drawWithContent
                        markedLines(laid, before.length, laid.layoutInput.text.length).forEach { area ->
                            val share = if (mark.style == HighlightStyle.Underline) 0.9f else 0.55f
                            val y = area.top + area.height * share
                            drawLine(line, Offset(area.left, y), Offset(area.right, y), (area.height * 0.06f).coerceAtLeast(1f))
                        }
                    },
            )
        }
    }
}

/** The area characters [start] until [end] take on each line of [layout]. */
private fun markedLines(layout: TextLayoutResult, start: Int, end: Int): List<Rect> =
    (start until end).groupBy(layout::getLineForOffset).values.map { offsets ->
        val boxes = offsets.map(layout::getBoundingBox)
        Rect(boxes.minOf { it.left }, boxes.minOf { it.top }, boxes.maxOf { it.right }, boxes.maxOf { it.bottom })
    }

@Composable
internal fun ProgressTrack(
    fraction: Float,
    ticks: List<Int>,
    trackColor: Color,
    fillColor: Color,
    rtl: Boolean,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier.fillMaxWidth().height(6.dp)) {
        val thickness = 2.dp.toPx()
        val top = (size.height - thickness) / 2f
        val lineSize = Size(size.width, thickness)
        val radius = thickness / 2f
        val corners = CornerRadius(radius, radius)
        drawRoundRect(color = trackColor, topLeft = Offset(0f, top), size = lineSize, cornerRadius = corners)
        val width = size.width * fraction.coerceIn(0f, 1f)
        if (width > 0f) {
            val left = if (rtl) size.width - width else 0f
            drawRoundRect(
                color = fillColor,
                topLeft = Offset(left, top),
                size = Size(width, thickness),
                cornerRadius = corners,
            )
        }
        for (tick in ticks) {
            val share = (tick / 10_000f).coerceIn(0f, 1f)
            val x = if (rtl) size.width * (1f - share) else size.width * share
            drawLine(
                color = fillColor.copy(alpha = 0.85f),
                start = Offset(x, 0f),
                end = Offset(x, size.height),
                strokeWidth = 1.5.dp.toPx(),
            )
        }
    }
}