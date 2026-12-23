package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.core.PageLayoutSettings
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ProgressLineMode
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.Strings
import app.versoreader.shared.design.Layout
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.settings.ProgressBarStyle
import app.versoreader.shared.settings.ProgressTrack
import app.versoreader.shared.settings.ReaderBarField
import app.versoreader.shared.settings.footerLeftField
import app.versoreader.shared.settings.footerRightField
import app.versoreader.shared.settings.headerField
import app.versoreader.shared.settings.progressBarStyle
import app.versoreader.shared.settings.readerBarText
import kotlin.math.sqrt

/** Millimetres to density-independent pixels at the baseline 160 dp per inch. */
internal const val MM_TO_DP = 160f / 25.4f

/** Millimetres the engine keeps for a bar and for a progress line without and with chapter marks (core `page_layout`). */
internal const val BAR_MM = 3f
private const val LINE_MM = 0.5f
private const val TICK_MM = 1.2f

/** The least margin the engine keeps around a bar or progress line (core `BAR_PAD_MM`), and all PDFs and comics get. */
internal const val BAR_PAD_MM = 2

/** The side margin the furniture has on PDFs and comics, instead of the reader's. */
private const val FIXED_SIDE_MM = 3

/** Half the height of a furniture text line, with a little air. */
internal const val FURNITURE_TEXT_HALF_DP = 11f

/** Where the furniture is centred, in dp from its screen edge, and the room the engine kept free of text. */
internal data class FurniturePlacement(
    val side: Float,
    val headerCenter: Float,
    val footerRoom: Float,
    val footerCenter: Float,
    val lineCenter: Float,
)

/** Keeps the furniture inside the room the engine reserved, whatever the margins and format. */
internal fun furniturePlacement(layout: PageLayoutSettings, fixed: Boolean): FurniturePlacement {
    // Text may reach the screen's sides; the furniture sits in its corners, which are often round.
    val side = if (fixed) FIXED_SIDE_MM else maxOf(layout.marginsSides, BAR_PAD_MM)
    val top = if (fixed) BAR_PAD_MM else maxOf(layout.marginsTop, BAR_PAD_MM)
    val bottom = if (fixed) BAR_PAD_MM else maxOf(layout.marginsBottom, BAR_PAD_MM)
    val line = when {
        layout.progress != ProgressLineMode.Bottom -> 0f
        layout.chapterMarks -> TICK_MM
        else -> LINE_MM
    }
    val room = (bottom + (if (layout.bottom.on) BAR_MM else 0f) + line) * MM_TO_DP
    val footer = room - FURNITURE_TEXT_HALF_DP - 3f
    val lineCenter = if (layout.bottom.on) (footer - FURNITURE_TEXT_HALF_DP + 2f) / 2f else room / 2f
    return FurniturePlacement(
        side = side * MM_TO_DP,
        headerCenter = maxOf((top + BAR_MM) / 2f * MM_TO_DP, FURNITURE_TEXT_HALF_DP),
        footerRoom = room,
        footerCenter = footer,
        lineCenter = lineCenter.coerceIn(3f, 16f),
    )
}

/** Air between the camera and the header beside it. */
private const val CAMERA_GAP_DP = 8f

/** The least width worth moving the header beside the camera for: a clock or a few words of a title. */
private const val MIN_BESIDE_DP = 72f

/** The header's place in the strip above the page, in dp from the window's top left corner. */
internal data class HeaderBeside(val left: Float, val width: Float, val height: Float, val alignRight: Boolean)

/**
 * Where the header goes beside the camera, or null when it stays in the page.
 * It is on the side where the book's lines start ([linesRtl]), unless that side
 * is much the narrower one. Whether it fits depends on the screen alone, never
 * on [sideDp] or the book, since it decides the page's layout.
 */
internal fun headerBesideCamera(viewport: ReaderViewport, sideDp: Float, linesRtl: Boolean): HeaderBeside? {
    val camera = viewport.camera ?: return null
    val dp = 160f / viewport.screen.dpi.coerceAtLeast(1)
    val height = viewport.top * dp
    if (height < FURNITURE_TEXT_HALF_DP * 2f) return null
    val window = (viewport.left + viewport.screen.width + viewport.right) * dp
    // The corner is round: at the text's top it reaches in this far.
    val corner = camera.corner * dp
    val up = (corner - (height / 2f - FURNITURE_TEXT_HALF_DP)).coerceIn(0f, corner)
    val edge = maxOf(corner - sqrt(corner * corner - up * up), BAR_PAD_MM * MM_TO_DP)
    val leftEdge = viewport.left * dp + edge
    val rightEdge = window - viewport.right * dp - edge
    val leftRoom = camera.left * dp - CAMERA_GAP_DP - leftEdge
    val rightRoom = rightEdge - camera.right * dp - CAMERA_GAP_DP
    val widest = maxOf(leftRoom, rightRoom)
    if (widest < MIN_BESIDE_DP) return null
    val startRoom = if (linesRtl) rightRoom else leftRoom
    val onStart = startRoom >= maxOf(widest / 2f, MIN_BESIDE_DP)
    val onRight = linesRtl == onStart
    val room = if (onRight) rightRoom else leftRoom
    // In line with the text, as far as that leaves room.
    val indent = (sideDp - edge).coerceIn(0f, room - MIN_BESIDE_DP)
    return HeaderBeside(
        left = if (onRight) rightEdge - room else leftEdge + indent,
        width = room - indent,
        height = height,
        alignRight = onRight,
    )
}

/** This viewport with its screen told whether the header goes beside the camera. */
internal fun ReaderViewport.withHeaderPlace(): ReaderViewport =
    copy(screen = screen.copy(headerOutside = headerBesideCamera(this, 0f, linesRtl = false) != null))

/** What of the footer is under a touch. */
internal enum class FooterTarget { Left, Right, Bar }

/** How far up from the screen edge the footer's touch area starts. */
private fun FurniturePlacement.slotBottom(): Float =
    minOf(footerCenter - FURNITURE_TEXT_HALF_DP, lineCenter * 2f).coerceAtLeast(0f)

/**
 * The footer part at page fractions [x], [y] of a page [heightDp] tall. A tap
 * reaches 48 dp up, a little over the page's last line, since a link or
 * highlight there is asked first; a [hold] stays below the text, where it
 * would select words.
 */
internal fun footerTargetAt(
    settings: PhoneSettings,
    fixed: Boolean,
    heightDp: Float,
    x: Float,
    y: Float,
    hold: Boolean,
): FooterTarget? {
    val place = furniturePlacement(settings.pageLayout, fixed)
    val up = (1f - y) * heightDp
    val left = x < 0.5f
    val field = if (left) settings.footerLeftField else settings.footerRightField
    val top = if (hold) place.footerRoom else maxOf(place.footerRoom, place.slotBottom() + 48f)
    if (field != ReaderBarField.Nothing && up >= place.slotBottom() && up <= top) {
        return if (left) FooterTarget.Left else FooterTarget.Right
    }
    return FooterTarget.Bar.takeIf {
        !hold && settings.progressBarStyle != ProgressBarStyle.Off && up <= place.lineCenter * 2f
    }
}

/** Whether a hold [yDp] below the page's top is on the header; above the page counts as 0. */
internal fun headerHeldAt(settings: PhoneSettings, fixed: Boolean, headerOutside: Boolean, yDp: Float): Boolean {
    if (settings.headerField == ReaderBarField.Nothing) return false
    return yDp <= if (headerOutside) 0f else furniturePlacement(settings.pageLayout, fixed).headerCenter * 2f
}

/** Whether nothing temporary covers the page: the furniture shows, and its touches count. */
internal fun pageIsBare(state: ReaderUiState, annotations: ReaderAnnotationUi): Boolean =
    !state.barsVisible && state.search == null && !coversPage(state, annotations)

/**
 * The persistent header, footer fields and progress line of the phone reader.
 * It sits over the page in the margins the engine reserved, or for a header
 * with room beside the camera in the strip above the page, and hides under any
 * temporary overlay. It takes no touches itself: the page's own gestures ask
 * [footerTargetAt], so a swipe, a link or a selection near the edge still works.
 */
@Composable
internal fun ReaderFurnitureOverlay(
    state: ReaderUiState,
    annotations: ReaderAnnotationUi,
    viewport: ReaderViewport,
    actions: ReaderActions,
    display: ReaderDisplay?,
) {
    val layout = state.layout ?: return
    val chrome = state.chrome?.takeIf { it.generation == layout.generation } ?: return
    val settings = state.settings ?: return
    val shownPage = state.slide?.to?.page ?: state.page?.page ?: return
    if (shownPage.generation != layout.generation) return
    if (!pageIsBare(state, annotations)) return

    val strings = LocalStrings.current
    val ink = MaterialTheme.colorScheme.onBackground
    val fields = listOf(settings.headerField, settings.footerLeftField, settings.footerRightField)
    val clockText = if (ReaderBarField.Clock in fields) display?.clockText().orEmpty() else ""
    val batteryPercent = if (ReaderBarField.Battery in fields) display?.batteryPercent() else null
    val density = LocalDensity.current
    val start = with(density) { viewport.left.toDp() }
    val top = with(density) { viewport.top.toDp() }
    val end = with(density) { viewport.right.toDp() }
    val bottom = with(density) { viewport.bottom.toDp() }
    val place = furniturePlacement(settings.pageLayout, layout.fixed)
    val sideMargin = place.side.dp
    // The room is in millimetres, so larger system text only grows as far as it fits.
    val textSize = (12f * density.fontScale.coerceAtMost(1.3f) / density.fontScale).sp
    // Without this the line grows with all of the system's scale and is cut by its room.
    val lineHeight = with(density) { (FURNITURE_TEXT_HALF_DP * 2f).dp.toSp() }
    val header = settings.headerField
    val headerText = if (header == ReaderBarField.Nothing) {
        ""
    } else {
        readerBarText(header, chrome, strings, clockText, batteryPercent)
    }
    val latestActions = rememberUpdatedState(actions)

    val beside = headerBesideCamera(viewport, place.side, linesRtl = layout.autoRtl)
    // The status bar's icons are in that strip while it shows.
    val statusBarShown = WindowInsets.statusBars.getTop(density) > 0

    // The fields, cutout insets and touch areas are physical left and right,
    // whatever the interface's direction.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        if (beside != null && headerText.isNotEmpty() && !statusBarShown) {
            HeaderBesideCamera(beside) {
                Text(
                    text = headerText,
                    color = ink.copy(alpha = 0.75f),
                    fontSize = textSize,
                    lineHeight = lineHeight,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = if (beside.alignRight) TextAlign.Right else TextAlign.Left,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        Box(Modifier.fillMaxSize().padding(start = start, top = top, end = end, bottom = bottom)) {
            if (beside == null && headerText.isNotEmpty()) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .fillMaxWidth()
                        .padding(start = sideMargin, end = sideMargin)
                        .height((place.headerCenter * 2f).dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = headerText,
                        color = ink.copy(alpha = 0.75f),
                        fontSize = textSize,
                        lineHeight = lineHeight,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            if (settings.progressBarStyle != ProgressBarStyle.Off) {
                val book = settings.progressScope == ProgressScope.Book
                val fraction = (if (book) chrome.bookProgress else chrome.chapterProgress) / 10_000f
                val showTicks = book && settings.progressBarStyle == ProgressBarStyle.Chapters
                val showControls = strings.t("reader-bar-show-controls")
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(horizontal = sideMargin)
                        .height((place.lineCenter * 2f).dp)
                        .semantics(mergeDescendants = true) {
                            role = Role.Button
                            contentDescription = showControls
                            progressBarRangeInfo = ProgressBarRangeInfo(fraction.coerceIn(0f, 1f), 0f..1f)
                            onClick { latestActions.value.onShowControls(); true }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    ProgressTrack(
                        fraction = fraction,
                        ticks = if (showTicks) chrome.ticks else emptyList(),
                        trackColor = ink.copy(alpha = 0.18f),
                        fillColor = ink.copy(alpha = 0.80f),
                        rtl = layout.rtl,
                    )
                }
            }
            val leftField = settings.footerLeftField
            val rightField = settings.footerRightField
            if (leftField != ReaderBarField.Nothing || rightField != ReaderBarField.Nothing) {
                // The touch target is taller than the room: it starts above the
                // progress line and reaches a little over the page.
                val slotBottom = place.slotBottom()
                Row(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(start = sideMargin, end = sideMargin, bottom = slotBottom.dp),
                ) {
                    listOf(leftField to true, rightField to false).forEach { (field, left) ->
                        FooterSlot(
                            field = field,
                            left = left,
                            chrome = chrome,
                            strings = strings,
                            clockText = clockText,
                            batteryPercent = batteryPercent,
                            ink = ink,
                            textSize = textSize,
                            lineHeight = lineHeight,
                            textBottom = (place.footerCenter - FURNITURE_TEXT_HALF_DP - slotBottom).dp,
                            onCycle = { latestActions.value.onFooterCycle(left) },
                            onHold = { latestActions.value.onFooterHold(left) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

/** The header's box at [place], in a left-to-right parent at the window's top left corner. */
@Composable
internal fun HeaderBesideCamera(place: HeaderBeside, content: @Composable () -> Unit) {
    Box(
        modifier = Modifier.offset(x = place.left.dp).size(place.width.dp, place.height.dp),
        contentAlignment = Alignment.Center,
    ) { content() }
}

@Composable
private fun FooterSlot(
    field: ReaderBarField,
    left: Boolean,
    chrome: ReaderChrome,
    strings: Strings,
    clockText: String,
    batteryPercent: Int?,
    ink: Color,
    textSize: TextUnit,
    lineHeight: TextUnit,
    textBottom: Dp,
    onCycle: () -> Unit,
    onHold: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (field == ReaderBarField.Nothing) {
        Box(modifier.heightIn(min = Layout.touchTarget))
        return
    }
    val text = readerBarText(field, chrome, strings, clockText, batteryPercent)
    val latestOnCycle = rememberUpdatedState(onCycle)
    val latestOnHold = rememberUpdatedState(onHold)
    val cycleLabel = strings.t("reader-bar-change")
    val holdLabel = strings.t("reader-bar-open-layout")
    Box(
        modifier = modifier
            .heightIn(min = Layout.touchTarget)
            .semantics(mergeDescendants = true) {
                role = Role.Button
                if (text.isNotEmpty()) contentDescription = text
                onClick(label = cycleLabel) {
                    latestOnCycle.value()
                    true
                }
                customActions = listOf(
                    CustomAccessibilityAction(holdLabel) {
                        latestOnHold.value()
                        true
                    },
                )
            },
        contentAlignment = Alignment.BottomCenter,
    ) {
        Box(
            Modifier.fillMaxWidth().padding(bottom = textBottom).height((FURNITURE_TEXT_HALF_DP * 2f).dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = text,
                color = ink.copy(alpha = 0.75f),
                fontSize = textSize,
                lineHeight = lineHeight,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = if (left) TextAlign.Start else TextAlign.End,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}