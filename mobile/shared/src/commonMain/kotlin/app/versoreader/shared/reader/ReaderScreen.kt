package app.versoreader.shared.reader

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.animation.rememberSplineBasedDecay
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.LocalSurfaceMoving
import app.versoreader.shared.SHORT_MS
import app.versoreader.shared.beginTrace
import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.ContentsEntry
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ReadaloudHighlight
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.ReaderContents
import app.versoreader.shared.core.ReaderLayout
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.SelectionAdjust
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.AlertDialog
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.dimAlpha
import app.versoreader.shared.design.showAction
import app.versoreader.shared.design.showUndo
import app.versoreader.shared.design.turnsSlide
import app.versoreader.shared.endTrace
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.settings.readingTheme
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private const val LOADING_DELAY_MS = 300L
internal val StandardEasing = CubicBezierEasing(0.2f, 0f, 0f, 1f)

/** How far a pull goes past the end of a Continuous book to open Finish. */
private val END_PULL = 80.dp

/** Slower than this a second, a lifted finger leaves the page where it is, as Android's own views do. */
private val MIN_FLING = 50.dp

/** A fling is the reader's own movement: like Android's lists, it goes on with animations switched off. */
private object FlingTime : MotionDurationScale {
    override val scaleFactor = 1f
}

/** The reader's callbacks, grouped to keep the screen signature short. */
data class ReaderActions(
    val onTap: (Float, Float, Int, Int) -> Unit,
    /** A finger down on a page of text, and its end by any way, after [onTap] if it was a tap. */
    val onPress: (Int, Int) -> Unit = { _, _ -> },
    val onPressEnd: () -> Unit = {},
    val onTurn: (forward: Boolean, initialProgress: Float) -> Unit,
    /** Any touch, before whatever it is for. */
    val onTouched: () -> Unit = {},
    val onSlideFrame: (Long) -> Unit,
    val onSlideFinished: (Long) -> Unit,
    /** After a frame with this page at rest: no slide, drag, settling back, zoom gesture or motion of the whole screen. */
    val onPageRested: (ReaderPageImage) -> Unit = {},
    /** A finger drags towards this neighbour, which has no picture yet. */
    val onNeighbourDragged: (forward: Boolean) -> Unit = {},
    val onBack: () -> Unit,
    val onGoBack: () -> Unit,
    val onClearReturn: () -> Unit,
    /** Goes to another device's newer position, or stays on this page. */
    val onSyncGo: () -> Unit,
    val onSyncStay: () -> Unit,
    /** The same for the linked audiobook's place. */
    val onHandoffGo: () -> Unit = {},
    val onHandoffStay: () -> Unit = {},
    /** Leaves the book for its audiobook. */
    val onSwitch: () -> Unit = {},
    val readaloud: ReadaloudActions = ReadaloudActions(),
    val onProgress: (Int) -> Unit,
    val onNoticeShown: (Long) -> Unit,
    val onContents: () -> Unit,
    val onGoTo: () -> Unit,
    val onSettings: () -> Unit,
    val onView: () -> Unit = {},
    val onFixedViewChange: (FixedPageView) -> Unit = {},
    val onFixedViewReset: () -> Unit = {},
    val onFixedPan: (Float, Float) -> Unit = { _, _ -> },
    val onFixedDoubleTap: (Float, Float) -> Unit = { _, _ -> },
    val onFixedPinchCommit: (Float, Float, Float, Float, Float) -> Unit = { _, _, _, _, _ -> },
    val onFixedFrame: (FixedPlaceImage) -> Unit = {},
    val onMore: () -> Unit,
    val onDirection: () -> Unit,
    val onPageText: () -> Unit = {},
    val onCopyPageText: () -> Unit = {},
    val onSharePageText: () -> Unit = {},
    val onSavedPassages: () -> Unit,
    val onPreviousChapter: () -> Unit,
    val onNextChapter: () -> Unit,
    val onReadingDirection: (ReadingDirection) -> Unit,
    val onAllReadingSettings: () -> Unit,
    val onAppSettings: () -> Unit,
    val onTypefaces: () -> Unit,
    val onFont: (String) -> Unit,
    val onLineSpacingStep: (Int) -> Unit,
    val onSideMarginStep: (Int) -> Unit,
    /** Null where Android ignores the reader's orientation. */
    val onRotate: ((Rotation) -> Unit)? = null,
    val onSearch: () -> Unit,
    val onSearchClose: () -> Unit,
    val onSearchSubmit: (String) -> Unit,
    val onSearchResult: (Int) -> Unit,
    val onSearchShowResults: () -> Unit,
    val onSearchPrevious: () -> Unit,
    val onSearchNext: () -> Unit,
    val onBookmark: () -> Unit,
    val onBookmarkConfirm: () -> Unit,
    val onBookmarkConfirmDismiss: () -> Unit,
    val onBookmarkConfirmEdit: () -> Unit = {},
    val onBookmarkAddNote: (String) -> Unit = {},
    val onUndoBookmarkRemoval: () -> Unit = {},
    val onDismissSheet: () -> Unit,
    val onContentsEntry: (ContentsEntry) -> Unit,
    val onContentsGroup: (Int) -> Unit,
    val onContentsLeftOut: (ContentsEntry, Boolean) -> Unit,
    val onContentsHideNotes: (Boolean) -> Unit,
    val onAnnotationsExport: () -> Unit,
    val onAnnotationSelect: (AnnotationItem) -> Unit,
    val onAnnotationEditNote: (AnnotationItem) -> Unit,
    val onAnnotationShare: (AnnotationItem) -> Unit,
    val onAnnotationDelete: (AnnotationItem) -> Unit,
    val onGoToPage: (String) -> Boolean,
    val onGoToPercent: (String) -> Boolean,
    val onFooterCycle: (left: Boolean) -> Unit,
    val onFooterHold: (left: Boolean) -> Unit,
    val onShowControls: () -> Unit,
    val onThemeChange: (Theme) -> Unit,
    val onFontSizeStep: (Int) -> Unit,
    val onBrightnessChange: (Int) -> Unit,
    val onSelectionStart: (Int, Int) -> Unit,
    val onSelectionDrag: (Int, Int) -> Unit,
    val onSelectionEnd: () -> Unit,
    val onSelectionCancel: () -> Unit = {},
    val onSelectionContinuePage: (forward: Boolean) -> Unit = {},
    /** Shows the selection's menu with its steps, closing the card over it. */
    val onSelectionAdjustMenu: () -> Unit = {},
    val onSelectionAdjust: (SelectionAdjust) -> Unit = {},
    val onSelectText: () -> Unit = {},
    val onSelectPageWord: (Int) -> Unit = {},
    val onHandleDragStart: (SelectionHandle) -> Unit,
    val onSelectionDismiss: () -> Unit,
    val onSelectionHighlight: () -> Unit,
    val onSelectionHighlightHold: () -> Unit = {},
    val onSelectionNote: () -> Unit,
    val onSelectionCopy: () -> Unit,
    val onSelectionShare: () -> Unit,
    val onSelectionLookup: () -> Unit,
    val onSelectionSearch: () -> Unit,
    val onHighlightMenuDismiss: () -> Unit,
    val onHighlightStyle: (HighlightStyle) -> Unit,
    val onHighlightColor: (HighlightColor) -> Unit,
    val onHighlightNote: () -> Unit,
    val onHighlightCopy: () -> Unit,
    val onHighlightShare: () -> Unit,
    val onHighlightDelete: () -> Unit,
    val onHighlightAdjust: () -> Unit = {},
    val onHighlightAdjustSave: () -> Unit = {},
    val onHighlightAdjustCancel: () -> Unit = {},
    val onPaletteStyle: (HighlightStyle) -> Unit = {},
    val onPaletteColor: (HighlightColor) -> Unit = {},
    val onPaletteSave: () -> Unit = {},
    val onNoteChange: (String) -> Unit,
    val onNoteSave: () -> Unit,
    val onNoteCancel: () -> Unit,
    val onNoteDiscard: () -> Unit = {},
    val onNoteKeepEditing: () -> Unit = {},
    val lookup: LookupActions,
    val onLookupHighlight: () -> Unit,
    val onLookupNote: () -> Unit,
    val onFootnoteDismiss: () -> Unit,
    val onFootnoteGoTo: () -> Unit,
    val onExternalLinkOpen: () -> Unit,
    val onExternalLinkCopy: () -> Unit,
    val onExternalLinkDismiss: () -> Unit,
    val onViewerClose: () -> Unit,
    val onViewerImageDisposed: (ImageBitmap) -> Unit,
)

/** The paper the open book is drawn on; fixed pages follow invert polarity. */
internal val ReaderUiState.paper: Theme
    get() = if (layout?.fixed == true) {
        if (layout.fixedView?.invert == true) Theme.Black else Theme.Light
    } else {
        settings?.readingTheme(appDark) ?: if (appDark) Theme.Dark else Theme.Light
    }

/** Changes once what is drawn has the latest fit and zoom, so a gesture's preview can go. */
private val ReaderUiState.drawnRevision: Long?
    get() = fixedZoom ?: page?.page?.revision

internal val Theme.isLight: Boolean
    get() = when (this) {
        Theme.Light, Theme.Sepia, Theme.NordLight, Theme.DraculaAlucard, Theme.GitHubLight,
        Theme.TokyoNightLight -> true
        Theme.Dark, Theme.Black, Theme.Nord, Theme.Dracula, Theme.GitHubDark, Theme.TokyoNight -> false
    }

/** The reading screen: the current page, tap zones, swipes, selection and the bars. */
@Composable
fun ReaderScreen(
    state: ReaderUiState,
    annotations: ReaderAnnotationUi,
    /** The pages beside the shown one, which come and go without `state` changing. */
    neighbours: ReaderNeighbours,
    viewport: ReaderViewport,
    /** Where a Continuous book is, which moves without `state` changing. */
    fixedPlace: ContinuousPlace,
    actions: ReaderActions,
    display: ReaderDisplay? = null,
    limits: TextSettingsLimits? = null,
    wikipedia: WikipediaUi? = null,
    translation: TranslationUi? = null,
    /** The open readaloud, null for other books. Read where it is used, as it changes while it plays. */
    readaloud: () -> ReadaloudState? = { null },
) {
    val theme = state.paper
    val density = LocalDensity.current
    val gapPx = with(density) { HANDLE_GAP.toPx() }
    val targetRadiusPx = with(density) { 24.dp.toPx() }
    val currentPage = state.page?.page
    val gestureRects = remember(annotations.selection, currentPage, viewport, gapPx, targetRadiusPx) {
        selectionGestureExclusions(annotations.selection, currentPage, viewport, gapPx, targetRadiusPx)
    }
    display?.excludeSystemGestures(gestureRects)
    ReadingPaper(theme) {
        ReaderScreenBody(
            state, annotations, neighbours, viewport, fixedPlace, actions, display, limits, wikipedia, translation,
            readaloud,
        )
    }
}

@Composable
private fun ReaderScreenBody(
    state: ReaderUiState,
    annotations: ReaderAnnotationUi,
    neighbours: ReaderNeighbours,
    viewport: ReaderViewport,
    fixedPlace: ContinuousPlace,
    actions: ReaderActions,
    display: ReaderDisplay?,
    limits: TextSettingsLimits?,
    wikipedia: WikipediaUi?,
    translation: TranslationUi?,
    readaloud: () -> ReadaloudState?,
) {
    // To the end of this function: nothing here may return early.
    beginTrace("verso.reader")
    val onSlideFrame = actions.onSlideFrame
    val onSlideFinished = actions.onSlideFinished
    val onNoticeShown = actions.onNoticeShown
    val latestActions = rememberUpdatedState(actions)
    val latestAnnotations = rememberUpdatedState(annotations)
    val rtl = state.layout?.rtl == true
    val background = state.layout?.let { Color(it.backgroundColor) } ?: MaterialTheme.colorScheme.background
    val bookmarkColor = MaterialTheme.colorScheme.primary
    val bookmarkHalo = MaterialTheme.colorScheme.surface
    val shownPageForMark = state.page?.page
    val markSnapshot = annotations.annotations
    val bookmarked = shownPageForMark != null &&
        markSnapshot != null &&
        markSnapshot.generation == shownPageForMark.generation &&
        markSnapshot.bookmarkedPages.contains(shownPageForMark.page)
    val showBookmarkMark = !state.barsVisible && bookmarked
    val narrationLine = with(LocalDensity.current) { NARRATION_LINE.toPx() }
    val narrationPadding = with(LocalDensity.current) { NARRATION_PADDING.toPx() }
    val markStyle = state.settings?.readaloudHighlight ?: ReadaloudHighlight.Tint
    val spoken = remember(readaloud, state.page?.page, markStyle, narrationLine, narrationPadding) {
        // Not from `state` in there: that would keep this frame's slide, with pages of 9 MB each, until the next page.
        val page = state.page?.page
        derivedStateOf {
            val now = readaloud()
            now?.marked?.takeIf { page != null && now.generation == page.generation && now.page == page.page }
                ?.let { narrationMark(it, markStyle, narrationLine, narrationPadding) }
        }
    }
    val narrationMotion = remember(state.page?.page?.let { Triple(it.generation, it.page, it.part) }) { NarrationMotion() }
    val narrated by remember(readaloud) { derivedStateOf { readaloud() != null } }
    val playSelection = actions.readaloud.onPlaySelection.takeIf { narrated }
    val offersSync by remember(readaloud) { derivedStateOf { readaloud()?.offersSync == true } }
    val slide = state.slide
    val reducedMotion = LocalReducedMotion.current
    val markSlideMs = markSlideMillis(state.settings?.readaloudMotionMs, reducedMotion)
    LaunchedEffect(spoken, narrationMotion, markSlideMs) {
        snapshotFlow { spoken.value }.collectLatest { narrationMotion.show(it, markSlideMs) }
    }
    val animateTurns = turnsSlide(reducedMotion, state.settings?.pageAnimation)
    val controlsVisible = state.barsVisible && state.sheet == null && state.search == null
    // The reading brightness, with a drag's value shown before it is saved.
    var dragBrightness by remember { mutableStateOf<Int?>(null) }
    val brightness = dragBrightness ?: state.settings?.brightness ?: 100
    LaunchedEffect(state.sheet) {
        if (state.sheet != ReaderSheet.Settings && state.sheet != ReaderSheet.View) dragBrightness = null
    }
    var slideProgress by remember { mutableFloatStateOf(1f) }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    var dragAnimation by remember { mutableStateOf<Job?>(null) }
    val liftFrames = remember { LiftFrames() }
    // The slide whose progress `slideProgress` holds. It is set in an effect, after the frame
    // that first shows a slide.
    var startedSlide by remember { mutableStateOf<Long?>(null) }
    var fixedPreviewScale by remember { mutableFloatStateOf(1f) }
    var fixedPreviewOffset by remember { mutableStateOf(Offset.Zero) }
    var fixedPreviewPivot by remember { mutableStateOf(Offset.Zero) }
    var fixedPreviewRevision by remember { mutableStateOf<Long?>(null) }
    var lastFixedTapTime by remember { mutableStateOf(0L) }
    var lastFixedTapPos by remember { mutableStateOf(Offset.Zero) }
    var pendingFixedTapJob by remember { mutableStateOf<Job?>(null) }
    val scope = rememberCoroutineScope()
    val shownRevision = state.drawnRevision
    LaunchedEffect(state.layout?.generation, state.page?.page?.page, shownRevision) {
        if (fixedPreviewRevision != null && shownRevision != fixedPreviewRevision) {
            fixedPreviewScale = 1f
            fixedPreviewOffset = Offset.Zero
            fixedPreviewPivot = Offset.Zero
            fixedPreviewRevision = null
        }
    }
    LaunchedEffect(fixedPreviewRevision) {
        if (fixedPreviewRevision != null) {
            delay(1500)
            fixedPreviewScale = 1f
            fixedPreviewOffset = Offset.Zero
            fixedPreviewPivot = Offset.Zero
            fixedPreviewRevision = null
        }
    }
    LaunchedEffect(fixedPlace) {
        snapshotFlow { fixedPlace.shown }.filterNotNull().collect { shown ->
            // A touch can move it just ahead of a frame: the one after that starts once it is drawn.
            withFrameNanos { }
            withFrameNanos { latestActions.value.onFixedFrame(shown) }
        }
    }
    val surfaceMoving = LocalSurfaceMoving.current
    // The page of each frame drawn at rest. Sent while drawing and received in a later message of the
    // main thread, when that frame has been handed over; a finger may have moved the page by then.
    val restedPages = remember { Channel<ReaderPageImage>(Channel.CONFLATED) }
    LaunchedEffect(restedPages) {
        for (page in restedPages) {
            if (dragOffset == 0f && fixedPreviewScale == 1f && fixedPreviewOffset == Offset.Zero && !surfaceMoving()) {
                latestActions.value.onPageRested(page)
            }
        }
    }
    val flingDecay = rememberSplineBasedDecay<Offset>()
    val pageWidth = viewport.screen.width.toFloat().coerceAtLeast(1f)
    val pageHeight = viewport.screen.height.toFloat().coerceAtLeast(1f)
    val latestState = rememberUpdatedState(state)
    val latestOnTap = rememberUpdatedState(actions.onTap)
    val latestOnTurn = rememberUpdatedState(actions.onTurn)
    val density = LocalDensity.current
    val handleRadiusPx = with(density) { HANDLE_DOT_RADIUS.toPx() }
    val handleGapPx = with(density) { HANDLE_GAP.toPx() }
    val handleTargetPx = with(density) { 24.dp.toPx() }
    val handleStrokePx = with(density) { 2.dp.toPx() }
    val narrationShape = remember { LineShapePath() }
    val selectionShape = remember { LineShapePath() }
    val bookmarkMark = remember(viewport, density) { BookmarkMark(viewport, density) }
    val selectionFill = MaterialTheme.colorScheme.primary.copy(alpha = 0.30f)
    val searchHitFill = MaterialTheme.colorScheme.primary.copy(alpha = 0.32f)
    val selectionAccent = MaterialTheme.colorScheme.primary
    val selectionRing = MaterialTheme.colorScheme.surface
    val pageInk = state.layout?.let { Color(it.textColor) } ?: MaterialTheme.colorScheme.onBackground
    val narrationColor = state.settings?.readaloudColor
    val narrationPaint = remember(narrationColor, selectionAccent, background, pageInk) {
        NarrationPaint(narrationColor, selectionAccent, background, pageInk)
    }
    val spreadRule = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.14f)
    val twoPagesShown = (state.layout?.columns ?: 1) >= 2
    val spreadTopInsetPx = with(density) {
        val topRoom = state.settings?.let {
            if (it.pageLayout.top.on && !viewport.screen.headerOutside) {
                furniturePlacement(it.pageLayout, state.layout?.fixed == true).headerCenter + FURNITURE_TEXT_HALF_DP
            } else {
                0f
            }
        } ?: 0f
        (topRoom + 12f).dp.toPx()
    }
    val spreadBottomInsetPx = with(density) {
        val bottomRoom = state.settings?.let {
            furniturePlacement(it.pageLayout, state.layout?.fixed == true).footerRoom
        } ?: 0f
        (bottomRoom + 12f).dp.toPx()
    }
    val loading = state.page == null ||
        state.layout?.continuous == true && state.fixedZoom == null && state.page.bitmap == null
    var showLoading by remember { mutableStateOf(false) }
    LaunchedEffect(loading) {
        if (!loading) {
            showLoading = false
            return@LaunchedEffect
        }
        delay(LOADING_DELAY_MS)
        showLoading = true
    }
    val notice = state.notice
    val noticeText = notice?.let { active ->
        val spec = readerMessageSpec(active.message)
        val mergedArgs = if (active.args.isEmpty()) spec.args else spec.args + active.args
        if (mergedArgs.isEmpty()) tr(spec.id) else tr(spec.id, mergedArgs)
    }
    val undoLabel = tr("common-undo")
    val addNoteLabel = tr("reader-bookmark-add-note")
    val snackbarHostState = remember { SnackbarHostState() }
    LaunchedEffect(notice?.id) {
        if (notice != null && noticeText != null) {
            when (val action = notice.action) {
                null -> snackbarHostState.showSnackbar(noticeText, duration = SnackbarDuration.Short)
                ReaderNoticeAction.UndoBookmarkRemoval ->
                    if (snackbarHostState.showUndo(noticeText, undoLabel)) {
                        latestActions.value.onUndoBookmarkRemoval()
                    }
                is ReaderNoticeAction.AddBookmarkNote ->
                    if (snackbarHostState.showAction(noticeText, addNoteLabel)) {
                        latestActions.value.onBookmarkAddNote(action.startPosition)
                    }
            }
            onNoticeShown(notice.id)
        }
    }

    LaunchedEffect(slide?.id, animateTurns) {
        if (slide == null) {
            // A drag begun during the slide goes on from the page it ended on.
            slideProgress = 1f
            return@LaunchedEffect
        }
        // Before the cancel, which forgets it.
        val liftFrame = liftFrames.last
        dragAnimation?.cancel()
        dragAnimation = null
        dragOffset = 0f
        val start = if (!animateTurns) 1f else slide.initialProgress.coerceIn(0f, 1f)
        slideProgress = start
        startedSlide = slide.id
        if (animateTurns) {
            slidePage(start, liftFrame, onShown = { onSlideFrame(slide.id) }) { slideProgress = it }
        } else {
            withFrameNanos { }
            onSlideFrame(slide.id)
        }
        onSlideFinished(slide.id)
    }

    val strings = LocalStrings.current
    val nextPageLabel = tr("reader-next-page")
    val previousPageLabel = tr("reader-previous-page")
    val bookmarkLabel = tr(if (bookmarked) "reader-bookmark-remove" else "reader-bookmark-add")
    val pageTextActionLabel = tr("reader-page-text-action")
    val loadingLabel = tr("reader-loading")
    val accessibleContent = remember(state.page?.page, state.pageText, rtl) {
        resolveAccessiblePageContent(state.page?.page, state.pageText, rtl)
    }
    val contentExcluded = pageContentExcluded(state, annotations)
    val pageDescription = accessiblePageDescription(
        pageLabel = state.page?.page?.label.orEmpty(),
        status = accessibleContent.status,
        strings = strings,
    )
    val pageActions = remember(nextPageLabel, previousPageLabel, bookmarkLabel, pageTextActionLabel) {
        listOf(
            CustomAccessibilityAction(nextPageLabel) { latestOnTurn.value(true, 0f); true },
            CustomAccessibilityAction(previousPageLabel) { latestOnTurn.value(false, 0f); true },
            CustomAccessibilityAction(bookmarkLabel) { latestActions.value.onBookmark(); true },
            CustomAccessibilityAction(pageTextActionLabel) { latestActions.value.onPageText(); true },
        )
    }

    Box(
        modifier = Modifier.fillMaxSize().background(background).pointerInput(Unit) {
            awaitEachGesture {
                awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                latestActions.value.onTouched()
            }
        },
    ) {
        val shownSlide = slide
        Box(modifier = Modifier.fillMaxSize().readerContentActive(!contentExcluded)) {
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .semantics {
                    contentDescription = pageDescription
                    customActions = pageActions
                }
                .pointerInput(animateTurns, rtl, viewport, handleGapPx, handleTargetPx) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        dragAnimation?.cancel()
                        dragAnimation = null
                        val downPage = pagePoint(down.position, viewport)
                        val activeSelection = latestAnnotations.value.selection
                        if (activeSelection != null) {
                            val handle = selectionHandleAt(
                                selection = activeSelection,
                                position = down.position,
                                viewport = viewport,
                                gap = handleGapPx,
                                targetRadius = handleTargetPx,
                            )
                            if (handle != null) {
                                down.consume()
                                val geometry = if (handle == SelectionHandle.Start) {
                                    activeSelection.startHandle
                                } else {
                                    activeSelection.endHandle
                                }
                                val offsetX = geometry.anchorX - downPage.first
                                val offsetY = geometry.anchorY - downPage.second
                                latestActions.value.onHandleDragStart(handle)
                                val edgeZonePx = with(density) { 32.dp.toPx() }
                                var edgeTurnJob: Job? = null
                                var edgeTurnDir = 0
                                var handleEnded = false
                                var handleCancelled = false
                                // Every exit (lift, lost pointer, cancellation) finishes cleanly once.
                                try {
                                    while (true) {
                                        val event = awaitPointerEvent()
                                        val change = event.changes.firstOrNull { it.id == down.id }
                                        if (change == null) {
                                            handleCancelled = true
                                            break
                                        }
                                        if (!change.pressed) {
                                            change.consume()
                                            handleEnded = true
                                            break
                                        }
                                        if (change.position != change.previousPosition) {
                                            change.consume()
                                            val p = pagePoint(change.position, viewport)
                                            latestActions.value.onSelectionDrag(
                                                (p.first + offsetX).roundToInt(),
                                                (p.second + offsetY).roundToInt(),
                                            )
                                            val st = latestState.value
                                            val pg = st.page?.page?.page ?: 0
                                            val pages = st.layout?.pages ?: 0
                                            val dir = edgeContinuationDirection(
                                                position = change.position,
                                                viewport = viewport,
                                                rtl = rtl,
                                                edgePx = edgeZonePx,
                                                activeHandle = handle,
                                                canTurnBackward = pg > 0,
                                                canTurnForward = pg + 1 < pages,
                                            )
                                            if (dir != edgeTurnDir) {
                                                edgeTurnJob?.cancel()
                                                edgeTurnJob = null
                                                edgeTurnDir = dir
                                                if (dir != 0) {
                                                    edgeTurnJob = scope.launch {
                                                        delay(EDGE_TURN_HOLD_MS)
                                                        latestActions.value.onSelectionContinuePage(dir > 0)
                                                        edgeTurnDir = 0
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    handleCancelled = true
                                    throw e
                                } finally {
                                    edgeTurnJob?.cancel()
                                    if (handleCancelled || !handleEnded) {
                                        latestActions.value.onSelectionCancel()
                                    } else {
                                        latestActions.value.onSelectionEnd()
                                    }
                                }
                            } else {
                                down.consume()
                                while (true) {
                                    val event = awaitPointerEvent()
                                    val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                    change.consume()
                                    if (!change.pressed) {
                                        latestActions.value.onSelectionDismiss()
                                        break
                                    }
                                }
                            }
                            return@awaitEachGesture
                        }
                        val isFixed = latestState.value.layout?.fixed == true
                        val isContinuous = latestState.value.layout?.continuous == true
                        // A touch that stops a fling does nothing else.
                        val stoppedFling = isContinuous && fixedPlace.grab()
                        if (stoppedFling) down.consume()
                        val velocity = VelocityTracker().apply { addPointerInputChange(down) }
                        val endPullPx = with(density) { END_PULL.toPx() }
                        val fixedSwipeThresholdPx = with(density) { 52.dp.toPx() }
                        val doubleTapRadiusPx = with(density) { 48.dp.toPx() }
                        var totalDx = 0f
                        var totalDy = 0f
                        var dragging = false
                        var panningFixed = false
                        var scrollingContinuous = false
                        var pinched = false
                        var pinchStartCentroid = Offset.Zero
                        var pinchLastCentroid = Offset.Zero
                        var pinchFactor = 1f
                        var longPressed = false
                        var movedTooFar = false
                        var ended = false
                        var cancelled = false
                        var dragEdgeTurnJob: Job? = null
                        var dragEdgeTurnDir = 0
                        val dragEdgeZonePx = with(density) { 32.dp.toPx() }
                        val selectionSlopPx = with(density) { SELECTION_DRAG_SLOP_DP.dp.toPx() }
                        // A press held still near an edge selects its word; only a drag turns pages.
                        var selectionDragged = false
                        val slop = viewConfiguration.touchSlop
                        val longPressTimeout = viewConfiguration.longPressTimeoutMillis
                        val doubleTapTimeout = viewConfiguration.doubleTapTimeoutMillis
                        var lastUptime = down.uptimeMillis
                        if (!isFixed) latestActions.value.onPress(downPage.first.roundToInt(), downPage.second.roundToInt())
                        try {
                            while (true) {
                                val event: PointerEvent? = if (!isFixed && !dragging && !longPressed && !movedTooFar) {
                                    val remaining = longPressTimeout - (lastUptime - down.uptimeMillis)
                                    if (remaining <= 0L) {
                                        null
                                    } else {
                                        withTimeoutOrNull(remaining) { awaitPointerEvent() }
                                    }
                                } else {
                                    awaitPointerEvent()
                                }
                                if (event == null) {
                                    longPressed = true
                                    latestActions.value.onSelectionStart(
                                        downPage.first.roundToInt(),
                                        downPage.second.roundToInt(),
                                    )
                                    continue
                                }
                                if (isFixed && event.changes.count { it.pressed } >= 2) {
                                    pendingFixedTapJob?.cancel()
                                    pendingFixedTapJob = null
                                    val zoom = event.calculateZoom()
                                    val centroid = event.calculateCentroid(useCurrent = true)
                                    if (!pinched) {
                                        pinched = true
                                        pinchStartCentroid = centroid
                                        pinchLastCentroid = centroid
                                        pinchFactor = 1f
                                        dragging = false
                                        panningFixed = false
                                        scrollingContinuous = false
                                        dragOffset = 0f
                                    }
                                    if (zoom.isFinite() && zoom > 0f) {
                                        val vp = latestState.value.fixedViewport
                                        val baseRatio = if (vp != null && vp.baseScale > 0f) {
                                            vp.scale / vp.baseScale
                                        } else {
                                            1f
                                        }
                                        val minFactor = (1f / baseRatio).coerceAtMost(1f)
                                        val maxFactor = (5f / baseRatio).coerceAtLeast(1f)
                                        pinchFactor = (pinchFactor * zoom).coerceIn(minFactor, maxFactor)
                                    }
                                    pinchLastCentroid = centroid
                                    fixedPreviewPivot = pinchStartCentroid
                                    fixedPreviewScale = pinchFactor
                                    fixedPreviewOffset = pinchLastCentroid - pinchStartCentroid
                                    event.changes.forEach { it.consume() }
                                    continue
                                }
                                if (pinched) {
                                    event.changes.forEach { it.consume() }
                                    if (event.changes.none { it.pressed }) {
                                        val from = pagePoint(pinchStartCentroid, viewport)
                                        val to = pagePoint(pinchLastCentroid, viewport)
                                        fixedPreviewRevision = latestState.value.drawnRevision ?: -1L
                                        latestActions.value.onFixedPinchCommit(
                                            from.first,
                                            from.second,
                                            to.first,
                                            to.second,
                                            pinchFactor,
                                        )
                                        ended = true
                                        break
                                    }
                                    continue
                                }
                                val change = event.changes.firstOrNull { it.id == down.id }
                                if (change == null) {
                                    if (longPressed) cancelled = true
                                    break
                                }
                                lastUptime = change.uptimeMillis
                                if (isContinuous) velocity.addPointerInputChange(change)
                                if (!change.pressed) {
                                    if (longPressed) {
                                        dragEdgeTurnJob?.cancel()
                                        dragEdgeTurnJob = null
                                        change.consume()
                                        latestActions.value.onSelectionEnd()
                                    } else if (scrollingContinuous) {
                                        change.consume()
                                        val most = viewConfiguration.maximumFlingVelocity
                                        val v = velocity.calculateVelocity(Velocity(most, most))
                                        val going = Offset(if (fixedPlace.movesSideways) -v.x else 0f, -v.y)
                                        if (going.getDistance() >= with(density) { MIN_FLING.toPx() }) {
                                            scope.launch(FlingTime, CoroutineStart.UNDISPATCHED) { fixedPlace.fling(going, flingDecay) }
                                        } else {
                                            fixedPlace.release()
                                        }
                                    } else if (panningFixed) {
                                        val vp = latestState.value.fixedViewport
                                        if (vp != null) {
                                            val nextX = if (vp.travelX > 0.5f) {
                                                (vp.panX - totalDx / vp.travelX).coerceIn(0f, 1f)
                                            } else {
                                                vp.panX
                                            }
                                            val nextY = if (vp.travelY > 0.5f) {
                                                (vp.panY - totalDy / vp.travelY).coerceIn(0f, 1f)
                                            } else {
                                                vp.panY
                                            }
                                            fixedPreviewRevision = latestState.value.drawnRevision ?: -1L
                                            latestActions.value.onFixedPan(nextX, nextY)
                                        } else {
                                            fixedPreviewOffset = Offset.Zero
                                        }
                                    } else if (!dragging) {
                                        if (!stoppedFling && abs(totalDx) < slop && abs(totalDy) < slop) {
                                            val fractionX = (downPage.first / pageWidth).coerceIn(0f, 1f)
                                            val fractionY = (downPage.second / pageHeight).coerceIn(0f, 1f)
                                            val p = pagePoint(change.position, viewport)
                                            val st = latestState.value
                                            val bareFixed = isFixed &&
                                                !st.barsVisible &&
                                                st.sheet == null &&
                                                st.search == null &&
                                                !coversPage(st, latestAnnotations.value)
                                            val inCorner = st.settings?.bookmarkCorner != false &&
                                                (1f - fractionX) * pageWidth <= with(density) { 48.dp.toPx() } &&
                                                fractionY * pageHeight <= with(density) { 48.dp.toPx() }
                                            val now = change.uptimeMillis
                                            val secondTap = pendingFixedTapJob?.isActive == true &&
                                                now - lastFixedTapTime <= doubleTapTimeout &&
                                                (change.position - lastFixedTapPos).getDistance() <= doubleTapRadiusPx
                                            if (bareFixed && !inCorner &&
                                                (secondTap || fixedTapWaits(st, viewport.screen, fractionX, fractionY))
                                            ) {
                                                if (secondTap) {
                                                    pendingFixedTapJob?.cancel()
                                                    pendingFixedTapJob = null
                                                    lastFixedTapTime = 0L
                                                    fixedPreviewRevision = st.drawnRevision ?: -1L
                                                    latestActions.value.onFixedDoubleTap(p.first, p.second)
                                                } else {
                                                    lastFixedTapTime = now
                                                    lastFixedTapPos = change.position
                                                    pendingFixedTapJob?.cancel()
                                                    val fx = fractionX
                                                    val fy = fractionY
                                                    val px = p.first.roundToInt()
                                                    val py = p.second.roundToInt()
                                                    pendingFixedTapJob = scope.launch {
                                                        delay(doubleTapTimeout)
                                                        latestOnTap.value(fx, fy, px, py)
                                                    }
                                                }
                                            } else {
                                                pendingFixedTapJob?.cancel()
                                                pendingFixedTapJob = null
                                                latestOnTap.value(
                                                    fractionX,
                                                    fractionY,
                                                    p.first.roundToInt(),
                                                    p.second.roundToInt(),
                                                )
                                            }
                                        }
                                    } else {
                                        val elapsed = (change.uptimeMillis - down.uptimeMillis).coerceAtLeast(1)
                                        val velocity = totalDx * 1000f / elapsed
                                        val forward = swipeTurnsForward(totalDx, rtl)
                                        val neighbour = neighbours.towards(forward)
                                        val fraction = (abs(totalDx) / pageWidth).coerceIn(0f, 1f)
                                        val vp = latestState.value.fixedViewport
                                        val fixedWideSwipe = isFixed &&
                                            (vp?.travelX ?: 0f) <= 0.5f &&
                                            abs(totalDx) > fixedSwipeThresholdPx &&
                                            abs(totalDx) > abs(totalDy)
                                        // No page comes in past the end, but going on opens Finish.
                                        val pastEnd = !isFixed && forward &&
                                            latestState.value.page?.page?.atEnd == true
                                        // After a jump or a return to the app the neighbour may not be known
                                        // yet; the turn waits for it, as a tap's does.
                                        val canTurn = neighbour != null || forward ||
                                            (latestState.value.page?.page?.page ?: 0) > 0
                                        val commit = if (isFixed) {
                                            fixedWideSwipe
                                        } else {
                                            canTurn &&
                                                (fraction > 0.25f || abs(velocity) > pageWidth * 0.8f)
                                        }
                                        if (commit) {
                                            latestOnTurn.value(forward, fraction.coerceAtLeast(0.01f))
                                            dragAnimation = scope.launch {
                                                // Without the slide nothing counts from the lift.
                                                if (!pastEnd) if (animateTurns) liftFrames.follow(600) else delay(600)
                                                if (latestState.value.slide == null && dragOffset != 0f) {
                                                    val from = dragOffset
                                                    animate(
                                                        initialValue = from,
                                                        targetValue = 0f,
                                                        animationSpec = tween(SHORT_MS),
                                                    ) { value, _ -> dragOffset = value }
                                                }
                                            }
                                        } else {
                                            val from = dragOffset
                                            dragAnimation = scope.launch {
                                                animate(
                                                    initialValue = from,
                                                    targetValue = 0f,
                                                    animationSpec = tween(SHORT_MS, easing = FastOutSlowInEasing),
                                                ) { value, _ -> dragOffset = value }
                                            }
                                        }
                                    }
                                    ended = true
                                    break
                                }
                                if (longPressed) {
                                    change.consume()
                                    val p = pagePoint(change.position, viewport)
                                    latestActions.value.onSelectionDrag(p.first.roundToInt(), p.second.roundToInt())
                                    val moved = change.position - down.position
                                    if (abs(moved.x) > selectionSlopPx || abs(moved.y) > selectionSlopPx) {
                                        selectionDragged = true
                                    }
                                    val st = latestState.value
                                    val pg = st.page?.page?.page ?: 0
                                    val pages = st.layout?.pages ?: 0
                                    val dir = if (!selectionDragged) 0 else edgeContinuationDirection(
                                        position = change.position,
                                        viewport = viewport,
                                        rtl = rtl,
                                        edgePx = dragEdgeZonePx,
                                        activeHandle = null,
                                        canTurnBackward = pg > 0,
                                        canTurnForward = pg + 1 < pages,
                                    )
                                    if (dir != dragEdgeTurnDir) {
                                        dragEdgeTurnJob?.cancel()
                                        dragEdgeTurnJob = null
                                        dragEdgeTurnDir = dir
                                        if (dir != 0) {
                                            dragEdgeTurnJob = scope.launch {
                                                delay(EDGE_TURN_HOLD_MS)
                                                latestActions.value.onSelectionContinuePage(dir > 0)
                                                dragEdgeTurnDir = 0
                                            }
                                        }
                                    }
                                    continue
                                }
                                val dx = change.position.x - change.previousPosition.x
                                val dy = change.position.y - change.previousPosition.y
                                totalDx += dx
                                totalDy += dy
                                // Now a drag: a PDF tap still waiting for its second must not act during it.
                                if (abs(totalDx) >= slop || abs(totalDy) >= slop) {
                                    pendingFixedTapJob?.cancel()
                                    pendingFixedTapJob = null
                                }
                                if (!longPressed && !dragging && !panningFixed &&
                                    totalDx * totalDx + totalDy * totalDy > slop * slop
                                ) {
                                    movedTooFar = true
                                }
                                val vp = latestState.value.fixedViewport
                                val canPanX = if (isContinuous) {
                                    fixedPlace.movesSideways
                                } else {
                                    isFixed && (vp?.travelX ?: 0f) > 0.5f
                                }
                                val canPanY = isFixed && (vp?.travelY ?: 0f) > 0.5f
                                if (isContinuous && !scrollingContinuous && !dragging) {
                                    if (!canPanX && abs(totalDx) > slop && abs(totalDx) > abs(totalDy)) {
                                        dragging = true
                                    } else if (abs(totalDy) > slop || (canPanX && abs(totalDx) > slop)) {
                                        scrollingContinuous = true
                                        change.consume()
                                        fixedPlace.drag(if (canPanX) -totalDx else 0f, -totalDy, endPullPx)
                                        continue
                                    }
                                } else if (scrollingContinuous) {
                                    change.consume()
                                    fixedPlace.drag(if (canPanX) -dx else 0f, -dy, endPullPx)
                                    continue
                                } else if (!panningFixed && !dragging && (canPanX || canPanY) &&
                                    ((canPanX && abs(totalDx) > slop) || (canPanY && abs(totalDy) > slop))
                                ) {
                                    // If only vertical pan is available and gesture is clearly horizontal, swipe steps instead.
                                    if (!canPanX && abs(totalDx) > abs(totalDy)) {
                                        dragging = true
                                    } else {
                                        panningFixed = true
                                    }
                                } else if (!dragging && !panningFixed && abs(totalDx) > slop && abs(totalDx) > abs(totalDy)) {
                                    dragging = true
                                }
                                if (panningFixed && vp != null) {
                                    change.consume()
                                    val shiftX = if (canPanX) {
                                        val clamped = (vp.panX - totalDx / vp.travelX).coerceIn(0f, 1f)
                                        -(clamped - vp.panX) * vp.travelX
                                    } else {
                                        0f
                                    }
                                    val shiftY = if (canPanY) {
                                        val clamped = (vp.panY - totalDy / vp.travelY).coerceIn(0f, 1f)
                                        -(clamped - vp.panY) * vp.travelY
                                    } else {
                                        0f
                                    }
                                    fixedPreviewScale = 1f
                                    fixedPreviewPivot = Offset.Zero
                                    fixedPreviewOffset = Offset(shiftX, shiftY)
                                } else if (dragging) {
                                    change.consume()
                                    val forward = swipeTurnsForward(totalDx, rtl)
                                    val neighbour = neighbours.towards(forward)
                                    val hasImage = neighbour?.bitmap != null
                                    if (animateTurns && neighbour != null && !hasImage) {
                                        latestActions.value.onNeighbourDragged(forward)
                                    }
                                    dragOffset = if (!animateTurns) 0f else if (hasImage) {
                                        totalDx.coerceIn(-pageWidth, pageWidth)
                                    } else {
                                        totalDx * 0.2f
                                    }
                                }
                            }
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            if (longPressed) cancelled = true
                            throw e
                        } finally {
                            if (!isFixed) latestActions.value.onPressEnd()
                            dragEdgeTurnJob?.cancel()
                            if (longPressed && !ended) {
                                if (cancelled) latestActions.value.onSelectionCancel()
                                else latestActions.value.onSelectionEnd()
                            }
                            // Whatever ended the gesture, unless a fling took over from it.
                            if (isContinuous && !(scrollingContinuous && ended)) fixedPlace.release()
                            if (!ended && (pinched || panningFixed)) {
                                // Nothing was committed, so no new page will clear the preview.
                                fixedPreviewScale = 1f
                                fixedPreviewOffset = Offset.Zero
                                fixedPreviewPivot = Offset.Zero
                                fixedPreviewRevision = null
                            }
                            if (!ended && dragging) dragOffset = 0f
                            // This touch stopped a page on its way back: it goes on.
                            if (!dragging && dragOffset != 0f) {
                                dragAnimation = scope.launch {
                                    animate(dragOffset, 0f, animationSpec = tween(SHORT_MS)) { value, _ -> dragOffset = value }
                                }
                            }
                        }
                    }
                },
        ) {
            // Read here, while drawing: a scroll, a slide and a drag draw again without composing.
            val drag = dragOffset
            // The page is at rest: no slide, finger drag or settling back.
            val atRest = shownSlide == null && drag == 0f
            val place = if (state.fixedZoom != null) fixedPlace.shown else null
            val searchMark = state.search?.mark?.takeIf { atRest }
            val drawShownPage = { xOffset: Float ->
                if (place != null) {
                    drawFixedPlace(place, viewport, background, xOffset)
                    // With the page, also while a pinch scales it.
                    if (searchMark?.ofPage == true) {
                        markRects(searchMark, place, viewport).forEach { drawRect(searchHitFill, it.topLeft, it.size) }
                    }
                } else {
                    drawPageFrame(state.page?.bitmap, viewport, xOffset, twoPagesShown, spreadRule, spreadTopInsetPx, spreadBottomInsetPx)
                }
            }
            if (shownSlide != null) {
                val progress = when {
                    !animateTurns -> 1f
                    // Not started yet: `slideProgress` still rests where the last slide ended.
                    startedSlide != shownSlide.id -> shownSlide.initialProgress.coerceIn(0f, 1f)
                    else -> slideProgress
                }
                val enterSign = if (shownSlide.forward != rtl) 1f else -1f
                val fromX = -progress * pageWidth * enterSign
                val toX = (1f - progress) * pageWidth * enterSign
                drawPageFrame(shownSlide.from.bitmap, viewport, fromX, twoPagesShown, spreadRule, spreadTopInsetPx, spreadBottomInsetPx)
                drawPageFrame(shownSlide.to.bitmap, viewport, toX, twoPagesShown, spreadRule, spreadTopInsetPx, spreadBottomInsetPx)
            } else if (drag != 0f) {
                val forward = if (rtl) drag > 0 else drag < 0
                val neighbour = neighbours.towards(forward)
                if (neighbour?.bitmap != null) {
                    val enterSign = if (forward != rtl) 1f else -1f
                    val fraction = (abs(drag) / pageWidth).coerceIn(0f, 1f)
                    drawPageFrame(state.page?.bitmap, viewport, -fraction * pageWidth * enterSign, twoPagesShown, spreadRule, spreadTopInsetPx, spreadBottomInsetPx)
                    drawPageFrame(neighbour.bitmap, viewport, (1f - fraction) * pageWidth * enterSign, twoPagesShown, spreadRule, spreadTopInsetPx, spreadBottomInsetPx)
                } else {
                    drawShownPage(drag)
                }
            } else if (state.layout?.fixed == true && (fixedPreviewScale != 1f || fixedPreviewOffset != Offset.Zero)) {
                withTransform({
                    translate(fixedPreviewOffset.x, fixedPreviewOffset.y)
                    scale(fixedPreviewScale, fixedPreviewScale, pivot = fixedPreviewPivot)
                }) {
                    drawShownPage(0f)
                }
            } else {
                // Continuous has no neighbours, and draws on every frame of a scroll. The end of the
                // screen's own motion draws again, which sends the report held back here.
                val rests = place == null && !surfaceMoving()
                // Reading the neighbours here also draws, and so reports, again when one arrives. A
                // slide must not read them: they change as it starts.
                if (rests) neighbours.forEachToWarm(state) { drawPagePixel(it, viewport) }
                drawShownPage(0f)
                if (rests) state.page?.let(restedPages::trySend)
            }
            if (atRest && place == null) {
                drawNarration(narrationMotion, viewport, narrationPaint, state.page?.bitmap, narrationShape)
            }
            val selection = annotations.selection
            val shownPage = state.page?.page
            if (atRest && selection != null && shownPage != null &&
                selection.generation == shownPage.generation && selection.page == shownPage.page
            ) {
                drawReaderSelection(
                    selection = selection,
                    viewport = viewport,
                    fill = selectionFill,
                    accent = selectionAccent,
                    ring = selectionRing,
                    dotRadius = handleRadiusPx,
                    gap = handleGapPx,
                    strokeWidth = handleStrokePx,
                    shape = selectionShape,
                )
            }
            if (searchMark != null && !searchMark.ofPage && shownPage != null &&
                searchMark.generation == shownPage.generation &&
                searchMark.page == shownPage.page &&
                searchMark.part == shownPage.part
            ) {
                markRects(searchMark, null, viewport).forEach { drawRect(searchHitFill, it.topLeft, it.size) }
            }
            if (showBookmarkMark && atRest) {
                drawBookmarkMark(bookmarkMark, bookmarkColor, bookmarkHalo)
            }
        }
        PageTextSemanticsOverlay(
            content = accessibleContent,
            viewport = viewport,
            strings = strings,
        )
        }
        Box(modifier = Modifier.fillMaxSize().readerContentActive(!contentExcluded)) {
            ReaderFurnitureOverlay(
                state = state,
                annotations = annotations,
                viewport = viewport,
                actions = actions,
                display = display,
            )
        }
        // Reading brightness: a black layer over the page and its furniture,
        // never over sheets, menus or the controls. It takes no touches and
        // has no semantics.
        val dim = dimAlpha(brightness)
        if (dim > 0f) {
            Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = dim)))
        }
        if (showLoading && loading) {
            CircularProgressIndicator(
                modifier = Modifier
                    .align(Alignment.Center)
                    .semantics { contentDescription = loadingLabel },
            )
        }
        var toolsHeight by remember { mutableStateOf(0) }
        val furniture = state.settings?.let { furniturePlacement(it.pageLayout, state.layout?.fixed == true) }
        val footerRoom = furniture?.footerRoom ?: 24f
        val bottomInset = with(density) { viewport.bottom.toDp() }
        SnackbarHost(
            hostState = snackbarHostState,
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(
                    bottom = Space.s + when {
                        controlsVisible -> with(density) { toolsHeight.toDp() }
                        state.search != null -> bottomInset + searchBarHeight(density.fontScale)
                        else -> bottomInset + footerRoom.dp
                    },
                ),
        )
        ReaderAnnotationOverlays(
            ui = annotations,
            viewport = viewport,
            currentPage = state.page?.page,
            pages = state.layout?.pages ?: 0,
            actions = actions,
            onPlay = playSelection,
        )
        Box(modifier = Modifier.fillMaxSize().readerContentActive(!contentExcluded)) {
            ReaderBars(
                visible = controlsVisible,
                state = state,
                annotations = annotations,
                viewport = viewport,
                actions = actions,
                readaloud = readaloud.takeIf { narrated },
                onToolsHeight = { toolsHeight = it },
            )
        }
        val syncShown = syncOfferLayerShown(state, annotations)
        val returnHidden = syncShown && syncOfferHidesReturn(state.offerForm)
        val returnPage = state.returnHistory.label
        val showReturnOnPage = !controlsVisible &&
            !returnHidden &&
            state.returnHistory.turns <= RETURN_ON_PAGE_TURNS &&
            state.search == null &&
            !coversPage(state, annotations)
        val direction = LocalLayoutDirection.current
        val sideStart = with(density) { viewport.startInset(direction).toDp() }
        val sideEnd = with(density) { viewport.endInset(direction).toDp() }
        val syncBottom = if (controlsVisible) {
            with(density) { toolsHeight.toDp() } + 8.dp
        } else {
            bottomInset + footerRoom.dp + 8.dp
        }
        val showsAudioPill = offersSync && showsSyncPill(state, annotations)
        if (showsAudioPill && !controlsVisible) {
            // Centred on the footer's line, between its fields.
            val center = (furniture?.footerCenter ?: 0f).dp
            NarrationSyncPill(
                onSync = actions.readaloud.onSync,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = bottomInset + (center - Layout.touchTarget / 2).coerceAtLeast(0.dp)),
            )
        }
        SyncOfferHost(
            offer = if (syncShown) readerOffer(strings, state) else null,
            returnLabel = returnPage?.takeIf { showReturnOnPage }
                ?.let { tr("reader-return-page", mapOf("page" to it)) },
            onReturn = actions.onGoBack,
            onClearReturn = actions.onClearReturn,
            onAudio = actions.readaloud.onSync.takeIf { showsAudioPill && controlsVisible },
            onAccept = if (state.syncOffer != null) actions.onSyncGo else actions.onHandoffGo,
            onStay = if (state.syncOffer != null) actions.onSyncStay else actions.onHandoffStay,
            onBack = actions.onGoBack,
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(start = sideStart + Space.m, end = sideEnd + Space.m, bottom = syncBottom),
        )
        val footnote = state.footnote
        if (footnote != null) {
            ReaderFootnotePopup(
                footnote = footnote,
                viewport = viewport,
                onGoTo = actions.onFootnoteGoTo,
                onClose = actions.onFootnoteDismiss,
            )
        }
        ReaderLookupHost(
            lookup = state.lookup,
            annotations = annotations,
            viewport = viewport,
            large = state.settings?.largeDefinitions == true,
            lookupActions = actions.lookup,
            actions = actions,
            onPlay = playSelection,
            wikipedia = wikipedia,
            translation = translation,
        )
        val sheet = state.sheet
        if (sheet != null) {
            ReaderSheetsHost(
                sheet = sheet,
                state = state,
                annotations = annotations,
                limits = limits,
                readaloud = readaloud,
                readaloudActions = actions.readaloud,
                onDismiss = actions.onDismissSheet,
                onGoTo = actions.onGoTo,
                onContentsEntry = actions.onContentsEntry,
                onContentsGroup = actions.onContentsGroup,
                onContentsLeftOut = actions.onContentsLeftOut,
                onContentsHideNotes = actions.onContentsHideNotes,
                onGoToPage = actions.onGoToPage,
                onGoToPercent = actions.onGoToPercent,
                quick = QuickSheetActions(
                    onThemeChange = actions.onThemeChange,
                    onFontSizeStep = actions.onFontSizeStep,
                    onLineSpacingStep = actions.onLineSpacingStep,
                    onSideMarginStep = actions.onSideMarginStep,
                    onFont = actions.onFont,
                    onBrightnessChange = actions.onBrightnessChange,
                    onBrightnessPreview = { value -> dragBrightness = value },
                    onAllSettings = actions.onAllReadingSettings,
                    onTypefaces = actions.onTypefaces,
                ),
                onAllSettings = actions.onAllReadingSettings,
                onAppSettings = actions.onAppSettings,
                onFixedViewChange = actions.onFixedViewChange,
                onFixedViewReset = actions.onFixedViewReset,
                onSwitch = actions.onSwitch,
                onOpenDirection = actions.onDirection,
                onReadingDirection = actions.onReadingDirection,
                onOpenPageText = actions.onPageText,
                onCopyPageText = actions.onCopyPageText,
                onSharePageText = actions.onSharePageText,
                onOpenSelectText = actions.onSelectText,
                onSelectPageWord = actions.onSelectPageWord,
                onPaletteStyle = actions.onPaletteStyle,
                onPaletteColor = actions.onPaletteColor,
                onPaletteSave = actions.onPaletteSave,
                onAnnotationsExport = actions.onAnnotationsExport,
                onAnnotationSelect = actions.onAnnotationSelect,
                onAnnotationEditNote = actions.onAnnotationEditNote,
                onAnnotationShare = actions.onAnnotationShare,
                onAnnotationDelete = actions.onAnnotationDelete,
            )
        }
        val search = state.search
        if (search != null) {
            when (search.view) {
                ReaderSearchView.Results -> ReaderSearchScreen(
                    search = search,
                    onBack = actions.onSearchClose,
                    onSubmit = actions.onSearchSubmit,
                    onOpenResult = actions.onSearchResult,
                )
                ReaderSearchView.Bar -> ReaderSearchBar(
                    search = search,
                    viewport = viewport,
                    fixedPlace = fixedPlace,
                    onShowResults = actions.onSearchShowResults,
                    onPrevious = actions.onSearchPrevious,
                    onNext = actions.onSearchNext,
                    onClose = actions.onSearchClose,
                )
            }
        }
        val noteEditor = annotations.noteEditor
        if (noteEditor != null) {
            ReaderNoteEditorDialog(
                editor = noteEditor,
                onTextChange = actions.onNoteChange,
                onSave = actions.onNoteSave,
                onCancel = actions.onNoteCancel,
            )
        }
        if (annotations.discardConfirm) {
            AlertDialog(
                onDismissRequest = actions.onNoteKeepEditing,
                title = { Text(tr("reader-note-keep-title")) },
                text = { Text(tr("reader-note-keep-body")) },
                confirmButton = {
                    TextButton(shape = Layout.controlShape, onClick = actions.onNoteKeepEditing) {
                        Text(tr("reader-note-keep-editing"))
                    }
                },
                dismissButton = {
                    TextButton(shape = Layout.controlShape, onClick = actions.onNoteDiscard) {
                        Text(tr("reader-note-discard"), color = MaterialTheme.colorScheme.error)
                    }
                },
            )
        }
        if (annotations.bookmarkConfirm) {
            AlertDialog(
                onDismissRequest = actions.onBookmarkConfirmDismiss,
                title = { Text(tr("reader-bookmark-confirm-title")) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(Space.s)) {
                        Text(tr("reader-bookmark-confirm-body"))
                        annotations.bookmarkConfirmNotes.forEach { note ->
                            Text(
                                text = note,
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 6,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                },
                confirmButton = {
                    TextButton(shape = Layout.controlShape, onClick = actions.onBookmarkConfirm) {
                        Text(tr("reader-bookmark-confirm-remove"))
                    }
                },
                dismissButton = {
                    TextButton(shape = Layout.controlShape, onClick = actions.onBookmarkConfirmEdit) {
                        Text(tr("reader-bookmark-confirm-edit"))
                    }
                },
            )
        }
        val externalLink = state.externalLink
        if (externalLink != null) {
            AlertDialog(
                onDismissRequest = actions.onExternalLinkDismiss,
                title = { Text(tr("reader-external-link-title")) },
                text = {
                    Column {
                        Text(externalLink, style = MaterialTheme.typography.bodyMedium)
                        TextButton(
                            shape = Layout.controlShape,
                            onClick = actions.onExternalLinkCopy,
                            contentPadding = PaddingValues(horizontal = 0.dp, vertical = Space.s),
                        ) {
                            Text(tr("reader-external-link-copy"))
                        }
                    }
                },
                confirmButton = {
                    TextButton(shape = Layout.controlShape, onClick = actions.onExternalLinkOpen) {
                        Text(tr("reader-external-link-open"))
                    }
                },
                dismissButton = {
                    TextButton(shape = Layout.controlShape, onClick = actions.onExternalLinkDismiss) {
                        Text(tr("common-cancel"))
                    }
                },
            )
        }
        val viewer = state.viewer
        if (viewer != null) {
            ReaderImageViewerOverlay(
                viewer = viewer,
                viewport = viewport,
                onClose = actions.onViewerClose,
                onImageDisposed = actions.onViewerImageDisposed,
            )
        }
    }
    endTrace()
}

/** What the navigation panel shows while the page slider is dragged, without touching the engine. */
internal data class SliderPreview(
    val chapter: String,
    val pageLabel: String,
    val percent: Int,
)

/** Computes chapter, page label and percentage for a slider drag at [progress] (`0..10_000`). */
internal fun previewSliderPosition(
    progress: Int,
    layout: ReaderLayout?,
    contents: ReaderContents?,
    chrome: ReaderChrome?,
): SliderPreview {
    val clamped = progress.coerceIn(0, 10_000)
    val fraction = clamped / 10_000f
    val percent = (clamped / 100f).roundToInt().coerceIn(0, 100)
    val rawPages = layout?.pages ?: 1
    val rawPage = if (rawPages > 1) (fraction * (rawPages - 1)).roundToInt().coerceIn(0, rawPages - 1) else 0
    val chapter = contents?.entries
        ?.takeIf { layout == null || it.isNotEmpty() && contents.generation == layout.generation }
        ?.lastOrNull { it.page <= rawPage }
        ?.title
        ?.takeIf { it.isNotBlank() }
        ?: chrome?.takeIf { layout == null || it.generation == layout.generation }?.chapter?.takeIf { it.isNotBlank() }
        ?: layout?.title.orEmpty()
    val total = layout?.numberedPages?.takeIf { it > 0 }
        ?: layout?.mainPages?.takeIf { it > 0 }
        ?: rawPages.coerceAtLeast(1)
    val number = (fraction * (total - 1).coerceAtLeast(0)).roundToInt().coerceIn(0, (total - 1).coerceAtLeast(0)) + 1
    return SliderPreview(
        chapter = chapter,
        pageLabel = "$number / $total",
        percent = percent,
    )
}

private fun pagePoint(position: Offset, viewport: ReaderViewport): Pair<Float, Float> {
    val width = viewport.screen.width.toFloat().coerceAtLeast(1f)
    val height = viewport.screen.height.toFloat().coerceAtLeast(1f)
    val x = (position.x - viewport.left).coerceIn(0f, width)
    val y = (position.y - viewport.top).coerceIn(0f, height)
    return x to y
}

private fun DrawScope.drawPageFrame(
    bitmap: ImageBitmap?,
    viewport: ReaderViewport,
    xOffset: Float,
    twoPages: Boolean = false,
    spreadRule: Color = Color.Transparent,
    topInsetPx: Float = 0f,
    bottomInsetPx: Float = 0f,
) {
    if (bitmap == null) return
    drawImage(
        image = bitmap,
        srcOffset = IntOffset.Zero,
        srcSize = IntSize(bitmap.width, bitmap.height),
        dstOffset = IntOffset(viewport.left + xOffset.roundToInt(), viewport.top),
        dstSize = IntSize(bitmap.width, bitmap.height),
        filterQuality = FilterQuality.None,
    )
    if (twoPages && spreadRule.alpha > 0f) {
        val x = viewport.left + xOffset + bitmap.width / 2f
        val top = viewport.top + topInsetPx
        val bottom = (viewport.top + bitmap.height - bottomInsetPx).coerceAtLeast(top)
        drawLine(
            color = spreadRule,
            start = Offset(x, top),
            end = Offset(x, bottom),
            strokeWidth = 1.dp.toPx(),
        )
    }
}

/** A pixel of [bitmap] at the page's corner, where the page drawn after it covers it. */
private fun DrawScope.drawPagePixel(bitmap: ImageBitmap, viewport: ReaderViewport) = drawImage(
    image = bitmap,
    srcOffset = IntOffset.Zero,
    srcSize = IntSize(1, 1),
    dstOffset = IntOffset(viewport.left, viewport.top),
    dstSize = IntSize(1, 1),
    filterQuality = FilterQuality.None,
)

/** The bookmark ribbon's outline and halo stroke, made once for a viewport and density. */
private class BookmarkMark(viewport: ReaderViewport, density: Density) {
    val path: Path
    val halo: Stroke

    init {
        with(density) {
            val margin = 10.dp.toPx()
            val width = 22.dp.toPx()
            val height = 34.dp.toPx()
            val notch = 8.dp.toPx()
            val right = viewport.left + viewport.screen.width - margin
            val left = right - width
            val top = viewport.top + margin
            val bottom = top + height
            path = Path().apply {
                moveTo(left, top)
                lineTo(right, top)
                lineTo(right, bottom)
                lineTo((left + right) / 2f, bottom - notch)
                lineTo(left, bottom)
                close()
            }
            halo = Stroke(width = 2.dp.toPx() * 2f)
        }
    }
}

private fun DrawScope.drawBookmarkMark(mark: BookmarkMark, color: Color, halo: Color) {
    drawPath(mark.path, color = halo, style = mark.halo)
    drawPath(mark.path, color = color)
}

/**
 * Keeps touches on an overlay from reaching the page below. Only the press is
 * consumed: taking its moves too would cancel a hold on a button inside as
 * soon as the finger wavers.
 */
internal fun Modifier.blockPointerInput(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent()
            event.changes.forEach { if (it.changedToDown()) it.consume() }
        }
    }
}
