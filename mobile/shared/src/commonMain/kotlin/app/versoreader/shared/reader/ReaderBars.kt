package app.versoreader.shared.reader

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.tappableElement
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.SHORT_MS
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.PressSurface
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.settings.ReaderBarField
import app.versoreader.shared.settings.readerBarText
import kotlin.math.roundToInt

private val TOP_BAR_HEIGHT = 52.dp

/** Larger system text than this gives the chapter a line of its own. */
private const val STACKED_FONT_SCALE = 1.3f

/** How much of a bar's own color covers the page, where its text stays readable. */
private const val BAR_ALPHA = 0.95f
private const val BAR_TEXT_CONTRAST = 4.5f

/** Where a bar sits: against an edge of the screen, or over the page by itself. */
internal enum class ReaderBarEdge { Top, Bottom, None }

/**
 * The opacity of the reader's bars in [scheme]: slightly see-through, or opaque
 * where a black or white page behind would take the text below 4.5:1. Text in
 * the accent color must sit on an opaque container, never on the bar itself.
 */
internal fun barAlpha(scheme: ColorScheme): Float {
    val surface = scheme.surface.copy(alpha = BAR_ALPHA)
    val readable = listOf(Color.Black, Color.White).all { page ->
        val behind = surface.compositeOver(page).luminance()
        listOf(scheme.onSurface, scheme.onSurfaceVariant).all { text ->
            val ink = text.luminance()
            (maxOf(ink, behind) + 0.05f) / (minOf(ink, behind) + 0.05f) >= BAR_TEXT_CONTRAST
        }
    }
    return if (readable) BAR_ALPHA else 1f
}

/** The line of a surface at the bottom: along its top and corners only, not down the sides of the screen. */
@Composable
internal fun bottomSurfaceBorder(): BorderStroke {
    val line = MaterialTheme.colorScheme.outlineVariant
    val corner = with(LocalDensity.current) { Layout.cardCorner.toPx() }
    return BorderStroke(1.dp, Brush.verticalGradient(listOf(line, line.copy(alpha = 0f)), endY = corner))
}

/** The look the reader's bars share. A line marks the edge: a shadow would show through. */
@Composable
internal fun ReaderBarSurface(edge: ReaderBarEdge, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val alpha = remember(scheme) { barAlpha(scheme) }
    val line = scheme.outlineVariant
    Surface(
        modifier = modifier
            .blockPointerInput()
            .drawWithContent {
                drawContent()
                if (edge == ReaderBarEdge.Top) {
                    val width = 1.dp.toPx()
                    drawRect(line, topLeft = Offset(0f, size.height - width), size = Size(size.width, width))
                }
            },
        shape = when (edge) {
            ReaderBarEdge.Top -> RectangleShape
            ReaderBarEdge.Bottom -> RoundedCornerShape(topStart = Layout.cardCorner, topEnd = Layout.cardCorner)
            ReaderBarEdge.None -> Layout.cardShape
        },
        color = scheme.surface.copy(alpha = alpha),
        contentColor = scheme.onSurface,
        border = when (edge) {
            ReaderBarEdge.Top -> null
            ReaderBarEdge.Bottom -> bottomSurfaceBorder()
            ReaderBarEdge.None -> BorderStroke(1.dp, line)
        },
        content = content,
    )
}

/** The page, the chapter and the time left. The page opens Go to and the chapter Contents. */
@Composable
private fun ReaderPlaceLine(
    page: String,
    chapter: String,
    end: String,
    onGoTo: () -> Unit,
    onContents: () -> Unit,
) {
    val stacked = LocalDensity.current.fontScale >= STACKED_FONT_SCALE
    val chapterText: @Composable (Modifier) -> Unit = { modifier ->
        Box(
            modifier = modifier
                .heightIn(min = Layout.touchTarget)
                .clickable(onClickLabel = tr("reader-contents"), role = Role.Button, onClick = onContents),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = chapter,
                style = MaterialTheme.typography.titleSmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        }
    }
    if (stacked) chapterText(Modifier.fillMaxWidth())
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget),
        horizontalArrangement = Arrangement.spacedBy(Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (page.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .heightIn(min = Layout.touchTarget)
                    .widthIn(min = Layout.touchTarget)
                    .clickable(onClickLabel = tr("reader-go-to"), role = Role.Button, onClick = onGoTo),
                contentAlignment = Alignment.CenterStart,
            ) {
                Text(
                    text = page,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (stacked) Spacer(Modifier.weight(1f)) else chapterText(Modifier.weight(1f))
        if (end.isNotEmpty()) {
            Text(
                text = end,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** The controls over the page: the book's bar at the top and the reading tools at the bottom. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ReaderBars(
    visible: Boolean,
    state: ReaderUiState,
    annotations: ReaderAnnotationUi,
    viewport: ReaderViewport,
    actions: ReaderActions,
    /** The height in pixels of the tools and the Return button above them. */
    onToolsHeight: (Int) -> Unit,
) {
    val density = LocalDensity.current
    // The system bars show with the controls. Navigation buttons need clearing, the gesture handle doesn't.
    val insets = WindowInsets(viewport.left, viewport.top, viewport.right, viewport.bottom)
        .union(WindowInsets.statusBars)
        .union(WindowInsets.tappableElement)
    val gutter = with(density) { viewport.screen.width.toDp() } * 0.05f
    val headOffset = with(density) { 70.dp.roundToPx() }
    val toolsOffset = with(density) { 60.dp.roundToPx() }
    val reducedMotion = LocalReducedMotion.current
    val enterMs = if (reducedMotion) 0 else STANDARD_MS
    val exitMs = if (reducedMotion) 0 else SHORT_MS
    val progressLabel = tr("reader-progress")
    val page = state.page?.page
    val layout = state.layout
    val rtl = layout?.rtl == true
    val bookDirection = if (rtl) LayoutDirection.Rtl else LayoutDirection.Ltr
    val contents = state.contents?.takeIf { page != null && it.generation == page.generation }
    val entries = contents?.entries.orEmpty()
    val currentSection = if (page != null) entries.indexOfLast { it.page <= page.page } else -1
    val chapterTitle = entries.getOrNull(currentSection)?.title?.takeIf { it.isNotBlank() }
        ?: layout?.title?.takeIf { it.isNotBlank() }
        ?: tr("reader-contents")
    val hasPreviousChapter = page != null && chapterTarget(entries, page.page, forward = false) != null
    val hasNextChapter = page != null && chapterTarget(entries, page.page, forward = true) != null
    val snapshot = annotations.annotations
    val bookmarked = snapshot != null && page != null &&
        snapshot.generation == page.generation &&
        snapshot.bookmarkedPages.contains(page.page)
    val canBookmark = snapshot != null && snapshot.ready && !snapshot.resolving && page != null &&
        snapshot.generation == page.generation
    val pageProgress = page?.progress ?: 0
    var sliderValue by remember { mutableFloatStateOf(0f) }
    var sliderDragging by remember { mutableStateOf(false) }
    LaunchedEffect(visible) {
        if (!visible) {
            sliderDragging = false
            sliderValue = pageProgress.toFloat()
        }
    }
    LaunchedEffect(pageProgress, page?.generation) {
        if (!sliderDragging) sliderValue = pageProgress.toFloat()
    }
    val sliderPreview = if (sliderDragging) {
        previewSliderPosition(
            progress = sliderValue.roundToInt(),
            layout = layout,
            contents = contents,
            chrome = state.chrome,
        )
    } else {
        null
    }
    val shownChapterTitle = sliderPreview?.chapter ?: chapterTitle
    val strings = LocalStrings.current
    val shownTimeLeft = if (!sliderDragging) {
        state.chrome?.takeIf { layout != null && it.generation == layout.generation }
            ?.let { readerBarText(ReaderBarField.ChapterTime, it, strings, "", null) }
            .orEmpty()
    } else {
        ""
    }
    Box(modifier = Modifier.fillMaxSize()) {
        AnimatedVisibility(
            visible = visible,
            enter = slideInVertically(
                animationSpec = tween(enterMs, easing = StandardEasing),
                initialOffsetY = { -headOffset },
            ) + fadeIn(tween(enterMs)),
            exit = slideOutVertically(
                animationSpec = tween(exitMs, easing = StandardEasing),
                targetOffsetY = { -headOffset },
            ) + fadeOut(tween(exitMs)),
            modifier = Modifier.align(Alignment.TopCenter),
        ) {
            ReaderBarSurface(ReaderBarEdge.Top, Modifier.fillMaxWidth()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(insets.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal).asPaddingValues())
                        .height(TOP_BAR_HEIGHT)
                        .padding(horizontal = Space.m),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s),
                ) {
                    IconButton(onClick = actions.onBack, modifier = Modifier.size(Layout.touchTarget)) {
                        Icon(VersoIcons.Back, contentDescription = tr("reader-back"))
                    }
                    Text(
                        text = layout?.title.orEmpty(),
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    actions.onRotate?.let { onRotate ->
                        val next = viewport.otherRotation()
                        IconButton(onClick = { onRotate(next) }, modifier = Modifier.size(Layout.touchTarget)) {
                            Icon(
                                VersoIcons.Rotate,
                                contentDescription = tr(
                                    if (next == Rotation.Portrait) "reader-rotate-portrait" else "reader-rotate-landscape",
                                ),
                            )
                        }
                    }
                    IconButton(onClick = actions.onSearch, modifier = Modifier.size(Layout.touchTarget)) {
                        Icon(VersoIcons.Search, contentDescription = tr("reader-search"))
                    }
                    IconButton(
                        onClick = actions.onBookmark,
                        enabled = canBookmark,
                        modifier = Modifier.size(Layout.touchTarget),
                    ) {
                        Icon(
                            if (bookmarked) VersoIcons.BookmarkFilled else VersoIcons.Bookmark,
                            contentDescription = tr(
                                if (bookmarked) "reader-bookmark-remove" else "reader-bookmark-add",
                            ),
                        )
                    }
                }
            }
        }
        AnimatedVisibility(
            visible = visible,
            enter = slideInVertically(
                animationSpec = tween(enterMs, easing = StandardEasing),
                initialOffsetY = { toolsOffset },
            ) + fadeIn(tween(enterMs)),
            exit = slideOutVertically(
                animationSpec = tween(exitMs, easing = StandardEasing),
                targetOffsetY = { toolsOffset },
            ) + fadeOut(tween(exitMs)),
            modifier = Modifier.align(Alignment.BottomCenter),
        ) {
            Column(
                modifier = Modifier.fillMaxWidth().onSizeChanged { onToolsHeight(it.height) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                val returnPage = state.returnHistory.label?.takeUnless {
                    syncOfferLayerShown(state, annotations) && syncOfferHidesReturn(state.syncOffer)
                }
                returnPage?.let { page ->
                    ReaderReturnPill(
                        page = page,
                        onReturn = actions.onGoBack,
                        onClose = actions.onClearReturn,
                        modifier = Modifier.padding(bottom = Space.s),
                    )
                }
                ReaderBarSurface(ReaderBarEdge.Bottom, Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(insets.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal).asPaddingValues())
                            .padding(start = gutter, end = gutter, top = 2.dp, bottom = Space.m),
                    ) {
                        ReaderPlaceLine(
                            page = if (page != null && layout != null) {
                                val label = sliderPreview?.pageLabel
                                    ?: page.label.ifBlank { "${page.page + 1} / ${layout.pages}" }
                                tr("reader-position-page", mapOf("label" to label))
                            } else {
                                ""
                            },
                            chapter = shownChapterTitle,
                            // A drag has no time left to show, so the percentage takes its place.
                            end = sliderPreview?.let { tr("reading-progress", mapOf("percent" to it.percent.toString())) }
                                ?: shownTimeLeft,
                            onGoTo = actions.onGoTo,
                            onContents = actions.onContents,
                        )
                        CompositionLocalProvider(LocalLayoutDirection provides bookDirection) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconButton(
                                    onClick = actions.onPreviousChapter,
                                    enabled = hasPreviousChapter,
                                    modifier = Modifier.size(Layout.touchTarget),
                                ) {
                                    Icon(
                                        VersoIcons.ChevronLeft,
                                        contentDescription = tr("reader-chapter-previous"),
                                        modifier = Modifier.graphicsLayer { scaleX = if (rtl) -1f else 1f },
                                    )
                                }
                                val accent = MaterialTheme.colorScheme.primary
                                val inactiveTrack = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f)
                                Slider(
                                    value = sliderValue.coerceIn(0f, 10_000f),
                                    onValueChange = {
                                        sliderDragging = true
                                        sliderValue = it
                                    },
                                    onValueChangeFinished = {
                                        sliderDragging = false
                                        actions.onProgress(sliderValue.roundToInt().coerceIn(0, 10_000))
                                    },
                                    enabled = layout != null && layout.pages > 1,
                                    valueRange = 0f..10_000f,
                                    thumb = {
                                        Box(
                                            Modifier
                                                .size(16.dp)
                                                .background(accent, CircleShape),
                                        )
                                    },
                                    track = { sliderState ->
                                        val fraction = (sliderState.value / 10_000f).coerceIn(0f, 1f)
                                        Canvas(Modifier.fillMaxWidth().height(6.dp)) {
                                            val radius = size.height / 2f
                                            val corners = CornerRadius(radius, radius)
                                            drawRoundRect(color = inactiveTrack, size = size, cornerRadius = corners)
                                            val activeWidth = size.width * fraction
                                            if (activeWidth > 0f) {
                                                val left = if (layoutDirection == LayoutDirection.Rtl) {
                                                    size.width - activeWidth
                                                } else {
                                                    0f
                                                }
                                                drawRoundRect(
                                                    color = accent,
                                                    topLeft = Offset(left, 0f),
                                                    size = Size(activeWidth, size.height),
                                                    cornerRadius = corners,
                                                )
                                            }
                                        }
                                    },
                                    modifier = Modifier
                                        .weight(1f)
                                        .height(Layout.touchTarget)
                                        .semantics { contentDescription = progressLabel },
                                )
                                IconButton(
                                    onClick = actions.onNextChapter,
                                    enabled = hasNextChapter,
                                    modifier = Modifier.size(Layout.touchTarget),
                                ) {
                                    Icon(
                                        VersoIcons.ChevronRight,
                                        contentDescription = tr("reader-chapter-next"),
                                        modifier = Modifier.graphicsLayer { scaleX = if (rtl) -1f else 1f },
                                    )
                                }
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            IconButton(onClick = actions.onContents, modifier = Modifier.size(Layout.touchTarget)) {
                                Icon(VersoIcons.List, contentDescription = tr("reader-contents"))
                            }
                            if (layout?.fixed == true) {
                                PressSurface(
                                    onClick = actions.onView,
                                    modifier = Modifier.heightIn(min = Layout.controlHeight),
                                    shape = Layout.controlShape,
                                    color = MaterialTheme.colorScheme.primaryContainer,
                                    contentColor = MaterialTheme.colorScheme.primary,
                                ) {
                                    Row(
                                        modifier = Modifier
                                            .padding(horizontal = Space.l)
                                            .heightIn(min = Layout.controlHeight),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(Space.s),
                                    ) {
                                        Icon(
                                            VersoIcons.Maximize,
                                            contentDescription = null,
                                            modifier = Modifier.size(18.dp),
                                        )
                                        Text(
                                            text = tr("settings-fixed-view"),
                                            style = MaterialTheme.typography.labelMedium.copy(
                                                fontWeight = FontWeight(650),
                                            ),
                                        )
                                    }
                                }
                            } else {
                                PressSurface(
                                    onClick = actions.onSettings,
                                    modifier = Modifier.heightIn(min = Layout.controlHeight),
                                    shape = Layout.controlShape,
                                    color = MaterialTheme.colorScheme.primaryContainer,
                                    contentColor = MaterialTheme.colorScheme.primary,
                                ) {
                                    Row(
                                        modifier = Modifier
                                            .padding(horizontal = Space.l)
                                            .heightIn(min = Layout.controlHeight),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(Space.s),
                                    ) {
                                        Text(
                                            text = "Aa",
                                            style = MaterialTheme.typography.headlineSmall.copy(
                                                fontFamily = FontFamily.Serif,
                                                fontWeight = FontWeight.SemiBold,
                                                fontSize = 20.sp,
                                                lineHeight = 24.sp,
                                            ),
                                        )
                                        Text(
                                            text = tr("settings-text"),
                                            style = MaterialTheme.typography.labelMedium.copy(
                                                fontWeight = FontWeight(650),
                                            ),
                                        )
                                    }
                                }
                            }
                            IconButton(onClick = actions.onSavedPassages, modifier = Modifier.size(Layout.touchTarget)) {
                                Icon(VersoIcons.Notes, contentDescription = tr("reader-saved-passages"))
                            }
                            IconButton(onClick = actions.onMore, modifier = Modifier.size(Layout.touchTarget)) {
                                Icon(VersoIcons.More, contentDescription = tr("reader-more"))
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The Return button, naming the [page] it goes back to for as long as it shows. */
@Composable
internal fun ReaderReturnPill(
    page: String,
    onReturn: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        // A floating control: drawn as high as any other, with the whole touch height around it.
        modifier = modifier
            .minimumInteractiveComponentSize()
            .height(Layout.controlHeight)
            .blockPointerInput(),
        shape = Layout.controlShape,
        color = MaterialTheme.colorScheme.primaryContainer,
        contentColor = MaterialTheme.colorScheme.primary,
        shadowElevation = 2.dp,
    ) {
        Row(
            modifier = Modifier.height(Layout.controlHeight),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                modifier = Modifier
                    // Large text shortens the label, never the close button.
                    .weight(1f, fill = false)
                    .height(Layout.controlHeight)
                    .clickable(role = Role.Button, onClick = onReturn)
                    .padding(start = Space.m, end = Space.xs),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(VersoIcons.Undo, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(Space.s))
                Text(
                    text = tr("reader-return-page", mapOf("page" to page)),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            IconButton(
                onClick = onClose,
                modifier = Modifier.size(Layout.touchTarget, Layout.controlHeight),
            ) {
                Icon(VersoIcons.Close, contentDescription = tr("reader-return-close"), modifier = Modifier.size(18.dp))
            }
        }
    }
}
