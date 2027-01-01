package app.versoreader.shared.test

import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.AnnotationsSnapshot
import app.versoreader.shared.core.BookmarkToggle
import app.versoreader.shared.core.CueGeometry
import app.versoreader.shared.core.ExclusionChange
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.FixedFit
import app.versoreader.shared.core.FixedPageView
import androidx.compose.ui.graphics.ImageBitmap
import app.versoreader.shared.core.FixedViewport
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.LentPixels
import app.versoreader.shared.core.ReaderContents
import app.versoreader.shared.core.ReaderNarration
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderHandoff
import app.versoreader.shared.core.ReaderJump
import app.versoreader.shared.core.ReaderLayout
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderPageWords
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.ReaderOnlineLanguages
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.ReaderTap
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.ReturnHistory
import app.versoreader.shared.core.SelectionAdjust
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.SelectionHandleGeometry
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.core.TypographySettings
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.receiveAsFlow

/** An in-memory [ReaderSession]: pages are drawn at once, one part each. */
class FakeReaderSession(
    override val bookId: String,
    pages: Int = 10,
    private val onEnded: () -> Unit = {},
) : ReaderSession {
    override val noteLimit: Int = 4000

    /** The sentences of pages by number, for those that have any. */
    val sentences = mutableMapOf<Int, List<CueGeometry>>()

    /** The dictionary groups this session was told to use, in order (null clears). */
    val dictionarySetCalls = mutableListOf<String?>()
    var dictionarySetId: String? = null

    override val layout = MutableStateFlow<ReaderLayout?>(
        ReaderLayout(
            generation = 1,
            title = "Book",
            authors = "Author",
            pages = pages,
            columns = 1,
            fixed = false,
            rtl = false,
            direction = ReadingDirection.Automatic,
            autoRtl = false,
            textColor = 0xFF000000,
            backgroundColor = 0xFFFFFFFF,
        ),
    )
    override val narration = MutableStateFlow<ReaderNarration?>(null)
    override val contents = MutableStateFlow<ReaderContents?>(null)
    override val page = MutableStateFlow<ReaderPage?>(pageAt(0))
    private val eventChannel = Channel<ReaderEvent>(Channel.UNLIMITED)
    override val events = eventChannel.receiveAsFlow()
    override val unseenFinish = MutableStateFlow<FinishUndo?>(null)
    var notesContinued = 0
    var finishUndos = 0
    var startRereads = 0

    /** How many pages were presented when [startReread] was called, newest last. */
    val startRereadAt = mutableListOf<Int>()

    val presented = mutableListOf<ReaderPage>()
    val positions = mutableListOf<String>()
    val jumps = mutableListOf<Pair<String, ReaderJump>>()
    val pageJumps = mutableListOf<Int>()
    val numberedJumps = mutableListOf<Int>()
    val progressJumps = mutableListOf<Int>()
    val sizes = mutableListOf<ReaderScreen>()
    val covered = mutableListOf<Boolean>()
    val neighbourCalls = mutableListOf<Boolean>()
    val turnCalls = mutableListOf<Boolean>()
    val directionCalls = mutableListOf<ReadingDirection>()
    val fixedViewCalls = mutableListOf<FixedPageView>()
    var resetFixedCalls = 0
    val fixedPanCalls = mutableListOf<Pair<Float, Float>>()
    val fixedDoubleTapCalls = mutableListOf<Pair<Float, Float>>()
    val fixedPinchCalls = mutableListOf<List<Float>>()
    /** The places the screen moved to: their id, page and vertical pan. */
    val movedPlaces = mutableListOf<Triple<Long, Int, Float>>()
    var pullsPastEnd = 0
    var currentFixedViewport: FixedViewport? = null
    val areaRequests = mutableListOf<Long>()
    /** Pixels of pages and areas not closed yet; below 0 when some were closed twice. */
    var pixelsLent = 0
    val presentedPlaces = mutableListOf<Triple<Long, Int, Float>>()
    /** Whether each of [presentedPlaces] was at rest. */
    val presentedSettled = mutableListOf<Boolean>()
    val hideNotesCalls = mutableListOf<Boolean>()
    val sectionLeftOutCalls = mutableListOf<Triple<String, Int, Boolean>>()
    /** What [setHideNotes] and [setSectionLeftOut] answer. */
    var exclusionResult: ExclusionChange = ExclusionChange.Changed
    val pixelRequests = mutableListOf<ReaderPage>()
    var settingsChanges = 0
    val appDarkChanges = mutableListOf<Boolean>()
    var openedAppDark = false
    var inBackground = false
    var closed = false
    /** When set, the next turn reports this event instead of drawing the next page. */
    var failNextTurn: ReaderEvent? = null

    var annotationsSnapshot: AnnotationsSnapshot? = null
    var selection: ReaderSelection? = null
    var selectionAtStart: ReaderSelection? = null
    var annotationAtResult: String? = null
    var tapResult: ReaderTap = ReaderTap.None
    val tapCalls = mutableListOf<Pair<Int, Int>>()
    var backAvailable = false
    var goBackCalls = 0
    var returnHistoryState = ReturnHistory()
    var clearReturnCalls = 0
    var inspectImageResult = false
    val imageInspections = mutableListOf<Pair<Int, Int>>()
    val selectionStarts = mutableListOf<Pair<Int, Int>>()
    val selectionDrags = mutableListOf<Pair<Int, Int>>()
    val handleDragStarts = mutableListOf<SelectionHandle>()
    var endHandleDrags = 0
    var clearSelectionCalls = 0
    val highlightSelectionCalls = mutableListOf<HighlightSelectionCall>()
    val addHighlightCalls = mutableListOf<AddHighlightCall>()
    val noteUpdates = mutableListOf<Pair<String, String?>>()
    val styleUpdates = mutableListOf<Triple<String, HighlightStyle, HighlightColor>>()
    val deletedAnnotations = mutableListOf<String>()
    val annotationAtCalls = mutableListOf<Pair<Int, Int>>()
    val bookmarkRequests = mutableListOf<Pair<Int?, Boolean>>()
    val searchQueries = mutableListOf<String>()
    var clearSearchCalls = 0
    val searchJumps = mutableListOf<Pair<Long, Int>>()
    var exportCalls = 0
    var exportResult = true
    var noteFailuresRemaining = 0
    var styleFailuresRemaining = 0
    var highlightSaveFailuresRemaining = 0
    private var editSequence = 0
    private var highlightSequence = 0
    private var bookmarkSequence = 0

    fun emit(event: ReaderEvent) {
        eventChannel.trySend(event)
    }

    fun showSelection(selection: ReaderSelection?) {
        this.selection = selection
        emit(ReaderEvent.Selection(selection))
    }

    fun updateAnnotations(snapshot: AnnotationsSnapshot) {
        annotationsSnapshot = snapshot
        emit(ReaderEvent.Annotations(snapshot))
    }

    override fun startSelection(x: Int, y: Int) {
        selectionStarts += x to y
        val next = selectionAtStart ?: defaultSelection(x, y)
        selection = next
        emit(ReaderEvent.Selection(next))
    }

    override fun beginHandleDrag(handle: SelectionHandle) {
        handleDragStarts += handle
    }

    override fun dragSelection(x: Int, y: Int) {
        selectionDrags += x to y
    }

    override fun endHandleDrag() {
        endHandleDrags += 1
        selection?.let { emit(ReaderEvent.Selection(it)) }
    }

    override fun cancelSelectionDrag() {
        clearSelection()
    }

    override fun continueSelectionPage(forward: Boolean) {
        val current = selection ?: return
        val nextPage = if (forward) current.endPage + 1 else (current.startPage - 1).coerceAtLeast(0)
        val updated = current.copy(
            page = nextPage,
            endPage = maxOf(current.endPage, nextPage),
            startVisible = nextPage == current.startPage,
            endVisible = true,
            canShorten = true,
            text = "${current.text} continued",
        )
        selection = updated
        emit(ReaderEvent.Selection(updated))
    }

    override fun adjustSelection(action: SelectionAdjust) {
        val current = selection ?: return
        val updated = when (action) {
            SelectionAdjust.ExtendWord -> current.copy(text = "${current.text} next", canShorten = true)
            SelectionAdjust.ShortenWord -> current.copy(text = current.text.substringBeforeLast(' '), canShorten = false)
            SelectionAdjust.SelectSentence -> current.copy(text = "A complete sentence.", canShorten = true)
            SelectionAdjust.ShowStart -> current.copy(page = current.startPage, startVisible = true, endVisible = current.startPage == current.endPage)
            SelectionAdjust.ShowEnd -> current.copy(page = current.endPage, startVisible = current.startPage == current.endPage, endVisible = true)
            SelectionAdjust.ContinueNextPage -> {
                continueSelectionPage(true)
                return
            }
        }
        selection = updated
        emit(ReaderEvent.Selection(updated))
    }

    override fun requestPageWords() {
        // As the real reader: only for the page it was told is on the screen.
        val shown = presented.lastOrNull()?.takeIf { it.generation == layout.value?.generation } ?: return
        emit(ReaderEvent.PageWordsReady(ReaderPageWords(shown.generation, shown.page, listOf("Alpha", "Beta", "Gamma"))))
    }

    override fun selectPageWord(index: Int) {
        val next = defaultSelection(40 + index * 20, 60).copy(text = "Word$index")
        selection = next
        emit(ReaderEvent.Selection(next))
    }

    override fun clearSelection() {
        clearSelectionCalls += 1
        val had = selection
        selection = null
        if (had != null) emit(ReaderEvent.Selection(null))
    }

    override suspend fun highlightSelection(style: HighlightStyle, color: HighlightColor, note: String?): String? {
        highlightSelectionCalls += HighlightSelectionCall(style, color, note)
        if (highlightSaveFailuresRemaining > 0) {
            highlightSaveFailuresRemaining--
            return null
        }
        val current = selection ?: return null
        selection = null
        emit(ReaderEvent.Selection(null))
        val snapshot = annotationsSnapshot ?: return null
        val id = "highlight-${++highlightSequence}"
        val item = AnnotationItem(
            id = id,
            kind = AnnotationKind.Highlight,
            style = style,
            color = color,
            quotation = current.text,
            note = note?.trim()?.takeIf { it.isNotEmpty() },
            chapter = "",
            created = "",
            page = current.page,
            lastPage = current.page,
            startPosition = current.startPosition,
            endPosition = current.endPosition,
        )
        updateAnnotations(snapshot.copy(items = snapshot.items + item))
        return id
    }

    override suspend fun addHighlight(
        startPosition: String,
        endPosition: String,
        quotation: String,
        startPage: Int,
        style: HighlightStyle,
        color: HighlightColor,
        note: String?,
    ): String? {
        addHighlightCalls += AddHighlightCall(
            startPosition = startPosition,
            endPosition = endPosition,
            quotation = quotation,
            startPage = startPage,
            style = style,
            color = color,
            note = note,
        )
        if (highlightSaveFailuresRemaining > 0) {
            highlightSaveFailuresRemaining--
            return null
        }
        val snapshot = annotationsSnapshot ?: return null
        val id = "highlight-${++highlightSequence}"
        val item = AnnotationItem(
            id = id,
            kind = AnnotationKind.Highlight,
            style = style,
            color = color,
            quotation = quotation,
            note = note?.trim()?.takeIf { it.isNotEmpty() },
            chapter = "",
            created = "",
            page = startPage,
            lastPage = startPage,
            startPosition = startPosition,
            endPosition = endPosition,
        )
        updateAnnotations(snapshot.copy(items = snapshot.items + item))
        return id
    }

    suspend fun annotationAt(x: Int, y: Int): String? {
        annotationAtCalls += x to y
        return annotationAtResult
    }

    override suspend fun tap(x: Int, y: Int): ReaderTap {
        tapCalls += x to y
        val hit = annotationAt(x, y)
        if (hit != null) return ReaderTap.Highlight(hit)
        return tapResult
    }

    override suspend fun goBack(): Boolean {
        goBackCalls += 1
        if (!backAvailable && returnHistoryState.places == 0) return false
        backAvailable = false
        val remaining = (returnHistoryState.places - 1).coerceAtLeast(0)
        returnHistoryState = if (remaining == 0) ReturnHistory() else returnHistoryState.copy(places = remaining, turns = 0)
        backAvailable = remaining > 0
        emit(ReaderEvent.Back(canGoBack = backAvailable))
        return true
    }

    override suspend fun inspectImage(x: Int, y: Int): Boolean {
        imageInspections += x to y
        return inspectImageResult
    }

    override fun search(query: String) {
        searchQueries += query
    }

    override fun clearSearch() {
        clearSearchCalls += 1
    }

    override suspend fun goToSearchHit(searchId: Long, index: Int): Boolean {
        searchJumps += searchId to index
        return true
    }

    /** The footer labels [pageLabels] answers with, by start position. */
    var pageLabelsByPosition: Map<String, String> = emptyMap()
    val pageLabelRequests = mutableListOf<List<String>>()

    override suspend fun pageLabels(positions: List<String>): List<String?> {
        pageLabelRequests += positions
        return positions.map { pageLabelsByPosition[it] }
    }

    override suspend fun setAnnotationNote(id: String, note: String?): String? {
        noteUpdates += id to note
        if (noteFailuresRemaining > 0) {
            noteFailuresRemaining--
            return null
        }
        val snapshot = annotationsSnapshot ?: return null
        val index = snapshot.items.indexOfFirst { it.id == id }
        if (index < 0) return null
        val cleaned = note?.trim()?.takeIf { it.isNotEmpty() }
        val old = snapshot.items[index]
        if (old.note == cleaned) return id
        val newId = "${old.id}-${++editSequence}"
        val items = snapshot.items.toMutableList()
        items[index] = old.copy(id = newId, note = cleaned)
        updateAnnotations(snapshot.copy(items = items))
        return newId
    }

    override suspend fun setHighlightStyle(id: String, style: HighlightStyle, color: HighlightColor): String? {
        styleUpdates += Triple(id, style, color)
        if (styleFailuresRemaining > 0) {
            styleFailuresRemaining--
            return null
        }
        val snapshot = annotationsSnapshot ?: return null
        val index = snapshot.items.indexOfFirst { it.id == id }
        if (index < 0) return null
        val old = snapshot.items[index]
        if (old.style == style && old.color == color) return id
        val newId = "${old.id}-${++editSequence}"
        val items = snapshot.items.toMutableList()
        items[index] = old.copy(id = newId, style = style, color = color)
        updateAnnotations(snapshot.copy(items = items))
        return newId
    }

    override fun deleteAnnotation(id: String) {
        deletedAnnotations += id
        val snapshot = annotationsSnapshot ?: return
        updateAnnotations(snapshot.copy(items = snapshot.items.filterNot { it.id == id }))
    }

    override suspend fun toggleBookmark(page: Int?, confirmed: Boolean): BookmarkToggle {
        bookmarkRequests += page to confirmed
        val snapshot = annotationsSnapshot ?: return BookmarkToggle.NotReady
        val target = page ?: this.page.value?.page ?: return BookmarkToggle.NotReady
        val marks = snapshot.items.filter {
            it.kind == AnnotationKind.Bookmark && it.page == target
        }
        if (marks.isEmpty()) {
            val item = AnnotationItem(
                id = "bookmark-${++bookmarkSequence}",
                kind = AnnotationKind.Bookmark,
                style = HighlightStyle.Highlight,
                color = HighlightColor.Yellow,
                quotation = "opening words",
                note = null,
                chapter = "",
                created = "",
                page = target,
                lastPage = target,
                startPosition = "/bm/start",
                endPosition = "/bm/end",
            )
            val pages = (snapshot.bookmarkedPages + target).distinct().sorted()
            updateAnnotations(snapshot.copy(items = snapshot.items + item, bookmarkedPages = pages))
            return BookmarkToggle.Requested
        }
        if (!confirmed && marks.any { it.note != null }) return BookmarkToggle.ConfirmNote
        val ids = marks.map { it.id }.toSet()
        updateAnnotations(
            snapshot.copy(
                items = snapshot.items.filterNot { it.id in ids },
                bookmarkedPages = snapshot.bookmarkedPages.filterNot { it == target },
            ),
        )
        return BookmarkToggle.Removed
    }

    override suspend fun exportAnnotations(): Boolean {
        exportCalls += 1
        return exportResult
    }

    /** What [beginHighlightAdjust] answers; false simulates a highlight that can't be adjusted. */
    var beginAdjustResult = true
    /** What [saveHighlightAdjust] answers; false keeps the edit open. */
    var saveAdjustResult = true
    var restoreRemovedResult = true
    val adjustStarts = mutableListOf<String>()
    var adjustSaves = 0
    var adjustCancels = 0
    var restoreRemovedCalls = 0

    override suspend fun beginHighlightAdjust(id: String): Boolean {
        adjustStarts += id
        if (!beginAdjustResult) return false
        emit(ReaderEvent.HighlightAdjust(id))
        return true
    }

    override suspend fun saveHighlightAdjust(): Boolean {
        adjustSaves += 1
        if (!saveAdjustResult) return false
        emit(ReaderEvent.HighlightAdjust(null))
        showSelection(null)
        return true
    }

    override suspend fun cancelHighlightAdjust(): Boolean {
        adjustCancels += 1
        emit(ReaderEvent.HighlightAdjust(null))
        showSelection(null)
        return true
    }

    override suspend fun restoreRemovedBookmark(): Boolean {
        restoreRemovedCalls += 1
        return restoreRemovedResult
    }

    private fun defaultSelection(x: Int, y: Int): ReaderSelection {
        val page = page.value
        val rect = SelectionRect(x = (x - 40).coerceAtLeast(0), y = y.coerceAtLeast(0), width = 80, height = 24)
        return ReaderSelection(
            generation = layout.value?.generation ?: 1,
            page = page?.page ?: 0,
            text = "word",
            rects = listOf(rect),
            startVisible = true,
            endVisible = true,
            startRtl = false,
            endRtl = false,
            startPosition = "/p/1",
            endPosition = "/p/5",
            startPage = page?.page ?: 0,
            startHandle = SelectionHandleGeometry(
                anchorX = rect.x + 1,
                anchorY = rect.y + rect.height / 2,
                edgeX = rect.x,
                edgeY = rect.y,
                above = true,
                visible = true,
                rtl = false,
            ),
            endHandle = SelectionHandleGeometry(
                anchorX = rect.x + rect.width - 1,
                anchorY = rect.y + rect.height / 2,
                edgeX = rect.x + rect.width,
                edgeY = rect.y + rect.height,
                above = false,
                visible = true,
                rtl = false,
            ),
            canSave = true,
        )
    }

    fun pageAt(number: Int): ReaderPage? {
        val layout = layout.value ?: return null
        if (number !in 0 until layout.pages) return null
        val progress = number * 10_000 / layout.pages
        return ReaderPage(
            generation = layout.generation,
            revision = 0,
            page = number,
            part = 0,
            parts = 1,
            progress = progress,
            percent = progress / 100,
            label = "${number + 1} / ${layout.pages}",
            cueRects = sentences[number].orEmpty(),
        )
    }

    override fun continueToNotes() {
        notesContinued++
    }

    override fun startReread() {
        startRereads++
        startRereadAt += presented.size
    }

    /** What [undoFinish] answers; false when there is no finish to take back. */
    var finishUndoable = true

    override suspend fun undoFinish(): Boolean {
        finishUndos++
        if (finishUndoable) unseenFinish.value = null
        return finishUndoable
    }

    override suspend fun turn(forward: Boolean): Boolean {
        turnCalls += forward
        val failure = failNextTurn
        if (failure != null) {
            failNextTurn = null
            emit(failure)
            return true
        }
        page.value = neighbour(forward) ?: return false
        return true
    }

    override fun setDictionarySet(setId: String?) {
        dictionarySetCalls += setId
        dictionarySetId = setId
    }

    override suspend fun dictionarySet(): String? = dictionarySetId

    var languages: ReaderOnlineLanguages? = ReaderOnlineLanguages("en", "en", "en")

    override suspend fun onlineLanguages() = languages

    override fun setWikipediaLanguage(code: String) {
        languages = languages?.copy(wikipedia = code)
    }

    override fun setReadingDirection(direction: ReadingDirection) {
        directionCalls += direction
        val current = layout.value ?: return
        val rtl = when (direction) {
            ReadingDirection.Automatic -> current.autoRtl
            ReadingDirection.LeftToRight -> false
            ReadingDirection.RightToLeft -> true
        }
        if (current.direction != direction || current.rtl != rtl) {
            layout.value = current.copy(direction = direction, rtl = rtl)
        }
    }

    override fun setFixedView(view: FixedPageView) {
        fixedViewCalls += view
        val current = layout.value ?: return
        layout.value = current.copy(
            generation = current.generation + 1,
            fixedView = view,
            fixedCustomized = true,
            backgroundColor = if (view.invert) 0xFF000000 else 0xFFFFFFFF,
            textColor = if (view.invert) 0xFFFFFFFF else 0xFF000000,
        )
    }

    override fun resetFixedView() {
        resetFixedCalls += 1
        val current = layout.value ?: return
        layout.value = current.copy(
            generation = current.generation + 1,
            fixedView = FixedPageView(),
            fixedCustomized = false,
            backgroundColor = 0xFFFFFFFF,
            textColor = 0xFF000000,
        )
    }

    override suspend fun fixedViewport(): FixedViewport? = currentFixedViewport

    override fun setFixedPan(panX: Float, panY: Float) {
        fixedPanCalls += panX to panY
    }

    override fun setFixedZoomPan(fit: FixedFit, zoom: Int, panX: Float, panY: Float) {
        fixedViewCalls += FixedPageView(fit = fit, zoom = zoom)
        fixedPanCalls += panX to panY
    }

    override fun doubleTapFixed(tapX: Float, tapY: Float) {
        fixedDoubleTapCalls += tapX to tapY
    }

    override fun commitFixedPinch(fromX: Float, fromY: Float, toX: Float, toY: Float, factor: Float) {
        fixedPinchCalls += listOf(fromX, fromY, toX, toY, factor)
    }

    override fun moveFixedPlace(placeId: Long, page: Int, panX: Float, panY: Float, dx: Float, dy: Float) {
        movedPlaces += Triple(placeId, page, panY)
    }

    override fun pullPastEnd() {
        pullsPastEnd++
    }

    private inner class FakePixels(override val width: Int, override val height: Int) : LentPixels {
        init {
            pixelsLent += 1
        }

        override fun copyTo(bitmap: ImageBitmap, firstRow: Int) = Unit

        override fun close() {
            pixelsLent -= 1
        }
    }

    override suspend fun areaPixels(area: Long): LentPixels {
        areaRequests += area
        return FakePixels(400, 1600)
    }

    override suspend fun presentedPlace(area: Long, page: Int, panX: Float, panY: Float, settled: Boolean): Boolean {
        presentedPlaces += Triple(area, page, panY)
        presentedSettled += settled
        return true
    }

    override suspend fun setHideNotes(on: Boolean): ExclusionChange {
        hideNotesCalls += on
        return exclusionResult
    }

    override suspend fun setSectionLeftOut(position: String, level: Int, leftOut: Boolean): ExclusionChange {
        sectionLeftOutCalls += Triple(position, level, leftOut)
        return exclusionResult
    }

    override suspend fun neighbour(forward: Boolean): ReaderPage? {
        neighbourCalls += forward
        if (!keepsNeighbours) return null
        return beside(forward)
    }

    private fun beside(forward: Boolean) = page.value?.let { pageAt(it.page + if (forward) 1 else -1) }

    var keepsNeighbours = true
        private set

    override fun keepNeighbours(keep: Boolean) {
        val again = keep && !keepsNeighbours
        keepsNeighbours = keep
        if (again) listOf(true, false).mapNotNull(::beside).forEach { emit(ReaderEvent.NeighbourReady(it)) }
    }

    /** Pages whose pixels were handed over before: asked for again, they come with [drawnAgain]. */
    val pixelsGone = mutableSetOf<Int>()

    /** Page [number] was drawn again, as the page to show. */
    fun drawnAgain(number: Int) {
        pixelsGone -= number
        page.value = pageAt(number)?.copy(revision = 1)
    }

    override suspend fun pixels(page: ReaderPage): LentPixels? {
        pixelRequests += page
        return if (page.generation == layout.value?.generation && page.page !in pixelsGone) {
            FakePixels(1, 1)
        } else {
            null
        }
    }

    var cueLookup: ReaderEvent.CueLocated? = null
    var cueProgress: Int? = null
    var cuePosition: String? = null
    var narrationWanted = false

    override fun attachNarration() {
        narrationWanted = true
    }

    override fun locateCue(generation: Long, requestId: Long, cue: Int?, progress: Int?, position: String?) {
        cueLookup = ReaderEvent.CueLocated(generation, requestId, cue, null)
        cueProgress = progress
        cuePosition = position
    }
    override fun followCue(generation: Long, page: Int) {
        if (layout.value?.generation == generation) goToPage(page)
    }

    override fun goToPage(page: Int) {
        pageJumps += page
        pageAt(page)?.let { this.page.value = it }
    }

    override fun goToNumberedPage(page: Int) {
        numberedJumps += page
        pageAt(page - 1)?.let { this.page.value = it }
    }

    override fun goToProgress(progress: Int) {
        progressJumps += progress
        layout.value?.let { goToPage((progress * it.pages / 10_000).coerceAtMost(it.pages - 1)) }
    }

    override fun goToPosition(position: String) {
        positions += position
    }

    override fun jumpToPosition(position: String, why: ReaderJump) {
        positions += position
        jumps += position to why
    }

    override suspend fun returnHistory(): ReturnHistory = returnHistoryState

    override suspend fun clearReturnHistory(): Boolean {
        clearReturnCalls += 1
        if (returnHistoryState.places == 0) return false
        returnHistoryState = ReturnHistory()
        backAvailable = false
        emit(ReaderEvent.Back(canGoBack = false))
        return true
    }

    override fun presented(page: ReaderPage) {
        if (page.generation == layout.value?.generation) presented += page
    }

    override fun setCovered(covered: Boolean) {
        this.covered += covered
    }

    /** While set, [background] waits for it before answering, as the finish page's flush does. */
    var backgroundGate: CompletableDeferred<Unit>? = null

    var backgroundSaved = true

    override suspend fun background(): Boolean {
        backgroundGate?.await()
        inBackground = true
        return backgroundSaved
    }

    override fun foreground(appReturned: Boolean) {
        inBackground = false
    }

    var touches = 0
    val syncAnswers = mutableListOf<String>()

    override fun touched() {
        touches += 1
    }

    override suspend fun acceptSyncOffer(): Boolean {
        syncAnswers += "accept"
        return true
    }

    override suspend fun dismissSyncOffer(): Boolean {
        syncAnswers += "dismiss"
        return true
    }

    /** What [handoff] answers, and how it was asked. */
    var handoffOffer: ReaderHandoff? = null
    var beforeHandoff: suspend () -> Unit = {}
    val handoffAsks = mutableListOf<Boolean>()
    var handoffsAccepted = 0

    override suspend fun handoff(switching: Boolean): ReaderHandoff? {
        handoffAsks += switching
        beforeHandoff()
        return handoffOffer
    }

    override suspend fun acceptHandoff(): Boolean {
        if (handoffOffer == null) return false
        handoffOffer = null
        handoffsAccepted++
        return true
    }

    override fun settingsChanged() {
        settingsChanges += 1
    }

    /** Text settings previewed with [previewTypography], newest last; their ids count 1, 2, … */
    val previewCalls = mutableListOf<TypographySettings>()

    /** True when previews are unavailable, as on a fixed page or a book that can't lay out in part. */
    var previewUnavailable = false
    var endPreviewCalls = 0
    private var previewSequence = 0L

    override suspend fun previewTypography(typography: TypographySettings): Long? {
        previewCalls += typography
        if (previewUnavailable) return null
        previewSequence += 1
        return previewSequence
    }

    override fun endPreview() {
        endPreviewCalls += 1
    }

    override fun setAppDark(dark: Boolean) {
        appDarkChanges += dark
    }

    override fun resize(screen: ReaderScreen) {
        sizes += screen
    }

    override suspend fun close(): Boolean {
        finishClose()
        return true
    }

    override fun requestClose() = finishClose()

    private fun finishClose() {
        if (closed) return
        closed = true
        emit(ReaderEvent.Closed(saved = true))
        eventChannel.close()
        onEnded()
    }
}

data class HighlightSelectionCall(
    val style: HighlightStyle,
    val color: HighlightColor,
    val note: String?,
)

data class AddHighlightCall(
    val startPosition: String,
    val endPosition: String,
    val quotation: String,
    val startPage: Int,
    val style: HighlightStyle,
    val color: HighlightColor,
    val note: String?,
)
