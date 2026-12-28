package app.versoreader.shared.core

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import app.versoreader.shared.traced
import com.sun.jna.Pointer
import kotlin.coroutines.resume
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.yield
import uniffi.verso_mobile.BookmarkToggle as RustBookmarkToggle
import uniffi.verso_mobile.CueGeometry as RustCueGeometry
import uniffi.verso_mobile.ExclusionChange as RustExclusionChange
import uniffi.verso_mobile.FinishUndo as RustFinishUndo
import uniffi.verso_mobile.FixedArea as RustFixedArea
import uniffi.verso_mobile.FixedFit as RustFixedFit
import uniffi.verso_mobile.FixedViewport as RustFixedViewport
import uniffi.verso_mobile.HighlightColor as RustHighlightColor
import uniffi.verso_mobile.HighlightStyle as RustHighlightStyle
import uniffi.verso_mobile.LentPixels as RustLentPixels
import uniffi.verso_mobile.PagePixels as RustPagePixels
import uniffi.verso_mobile.ReaderChrome as RustReaderChrome
import uniffi.verso_mobile.ReaderContents as RustReaderContents
import uniffi.verso_mobile.ReaderEvent as RustReaderEvent
import uniffi.verso_mobile.ReaderFailure as RustReaderFailure
import uniffi.verso_mobile.ReaderJump as RustReaderJump
import uniffi.verso_mobile.ReaderLayout as RustReaderLayout
import uniffi.verso_mobile.ReaderPage as RustReaderPage
import uniffi.verso_mobile.ReaderPageText as RustReaderPageText
import uniffi.verso_mobile.ReaderPageWords as RustReaderPageWords
import uniffi.verso_mobile.ReaderScreen as RustReaderScreen
import uniffi.verso_mobile.ReaderSession as RustReaderSession
import uniffi.verso_mobile.ReaderHandoff as RustReaderHandoff
import uniffi.verso_mobile.ReaderSyncOffer as RustReaderSyncOffer
import uniffi.verso_mobile.ReadingDirection as RustReadingDirection
import uniffi.verso_mobile.ReturnHistory as RustReturnHistory
import uniffi.verso_mobile.SelectionAdjust as RustSelectionAdjust
import uniffi.verso_mobile.SelectionHandle as RustSelectionHandle
import uniffi.verso_mobile.SyncOfferForm as RustSyncOfferForm

/**
 * [ReaderSession] over the UniFFI object, which only the bridge dispatcher
 * touches. [onEnded] runs there once the Rust session is gone, and
 * [onChanged] when the book's file isn't the one that was listed.
 * [startDictionaries] runs there once, right before a text book's first page is
 * presented: presenting it prepares them for the book.
 */
internal class AndroidReaderSession(
    override val bookId: String,
    handle: RustReaderSession,
    private val dispatcher: BridgeDispatcher,
    private val onChanged: () -> Unit,
    private val startDictionaries: () -> Unit = {},
    private val onEnded: (AndroidReaderSession) -> Unit,
) : ReaderSession {
    private var handle: RustReaderSession? = handle

    /** The live session for another bridge object's call, on the dispatcher; null once it ended. */
    val rustSession: RustReaderSession? get() = handle
    private var dictionariesStarted = false
    private val layoutFlow = MutableStateFlow<ReaderLayout?>(null)
    private val contentsFlow = MutableStateFlow<ReaderContents?>(null)
    private val narrationFlow = MutableStateFlow<ReaderNarration?>(null)
    private val pageFlow = MutableStateFlow<ReaderPage?>(null)
    // Events carry no pixels, so a slow collector costs little.
    private val eventChannel = Channel<ReaderEvent>(Channel.UNLIMITED)
    private val unseenFinishFlow = MutableStateFlow<FinishUndo?>(null)
    private val flushes = Pending(false)
    private val handoffs = Pending<ReaderHandoff?>(null)
    private val ended = CompletableDeferred<Boolean>()

    override val noteLimit: Int by lazy { uniffi.verso_mobile.noteLimit().toInt() }
    override val layout: StateFlow<ReaderLayout?> = layoutFlow.asStateFlow()
    override val contents: StateFlow<ReaderContents?> = contentsFlow.asStateFlow()
    override val narration = narrationFlow.asStateFlow()
    override val page: StateFlow<ReaderPage?> = pageFlow.asStateFlow()
    override val events: Flow<ReaderEvent> = eventChannel.receiveAsFlow()
    override val unseenFinish: StateFlow<FinishUndo?> = unseenFinishFlow.asStateFlow()

    override suspend fun turn(forward: Boolean): Boolean = ask("turn", false) { it.turn(forward) }

    override fun continueToNotes() = run("continue_to_notes") { it.continueToNotes() }

    override fun startReread() = run("start_reread") { it.startReread() }

    override suspend fun undoFinish(): Boolean = ask("undo_finish", false) { session ->
        // A finish still on its way would otherwise show up after it was taken back.
        drain()
        session.undoFinish().also { undone -> if (undone) unseenFinishFlow.value = null }
    }

    override fun setReadingDirection(direction: ReadingDirection) =
        run("set_reading_direction") { it.setReadingDirection(direction.toRust()) }

    override fun setDictionarySet(setId: String?) =
        run("set_dictionary_set") { it.setDictionarySet(setId) }

    override suspend fun dictionarySet(): String? = ask("dictionary_set", null) { it.dictionarySet() }

    override suspend fun onlineLanguages(): ReaderOnlineLanguages? = ask("online_languages", null) { session ->
        session.onlineLanguages()?.let { ReaderOnlineLanguages(it.wikipedia, it.bookWikipedia, it.written) }
    }

    override fun setWikipediaLanguage(code: String) =
        run("set_wikipedia_language") { it.setWikipediaLanguage(code) }

    override fun setFixedView(view: FixedPageView) =
        run("set_fixed_view") { it.setFixedView(view.toRust()) }

    override fun resetFixedView() =
        run("reset_fixed_view") { it.resetFixedView() }

    override suspend fun fixedViewport(): FixedViewport? =
        ask("fixed_viewport", null) { it.fixedViewport()?.toModel() }

    override fun setFixedPan(panX: Float, panY: Float) =
        run("set_fixed_pan") { it.setFixedPan(panX, panY) }

    override fun setFixedZoomPan(fit: FixedFit, zoom: Int, panX: Float, panY: Float) =
        run("set_fixed_zoom_pan") {
            val rustFit = when (fit) {
                FixedFit.Page -> RustFixedFit.PAGE
                FixedFit.Width -> RustFixedFit.WIDTH
                FixedFit.Zoom -> RustFixedFit.ZOOM
            }
            it.setFixedZoomPan(rustFit, zoom.coerceAtLeast(0).toUInt(), panX, panY)
        }

    override fun doubleTapFixed(tapX: Float, tapY: Float) =
        run("double_tap_fixed") { it.doubleTapFixed(tapX, tapY) }

    override fun commitFixedPinch(fromX: Float, fromY: Float, toX: Float, toY: Float, factor: Float) =
        run("commit_fixed_pinch") { it.commitFixedPinch(fromX, fromY, toX, toY, factor) }

    override fun moveFixedPlace(placeId: Long, page: Int, panX: Float, panY: Float, dx: Float, dy: Float) =
        run("move_fixed_place") { it.moveFixedPlace(placeId.toULong(), page.toUInt(), panX, panY, dx, dy) }

    override fun pullPastEnd() =
        run("pull_past_end") { it.pullPastEnd() }

    override suspend fun areaPixels(area: Long): LentPixels? =
        lend("area_pixels") { it.areaPixels(area.toULong()) }

    override suspend fun presentedPlace(area: Long, page: Int, panX: Float, panY: Float, settled: Boolean): Boolean =
        ask("presented_place", false) { it.presentedPlace(area.toULong(), page.toUInt(), panX, panY, settled) }

    override fun trimMemory() = run("trim_memory") { it.trimMemory() }

    override fun keepNeighbours(keep: Boolean) = run("keep_neighbours") { it.keepNeighbours(keep) }

    override suspend fun setHideNotes(on: Boolean): ExclusionChange =
        ask("set_hide_notes", ExclusionChange.Unavailable) { it.setHideNotes(on).toModel() }

    override suspend fun setSectionLeftOut(position: String, level: Int, leftOut: Boolean): ExclusionChange =
        ask("set_section_left_out", ExclusionChange.Unavailable) {
            it.setSectionLeftOut(position, level.coerceAtLeast(0).toUInt(), leftOut).toModel()
        }

    override suspend fun neighbour(forward: Boolean): ReaderPage? =
        ask("neighbour", null) { it.neighbour(forward)?.toModel() }

    override suspend fun pixels(page: ReaderPage): LentPixels? {
        // Set on the dispatcher before the answer. Null alone says that Rust draws the page again.
        var failure: Throwable? = null
        val lent = lend("pixels", onFailed = { failure = it }) {
            traced("verso.picture.pixels") {
                it.pixels(page.generation.toULong(), page.page.toUInt(), page.part.toUInt())
            }
        }
        failure?.let { throw IllegalStateException("no pixels of page ${page.page}", it) }
        return lent
    }

    override fun attachNarration() = run("attach_narration") { it.attachNarration() }

    override fun locateCue(generation: Long, requestId: Long, cue: Int?, progress: Int?, position: String?) =
        run("locate_cue") {
            it.locateCue(generation.toULong(), requestId.toULong(), cue?.toUInt(), progress?.toUInt(), position)
        }

    override fun followCue(generation: Long, page: Int) =
        run("follow_cue") { it.followCue(generation.toULong(), page.toUInt()) }

    override fun goToPage(page: Int) = run("go_to_page") { it.goToPage(page.coerceAtLeast(0).toUInt()) }

    override fun goToNumberedPage(page: Int) =
        run("go_to_numbered_page") { it.goToNumberedPage(page.coerceAtLeast(1).toUInt()) }

    override fun goToProgress(progress: Int) =
        run("go_to_progress") { it.goToProgress(progress.coerceIn(0, 10_000).toUInt()) }

    override fun goToPosition(position: String) = run("go_to_position") { it.goToPosition(position) }

    override fun jumpToPosition(position: String, why: ReaderJump) =
        run("jump_to_position") { it.jumpToPosition(position, why.toRust()) }

    override suspend fun returnHistory(): ReturnHistory =
        ask("return_history", ReturnHistory()) { it.returnHistory().toModel() }

    override suspend fun clearReturnHistory(): Boolean =
        ask("clear_return_history", false) { it.clearReturnHistory() }

    override fun presented(page: ReaderPage) = run("presented") {
        // Only now, so that starting them doesn't hold up the opening. A lookup starts them too.
        if (!dictionariesStarted && layoutFlow.value?.fixed != true) {
            dictionariesStarted = true
            attempt("starting the dictionaries", Unit, startDictionaries)
        }
        it.presented(page.generation.toULong(), page.page.toUInt(), page.part.toUInt())
    }

    override fun setCovered(covered: Boolean) = run("set_covered") { it.setCovered(covered) }

    override fun foreground(appReturned: Boolean) = run("foreground") { it.foreground(appReturned) }

    override fun touched() = run("touched") { it.touched() }

    override suspend fun acceptSyncOffer(): Boolean = ask("accept_sync_offer", false) { it.acceptSyncOffer() }

    override suspend fun dismissSyncOffer(): Boolean = ask("dismiss_sync_offer", false) { it.dismissSyncOffer() }

    override suspend fun handoff(switching: Boolean): ReaderHandoff? =
        request("request_handoff", handoffs) { it.requestHandoff(switching) }

    override suspend fun acceptHandoff(): Boolean = ask("accept_handoff", false) { it.acceptHandoff() }

    override fun settingsChanged() = run("settings_changed") { it.settingsChanged() }

    override suspend fun previewTypography(typography: TypographySettings): Long? =
        ask("preview_typography", null) { it.previewTypography(typography.toRust())?.toLong() }

    override fun endPreview() = run("end_preview") { it.endPreview() }

    override fun setAppDark(dark: Boolean) = run("set_app_dark") { it.setAppDark(dark) }

    override fun resize(screen: ReaderScreen) = run("resize") { it.resize(screen.toRust()) }

    override suspend fun background(): Boolean = request("background", flushes) { it.background() }

    override suspend fun close(): Boolean {
        // Nothing posted: the app is closing, which saves the book itself.
        val posted = dispatcher.post { handle?.let { attempt("close_book", Unit) { it.closeBook() } } }
        return (posted || ended.isCompleted) && ended.await()
    }

    override fun requestClose() = run("close_book") { it.closeBook() }

    override fun startSelection(x: Int, y: Int) = run("start_selection") { it.startSelection(x, y) }

    override fun beginHandleDrag(handle: SelectionHandle) =
        run("begin_handle_drag") { it.beginHandleDrag(handle.toRust()) }

    override fun dragSelection(x: Int, y: Int) = run("drag_selection") { it.dragSelection(x, y) }

    override fun endHandleDrag() = run("end_handle_drag") { it.endHandleDrag() }

    override fun cancelSelectionDrag() = run("cancel_selection_drag") { it.cancelSelectionDrag() }

    override fun continueSelectionPage(forward: Boolean) =
        run("continue_selection_page") { it.continueSelectionPage(forward) }

    override fun adjustSelection(action: SelectionAdjust) =
        run("adjust_selection") { it.adjustSelection(action.toRust()) }

    override fun requestPageWords() = run("request_page_words") { it.requestPageWords() }

    override fun selectPageWord(index: Int) =
        run("select_page_word") { it.selectPageWord(index.coerceAtLeast(0).toUInt()) }

    override fun clearSelection() = run("clear_selection") { it.clearSelection() }

    override suspend fun highlightSelection(style: HighlightStyle, color: HighlightColor, note: String?): String? =
        ask("highlight_selection", null) { it.highlightSelection(style.toRust(), color.toRust(), note) }

    override suspend fun addHighlight(
        startPosition: String,
        endPosition: String,
        quotation: String,
        startPage: Int,
        style: HighlightStyle,
        color: HighlightColor,
        note: String?,
    ): String? = ask("add_highlight", null) {
        it.addHighlight(
            startPosition = startPosition,
            endPosition = endPosition,
            quotation = quotation,
            startPage = startPage.coerceAtLeast(0).toUInt(),
            style = style.toRust(),
            color = color.toRust(),
            note = note,
        )
    }

    override suspend fun tap(x: Int, y: Int): ReaderTap =
        ask("tap", ReaderTap.None) { it.tap(x, y).toModel() }

    override suspend fun goBack(): Boolean = ask("go_back", false) { it.goBack() }

    override suspend fun inspectImage(x: Int, y: Int): Boolean =
        ask("inspect_image_at", false) { it.inspectImageAt(x, y) }

    override fun search(query: String) = run("search") { it.search(query) }

    override fun clearSearch() = run("clear_search") { it.clearSearch() }

    override suspend fun goToSearchHit(searchId: Long, index: Int): Boolean =
        ask("go_to_search_hit", false) {
            it.goToSearchHit(searchId.coerceAtLeast(0).toULong(), index.coerceAtLeast(0).toUInt())
        }

    override suspend fun pageLabels(positions: List<String>): List<String?> =
        ask("page_labels", emptyList()) { it.pageLabels(positions) }

    override suspend fun setAnnotationNote(id: String, note: String?): String? =
        ask("set_annotation_note", null) { it.setAnnotationNote(id, note) }

    override suspend fun setHighlightStyle(id: String, style: HighlightStyle, color: HighlightColor): String? =
        ask("set_highlight_style", null) { it.setHighlightStyle(id, style.toRust(), color.toRust()) }

    override fun deleteAnnotation(id: String) = run("delete_annotation") { it.deleteAnnotation(id) }

    override suspend fun beginHighlightAdjust(id: String): Boolean =
        ask("begin_highlight_adjust", false) { it.beginHighlightAdjust(id) }

    override suspend fun saveHighlightAdjust(): Boolean =
        ask("save_highlight_adjust", false) { it.saveHighlightAdjust() }

    override suspend fun cancelHighlightAdjust(): Boolean =
        ask("cancel_highlight_adjust", false) { it.cancelHighlightAdjust() }

    override suspend fun restoreRemovedBookmark(): Boolean =
        ask("restore_removed_bookmark", false) { it.restoreRemovedBookmark() }

    override suspend fun toggleBookmark(page: Int?, confirmed: Boolean): BookmarkToggle =
        ask("toggle_bookmark", BookmarkToggle.NotReady) {
            it.toggleBookmark(page?.coerceAtLeast(0)?.toUInt(), confirmed).toModel()
        }

    override suspend fun exportAnnotations(): Boolean =
        ask("export_annotations", false) { it.exportAnnotations() }

    /** Publishes Rust's events; runs on the dispatcher for every wake of the reader. */
    fun drain() {
        val handle = handle ?: return
        val events = try {
            handle.drain()
        } catch (t: Throwable) {
            VersoLog.e("ReaderSession", "drain failed: $t")
            // A flush's or the close's answer may be among the lost ones, so nobody can wait
            // for it. This saves the book first, if Rust hasn't.
            emit(ReaderEvent.WorkerGone)
            end(saved = false)
            return
        }
        // One event that can't be shown mustn't keep the answers after it.
        for (event in events) attempt("event", Unit) { deliver(event) }
    }

    private fun deliver(event: RustReaderEvent) {
        when (event) {
            is RustReaderEvent.Layout -> layoutFlow.value = event.layout.toModel()
            is RustReaderEvent.Contents -> contentsFlow.value = event.contents.toModel()
            is RustReaderEvent.Page -> pageFlow.value = event.page.toModel()
            is RustReaderEvent.FixedViewport -> emit(ReaderEvent.FixedViewport(event.viewport.toModel()))
            is RustReaderEvent.FixedArea -> emit(ReaderEvent.FixedArea(event.area.toModel()))
            is RustReaderEvent.FixedViewStep ->
                emit(ReaderEvent.FixedViewStep(event.page.toInt(), event.view.toInt(), event.views.toInt()))
            is RustReaderEvent.Finished -> unseenFinishFlow.value = event.undo.toModel()
            is RustReaderEvent.EndReached -> {
                unseenFinishFlow.value = null
                emit(ReaderEvent.EndReached(event.notesFollow))
            }
            is RustReaderEvent.Preview ->
                emit(ReaderEvent.Preview(event.requestId.toLong(), event.pixels.toModel()))
            is RustReaderEvent.Chrome -> emit(ReaderEvent.Chrome(event.chrome.toModel()))
            is RustReaderEvent.Flushed -> flushes.answer(event.requestId, event.saved)
            is RustReaderEvent.Handoff -> handoffs.answer(event.requestId, event.offer?.toModel())
            is RustReaderEvent.NeighbourReady -> emit(ReaderEvent.NeighbourReady(event.page.toModel()))
            is RustReaderEvent.NarrationAvailable ->
                narrationFlow.value = ReaderNarration(cues = null, place = null, listened = event.listened)
            is RustReaderEvent.NarrationFailed -> narrationFlow.value = null
            is RustReaderEvent.PageCues -> emit(
                ReaderEvent.PageCues(event.generation.toLong(), event.page.toInt(), event.cueRects.map { it.toModel() }),
            )
            is RustReaderEvent.Narration -> narrationFlow.value = ReaderNarration(
                event.cues.map { ReaderCue(it.track.toInt(), it.beginMs.toLong(), it.endMs?.toLong()) },
                event.place?.let { AudioPoint(it.track.toInt(), it.positionMs.toLong()) },
                event.listened,
            )
            is RustReaderEvent.CueLocated -> emit(
                ReaderEvent.CueLocated(event.generation.toLong(), event.requestId.toLong(), event.cue?.toInt(), event.page?.toInt()),
            )
            is RustReaderEvent.PageTextReady -> emit(ReaderEvent.PageTextReady(event.text.toModel()))
            is RustReaderEvent.OpenFailed -> {
                if (event.reason == RustReaderFailure.LINKED_CHANGED) onChanged()
                emit(ReaderEvent.OpenFailed(event.reason.toModel(), event.detail))
            }
            is RustReaderEvent.Failed -> emit(ReaderEvent.Failed(event.detail))
            is RustReaderEvent.PageFailed -> emit(ReaderEvent.PageFailed(event.page.toInt(), event.detail))
            is RustReaderEvent.SaveFailed -> emit(ReaderEvent.SaveFailed(event.detail))
            RustReaderEvent.SaveRecovered -> emit(ReaderEvent.SaveRecovered)
            RustReaderEvent.WorkerGone -> emit(ReaderEvent.WorkerGone)
            is RustReaderEvent.Closed -> end(event.saved)
            is RustReaderEvent.Annotations -> emit(ReaderEvent.Annotations(event.annotations.toModel()))
            is RustReaderEvent.Selection -> emit(ReaderEvent.Selection(event.selection?.toModel()))
            is RustReaderEvent.HighlightAdjust -> emit(ReaderEvent.HighlightAdjust(event.id))
            is RustReaderEvent.PageWordsReady -> emit(ReaderEvent.PageWordsReady(event.words.toModel()))
            is RustReaderEvent.Search -> emit(ReaderEvent.Search(event.search.toModel()))
            is RustReaderEvent.SearchHit -> emit(ReaderEvent.SearchHit(event.hit.toModel()))
            is RustReaderEvent.Footnote -> emit(ReaderEvent.Footnote(event.footnote.toModel()))
            is RustReaderEvent.ExternalLink -> emit(ReaderEvent.ExternalLink(event.url))
            is RustReaderEvent.LinkJump -> emit(ReaderEvent.LinkJump(event.position))
            is RustReaderEvent.SyncOffer -> emit(ReaderEvent.SyncOffer(event.offer?.toModel()))
            is RustReaderEvent.Back -> emit(ReaderEvent.Back(event.canGoBack))
            is RustReaderEvent.Image -> emit(ReaderEvent.Image(event.image.toModel()))
            is RustReaderEvent.ImageFailed -> emit(ReaderEvent.ImageFailed(event.detail))
            is RustReaderEvent.AnnotationsLoadFailed ->
                emit(ReaderEvent.AnnotationsLoadFailed(event.detail))
            is RustReaderEvent.AnnotationsSaveFailed ->
                emit(ReaderEvent.AnnotationsSaveFailed(event.detail))
            is RustReaderEvent.BookmarkFailed -> emit(ReaderEvent.BookmarkFailed(event.detail))
            is RustReaderEvent.AnnotationsExported -> emit(ReaderEvent.AnnotationsExported(event.path))
            is RustReaderEvent.AnnotationsExportFailed ->
                emit(ReaderEvent.AnnotationsExportFailed(event.detail))
            // The UI has no state to refresh on a save commit; the snapshot carried it.
            RustReaderEvent.AnnotationsSaved -> Unit
        }
    }

    /**
     * Lets the Rust session go, on the dispatcher. One that isn't closed yet
     * saves first, and this waits for it.
     */
    fun end(saved: Boolean) {
        val handle = handle ?: return
        this.handle = null
        // After a panic, letting it go may panic too; whoever waits is still answered.
        attempt("letting go", Unit) { handle.close() }
        // A reset waiting for a flush must see that this session has already ended.
        attempt("ending session", Unit) { onEnded(this) }
        flushes.lose()
        handoffs.lose()
        emit(ReaderEvent.Closed(saved))
        eventChannel.close()
        ended.complete(saved)
    }

    private fun emit(event: ReaderEvent) {
        eventChannel.trySend(event)
    }

    /** Runs [block] on the dispatcher, whatever becomes of the caller. */
    private fun run(what: String, block: (RustReaderSession) -> Unit) {
        dispatcher.post { handle?.let { attempt(what, Unit) { block(it) } } }
    }

    /** Makes [call] on the dispatcher, whatever becomes of the caller, and waits for its event. */
    private suspend fun <T> request(what: String, pending: Pending<T>, call: (RustReaderSession) -> ULong): T {
        val answer = CompletableDeferred<T>()
        val posted = dispatcher.post {
            val request = handle?.let { attempt(what, null) { call(it) } }
            if (request == null) answer.complete(pending.lost) else pending.add(request, answer)
        }
        return if (posted) answer.await() else pending.lost
    }

    /** Asks for pixels, which are closed here when the caller was cancelled before it got them. */
    private suspend fun lend(
        what: String,
        onFailed: (Throwable) -> Unit = {},
        block: (RustReaderSession) -> RustLentPixels?,
    ): LentPixels? =
        ask<BridgeLentPixels?>(what, null, { it?.close() }) { session ->
            try {
                block(session)?.let(::lentPixels)
            } catch (e: Throwable) {
                onFailed(e)
                throw e
            }
        }

    /**
     * Asks the session on the dispatcher; [none] when it is gone or fails. [unclaimed] gets an answer
     * whose caller was cancelled, during the call or before it went on with it.
     */
    private suspend fun <T> ask(
        what: String,
        none: T,
        unclaimed: (T) -> Unit = {},
        block: (RustReaderSession) -> T,
    ): T =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (continuation.isActive) {
                    val answer = handle?.let { attempt(what, none) { block(it) } } ?: none
                    continuation.resume(answer) { _, late, _ -> attempt("$what, unclaimed", Unit) { unclaimed(late) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(none)
        }

    /** Catches everything, such as no memory for a page's pixels: the caller waits for an answer. */
    private fun <T> attempt(what: String, none: T, block: () -> T): T = try {
        block()
    } catch (e: Throwable) {
        VersoLog.e("ReaderSession", "$what failed: $e")
        none
    }
}

/**
 * Opens readers for callers that may be cancelled. Rust opens no reader before the last one is
 * closed, so one that nobody took is closed without waiting for it on the dispatcher, and the next
 * opening waits instead. [onAbandoned] runs on the dispatcher.
 */
internal class ReaderOpenings(
    private val dispatcher: BridgeDispatcher,
    private val onAbandoned: (AndroidReaderSession) -> Unit,
) {
    @Volatile
    private var abandoned: AndroidReaderSession? = null

    suspend fun open(openNow: () -> OpenReaderResult): OpenReaderResult {
        // An opening cancelled a moment ago may still run there: only then is its session known.
        dispatcher.call {}
        // Its session is abandoned on this caller's dispatcher, where its answer may wait in line;
        // a call answered before it suspended doesn't wait behind that.
        yield()
        abandoned?.close()
        return suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val result = openNow()
                continuation.resume(result) { _, _, _ ->
                    ((result as? OpenReaderResult.Opened)?.session as? AndroidReaderSession)?.let(::abandon)
                }
            }
            if (!posted && continuation.isActive) continuation.resume(OpenReaderResult.NotReady)
        }
    }

    /** Called when a session is gone. */
    fun ended(session: AndroidReaderSession) {
        if (abandoned === session) abandoned = null
    }

    private fun abandon(session: AndroidReaderSession) {
        abandoned = session
        dispatcher.post { onAbandoned(session) }
        session.requestClose()
    }
}

internal fun ReaderScreen.toRust() = RustReaderScreen(
    width = width.coerceAtLeast(0).toUInt(),
    height = height.coerceAtLeast(0).toUInt(),
    dpi = dpi.coerceAtLeast(0).toUInt(),
    headerOutside = headerOutside,
)

private fun ReaderJump.toRust() = when (this) {
    ReaderJump.Seek -> RustReaderJump.SEEK
    ReaderJump.Link -> RustReaderJump.LINK
    ReaderJump.Reference -> RustReaderJump.REFERENCE
    ReaderJump.Passage -> RustReaderJump.PASSAGE
    ReaderJump.Sync -> RustReaderJump.SYNC
}

private fun RustReaderHandoff.toModel() = ReaderHandoff(
    from = from,
    matched = matched.toModel(),
    chapter = chapter,
    progress = progress.toInt(),
    label = label,
    fromLabel = fromLabel,
)

private fun RustReaderSyncOffer.toModel() = ReaderSyncOffer(
    form = when (form) {
        RustSyncOfferForm.CARD -> SyncOfferForm.Card
        RustSyncOfferForm.PILL -> SyncOfferForm.Pill
        RustSyncOfferForm.MOVED -> SyncOfferForm.Moved
    },
    device = device,
    leftAt = leftAt.toLong(),
    progress = progress.toInt(),
    label = label,
    fromLabel = fromLabel,
)

private fun RustReturnHistory.toModel() = ReturnHistory(
    places = places.toInt(),
    page = page?.toInt(),
    label = label,
    turns = turns.toInt(),
)

private fun RustFixedViewport.toModel() = FixedViewport(
    generation = generation.toLong(),
    page = page.toInt(),
    baseScale = baseScale,
    scale = scale,
    pageWidth = pageWidth,
    pageHeight = pageHeight,
    travelX = travelX,
    travelY = travelY,
    panX = panX,
    panY = panY,
    cols = cols.toInt(),
    rows = rows.toInt(),
    viewIndex = viewIndex.toInt(),
    viewCount = viewCount.toInt(),
    zoom = zoom.toInt(),
    canFitWidth = canFitWidth,
    drawX = drawX,
    drawY = drawY,
    drawWidth = drawWidth,
    drawHeight = drawHeight,
    continuous = continuous,
    slotHeight = slotHeight,
    placeId = placeId.toLong(),
    zoomId = zoomId.toLong(),
)

private fun RustFixedArea.toModel() = FixedArea(
    id = id.toLong(),
    generation = generation.toLong(),
    zoomId = zoomId.toLong(),
    width = width.toInt(),
    height = height.toInt(),
    viewLeft = viewLeft,
    viewTop = viewTop,
    viewWidth = viewWidth,
    viewHeight = viewHeight,
    marginColor = marginColor.toLong(),
    gapColor = gapColor.toLong(),
    bookPages = bookPages.toInt(),
    pages = pages.map {
        FixedAreaPage(
            page = it.page.toInt(),
            top = it.top,
            slotHeight = it.slotHeight,
            width = it.width,
            height = it.height,
            travelX = it.travelX,
            drawnX = it.drawnX,
            drawnTop = it.drawnTop,
            drawnWidth = it.drawnWidth,
            drawnHeight = it.drawnHeight,
        )
    },
)

/** Wraps what Rust lent, or gives it back when even its size can't be read. */
private fun lentPixels(pixels: RustLentPixels) = try {
    BridgeLentPixels(pixels)
} catch (t: Throwable) {
    pixels.close()
    throw t
}

/**
 * Rust's own buffer, read in place: the only copy is the one into the bitmap. Rust lends no buffer
 * shorter than its width and height take, so rows inside them are always there to read.
 */
private class BridgeLentPixels(private val pixels: RustLentPixels) : LentPixels {
    override val width = pixels.width().toInt()
    override val height = pixels.height().toInt()

    override fun copyTo(bitmap: ImageBitmap, firstRow: Int) {
        val stride = width.toLong() * 4
        require(bitmap.width == width && firstRow >= 0 && bitmap.height <= height - firstRow)
        val rows = Pointer(pixels.address().toLong()).getByteBuffer(firstRow * stride, bitmap.height * stride)
        bitmap.asAndroidBitmap().copyPixelsFromBuffer(rows)
    }

    override fun close() = pixels.close()
}

private fun RustReaderLayout.toModel() = ReaderLayout(
    generation = generation.toLong(),
    title = title,
    authors = authors,
    pages = pages.toInt(),
    columns = columns.toInt(),
    fixed = fixed,
    fixedView = fixedView?.toModel(),
    fixedCustomized = fixedCustomized,
    rtl = rtl,
    direction = direction.toModel(),
    autoRtl = autoRtl,
    language = language,
    publisherFonts = publisherFonts,
    textColor = textColor.toLong(),
    backgroundColor = backgroundColor.toLong(),
    mainPages = mainPages.toInt(),
    numberedPages = numberedPages.toInt(),
)

private fun RustReaderChrome.toModel() = ReaderChrome(
    generation = generation.toLong(),
    title = title,
    authors = authors,
    chapter = chapter,
    page = page.toInt(),
    pages = pages.toInt(),
    pageLabel = pageLabel,
    pageTotalLabel = pageTotalLabel,
    chapterPage = chapterPage.toInt(),
    chapterPages = chapterPages.toInt(),
    pagesLeftChapter = pagesLeftChapter.toInt(),
    pagesLeftBook = pagesLeftBook.toInt(),
    chapterMinutes = chapterMinutes.toInt(),
    bookMinutes = bookMinutes.toInt(),
    percent = percent.toInt(),
    bookProgress = bookProgress.toInt(),
    chapterProgress = chapterProgress.toInt(),
    ticks = ticks.map { it.toInt() },
)

private fun RustReadingDirection.toModel(): ReadingDirection = when (this) {
    RustReadingDirection.AUTOMATIC -> ReadingDirection.Automatic
    RustReadingDirection.LEFT_TO_RIGHT -> ReadingDirection.LeftToRight
    RustReadingDirection.RIGHT_TO_LEFT -> ReadingDirection.RightToLeft
}

private fun ReadingDirection.toRust(): RustReadingDirection = when (this) {
    ReadingDirection.Automatic -> RustReadingDirection.AUTOMATIC
    ReadingDirection.LeftToRight -> RustReadingDirection.LEFT_TO_RIGHT
    ReadingDirection.RightToLeft -> RustReadingDirection.RIGHT_TO_LEFT
}

private fun RustReaderContents.toModel() = ReaderContents(
    generation = generation.toLong(),
    pending = pending,
    entries = entries.map {
        ContentsEntry(
            title = it.title,
            level = it.level.toInt(),
            page = it.page.toInt(),
            position = it.position,
            parent = it.parent?.toInt(),
            hasChildren = it.hasChildren,
            label = it.label,
            leftOut = it.leftOut,
            counted = it.counted,
        )
    },
    mainPages = mainPages.toInt(),
    hideNotes = hideNotes,
    hideNotesAvailable = hideNotesAvailable,
)

private fun RustReaderPage.toModel() = ReaderPage(
    generation = generation.toLong(),
    revision = revision.toLong(),
    page = page.toInt(),
    part = part.toInt(),
    parts = parts.toInt(),
    progress = progress.toInt(),
    percent = percent.toInt(),
    label = label,
    excluded = excluded,
    atEnd = atEnd,
    cueRects = cueRects?.map { it.toModel() },
)

private fun RustCueGeometry.toModel() = CueGeometry(
    cues.map { it.toInt() },
    rects.map { SelectionRect(it.x, it.y, it.width, it.height) },
    lines.map { line -> line?.let { CueLine(it.baseline, it.xHeight, it.underline) } },
    ends.map { CueEnds(it.left, it.right) },
    from.toInt(),
    to.toInt(),
)

internal fun RustFinishUndo.toModel() = FinishUndo(
    bookId = bookId,
    finishedAt = finishedAt.toLong(),
    rereadSince = rereadSince?.toLong(),
)

internal fun FinishUndo.toRust() = RustFinishUndo(
    bookId = bookId,
    finishedAt = finishedAt.toULong(),
    rereadSince = rereadSince?.toULong(),
)

private fun RustPagePixels.toModel() = PagePixels(width = width.toInt(), height = height.toInt(), rgba = rgba)

private fun RustReaderFailure.toModel() = when (this) {
    RustReaderFailure.DRM -> ReaderFailure.Drm
    RustReaderFailure.PASSWORD -> ReaderFailure.Password
    RustReaderFailure.MISSING -> ReaderFailure.Missing
    RustReaderFailure.DAMAGED -> ReaderFailure.Damaged
    RustReaderFailure.STATE_UNREADABLE -> ReaderFailure.StateUnreadable
    RustReaderFailure.ENGINE -> ReaderFailure.Engine
    RustReaderFailure.LINKED_MISSING -> ReaderFailure.LinkedMissing
    RustReaderFailure.LINKED_ACCESS -> ReaderFailure.LinkedAccess
    RustReaderFailure.LINKED_CHANGED -> ReaderFailure.LinkedChanged
    RustReaderFailure.LINKED_UNAVAILABLE -> ReaderFailure.LinkedUnavailable
    RustReaderFailure.LINKED_NO_SPACE -> ReaderFailure.LinkedNoSpace
    RustReaderFailure.AUDIOBOOK -> ReaderFailure.Audiobook
}

internal fun HighlightStyle.toRust() = when (this) {
    HighlightStyle.Highlight -> RustHighlightStyle.HIGHLIGHT
    HighlightStyle.Underline -> RustHighlightStyle.UNDERLINE
    HighlightStyle.Strikethrough -> RustHighlightStyle.STRIKETHROUGH
}

internal fun RustHighlightStyle.toModel() = when (this) {
    RustHighlightStyle.HIGHLIGHT -> HighlightStyle.Highlight
    RustHighlightStyle.UNDERLINE -> HighlightStyle.Underline
    RustHighlightStyle.STRIKETHROUGH -> HighlightStyle.Strikethrough
}

internal fun HighlightColor.toRust() = when (this) {
    HighlightColor.Yellow -> RustHighlightColor.YELLOW
    HighlightColor.Orange -> RustHighlightColor.ORANGE
    HighlightColor.Blue -> RustHighlightColor.BLUE
    HighlightColor.Pink -> RustHighlightColor.PINK
    HighlightColor.Green -> RustHighlightColor.GREEN
}

internal fun RustHighlightColor.toModel() = when (this) {
    RustHighlightColor.YELLOW -> HighlightColor.Yellow
    RustHighlightColor.ORANGE -> HighlightColor.Orange
    RustHighlightColor.BLUE -> HighlightColor.Blue
    RustHighlightColor.PINK -> HighlightColor.Pink
    RustHighlightColor.GREEN -> HighlightColor.Green
}

private fun RustExclusionChange.toModel(): ExclusionChange = when (this) {
    RustExclusionChange.CHANGED -> ExclusionChange.Changed
    RustExclusionChange.UNCHANGED -> ExclusionChange.Unchanged
    RustExclusionChange.REFUSED_LAST -> ExclusionChange.RefusedLast
    RustExclusionChange.UNAVAILABLE -> ExclusionChange.Unavailable
}

private fun RustBookmarkToggle.toModel() = when (this) {
    RustBookmarkToggle.REQUESTED -> BookmarkToggle.Requested
    RustBookmarkToggle.REMOVED -> BookmarkToggle.Removed
    RustBookmarkToggle.CONFIRM_NOTE -> BookmarkToggle.ConfirmNote
    RustBookmarkToggle.NOT_READY -> BookmarkToggle.NotReady
}

private fun SelectionHandle.toRust() = when (this) {
    SelectionHandle.Start -> RustSelectionHandle.START
    SelectionHandle.End -> RustSelectionHandle.END
}

private fun SelectionAdjust.toRust() = when (this) {
    SelectionAdjust.ExtendWord -> RustSelectionAdjust.EXTEND_WORD
    SelectionAdjust.ShortenWord -> RustSelectionAdjust.SHORTEN_WORD
    SelectionAdjust.SelectSentence -> RustSelectionAdjust.SELECT_SENTENCE
    SelectionAdjust.ShowStart -> RustSelectionAdjust.SHOW_START
    SelectionAdjust.ShowEnd -> RustSelectionAdjust.SHOW_END
    SelectionAdjust.ContinueNextPage -> RustSelectionAdjust.CONTINUE_NEXT_PAGE
}

private fun RustSelectionHandle.toModel() = when (this) {
    RustSelectionHandle.START -> SelectionHandle.Start
    RustSelectionHandle.END -> SelectionHandle.End
}

private fun uniffi.verso_mobile.SelectionRect.toModel() =
    SelectionRect(x = x, y = y, width = width, height = height)

private fun uniffi.verso_mobile.SelectionHandleGeometry.toModel() = SelectionHandleGeometry(
    anchorX = anchorX,
    anchorY = anchorY,
    edgeX = edgeX,
    edgeY = edgeY,
    above = above,
    visible = visible,
    rtl = rtl,
)

private fun uniffi.verso_mobile.SearchMatch.toModel() = SearchMatch(
    page = page.toInt(),
    chapter = chapter,
    before = before,
    matched = matched,
    after = after,
    startPosition = startPosition,
    endPosition = endPosition,
    label = label,
    excluded = excluded,
)

private fun uniffi.verso_mobile.SearchSnapshot.toModel() = SearchSnapshot(
    id = id.toLong(),
    generation = generation.toLong(),
    query = query,
    matches = matches.map { it.toModel() },
    searching = searching,
    done = done,
    limited = limited,
    searchedPages = searchedPages.toInt(),
    pages = pages.toInt(),
    error = error,
)

private fun uniffi.verso_mobile.SearchHitMark.toModel() = SearchHitMark(
    searchId = searchId.toLong(),
    index = index.toInt(),
    generation = generation.toLong(),
    page = page.toInt(),
    part = part.toInt(),
    rects = rects.map { it.toModel() },
    ofPage = ofPage,
)

private fun uniffi.verso_mobile.ReaderFootnote.toModel() = ReaderFootnote(
    label = label,
    paragraphs = paragraphs,
    targetPosition = targetPosition,
)

private fun uniffi.verso_mobile.ReaderImage.toModel() = ReaderImage(
    width = width.toInt(),
    height = height.toInt(),
    rgba = rgba,
)

private fun uniffi.verso_mobile.ReaderTap.toModel(): ReaderTap = when (this) {
    is uniffi.verso_mobile.ReaderTap.Highlight -> ReaderTap.Highlight(id)
    uniffi.verso_mobile.ReaderTap.Link -> ReaderTap.Link
    uniffi.verso_mobile.ReaderTap.None -> ReaderTap.None
}

private fun uniffi.verso_mobile.ReaderSelection.toModel() = ReaderSelection(
    generation = generation.toLong(),
    page = page.toInt(),
    text = text,
    rects = rects.map { it.toModel() },
    startVisible = startVisible,
    endVisible = endVisible,
    startRtl = startRtl,
    endRtl = endRtl,
    startPosition = startPosition,
    endPosition = endPosition,
    startPage = startPage.toInt(),
    endPage = endPage.toInt(),
    canShorten = canShorten,
    startHandle = startHandle.toModel(),
    endHandle = endHandle.toModel(),
    canSave = canSave,
)

private fun RustReaderPageWords.toModel() = ReaderPageWords(
    generation = generation.toLong(),
    page = page.toInt(),
    words = words,
)

private fun RustReaderPageText.toModel() = ReaderPageText(
    generation = generation.toLong(),
    page = page.toInt(),
    part = part.toInt(),
    rtl = rtl,
    text = text,
    hasImages = hasImages,
    fixed = fixed,
    truncated = truncated,
)

internal fun uniffi.verso_mobile.AnnotationKind.toModel(): AnnotationKind = when (this) {
    uniffi.verso_mobile.AnnotationKind.HIGHLIGHT -> AnnotationKind.Highlight
    uniffi.verso_mobile.AnnotationKind.BOOKMARK -> AnnotationKind.Bookmark
}

private fun uniffi.verso_mobile.AnnotationItem.toModel() = AnnotationItem(
    id = id,
    kind = kind.toModel(),
    style = style.toModel(),
    color = color.toModel(),
    quotation = quotation,
    note = note,
    chapter = chapter,
    created = created,
    page = page?.toInt(),
    lastPage = lastPage?.toInt(),
    pageLabel = pageLabel,
    lastPageLabel = lastPageLabel,
    startPosition = startPosition,
    endPosition = endPosition,
)

private fun uniffi.verso_mobile.AnnotationsSnapshot.toModel() = AnnotationsSnapshot(
    generation = generation.toLong(),
    ready = ready,
    resolving = resolving,
    items = items.map { it.toModel() },
    bookmarkedPages = bookmarkedPages.map { it.toInt() },
    canExport = canExport,
)
