package app.versoreader.shared.reader

import androidx.compose.ui.graphics.ImageBitmap
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.CompanionConsumer
import app.versoreader.shared.core.ContentsEntry
import app.versoreader.shared.core.DetailsConsumer
import app.versoreader.shared.core.ExclusionChange
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.FixedViewport
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightMark
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.LentPixels
import app.versoreader.shared.core.LookupError
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.LookupState
import app.versoreader.shared.core.NextBook
import app.versoreader.shared.core.OpenReaderResult
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.ReaderContents
import app.versoreader.shared.core.AudioPlayer
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderFailure
import app.versoreader.shared.core.ReaderFootnote
import app.versoreader.shared.core.ReaderHandoff
import app.versoreader.shared.core.ReaderImage
import app.versoreader.shared.core.ReaderJump
import app.versoreader.shared.core.ReaderLayout
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderPageText
import app.versoreader.shared.core.ReaderPageWords
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.ReaderTap
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.ReaderSyncOffer
import app.versoreader.shared.core.SyncOfferForm
import app.versoreader.shared.core.ReturnHistory
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.core.SearchSnapshot
import app.versoreader.shared.core.SelectionAdjust
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.Sharing
import app.versoreader.shared.core.StatsRead
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.TypographySettings
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.core.next
import app.versoreader.shared.settings.SettingIds
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.settings.withLineSpacing
import app.versoreader.shared.settings.withMargin
import app.versoreader.shared.settings.withBrightness
import app.versoreader.shared.settings.withCycledFooter
import app.versoreader.shared.settings.withFont
import app.versoreader.shared.settings.withFontSize
import app.versoreader.shared.settings.withReadingTheme
import kotlin.coroutines.cancellation.CancellationException
import kotlin.coroutines.coroutineContext
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.roundToLong
import kotlin.time.TimeSource
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A page with its decoded bitmap. */
data class ReaderPageImage(val page: ReaderPage, val bitmap: ImageBitmap?)

/**
 * The Text page's unsaved-settings image while a control is dragged, laid out
 * by the book thread. [requestId] matches it to the newest request: an older
 * image never replaces a newer one.
 */
data class ReaderTextPreview(val requestId: Long, val bitmap: ImageBitmap?)

/** A turn in progress: [from] and [to] slide across the page area. */
data class ReaderSlide(
    val id: Long,
    val from: ReaderPageImage,
    val to: ReaderPageImage,
    /** Page progression forward (the next page in the book). */
    val forward: Boolean,
    /** Where the animation starts, 0..1; a swipe seeds it with how far the finger moved. */
    val initialProgress: Float,
)

/** How often the place is saved while a Continuous book moves. */
internal const val SAVE_ON_THE_WAY_MS = 2_000L

/** How many page turns after a jump the Return button stays on the page (and Back returns). */
internal const val RETURN_ON_PAGE_TURNS = 5

/** Android's own time for the second tap. */
private const val DOUBLE_TAP_MS = 300L
/** How far beside a sentence a tap still counts as on it. Small, so taps in the margins turn at once. */
private const val CUE_SLACK_DP = 8

/** A short reader message: a failed page or layout, a failed save, or annotations. */
enum class ReaderMessage {
    PageFailed, Failed, SaveFailed, AnnotationsLoadFailed, AnnotationsSaveFailed,
    BookmarkFailed, BookmarkAdded, BookmarkRemoved, HighlightNotSaved, HighlightUpdated,
    HighlightNotAdjusted, NoteNotSaved, StyleNotSaved, ExportFailed,
    ImageFailed, ExternalLinkFailed, FixedViewStep, Copied,
    /** Mark unfinished took the finish back; the book is in Continue reading again. */
    FinishUndone,
}

/** What the action button on a reader notice does. */
sealed interface ReaderNoticeAction {
    /** Puts back the bookmarks the notice's removal took. */
    data object UndoBookmarkRemoval : ReaderNoticeAction

    /** Opens the note editor for the bookmark just added at [startPosition]; its page changes with the layout. */
    data class AddBookmarkNote(val startPosition: String) : ReaderNoticeAction
}

data class ReaderNotice(
    val id: Long,
    val message: ReaderMessage,
    val args: Map<String, String> = emptyMap(),
    /** An action the notice offers (Undo, Add note); null for a plain notice. */
    val action: ReaderNoticeAction? = null,
)

/** Why a change to what counts toward progress didn't take, shown in the Contents sheet. */
enum class ReaderExclusionError { RefusedLast, Unavailable }

/** A bottom sheet over the reader page. Annotations opens Contents on its highlights tab. */
enum class ReaderSheet {
    Contents, Annotations, GoTo, Settings, View, More, Direction, PageText,
    SelectText, HighlightPalette, Readaloud, ReadaloudSpeed, ReadaloudSleep,
}

/** A book footnote over its page, with the tapped marker point in page pixels. */
data class ReaderFootnoteUi(
    val footnote: ReaderFootnote,
    val markerX: Int,
    val markerY: Int,
)

/** The full-screen book picture viewer; pixels are absent while it opens or decodes. */
sealed interface ReaderImageViewer {
    data object Loading : ReaderImageViewer
    data class Shown(val bitmap: ImageBitmap?) : ReaderImageViewer
}

/** The reader went on from the end of the book and wants its finish screen. */
data class ReaderFinish(
    /** Pages left out of progress follow, for [ReaderViewModel.continueToNotes]. */
    val notesFollow: Boolean,
    /** The finished book's cover key from the library, when it is known. */
    val coverKey: String? = null,
    /** This read's figures and days once the stats answer came; null while loading or with none to show. */
    val read: ReaderFinishRead? = null,
    /** The stats request settled (answered or failed): the figures slot is no longer held open. */
    val readLoaded: Boolean = false,
    /** The next book to offer once the library answered; null while loading or when the request failed. */
    val next: NextBook? = null,
    /** The next-book request settled (answered or failed). */
    val nextLoaded: Boolean = false,
    /** Set for a book that was listened to: the page says so, with a square cover and no pages. */
    val listening: FinishedListening? = null,
)

/** What the finish page says of an audiobook. */
data class FinishedListening(
    /** The whole book; 0 when unknown. */
    val lengthMs: Long,
    /** It has bookmarks to look through. */
    val notes: Boolean = false,
)

/** What the finish page shows about one read, from its statistics answer. */
data class ReaderFinishRead(
    /** 1-based, oldest first; "Read N" is shown from the second read on. */
    val number: Int,
    /** This read's figures; null when it recorded no sessions. */
    val figures: ReaderFinishFigures?,
    /** The days it covers, oldest first: one day, or the first and last; empty when none are known. */
    val days: List<String>,
)

/** One read's figures, in the units the statistics screens show. */
data class ReaderFinishFigures(
    val minutes: Long,
    val daysRead: Int,
    val pages: Long,
    val averageMinutes: Long,
    /** Shown in place of the average for a readaloud that was also listened to. */
    val listeningMinutes: Long = 0,
)

/**
 * Derives what the finish page shows about [read]. Only what the read
 * recorded is kept: no time read means no figures, and days nobody recorded
 * are left out rather than shown as zero.
 */
internal fun finishRead(read: StatsRead): ReaderFinishRead {
    val last = read.finishDay ?: read.lastDay
    val days = when {
        read.firstDay == null -> listOfNotNull(last)
        last == null || last == read.firstDay -> listOf(read.firstDay)
        else -> listOf(read.firstDay, last)
    }
    // Under half a minute says nothing worth a row of zeros.
    val figures = if (read.sessions == 0 || read.totals.minutes == 0L) {
        null
    } else {
        ReaderFinishFigures(
            minutes = read.totals.minutes,
            daysRead = read.daysRead,
            pages = read.totals.pages,
            averageMinutes = (read.totals.secs.toDouble() / read.sessions / 60.0).roundToLong(),
            listeningMinutes = read.totals.listeningMinutes,
        )
    }
    return ReaderFinishRead(number = read.index, figures = figures, days = days)
}

/** Where the linked audiobook is, as the reader offers it. */
data class ReaderHandoffOffer(val place: ReaderHandoff, val form: SyncOfferForm)

data class ReaderUiState(
    /** The reader screen should cover the library. */
    val visible: Boolean = false,
    /** The latest layout; null until the book is laid out. */
    val layout: ReaderLayout? = null,
    /** Zoom/pan/stop geometry for the displayed fixed page. */
    val fixedViewport: FixedViewport? = null,
    /** In Continuous, the zoom of the area [ReaderViewModel.fixedPlace] shows instead of [page]'s bitmap. */
    val fixedZoom: Long? = null,
    /** Values for the phone's persistent header, footer and progress bar. */
    val chrome: ReaderChrome? = null,
    /** The page at rest; during a slide stays on the outgoing page until the slide finishes. */
    val page: ReaderPageImage? = null,
    /** Extractable text for the displayed page, fresh for `(generation, page, part)`. */
    val pageText: ReaderPageText? = null,
    /** Selectable words for the displayed page (for More → Select text). */
    val pageWords: ReaderPageWords? = null,
    val slide: ReaderSlide? = null,
    /**
     * The [ReaderNeighbours] were dropped when the app went out of sight, and wait for the page to be
     * drawn again. Part of the state so that coming back always draws, also where it changes nothing else.
     */
    val neighboursDropped: Boolean = false,
    val barsVisible: Boolean = false,
    val sheet: ReaderSheet? = null,
    /** The in-book search over the page: results or the slim bar; null when closed. */
    val search: ReaderSearchUi? = null,
    /** A link jump left a way back; Rust decides when the stack changes. */
    val canGoBack: Boolean = false,
    /** The open book's return history (places, newest page/label, turns since jumping). */
    val returnHistory: ReturnHistory = ReturnHistory(),
    /** Another device's newer position: offered on a card or a pill, or already moved to. */
    val syncOffer: ReaderSyncOffer? = null,
    /** The linked audiobook's place; never beside [syncOffer], which is answered first. */
    val handoff: ReaderHandoffOffer? = null,
    /** The linked audiobook's id, while it is there to switch to. */
    val audiobook: String? = null,
    /** A footnote over the page its marker is on. */
    val footnote: ReaderFootnoteUi? = null,
    /** The dictionary lookup card over the page. */
    val lookup: ReaderLookupUi? = null,
    /** An external link waiting for the reader to confirm opening it. */
    val externalLink: String? = null,
    /** A picture in the full-screen viewer. */
    val viewer: ReaderImageViewer? = null,
    /** Set by going forward from the end, until the reader moves on or [ReaderViewModel.closeFinish]. */
    val finish: ReaderFinish? = null,
    /** The bound book's latest table of contents. */
    val contents: ReaderContents? = null,
    /** Contents rows with children the sheet has unfolded; the sheet sets it when it opens. */
    val contentsExpanded: Set<Int> = emptySet(),
    /** Why the Contents sheet's last exclusion didn't take; null when it did or wasn't tried. */
    val exclusionError: ReaderExclusionError? = null,
    /** The saved phone settings; null until read. */
    val settings: PhoneSettings? = null,
    /** The registered book fonts, for the Aa sheet's typefaces. */
    val fonts: List<BookFont> = emptyList(),
    /** Whether the open reader is using dark mode's saved reading paper (dark or black). */
    val appDark: Boolean = false,
    /** The Text page's unsaved-settings image while a control is dragged; null otherwise. */
    val textPreview: ReaderTextPreview? = null,
    val failure: ReaderFailure? = null,
    val notice: ReaderNotice? = null,
) {
    /** The form of the place offered over the page, if any. */
    val offerForm: SyncOfferForm? get() = syncOffer?.form ?: handoff?.form
}

/**
 * One reader screen's state over the app-scoped [VersoCore.reader] session.
 * It opens and closes books, keeps at most the current page and its two
 * neighbours as bitmaps, serializes turns (a tap during a slide snaps it and
 * starts the next) and tells the session about a page only when it is settled
 * and visible.
 */
class ReaderViewModel(
    private val core: VersoCore,
    private val platform: PageDecoder,
    private val sharing: Sharing,
    private val linkOpener: LinkOpener = LinkOpener { false },
    private val settingsStore: SettingsStore = SettingsStore(core),
    private val audioPlayer: AudioPlayer? = null,
) : ViewModel() {
    val readaloud = ReadaloudController(viewModelScope, audioPlayer)
    private val _state = MutableStateFlow(ReaderUiState())
    val state: StateFlow<ReaderUiState> = _state.asStateFlow()

    /** The pages before and after [ReaderUiState.page], or during a slide its target. */
    val neighbours = ReaderNeighbours()

    private val _finishNotice = MutableStateFlow<FinishUndo?>(null)

    /**
     * A finish the closed book was left with before its finish screen was asked for, so that Home
     * can say it was marked and offer to take it back. Set once the finish is on disk.
     */
    val finishNotice: StateFlow<FinishUndo?> = _finishNotice.asStateFlow()

    /** Bumped by each finish load, so an older one never writes the page's state. */
    private var finishLoadToken = 0L
    private var finishReadJob: Job? = null
    /** The session left in the background for the finish page's flush; foregrounded when it closes. */
    private var finishBackgrounded: ReaderSession? = null

    /** The engine's ranges, steps and defaults, for the quick sheet's size stepper. */
    private val _limits = MutableStateFlow<TextSettingsLimits?>(null)
    val limits: StateFlow<TextSettingsLimits?> = _limits.asStateFlow()

    private val annotationController = ReaderAnnotationsController(
        sharing = sharing,
        scope = viewModelScope,
        onNoteEditorCovered = ::onNoteEditorCovered,
        onNotice = { message, action -> showNotice(message, action = action) },
        onWordSelected = { selection -> lookupSelected(selection) },
        onSelectionMoved = ::closeLookupCard,
        dragSlop = { SELECTION_DRAG_SLOP_DP * (latestScreen?.dpi ?: 160) / 160 },
        defaultMark = { settingsStore.settings.value?.highlight ?: HighlightMark() },
        onMarkPicked = { style, color ->
            viewModelScope.launch { settingsStore.edit { it.copy(highlight = HighlightMark(style, color)) } }
        },
    )

    private val wikipediaController = ReaderWikipediaController(core, viewModelScope) {
        platform.logDebug("Reader", it)
    }

    /** The lookup card's Wikipedia tab; null until it is first shown. */
    val wikipedia: StateFlow<WikipediaUi?> = wikipediaController.ui

    private val translationController = ReaderTranslationController(
        core,
        viewModelScope,
        settingsStore,
        shown = { _state.value.lookup?.tab == LookupTool.Translate },
    ) {
        platform.logDebug("Reader", it)
    }

    /** The lookup card's Translate tab; null until it is first shown. */
    val translation: StateFlow<TranslationUi?> = translationController.ui

    /** Selection, annotations and their menus over the page. */
    val annotations: StateFlow<ReaderAnnotationUi> = annotationController.ui

    private data class PageKey(val generation: Long, val page: Int, val part: Int)

    private data class CachedFrame(
        val frame: ReaderPageImage,
        val revision: Long,
        val copyNanos: Long,
        val decodeNanos: Long,
    )

    private data class TurnRequest(
        val forward: Boolean,
        val initialProgress: Float,
        val tapMark: TimeSource.Monotonic.ValueTimeMark,
    )

    private class SlideTiming(
        val tapMark: TimeSource.Monotonic.ValueTimeMark,
        val copyNanos: Long,
        val decodeNanos: Long,
        val page: ReaderPage,
    ) {
        var firstFrameNanos: Long? = null
    }

    private data class OpenRequest(
        val bookId: String,
        val screen: ReaderScreen,
        val start: String? = null,
        /** Read this finished book again from its beginning. */
        val reread: Boolean = false,
        /** Coming from its audiobook. */
        val switching: Boolean = false,
        /** Coming from its own player. */
        val alongAudio: Boolean = false,
    )

    /** What a finger does on the page, handled in order. */
    private sealed interface PageTouch
    private data class PagePress(val pageX: Int, val pageY: Int) : PageTouch
    private data class PageTap(val zoneX: Float, val zoneY: Float, val pageX: Int, val pageY: Int) : PageTouch
    private data object PagePressEnd : PageTouch

    private class PendingLongPress {
        var drag: Pair<Int, Int>? = null
        var ended = false
        var cancelled = false
    }

    /** A tap that may become a double tap. Without [waitingTapJob] it waits for the second press to end. */
    private var waitingTap: PageTap? = null
    private var waitingTapJob: Job? = null

    private var bound: ReaderSession? = null
    private val sessionJobs = mutableListOf<Job>()
    // Serialize opening and closing. A null request means Back, even during an open.
    private val openRequests = Channel<OpenRequest?>(Channel.CONFLATED)
    private var pendingOpen: OpenRequest? = null

    /** The book to restore if the process dies, including a still-pending open. */
    val requestedBookId: String?
        get() = if (_state.value.visible) pendingOpen?.bookId ?: bound?.bookId else null

    private var latestScreen: ReaderScreen? = null
    private var sessionOpenedScreen: ReaderScreen? = null
    private var latestAppDark: Boolean? = null
    private var sessionAppDark: Boolean? = null
    private var pendingAppDark: Boolean? = null
    private var leaving = false
    /** The book language the fonts were last listed for. */
    private var fontsLanguage: String? = null
    private var saveFailureReported = false
    private var noticeSequence = 0L
    /** Highest search snapshot id seen; older snapshots never come back. */
    private var highestSearchId = 0L
    /** The newest text-settings preview asked for. */
    private var newestPreview = 0L
    /** Previews up to this one are over; their images are ignored. */
    private var endedPreviews = 0L
    private var previewEnds = 0
    /** The layout a saved preview was tried on, while its image waits for the new layout's page. */
    private var heldPreviewGeneration: Long? = null
    /** The search id currently shown in [ReaderUiState.search], or null while awaiting a new one. */
    private var activeSearchId: Long? = null

    private val cache = LinkedHashMap<PageKey, CachedFrame>()
    private var neighbourPrev: ReaderPage? = null
    private var neighbourNext: ReaderPage? = null
    /** The way the last turn went: the neighbour there is copied first. */
    private var turnedForward = true
    private var prefetchToken = 0L
    /** Looks up the neighbours; then, once a page rests, copies one of them. */
    private var prefetchJob: Job? = null

    private var current: ReaderPageImage? = null
    private var slide: ReaderSlide? = null
    private var slideTiming: SlideTiming? = null
    private var slideSequence = 0L
    /** The generation and page a chapter step is going to, until its page arrives. */
    private var chapterStep: Pair<Long, Int>? = null
    private var presented: Pair<PageKey, Long>? = null
    private val fixedAreas = FixedAreaLoader(
        viewModelScope,
        platform,
        show = { area, bitmap ->
            fixedPlace.show(area, bitmap).also { shown ->
                if (shown) _state.update { if (it.fixedZoom == area.zoomId) it else it.copy(fixedZoom = area.zoomId) }
            }
        },
        onFailed = { showNotice(ReaderMessage.PageFailed) },
    )
    /** The place of a Continuous book. */
    val fixedPlace: ContinuousPlace = ContinuousPlace(object : ContinuousPlaceListener {
        override fun moved(place: FixedPlaceImage, placeId: Long, dx: Float, dy: Float) {
            if (leaving) return
            bound?.moveFixedPlace(placeId, place.page, place.panX, place.panY, dx, dy)
            saveOnTheWay()
        }

        override fun rested() {
            if (shownPlace == fixedPlace.shown) shownPlace?.let { presentPlace(it, settled = true) }
        }

        override fun pulledPastEnd() {
            bound?.pullPastEnd()
        }
    })
    /** What the screen drew last of it, and the last of those with nothing left to draw. */
    private var shownPlace: FixedPlaceImage? = null
    private var drawnPlace: FixedPlaceImage? = null
    private var savingOnTheWay: Job? = null
    /** The last page presented by such a place. */
    private var shownPlacePage: PageKey? = null

    private val pendingTurns = ArrayDeque<TurnRequest>()
    private var turnJob: Job? = null
    private var turnWaiter: CompletableDeferred<Unit>? = null
    private var turnWaiterBefore: PageKey? = null
    private var activeTurn: TurnRequest? = null

    private val pageTouches = Channel<PageTouch>(Channel.UNLIMITED)
    private var pendingLongPress: PendingLongPress? = null
    private var pendingLinkTap: Pair<Int, Int>? = null
    private var covered = false
    private var noteEditorCovered = false
    private var appScreenCovered = false
    private var viewerToken = 0L

    /** The page (generation and number) the words for Select text were last asked for. */
    private var pageWordsFor: Pair<Long, Int>? = null
    private val retiredViewerImages = mutableListOf<ImageBitmap>()

    /** Bumped by each lookup and by closing the card, so an answer for an older one is ignored. */
    private var lookupToken = 0L
    private var lookupJob: Job? = null
    /** The core's request id of the lookup on the card; null while the call is going out. */
    private var lookupId: Long? = null
    /** A result that arrived before the core said which request it started. */
    private var earlyLookup: LookupResult? = null
    /** The Dictionaries page was opened from the card. */
    private var managingDictionaries = false

    private var returnHistoryToken = 0L

    private var handoffJob: Job? = null
    /** How to ask for the audiobook's place: being asked, offered, or put off by another device's place. */
    private var handoffAsk: Boolean? = null
    /** Nothing was touched since the book opened or another offer was answered, so a card may ask. */
    private var untouched = true
    /** The page presented last; going on from it answers the offer. */
    private var handoffPage: PageKey? = null

    init {
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            for (request in openRequests) {
                if (request == null) {
                    core.reader.value?.let { closeSession(it) }
                } else if (pendingOpen === request) {
                    handleOpen(request)
                    if (pendingOpen === request) pendingOpen = null
                }
            }
        }
        if (audioPlayer != null) followPlayer(audioPlayer)
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            for (touch in pageTouches) {
                if (bound == null) continue
                when (touch) {
                    is PagePress -> holdWaitingTap(touch)
                    is PageTap -> processTap(touch)
                    PagePressEnd -> releaseWaitingTap()
                }
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            // Adopt an existing session once. Later opens publish to core.reader
            // before openReader returns, even when Back has already cancelled them.
            core.reader.value?.let { bindSession(it) }
            core.reader.collect { session ->
                if (session == null && bound != null) {
                    teardownSession()
                    if (pendingOpen == null) _state.update { it.copy(visible = false) }
                }
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            platform.memoryLow.collect {
                fixedAreas.trim()
                bound?.trimMemory()
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            platform.hidden.collect { hidden -> if (hidden) dropNeighbours() }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            settingsStore.settings.collect { loaded ->
                readaloud.doubleTapEnabled = loaded?.readaloudDoubleTap == true
                _state.update { if (it.settings == loaded) it else it.copy(settings = loaded) }
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            settingsStore.fonts.collect { fonts -> _state.update { it.copy(fonts = fonts) } }
        }
        var seenSaves = settingsStore.saves.value
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            settingsStore.saves.collect { version ->
                if (version != seenSaves) {
                    seenSaves = version
                    bound?.settingsChanged()
                }
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            combine(
                annotationController.ui.map { it.selection != null || it.noteEditor != null },
                _state.map { it.search != null },
            ) { annBlocked, searchBlocked -> annBlocked || searchBlocked }
                .distinctUntilChanged()
                .collect { blocked ->
                    if (!blocked) flushPendingAppDark()
                }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) { settingsStore.load() }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) { _limits.value = core.settings.textLimits() }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.dictionaries.lookupResults.collect(::onLookupResult)
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            var wasSignedIn = core.storyteller.setup.value?.signedIn == true
            core.storyteller.setup.map { it?.signedIn == true }.distinctUntilChanged().collect { signedIn ->
                if (wasSignedIn && !signedIn && _state.value.syncOffer?.device == "Storyteller") {
                    bound?.let { onSyncOffer(it, null) } ?: _state.update { it.copy(syncOffer = null) }
                }
                wasSignedIn = signedIn
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            var seen = core.stats.changes.value.resets
            core.stats.changes.collect { change ->
                if (change.resets == seen) return@collect
                // If several resets coalesced, any could have affected this book.
                if (change.resets > seen + 1 || change.lastBook == null || change.lastBook == bound?.bookId) {
                    refreshFinishRead()
                }
                seen = change.resets
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            // A dictionary that finished downloading or was turned on may have the word.
            core.dictionaries.packs.map { packs -> packs?.dictionaries?.map { it.id to it.enabled } }
                .distinctUntilChanged()
                .drop(1)
                .collect {
                    val result = _state.value.lookup?.result ?: return@collect
                    if (!managingDictionaries && result.state != LookupState.Found) runLookup()
                }
        }
    }

    /** Activity recreation keeps the live session. Only a fresh model needs the saved request. */
    fun restore(bookId: String?, screen: ReaderScreen, appDark: Boolean = latestAppDark ?: false) {
        if (bookId != null && requestedBookId == null) open(bookId, screen, appDark)
    }

    /** Opens [bookId], closing a different open book first. */
    fun open(
        bookId: String,
        screen: ReaderScreen,
        appDark: Boolean = latestAppDark ?: false,
        /** A saved passage's start position: the book lands there, not at its saved place. */
        startPosition: String? = null,
        /**
         * Read this finished book again from its beginning: the reader opens
         * (or goes back) to the first page, and the re-read is recorded once
         * that page reaches the screen.
         */
        reread: Boolean = false,
        /** The reader comes from the book's audiobook, whose place is offered also when it is behind. */
        switching: Boolean = false,
        /** The reader comes from the readaloud's own player: it opens at the sentence there. */
        alongAudio: Boolean = false,
    ) {
        latestScreen = screen
        latestAppDark = appDark
        untouched = true
        if (_finishNotice.value?.bookId == bookId) _finishNotice.value = null
        // Another book takes the finished one's place, and a re-read leaves the
        // finish page behind; either way the finish page closes with it.
        if (_state.value.finish != null && (reread || switching || bound?.bookId != bookId)) closeFinish()
        val request =
            OpenRequest(bookId, screen, startPosition?.takeIf { it.isNotEmpty() }, reread, switching, alongAudio)
        pendingOpen = request
        if (bound != null && bound?.bookId != bookId) {
            leavePlace()
            teardownSession()
        }
        _state.update { it.copy(visible = true, failure = null, appDark = sessionAppDark ?: appDark) }
        openRequests.trySend(request)
    }

    /** Passes the app's light or dark (including black) mode without saving settings. */
    fun setAppDark(dark: Boolean) {
        latestAppDark = dark
        val session = bound ?: run {
            _state.update { if (it.appDark == dark) it else it.copy(appDark = dark) }
            return
        }
        if (sessionAppDark == dark) {
            pendingAppDark = null
            return
        }
        if (themeChangeBlocked()) {
            pendingAppDark = dark
            return
        }
        applyAppDark(session, dark)
    }

    private fun themeChangeBlocked(): Boolean {
        val annotations = annotationController.ui.value
        return annotations.selection != null || annotations.noteEditor != null || _state.value.search != null
    }

    private fun applyAppDark(session: ReaderSession, dark: Boolean) {
        pendingAppDark = null
        sessionAppDark = dark
        _state.update { if (it.appDark == dark) it else it.copy(appDark = dark) }
        session.setAppDark(dark)
    }

    private fun flushPendingAppDark() {
        val dark = pendingAppDark ?: return
        val session = bound ?: return
        if (themeChangeBlocked()) return
        if (sessionAppDark == dark) {
            pendingAppDark = null
            return
        }
        applyAppDark(session, dark)
    }

    private suspend fun handleOpen(request: OpenRequest) {
        val existing = core.reader.value
        if (existing != null && existing.bookId == request.bookId && !leaving) {
            if (request.start != null || request.reread) dismissHandoff()
            request.start?.let { existing.jumpToPosition(it, ReaderJump.Passage) }
            // Before binding: no page of this open is presented until then.
            if (request.reread) existing.startReread()
            bindSession(existing, browsing = request.start != null || request.reread)
            if (request.alongAudio) readaloud.syncToAudio()
            if (request.switching) askHandoff(existing, switching = true)
            return
        }
        if (existing != null) {
            closeSession(existing)
        }
        var attempts = 0
        while (pendingOpen === request) {
            val screen = latestScreen ?: request.screen
            val appDark = latestAppDark ?: false
            val result = core.openReader(request.bookId, screen, appDark)
            // The next queued request will close or reuse any superseded session.
            if (pendingOpen !== request) return
            when (result) {
                is OpenReaderResult.Opened -> {
                    // Before binding: a jump asked for before the first page
                    // wins, so the passage's page is the one announced, and a
                    // re-read is armed before any page of it can be presented.
                    request.start?.let { result.session.jumpToPosition(it, ReaderJump.Passage) }
                    if (request.reread) result.session.startReread()
                    bindSession(result.session, screen, appDark, browsing = request.start != null || request.reread)
                    if (request.alongAudio) readaloud.syncToAudio()
                    // Who chose a place to open doesn't look for another.
                    if (request.start == null && !request.reread) askHandoff(result.session, request.switching)
                    return
                }
                is OpenReaderResult.AlreadyOpen -> {
                    val open = core.reader.value
                    if (open != null && open.bookId == request.bookId) {
                        bindSession(open)
                        return
                    }
                    if (open != null && attempts++ < 2) {
                        closeSession(open)
                        continue
                    }
                    failOpen(ReaderFailure.Engine, "already open: ${result.bookId}")
                    return
                }
                OpenReaderResult.NotReady -> {
                    failOpen(ReaderFailure.Engine, "library not ready")
                    return
                }
                OpenReaderResult.UnknownBook -> {
                    failOpen(ReaderFailure.Missing, "unknown book ${request.bookId}")
                    return
                }
                is OpenReaderResult.Failed -> {
                    failOpen(ReaderFailure.Engine, result.detail)
                    return
                }
            }
        }
    }

    private suspend fun closeSession(session: ReaderSession) {
        try {
            session.close()
        } catch (e: CancellationException) {
            session.requestClose()
            throw e
        }
        session.unseenFinish.value?.let { _finishNotice.value = it }
        if (bound === session) teardownSession()
    }

    private fun failOpen(reason: ReaderFailure, detail: String) {
        platform.logDebug("Reader", "open failed: $reason ($detail)")
        pendingTurns.clear()
        turnJob?.cancel()
        turnJob = null
        pendingLinkTap = null
        pendingLongPress = null
        covered = false
        noteEditorCovered = false
        viewerToken++
        resetLookup()
        returnHistoryToken++
        releaseViewer(_state.value.viewer)
        _state.update {
            it.copy(
                visible = false,
                failure = reason,
                barsVisible = false,
                sheet = null,
                search = null,
                contents = null,
                canGoBack = false,
                returnHistory = ReturnHistory(),
                footnote = null,
                lookup = null,
                externalLink = null,
                viewer = null,
            )
        }
    }

    /** The book is closing for good or for a switch; the app leaves the reader. */
    fun leave() {
        pendingOpen = null
        leavePlace()
        leaving = true
        teardownSession()
        _state.update { it.copy(visible = false) }
        openRequests.trySend(null)
    }

    /** The page area changed size (rotation, split screen), even while a book is still opening. */
    fun resize(screen: ReaderScreen) {
        latestScreen = screen
        bound?.let(::resizeBoundToLatest)
    }

    /**
     * A tap across the page area at [zoneX] and [zoneY] fractions from its
     * left and top edges. Taps are decided in order: an open selection, menu
     * or popup closes; a highlight opens its menu; a link is followed;
     * otherwise the tap zones turn (book direction and tap layout separate)
     * and the middle toggles bars. Deciding a tap reads only memory in Rust,
     * so plain text still turns at once, and queued taps keep their order.
     */
    fun onTap(zoneX: Float, zoneY: Float, pageX: Int, pageY: Int) {
        if (leaving || bound == null) return
        pageTouches.trySend(PageTap(zoneX, zoneY, pageX, pageY))
    }

    /** A finger came down on the page. [onPressEnd] follows, after [onTap] if it was a tap. */
    fun onPress(pageX: Int, pageY: Int) {
        pageTouches.trySend(PagePress(pageX, pageY))
    }

    fun onPressEnd() {
        pageTouches.trySend(PagePressEnd)
    }

    private suspend fun processTap(tap: PageTap) {
        val session = bound ?: return
        if (leaving) return
        if (closeOpenOverlay()) return
        val decision = try {
            session.tap(tap.pageX, tap.pageY)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            platform.logDebug("Reader", "tap decision failed: $e")
            ReaderTap.None
        }
        if (bound !== session || leaving) return
        // A faster tap, menu or popup may have appeared while Rust answered.
        if (closeOpenOverlay()) return
        // Near a waiting tap, the link or highlight is all the pair does.
        if (decision != ReaderTap.None && waitingTap?.let { nearTap(it, tap.pageX, tap.pageY) } == true) {
            dropWaitingTap()
        }
        when (decision) {
            is ReaderTap.Highlight -> annotationController.openHighlightMenu(decision.id, tap.pageX, tap.pageY)
            ReaderTap.Link -> pendingLinkTap = tap.pageX to tap.pageY
            ReaderTap.None -> tapPage(tap)
        }
    }

    /**
     * Only taps on narrated text wait for a second tap when double-tap to play is enabled.
     * All other taps act immediately.
     */
    private fun tapPage(tap: PageTap) {
        val first = waitingTap
        dropWaitingTap()
        val listens = readaloud.doubleTapEnabled && pageIsBare(_state.value, annotationController.ui.value)
        val cue = if (listens && !inBookmarkCorner(tap.zoneX, tap.zoneY)) cueNear(tap) else null
        if (first != null) {
            // The second tap may miss the text that the first one hit.
            val played = if (listens && nearTap(first, tap.pageX, tap.pageY)) cue ?: cueNear(first) else null
            if (played != null) return readaloud.playCue(played)
            performTap(first.zoneX, first.zoneY)
        }
        if (cue == null || first != null) return performTap(tap.zoneX, tap.zoneY)
        waitingTap = tap
        waitingTapJob = viewModelScope.launch {
            delay(DOUBLE_TAP_MS)
            performWaitingTap()
        }
    }

    private fun performWaitingTap() {
        val tap = waitingTap ?: return
        waitingTap = null
        waitingTapJob = null
        // Something may have opened over the page meanwhile.
        if (pageIsBare(_state.value, annotationController.ui.value)) performTap(tap.zoneX, tap.zoneY)
    }

    /** A second press in time counts however long it takes to lift, so the first tap waits for its end. */
    private fun holdWaitingTap(press: PagePress) {
        val first = waitingTap ?: return
        if (!nearTap(first, press.pageX, press.pageY)) return
        waitingTapJob?.cancel()
        waitingTapJob = null
    }

    /** The second press ended as something other than a tap that played. */
    private fun releaseWaitingTap() {
        if (waitingTapJob == null) performWaitingTap()
    }

    private fun nearTap(first: PageTap, pageX: Int, pageY: Int): Boolean {
        val near = dpToPx(48)
        return abs(first.pageX - pageX) <= near && abs(first.pageY - pageY) <= near
    }

    private fun cueNear(tap: PageTap): Int? = readaloud.cueAt(tap.pageX, tap.pageY, dpToPx(CUE_SLACK_DP))

    private fun dpToPx(dp: Int): Int = dp * (latestScreen?.dpi ?: 160) / 160

    private fun dropWaitingTap() {
        waitingTap = null
        waitingTapJob?.cancel()
        waitingTapJob = null
    }

    /** Narration from the selected text on. */
    fun playSelection() {
        val start = annotationController.ui.value.selection?.startPosition ?: return
        dismissLookup()
        annotationController.dismissSelection()
        readaloud.playFromHere(start)
    }

    /** Closes whatever covers the page, first in the tap order; false when bare. */
    private fun closeOpenOverlay(): Boolean {
        val current = annotationController.ui.value
        if (current.noteEditor != null) return true
        if (_state.value.lookup != null) {
            dismissLookup()
            return true
        }
        if (current.selection != null || current.selectionMenu) {
            annotationController.dismissSelection()
            return true
        }
        if (current.highlightMenu != null) {
            annotationController.closeHighlightMenu()
            return true
        }
        val state = _state.value
        if (state.lookup != null) {
            dismissLookup()
            return true
        }
        if (state.footnote != null) {
            dismissFootnote()
            return true
        }
        if (state.externalLink != null) {
            dismissExternalLink()
            return true
        }
        if (state.viewer != null) return true
        return false
    }

    private fun performTap(zoneX: Float, zoneY: Float) {
        // A tap while a search hit is open closes its slim bar; it never turns.
        if (_state.value.search?.view == ReaderSearchView.Bar) {
            closeSearch()
            return
        }
        if (inBookmarkCorner(zoneX, zoneY)) {
            toggleBookmark()
            return
        }
        when (footerTarget(zoneX, zoneY, hold = false)) {
            FooterTarget.Left -> return cycleFooter(left = true)
            FooterTarget.Right -> return cycleFooter(left = false)
            FooterTarget.Bar -> return showControls()
            null -> Unit
        }
        val layout = _state.value.layout
        val tapZone = _state.value.settings?.tapZones ?: TapZone.Standard
        when (readerTapAction(zoneX, zoneY, layout?.rtl == true, tapZone)) {
            ReaderTapAction.Back -> turn(forward = false)
            ReaderTapAction.Forward -> turn(forward = true)
            ReaderTapAction.Menu -> toggleBars()
        }
    }

    /** The footer part under page fractions [zoneX], [zoneY], when the footer shows. */
    internal fun footerTarget(zoneX: Float, zoneY: Float, hold: Boolean): FooterTarget? {
        val state = _state.value
        val settings = state.settings ?: return null
        val layout = state.layout ?: return null
        val screen = latestScreen ?: return null
        if (screen.dpi <= 0 || !pageIsBare(state, annotationController.ui.value)) return null
        return footerTargetAt(settings, layout.fixed, screen.height * 160f / screen.dpi, zoneX, zoneY, hold)
    }

    /** The footer field a long press at page pixel ([x], [y]) holds; null leaves the press to the page. */
    internal fun footerHoldTarget(x: Int, y: Int): FooterTarget? {
        val screen = latestScreen ?: return null
        if (screen.width <= 0 || screen.height <= 0) return null
        return footerTarget(x.toFloat() / screen.width, y.toFloat() / screen.height, hold = true)
    }

    /** Whether a long press at page pixel row [y] holds the header, in the page or above it. */
    internal fun headerHeld(y: Int): Boolean {
        val state = _state.value
        val settings = state.settings ?: return false
        val layout = state.layout ?: return false
        val screen = latestScreen ?: return false
        if (screen.dpi <= 0 || !pageIsBare(state, annotationController.ui.value)) return false
        return headerHeldAt(settings, layout.fixed, screen.headerOutside, y * 160f / screen.dpi)
    }

    /** Whether a tap at page fractions [zoneX], [zoneY] falls in the top-right 48dp bookmark corner. */
    private fun inBookmarkCorner(zoneX: Float, zoneY: Float): Boolean {
        if (_state.value.settings?.bookmarkCorner == false) return false
        val screen = latestScreen ?: return false
        if (screen.width <= 0 || screen.height <= 0) return false
        val corner = 48f * screen.dpi / 160f
        return (1f - zoneX) * screen.width <= corner && zoneY * screen.height <= corner
    }

    /** Whether page turns slide; a fresh install and old files default to on. */
    private fun pageAnimationEnabled(): Boolean = _state.value.settings?.pageAnimation != false

    /** Chooses this book's reading direction; the session saves it and sends a new layout. */
    fun setReadingDirection(direction: ReadingDirection) {
        val session = bound ?: return
        if (leaving) return
        session.setReadingDirection(direction)
    }

    /** A long press at page pixel (x, y): opens an image under it, else selects text. */
    fun startSelection(x: Int, y: Int) {
        val session = bound ?: return
        if (leaving) return
        // A tap and then a hold selects on this page.
        dropWaitingTap()
        val pending = PendingLongPress()
        pendingLongPress = pending
        viewModelScope.launch {
            val image = try {
                session.inspectImage(x, y)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "image inspection failed: $e")
                false
            }
            if (pendingLongPress !== pending || bound !== session || leaving) return@launch
            pendingLongPress = null
            if (image) {
                showViewerLoading()
            } else if (_state.value.layout?.fixed != true) {
                dismissLookup()
                annotationController.startSelectionTouch(x, y)
                pending.drag?.let { annotationController.dragSelection(it.first, it.second) }
                when {
                    pending.cancelled -> annotationController.cancelSelectionTouch()
                    pending.ended -> annotationController.endSelectionTouch()
                }
            }
        }
    }

    /** Moves the selection's dragged end to page pixel (x, y). */
    fun dragSelection(x: Int, y: Int) {
        val pending = pendingLongPress
        if (pending != null) {
            pending.drag = x to y
            return
        }
        annotationController.dragSelection(x, y)
    }

    /** Ends the touch holding the selection; its menu shows once released. */
    fun endSelectionTouch() {
        val pending = pendingLongPress
        if (pending != null) {
            pending.ended = true
            return
        }
        annotationController.endSelectionTouch()
    }

    /** Cancels an active selection touch (e.g. pointercancel), restoring or clearing cleanly. */
    fun cancelSelectionTouch() {
        val pending = pendingLongPress
        if (pending != null) {
            pending.cancelled = true
            pendingLongPress = null
            return
        }
        annotationController.cancelSelectionTouch()
    }

    /** Turns one page forward or backward while keeping the selection anchor. */
    fun continueSelectionPage(forward: Boolean) = annotationController.continueSelectionPage(forward)

    /** Shows the selection's menu with its steps, closing the card over it; the selection stays. */
    fun openSelectionSteps() {
        if (annotationController.ui.value.selection == null) return
        if (_state.value.lookup != null) closeLookupCard()
        annotationController.restoreSelectionMenu()
    }

    /** Applies a precise adjustment action to the active selection. */
    fun adjustSelection(action: SelectionAdjust) = annotationController.adjustSelection(action)

    /** Opens More → Select text and requests real selectable words for the current page. */
    fun openSelectText() {
        if (_state.value.layout?.fixed == true) return
        openSheet(ReaderSheet.SelectText)
        pageWordsFor = current?.page?.let { it.generation to it.page }
        bound?.requestPageWords()
    }

    /** Selects the [index]-th word from the Select text sheet using the engine. */
    fun selectPageWord(index: Int) {
        if (_state.value.sheet == ReaderSheet.SelectText) dismissSheet()
        annotationController.selectPageWord(index)
    }

    /** Starts dragging [handle] of the active selection. */
    fun beginHandleDrag(handle: SelectionHandle) = annotationController.beginHandleDrag(handle)

    /** A touch on the page beside the selection clears it, unless it was meant for the menu that just moved. */
    fun dismissSelection() = annotationController.onTouchOutside()

    fun highlightSelection() = annotationController.highlightSelection()

    /** Opens the highlight palette (a hold on Highlight), showing the remembered style and colour. */
    fun openHighlightPalette() {
        if (annotationController.ui.value.selection == null) return
        annotationController.openHighlightPalette()
        openSheet(ReaderSheet.HighlightPalette)
    }

    fun pickPaletteStyle(style: HighlightStyle) = annotationController.pickPaletteStyle(style)

    fun pickPaletteColor(color: HighlightColor) = annotationController.pickPaletteColor(color)

    /** Saves the selection with the palette's pick. */
    fun paletteHighlight() {
        annotationController.paletteHighlight()
        dismissSheet()
        if (_state.value.lookup != null) closeLookupCard()
    }

    /** Starts adjusting the highlighted text of the open highlight menu, keeping its note. */
    fun startHighlightAdjust() = annotationController.startHighlightAdjust()

    fun saveHighlightAdjust() = annotationController.saveHighlightAdjust()

    fun cancelHighlightAdjust() = annotationController.cancelHighlightAdjust()

    fun restoreRemovedBookmark() = annotationController.restoreRemovedBookmark()

    /** Opens the note editor for the bookmark just added at [startPosition]. */
    fun addBookmarkNote(startPosition: String) = annotationController.openBookmarkNote(startPosition)

    /** Opens the note editor for the noted bookmark the removal confirmation names. */
    fun editBookmarkConfirmNote() = annotationController.editBookmarkConfirmNote()

    fun copySelection() {
        val kept = droppedSelectionText() ?: return annotationController.copySelection()
        sharing.copyText(kept)
        showNotice(ReaderMessage.Copied)
        dismissLookup()
    }

    fun shareSelection() {
        val kept = droppedSelectionText() ?: return annotationController.shareSelection()
        sharing.shareText(kept)
        dismissLookup()
    }

    /** The card's selected text, when a new layout has dropped the selection under it. */
    private fun droppedSelectionText(): String? =
        _state.value.lookup?.selectedText?.takeIf { annotationController.ui.value.selection == null }

    fun openSelectionNote() = annotationController.openSelectionNote()

    fun dismissHighlightMenu() = annotationController.closeHighlightMenu()

    fun changeHighlightStyle(style: HighlightStyle) = annotationController.changeHighlightStyle(style)

    fun changeHighlightColor(color: HighlightColor) = annotationController.changeHighlightColor(color)

    fun copyHighlight() = annotationController.copyHighlight()

    fun shareHighlight() = annotationController.shareHighlight()

    fun deleteHighlight() = annotationController.deleteHighlight()

    fun openHighlightNote() = annotationController.openHighlightNote()

    fun updateNoteDraft(text: String) = annotationController.updateNoteDraft(text)

    fun saveNote() = annotationController.saveNote()

    fun cancelNote() = annotationController.cancelNote()

    /** Drops the changed note draft after the reader confirmed it. */
    fun discardNote() = annotationController.discardNote()

    /** Keeps the note editor open with the draft. */
    fun keepEditingNote() = annotationController.keepEditingNote()

    /** Toggles the bookmark on the displayed page; a noted bookmark asks first. */
    fun toggleBookmark() {
        // During a slide the page meant is the one coming in.
        val shown = _state.value
        val page = (shown.slide?.to ?: shown.page)?.page?.page ?: return
        annotationController.toggleBookmark(page)
    }

    fun confirmBookmarkRemoval() = annotationController.confirmBookmarkRemoval()

    fun dismissBookmarkConfirm() = annotationController.dismissBookmarkConfirm()

    fun exportAnnotations() = annotationController.exportAnnotations()

    /** The book open now, if any; the reader's Saved passages scopes Notes with it. */
    val openBookId: String?
        get() = bound?.takeIf { _state.value.visible }?.bookId

    /** Jumps to a saved passage (a Notes entry) in the open book, as a passage in Return history. */
    fun jumpToPassage(startPosition: String) {
        if (startPosition.isEmpty()) return
        val session = prepareJump() ?: return
        dismissHandoff()
        session.jumpToPosition(startPosition, ReaderJump.Passage)
        finishJump()
    }

    /** Jumps to a highlight or bookmark by position or page and closes the sheet. */
    fun selectAnnotation(item: AnnotationItem) {
        if (item.startPosition.isEmpty() && item.page == null) return
        val session = prepareJump() ?: return
        dismissHandoff()
        if (item.startPosition.isNotEmpty()) {
            session.jumpToPosition(item.startPosition, ReaderJump.Passage)
        } else {
            session.goToPage(item.page!!.coerceAtLeast(0))
        }
        finishJump()
    }

    fun editAnnotationNote(item: AnnotationItem) = annotationController.openAnnotationNote(item)

    fun shareAnnotation(item: AnnotationItem) = annotationController.shareAnnotation(item)

    fun deleteAnnotation(item: AnnotationItem) = annotationController.deleteAnnotation(item)

    /** Looks the selected text up and shows the card; the selection is cleared. */
    fun lookupSelection() {
        val selection = annotationController.ui.value.selection ?: return
        annotationController.closeMenus()
        lookupSelected(selection)
    }

    /** The card for [selection], which stays selected under it for Highlight and Note. */
    private fun lookupSelected(selection: ReaderSelection) {
        val query = lookupQuery(selection.text)
        if (query.isEmpty() || leaving) return
        val session = bound ?: return
        _state.update {
            val lookup = ReaderLookupUi(listOf(LookupVisit(query)), selectedText = selection.text)
            it.copy(lookup = lookup, footnote = null, barsVisible = false)
        }
        updateCovered()
        runLookup()
        loadLookupGroup(session)
    }

    /** Highlights the selection the card was opened for and closes the card. */
    fun highlightLookup() {
        if (_state.value.lookup == null) return
        annotationController.highlightSelection()
        closeLookupCard()
    }

    /** Opens the note editor for the selection the card was opened for and closes the card. */
    fun noteLookup() {
        if (_state.value.lookup == null) return
        annotationController.openSelectionNote()
        closeLookupCard()
    }

    /**
     * Looks up [text], followed in a definition or typed over the word. The
     * selection on the page stays, and Back returns to the entry before it.
     */
    fun lookupText(text: String) {
        val lookup = _state.value.lookup ?: return
        val next = lookup.visit(text)
        setLookup(next)
        if (next.visits !== lookup.visits) runLookup()
    }

    /** Returns to the selected text, forgetting the entries followed from it. */
    fun restoreLookup() {
        val lookup = _state.value.lookup ?: return
        setLookup(lookup.restored())
        runLookup()
    }

    /** Back on the card: the field, the shown tab's history, the normal height and then the card itself. */
    fun lookupBack() {
        val lookup = _state.value.lookup ?: return
        val mark = lookupMark(lookup.tab)
        if (lookup.tab == LookupTool.Wikipedia && onWikipedia { back() }) {
            // A field opened on the page left would keep its title.
            editLookup(false)
        } else {
            val previous = lookup.back() ?: return dismissLookup()
            setLookup(previous)
            if (previous.visits !== lookup.visits) runLookup()
        }
        _state.value.lookup?.let { setLookup(it.copy(carry = it.carry.back(mark, lookupMark(it.tab)))) }
    }

    /** Opens or closes the field over the card's word. */
    fun editLookup(open: Boolean) {
        _state.value.lookup?.let { setLookup(it.copy(editing = open, draft = null)) }
    }

    /** The reader gave the card its full or its normal height. */
    fun setLookupFull(full: Boolean) {
        _state.value.lookup?.let { setLookup(it.copy(full = full)) }
    }

    /** Chooses the group this book looks up in, null for its language's, and looks the word up in it. */
    fun chooseLookupGroup(groupId: String?) {
        val lookup = _state.value.lookup ?: return
        val session = bound ?: return
        session.setDictionarySet(groupId)
        setLookup(
            lookup.copy(groupId = groupId)
                // What the old answer searched isn't what this choice will.
                .updateCurrent { it.copy(dictionaryId = null, result = it.result?.copy(group = null)) },
        )
        runLookup()
    }

    /** The Dictionaries page opens over the reader; the card waits and looks its word up again on return. */
    fun manageDictionaries() {
        managingDictionaries = _state.value.lookup != null
        // What is chosen there mustn't send by itself.
        if (_state.value.lookup?.tab == LookupTool.Translate) translationController.dropPending()
        setAppScreenCovered(true)
    }

    private fun setLookup(lookup: ReaderLookupUi) {
        _state.update { if (it.lookup == null) it else it.copy(lookup = lookup) }
    }

    private fun loadLookupGroup(session: ReaderSession) {
        viewModelScope.launch {
            val group = session.dictionarySet()
            if (bound !== session) return@launch
            _state.update { state -> state.lookup?.let { state.copy(lookup = it.copy(groupId = group)) } ?: state }
        }
    }

    /** Asks for the card's current entry, keeping a definition it already has until the answer is in. */
    private fun runLookup() {
        val lookup = _state.value.lookup ?: return
        val query = lookup.current.query
        val token = ++lookupToken
        lookupId = null
        earlyLookup = null
        lookupJob?.cancel()
        lookupJob = viewModelScope.launch {
            val id = try {
                core.dictionaries.lookupWord(query, selected = lookup.visits.size == 1)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "lookup failed: $e")
                null
            }
            if (token != lookupToken) return@launch
            if (id == null) {
                showLookupResult(lookupFailed(query))
                return@launch
            }
            lookupId = id
            val early = earlyLookup
            earlyLookup = null
            if (early != null && early.requestId == id) showLookupResult(early)
            // An entry returned to opens in the dictionary picked for it. Not looked up again if that
            // fails: a dictionary that panics each time would never end.
            val picked = _state.value.lookup?.current?.dictionaryId ?: return@launch
            if (!openLookupDictionary(picked) && token == lookupToken) showLookupResult(lookupFailed(query))
        }
    }

    private fun lookupFailed(query: String) = LookupResult(
        requestId = 0,
        query = query,
        state = LookupState.Error,
        complete = true,
        preparing = null,
        dictionary = null,
        matches = emptyList(),
        error = LookupError.ReadFailed,
    )

    private fun onLookupResult(result: LookupResult) {
        if (_state.value.lookup == null) return
        val id = lookupId
        if (id == null) {
            val early = earlyLookup
            if (early == null || result.requestId >= early.requestId) earlyLookup = result
            return
        }
        if (result.requestId == id) showLookupResult(result)
    }

    private fun showLookupResult(result: LookupResult) {
        _state.update { state ->
            val lookup = state.lookup ?: return@update state
            if (!lookup.current.accepts(result)) return@update state
            state.copy(lookup = lookup.updateCurrent { it.copy(result = result) })
        }
    }

    /** Shows another matching dictionary's definition for the word on the card. */
    fun showLookupDictionary(dictionaryId: String) {
        val lookup = _state.value.lookup ?: return
        setLookup(lookup.updateCurrent { it.copy(dictionaryId = dictionaryId) })
        val token = lookupToken
        viewModelScope.launch {
            // The lookup is gone when the dictionaries stopped since: the word is looked up again.
            if (!openLookupDictionary(dictionaryId) && token == lookupToken) runLookup()
        }
    }

    /** False when there is no lookup to show it for. */
    private suspend fun openLookupDictionary(dictionaryId: String): Boolean = try {
        core.dictionaries.showLookupDictionary(dictionaryId)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        platform.logDebug("Reader", "showing a dictionary failed: $e")
        false
    }

    /** What is typed in the shown tab's field; it goes along to the next tab. */
    fun draftLookup(text: String) {
        _state.value.lookup?.let { setLookup(it.copy(draft = text)) }
    }

    /**
     * Shows another tab of the card, which takes over what was typed on the
     * others since. Neither online tool is asked before its tab is shown.
     */
    fun showLookupTab(tab: LookupTool, appLanguage: String) {
        val lookup = _state.value.lookup ?: return
        val session = bound ?: return
        if (tab == lookup.tab) return
        val left = when (lookup.tab) {
            LookupTool.Dictionary -> lookup.query
            LookupTool.Wikipedia -> wikipedia.value?.text
            LookupTool.Translate -> translation.value?.whole
        }.orEmpty()
        val carry = lookup.carry.leave(lookup.tab, lookupMark(lookup.tab), left, lookup.draft)
        setLookup(lookup.copy(tab = tab, editing = false, draft = null))
        val text = carry.forTab(tab)
        when (tab) {
            LookupTool.Dictionary -> if (text != null) takeLookupText(text)
            LookupTool.Wikipedia -> if (wikipedia.value == null) {
                wikipediaController.open(text ?: lookup.query, session)
            } else if (text != null) {
                wikipediaController.search(text)
            }
            LookupTool.Translate -> when {
                translation.value == null ->
                    translationController.open(text ?: lookup.query, lookup.opening, session, appLanguage)
                text != null -> translationController.take(text)
                // The tab was left before it could send.
                else -> translationController.sendPending()
            }
        }
        _state.value.lookup?.let { setLookup(it.copy(carry = carry.enter(tab, lookupMark(tab)))) }
    }

    /** Tells whether [tab] was typed on: the word asked for, which a phrase found around it doesn't change. */
    private fun lookupMark(tab: LookupTool): String = when (tab) {
        LookupTool.Dictionary -> _state.value.lookup?.current?.query
        LookupTool.Wikipedia -> wikipedia.value?.text
        LookupTool.Translate -> translation.value?.whole
    }.orEmpty()

    /** A text from another tab: the selected one again, or a new entry. */
    private fun takeLookupText(text: String) {
        val lookup = _state.value.lookup ?: return
        val query = lookupQuery(text)
        if (query != lookup.opening && query != lookup.visits.first().query) {
            lookupText(query)
        } else if (lookup.visits.size > 1) {
            restoreLookup()
        }
    }

    /** A new search in the field replaces what was being typed there. */
    private fun <T> onWikipedia(change: ReaderWikipediaController.() -> T): T {
        val before = wikipedia.value?.query
        val done = wikipediaController.change()
        if (wikipedia.value?.query != before) _state.value.lookup?.let { setLookup(it.copy(draft = null)) }
        return done
    }

    fun searchWikipedia(text: String) = onWikipedia { search(text) }

    fun searchShortenedWikipedia() = onWikipedia { searchShortened() }

    fun openWikipediaArticle(title: String) = wikipediaController.openArticle(title)

    fun chooseWikipediaLanguage(code: String) = wikipediaController.chooseEdition(code)

    fun retryWikipedia() = wikipediaController.retry()

    /** Asks before the article opens in the browser, as a link in the book does. */
    fun openWikipediaInBrowser(url: String) {
        if (wikipedia.value == null) return
        _state.update { it.copy(externalLink = url) }
        updateCovered()
    }

    fun editTranslation(text: String) = translationController.edit(text)

    fun translate() = translationController.translate()

    fun translateShortened() = translationController.translateShortened()

    fun retryTranslation() = translationController.retry()

    fun restoreTranslationText() = translationController.restore()

    fun chooseTranslationSource(code: String?) = translationController.chooseSource(code)

    fun chooseTranslationTarget(code: String) = translationController.chooseTarget(code)

    fun chooseTranslationProvider(provider: TranslationProvider) = translationController.chooseProvider(provider)

    /** Closes the lookup card, forgets its word and clears the selection it was opened for. */
    fun dismissLookup() {
        if (_state.value.lookup == null) return
        closeLookupCard()
        annotationController.dismissSelection()
    }

    /** Closes the card without touching the selection (Highlight and Note use it). */
    private fun closeLookupCard() {
        resetLookup()
        _state.update { it.copy(lookup = null) }
        updateCovered()
    }

    private fun resetLookup() {
        wikipediaController.close()
        translationController.close()
        managingDictionaries = false
        lookupToken++
        val hadLookup = lookupJob != null || lookupId != null
        if (hadLookup) {
            // The core frees the lookup's memory; nothing waits on it.
            viewModelScope.launch {
                try {
                    core.dictionaries.cancelLookup()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    platform.logDebug("Reader", "cancelling the lookup failed: $e")
                }
            }
        }
        lookupJob?.cancel()
        lookupJob = null
        lookupId = null
        earlyLookup = null
    }

    /** Closes the footnote popup without moving the page. */
    fun dismissFootnote() {
        if (_state.value.footnote == null) return
        _state.update { it.copy(footnote = null) }
        updateCovered()
    }

    /** Jumps to the note the popup describes; the way back stays in Rust. */
    fun goToFootnote() {
        val target = _state.value.footnote?.footnote?.targetPosition ?: return
        dismissFootnote()
        val session = prepareJump() ?: return
        session.jumpToPosition(target, ReaderJump.Reference)
        finishJump()
    }

    /** Opens the confirmed external link in another app, saying so when none answers. */
    fun openExternalLink() {
        val url = _state.value.externalLink ?: return
        _state.update { it.copy(externalLink = null) }
        updateCovered()
        val opened = try {
            linkOpener.open(url)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            platform.logDebug("Reader", "opening a link failed: $e")
            false
        }
        if (!opened) showNotice(ReaderMessage.ExternalLinkFailed)
    }

    /** Copies the link without opening it, then closes the dialog. */
    fun copyExternalLink() {
        val url = _state.value.externalLink ?: return
        _state.update { it.copy(externalLink = null) }
        updateCovered()
        sharing.copyText(url)
    }

    fun dismissExternalLink() {
        if (_state.value.externalLink == null) return
        _state.update { it.copy(externalLink = null) }
        updateCovered()
    }

    /** Returns to the page the last jump left; Rust says whether there is one. */
    fun goBack() {
        if (leaving || !_state.value.canGoBack) return
        val session = prepareJump() ?: return
        finishJump()
        viewModelScope.launch {
            try {
                session.goBack()
                if (bound === session) refreshReturnHistory(session)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "going back failed: $e")
            }
        }
    }

    /** Any touch on the reader, so a position from another device doesn't move or cover what is being done. */
    fun onTouched() {
        untouched = false
        if (!leaving) bound?.touched()
    }

    /** Goes to the position another device left; [goBack] returns. */
    fun goToSyncOffer() {
        if (_state.value.syncOffer == null) return
        val session = prepareJump() ?: return
        finishJump()
        untouched = true
        // The sync jump is the starting page for the deferred handoff.
        handoffPage = null
        viewModelScope.launch { session.acceptSyncOffer() }
    }

    /** Stays on this page, or closes the notice of a move. */
    fun dismissSyncOffer() {
        val session = bound ?: return
        if (_state.value.syncOffer == null) return
        untouched = true
        viewModelScope.launch { session.dismissSyncOffer() }
    }

    /**
     * Asks where the linked audiobook is, to offer it. Another device's place in this book goes
     * first: until that is answered, this waits, as the answer may move the reader.
     */
    private fun askHandoff(session: ReaderSession, switching: Boolean) {
        handoffJob?.cancel()
        handoffAsk = switching
        _state.update { it.copy(handoff = null) }
        if (_state.value.syncOffer == null) lookForHandoff(session, switching)
    }

    /** Offers the audiobook's place, in the form it already has if it is offered. */
    private fun lookForHandoff(session: ReaderSession, switching: Boolean) {
        handoffJob?.cancel()
        handoffJob = viewModelScope.launch {
            val place = session.handoff(switching)
            if (bound !== session || leaving) return@launch
            if (place == null) handoffAsk = null
            val form = if (untouched) SyncOfferForm.Card else SyncOfferForm.Pill
            _state.update { it.copy(handoff = place?.let { to -> ReaderHandoffOffer(to, it.handoff?.form ?: form) }) }
        }
    }

    private fun onSyncOffer(session: ReaderSession, offer: ReaderSyncOffer?) {
        val before = _state.value.syncOffer
        _state.update { it.copy(syncOffer = offer, handoff = it.handoff.takeIf { offer == null }) }
        if ((before == null) != (offer == null)) handoffAsk?.let { askHandoff(session, it) }
    }

    /** Goes to the audiobook's place; [goBack] returns. */
    fun goToHandoff() {
        val switching = handoffAsk ?: return
        if (_state.value.handoff == null) return
        val session = prepareJump() ?: return
        finishJump()
        dismissHandoff()
        viewModelScope.launch {
            // It can't while the book is being laid out again; the offer comes back after that.
            if (!session.acceptHandoff() && bound === session && !leaving) askHandoff(session, switching)
        }
    }

    /** Stays on this page. */
    fun dismissHandoff() {
        handoffJob?.cancel()
        handoffAsk = null
        _state.update { it.copy(handoff = null) }
    }

    /** Reading on answers the offer, as it answers another device's. A new layout only numbers its pages anew. */
    private fun onPagePresented(session: ReaderSession, key: PageKey) {
        val before = handoffPage ?: key
        handoffPage = key
        val switching = handoffAsk ?: return
        if (_state.value.syncOffer != null) return
        if (before.generation != key.generation) {
            if (_state.value.handoff != null) lookForHandoff(session, switching)
        } else if (before.page != key.page && annotationController.ui.value.selection == null) {
            dismissHandoff()
        }
    }

    /** Clears the return history: the Return button's close. */
    fun clearReturnHistory() {
        val session = bound ?: return
        if (leaving || _state.value.returnHistory.places == 0) return
        _state.update { it.copy(canGoBack = false, returnHistory = ReturnHistory()) }
        viewModelScope.launch {
            try {
                session.clearReturnHistory()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "clearing return history failed: $e")
            }
            if (bound === session) refreshReturnHistory(session)
        }
    }

    /** Reads the latest return history on the FIFO dispatcher (after presented/Back/closeSearch). */
    private fun refreshReturnHistory(session: ReaderSession) {
        val token = ++returnHistoryToken
        viewModelScope.launch {
            val history = try {
                session.returnHistory()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "reading return history failed: $e")
                return@launch
            }
            if (bound !== session || token != returnHistoryToken) return@launch
            applyReturnHistory(history)
        }
    }

    private fun applyReturnHistory(history: ReturnHistory) {
        _state.update {
            if (history.places == 0) {
                it.copy(canGoBack = false, returnHistory = ReturnHistory())
            } else {
                it.copy(canGoBack = true, returnHistory = history)
            }
        }
    }

    /**
     * System Back: overlays close first, then returns during the five-turn
     * window, then leaves the book (even if controls reveal older history).
     */
    fun onSystemBack() {
        val current = _state.value
        val annotations = annotationController.ui.value
        val inReturnWindow = current.returnHistory.places > 0 && current.returnHistory.turns <= RETURN_ON_PAGE_TURNS
        when {
            current.finish != null -> closeFinish()
            current.viewer != null -> closeViewer()
            current.externalLink != null -> dismissExternalLink()
            current.lookup != null -> lookupBack()
            current.footnote != null -> dismissFootnote()
            annotations.discardConfirm -> annotationController.keepEditingNote()
            annotations.noteEditor != null -> annotationController.cancelNote()
            annotations.bookmarkConfirm -> annotationController.dismissBookmarkConfirm()
            current.search != null -> closeSearch()
            current.sheet != null -> dismissSheet()
            annotations.highlightMenu != null -> annotationController.closeHighlightMenu()
            annotations.adjusting != null -> annotationController.cancelHighlightAdjust()
            annotations.selection != null || annotations.selectionMenu -> annotationController.dismissSelection()
            // Back on the question card answers it as Stay here does. On a pill
            // or a move's notice Back keeps its ordinary meaning.
            current.syncOffer?.form == SyncOfferForm.Card -> dismissSyncOffer()
            current.handoff?.form == SyncOfferForm.Card -> dismissHandoff()
            inReturnWindow -> goBack()
            else -> leave()
        }
    }

    /** A decoded picture takes the page; another jump or turn leaves it to Rust. */
    private fun showViewerLoading() {
        releaseViewer(_state.value.viewer)
        viewerToken++
        _state.update { it.copy(viewer = ReaderImageViewer.Loading, footnote = null) }
        updateCovered()
    }

    /** Closes the picture viewer and frees its bitmap. */
    fun closeViewer() {
        val viewer = _state.value.viewer ?: return
        viewerToken++
        _state.update { it.copy(viewer = null) }
        releaseViewer(viewer)
        updateCovered()
    }

    /**
     * Retires a viewer's bitmap. Compose may still draw it until the next
     * frame, so it is recycled when the overlay leaves composition
     * ([onViewerImageDisposed]), or at the latest when the model is cleared.
     */
    private fun releaseViewer(viewer: ReaderImageViewer?) {
        if (viewer is ReaderImageViewer.Shown) viewer.bitmap?.let { retiredViewerImages += it }
    }

    /** The overlay stopped drawing [bitmap]: frees it if its viewer was closed. */
    fun onViewerImageDisposed(bitmap: ImageBitmap) {
        val index = retiredViewerImages.indexOfFirst { it === bitmap }
        if (index < 0) return
        retiredViewerImages.removeAt(index)
        platform.releaseImage(bitmap)
    }

    /** An app screen (Dictionaries) is open over the reader, so the page isn't being read. */
    fun setAppScreenCovered(active: Boolean) {
        if (appScreenCovered == active) return
        appScreenCovered = active
        updateCovered()
        if (active) return
        presentIfSettled()
        leaveIfGone()
        if (managingDictionaries) {
            managingDictionaries = false
            runLookup()
            bound?.let(::loadLookupGroup)
        }
    }

    /**
     * A folder unlinked or a book deleted on a settings page closes the reader
     * under it, so Back goes on to where the book was opened. Asked on the way
     * back: the library holds its snapshots while a book is open.
     */
    private fun leaveIfGone() {
        val bookId = openBookId ?: return
        viewModelScope.launch {
            if (core.library.bookDetails(bookId, DetailsConsumer.Reader)?.book?.available == false && openBookId == bookId) leave()
        }
    }

    private fun onNoteEditorCovered(active: Boolean) {
        noteEditorCovered = active
        updateCovered()
    }

    /** Tells Rust once whether anything covers the page, whichever overlay changed. */
    private fun updateCovered() {
        val session = bound ?: return
        val current = _state.value
        val overlay = current.sheet != null || current.search != null || current.footnote != null ||
            current.lookup != null || current.externalLink != null || current.viewer != null ||
            current.finish != null
        // A fling doesn't go on where nobody sees it. The bars leave the page visible.
        if (overlay) leavePlace()
        val next = overlay || current.barsVisible || noteEditorCovered || appScreenCovered
        if (next == covered) return
        covered = next
        session.setCovered(next)
    }

    fun toggleBars() {
        val current = _state.value
        if (current.sheet != null) {
            dismissSheet()
            return
        }
        _state.update { it.copy(barsVisible = !current.barsVisible) }
        updateCovered()
    }

    /** Shows the reader controls without hiding them if they are already open. */
    fun showControls() {
        if (!_state.value.barsVisible) {
            _state.update { it.copy(barsVisible = true) }
            updateCovered()
        }
    }

    /** Taps a footer field, cycling it through the phone footer choices. */
    fun cycleFooter(left: Boolean) {
        if (leaving || bound == null) return
        viewModelScope.launch {
            settingsStore.edit { it.withCycledFooter(left) }
        }
    }

    fun openContents() = openSheet(ReaderSheet.Contents)

    fun openAnnotations() = openSheet(ReaderSheet.Annotations)

    fun openGoTo() = openSheet(ReaderSheet.GoTo)

    fun openSettingsSheet() {
        openSheet(ReaderSheet.Settings)
        refreshFonts()
    }

    fun openViewSheet() {
        openSheet(ReaderSheet.View)
    }

    fun setFixedView(view: FixedPageView) {
        val session = bound ?: return
        if (leaving || _state.value.layout?.fixed != true) return
        session.setFixedView(view)
    }

    fun resetFixedView() {
        val session = bound ?: return
        if (leaving || _state.value.layout?.fixed != true) return
        session.resetFixedView()
    }

    fun setFixedPan(panX: Float, panY: Float) {
        val session = bound ?: return
        if (leaving || _state.value.layout?.fixed != true) return
        session.setFixedPan(panX, panY)
    }

    fun doubleTapFixed(pageX: Float, pageY: Float) {
        val session = bound ?: return
        if (leaving || _state.value.layout?.fixed != true) return
        session.doubleTapFixed(pageX, pageY)
    }

    fun commitFixedPinch(fromX: Float, fromY: Float, toX: Float, toY: Float, factor: Float) {
        val session = bound ?: return
        if (leaving || _state.value.layout?.fixed != true) return
        session.commitFixedPinch(fromX, fromY, toX, toY, factor)
    }

    /** The screen drew a frame with this place: only such a place is saved, mostly once it stays. */
    fun onFixedFrame(shown: FixedPlaceImage) {
        fixedAreas.onFrame(shown.area.id)
        shownPlace = shown
        if (shown.drawn) drawnPlace = shown
        if (fixedPlace.atRest && shown == fixedPlace.shown) presentPlace(shown, settled = true)
    }

    /** Saves now and then while the place moves, so that little is lost if the app is killed. */
    private fun saveOnTheWay() {
        if (savingOnTheWay?.isActive == true) return
        savingOnTheWay = viewModelScope.launch {
            var saved: FixedPlaceImage? = null
            while (true) {
                delay(SAVE_ON_THE_WAY_MS)
                if (fixedPlace.atRest) break
                val place = drawnPlace?.takeIf { it != saved } ?: continue
                presentPlace(place, settled = false)
                saved = place
            }
        }
    }

    /** The reader or the app goes away: a scroll ends here, and the place on the screen is saved. */
    fun leavePlace() {
        if (fixedPlace.atRest) return
        // Where part of the last frame wasn't drawn yet, this is what counts.
        listOfNotNull(drawnPlace, shownPlace).distinct().forEach { presentPlace(it, settled = false) }
        fixedPlace.stop()
    }

    private fun presentPlace(shown: FixedPlaceImage, settled: Boolean) {
        val session = bound ?: return
        if (appScreenCovered || shown.area.generation != session.layout.value?.generation) return
        val key = PageKey(shown.area.generation, shown.page, 0)
        viewModelScope.launch {
            val presented = session.presentedPlace(shown.area.id, shown.page, shown.panX, shown.panY, settled)
            if (!presented || bound !== session || shownPlacePage == key) return@launch
            shownPlacePage = key
            onPagePresented(session, key)
            refreshReturnHistory(session)
        }
    }

    /** Opens the Readaloud sheet, or [page] of it. */
    fun openReadaloudSheet(page: ReaderSheet = ReaderSheet.Readaloud) = openSheet(page)

    fun openMore() = openSheet(ReaderSheet.More)

    fun openDirection() = openSheet(ReaderSheet.Direction)

    fun openPageText() = openSheet(ReaderSheet.PageText)

    fun copyPageText() {
        val state = _state.value
        val content = resolveAccessiblePageContent(state.page?.page, state.pageText, state.layout?.rtl == true)
        if (content.text.isNotBlank()) {
            sharing.copyText(content.text)
            showNotice(ReaderMessage.Copied)
        }
    }

    fun sharePageText() {
        val state = _state.value
        val content = resolveAccessiblePageContent(state.page?.page, state.pageText, state.layout?.rtl == true)
        if (content.text.isNotBlank()) sharing.shareText(content.text)
    }

    /** Jumps to the previous chapter's start, keeping the controls open. */
    fun previousChapter() = stepChapter(forward = false)

    /** Jumps to the next chapter's start, keeping the controls open. */
    fun nextChapter() = stepChapter(forward = true)

    private fun stepChapter(forward: Boolean) {
        val state = _state.value
        val page = state.page?.page ?: return
        val contents = state.contents ?: return
        if (contents.generation != page.generation) return
        // A quick second tap steps on from the chapter the first one is still going to.
        val from = chapterStep?.takeIf { it.first == page.generation }?.second ?: page.page
        val target = chapterTarget(contents.entries, from, forward) ?: return
        val session = prepareJump() ?: return
        chapterStep = page.generation to target.page
        if (target.position.isNotEmpty()) {
            session.jumpToPosition(target.position, ReaderJump.Seek)
        } else {
            session.goToPage(target.page.coerceAtLeast(0))
        }
    }

    fun dismissSheet() {
        val current = _state.value
        if (current.sheet == null) return
        _state.update { it.copy(sheet = null) }
        when (current.sheet) {
            ReaderSheet.HighlightPalette -> {
                annotationController.closeHighlightPalette()
                // Opened from the card, it goes back to the card.
                if (current.lookup != null) annotationController.closeMenus()
            }
            else -> {}
        }
        updateCovered()
    }

    /** Opens the in-book search results screen, covering the page like a sheet. */
    fun openSearch() = openSearch(dismissSelection = true)

    private fun openSearch(dismissSelection: Boolean) {
        if (leaving) return
        val current = _state.value
        if (current.search != null) return
        if (dismissSelection) annotationController.dismissSelection()
        annotationController.closeMenus()
        activeSearchId = null
        _state.update {
            it.copy(search = ReaderSearchUi(), sheet = null, barsVisible = true)
        }
        updateCovered()
    }

    /** Starts [query] (a blank one does nothing), clearing the old results at once. */
    fun submitSearch(query: String) {
        if (query.isBlank() || leaving) return
        val session = bound ?: return
        val current = _state.value
        val search = current.search ?: return
        if (search.view != ReaderSearchView.Results) return
        activeSearchId = null
        _state.update { state ->
            val ui = state.search ?: return@update state
            state.copy(
                search = ui.copy(
                    query = query.trim(),
                    snapshot = null,
                    current = null,
                    view = ReaderSearchView.Results,
                    mark = null,
                ),
            )
        }
        session.search(query)
    }

    /** Reopens the results list from the slim bar, keeping the hit being visited. */
    fun showSearchResults() {
        val current = _state.value
        val search = current.search ?: return
        if (search.view != ReaderSearchView.Bar || search.snapshot == null) return
        _state.update { state ->
            val ui = state.search ?: return@update state
            if (ui.view != ReaderSearchView.Bar) state else state.copy(search = ui.copy(view = ReaderSearchView.Results))
        }
    }

    /**
     * Closes the search screen or slim bar and clears the search in Rust. From
     * the list reopened over the slim bar, Back returns to the bar and the
     * search keeps running, as closing the prototype's sheet does.
     */
    fun closeSearch() {
        val current = _state.value
        val search = current.search ?: return
        if (search.view == ReaderSearchView.Results && search.current != null) {
            _state.update { state ->
                val ui = state.search ?: return@update state
                if (ui.view != ReaderSearchView.Results || ui.current == null) {
                    state
                } else {
                    state.copy(search = ui.copy(view = ReaderSearchView.Bar))
                }
            }
            return
        }
        val fromBar = search.view == ReaderSearchView.Bar
        activeSearchId = null
        val bars = if (fromBar) false else current.barsVisible
        _state.update { it.copy(search = null, barsVisible = bars) }
        val session = bound
        session?.clearSearch()
        if (session != null) refreshReturnHistory(session)
        updateCovered()
    }

    /** Opens in-book search with the selected text as the query, as the selection's Search in book does. */
    fun searchSelection() {
        if (leaving) return
        val text = annotationController.ui.value.selection?.text ?: droppedSelectionText() ?: return
        val query = searchQueryForSelection(text)
        // Start search before clearing selection so two-page fallback stays on
        // one page instead of relayouting 1 -> 2 -> 1.
        openSearch(dismissSelection = false)
        submitSearch(query)
        annotationController.dismissSelection()
    }

    /** Opens match [index] of the results, hiding them behind the slim search bar. */
    fun openSearchResult(index: Int) {
        val current = _state.value
        val search = current.search ?: return
        if (search.view != ReaderSearchView.Results) return
        val snapshot = search.snapshot ?: return
        val searchId = activeSearchId ?: return
        if (snapshot.id != searchId || index !in snapshot.matches.indices) return
        val session = prepareJump() ?: return
        _state.update { state ->
            val ui = state.search ?: return@update state
            state.copy(
                search = ui.copy(view = ReaderSearchView.Bar, current = index, mark = null),
                barsVisible = false,
                sheet = null,
            )
        }
        viewModelScope.launch {
            val moved = searchJump(session, searchId, index)
            if (!moved && bound === session) {
                val ui = _state.value.search
                if (ui != null && ui.view == ReaderSearchView.Bar && ui.current == index) closeSearch()
            }
        }
    }

    /** Moves to the previous search hit; stops at the first. */
    fun previousSearchHit() = stepSearch(-1)

    /** Moves to the next search hit; stops at the last. */
    fun nextSearchHit() = stepSearch(1)

    private fun stepSearch(delta: Int) {
        val current = _state.value
        val search = current.search ?: return
        if (search.view != ReaderSearchView.Bar) return
        val snapshot = search.snapshot ?: return
        val searchId = activeSearchId ?: return
        if (snapshot.id != searchId) return
        val from = search.current ?: return
        val target = from + delta
        if (target !in snapshot.matches.indices) return
        val session = prepareJump() ?: return
        _state.update { state ->
            val ui = state.search ?: return@update state
            if (ui.view != ReaderSearchView.Bar) state else state.copy(search = ui.copy(current = target, mark = null))
        }
        viewModelScope.launch {
            val moved = searchJump(session, searchId, target)
            if (!moved && bound === session) {
                val ui = _state.value.search
                if (ui != null && ui.view == ReaderSearchView.Bar && ui.current == target && activeSearchId == searchId) {
                    _state.update { state ->
                        val currentUi = state.search ?: return@update state
                        state.copy(search = currentUi.copy(current = from))
                    }
                }
            }
        }
    }

    private suspend fun searchJump(session: ReaderSession, searchId: Long, index: Int): Boolean = try {
        session.goToSearchHit(searchId, index)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        platform.logDebug("Reader", "search hit jump failed: $e")
        false
    }

    private fun onSearchSnapshot(snapshot: SearchSnapshot) {
        if (snapshot.id < highestSearchId) return
        val active = activeSearchId
        if (active == snapshot.id) {
            if (snapshot.query.isEmpty()) {
                closeSearchFromRust()
                return
            }
            _state.update { state ->
                val search = state.search ?: return@update state
                state.copy(search = search.copy(query = snapshot.query, snapshot = snapshot))
            }
            return
        }
        if (snapshot.id <= highestSearchId) return
        highestSearchId = snapshot.id
        if (snapshot.query.isEmpty()) {
            closeSearchFromRust()
            return
        }
        if (_state.value.search == null) return
        activeSearchId = snapshot.id
        _state.update { state ->
            val search = state.search ?: return@update state
            state.copy(
                search = search.copy(
                    query = snapshot.query,
                    snapshot = snapshot,
                    current = null,
                    view = ReaderSearchView.Results,
                    mark = null,
                ),
            )
        }
    }

    private fun onSearchHitMark(mark: SearchHitMark) {
        val search = _state.value.search ?: return
        if (mark.searchId != activeSearchId || search.view != ReaderSearchView.Bar) return
        if (mark.index != search.current) return
        val snapshot = search.snapshot ?: return
        if (mark.generation != snapshot.generation) return
        _state.update { state ->
            val ui = state.search ?: return@update state
            if (ui.view != ReaderSearchView.Bar || ui.current != mark.index) state else state.copy(search = ui.copy(mark = mark))
        }
    }

    /** Rust cleared the search (a relayout reset it); put the page's reading UI back. */
    private fun closeSearchFromRust() {
        val current = _state.value
        val search = current.search
        activeSearchId = null
        if (search == null) return
        val fromBar = search.view == ReaderSearchView.Bar
        val bars = if (fromBar) false else current.barsVisible
        _state.update { it.copy(search = null, barsVisible = bars) }
        updateCovered()
    }

    private fun openSheet(sheet: ReaderSheet) {
        if (leaving) return
        val current = _state.value
        if (current.sheet == sheet) return
        annotationController.closeMenus()
        _state.update {
            it.copy(
                sheet = sheet,
                // The palette goes back to the passage and its menu, not to the controls.
                barsVisible = it.barsVisible || sheet != ReaderSheet.HighlightPalette,
                contentsExpanded = initialContentsExpanded(current.contents, current.page?.page),
                exclusionError = null,
            )
        }
        updateCovered()
    }

    /**
     * The rows the Contents sheet unfolds at first: the path down to the page
     * shown, and the current row itself when it has children, so a page on a
     * part's or section's own start still opens it (the prototype's rule).
     */
    private fun initialContentsExpanded(contents: ReaderContents?, page: ReaderPage?): Set<Int> {
        if (contents == null || page == null || contents.generation != page.generation) return emptySet()
        val entries = contents.entries
        val current = entries.indexOfLast { it.page <= page.page }
        if (current < 0) return emptySet()
        val open = mutableSetOf<Int>()
        if (entries[current].hasChildren) open.add(current)
        var parent = entries[current].parent
        while (parent != null && parent in entries.indices && open.add(parent)) {
            parent = entries[parent].parent
        }
        return open
    }

    private fun refreshFonts() {
        viewModelScope.launch { settingsStore.refreshFonts() }
    }

    /** Changes the reading theme for the app mode in use, saves it and lays the book out again once. */
    fun setTheme(theme: Theme) {
        val dark = sessionAppDark ?: latestAppDark ?: false
        editSettings { it.withReadingTheme(theme, dark) }
    }

    fun setFont(font: String) = editSettings { it.withFont(font) }

    fun setFontSize(sizePt: Float) = editSettings { it.withFontSize(sizePt) }

    /** One engine step: the coarse one once the size is high. */
    fun stepFontSize(delta: Int) {
        if (delta == 0) return
        val limits = _limits.value
        editSettings { settings ->
            val current = settings.typography.sizePt.roundToInt()
            settings.withFontSize((limits?.size?.next(current, delta > 0) ?: (current + delta)).toFloat())
        }
    }

    fun stepLineSpacing(delta: Int) {
        if (delta == 0) return
        val limits = _limits.value?.lineSpacing ?: return
        editSettings { it.withLineSpacing(limits.next(it.typography.lineSpacing, delta > 0)) }
    }

    fun stepSideMargin(delta: Int) {
        editSettings { it.withMargin(SettingIds.MarginSides, it.pageLayout.marginsSides + delta) }
    }

    /** Dims PDFs and comics too, unlike the text settings. */
    fun setBrightness(percent: Int) {
        viewModelScope.launch { settingsStore.edit { it.withBrightness(percent) } }
    }

    /**
     * Lays the open passage out with unsaved [typography] for the Text page's
     * preview and returns its request id; the newest request wins. Null when
     * no book is open, it is fixed, or it can't lay out in part: the caller
     * then saves without a preview.
     */
    suspend fun previewTypography(typography: TypographySettings): Long? {
        val session = bound ?: return null
        if (_state.value.layout?.fixed == true) return null
        val ends = previewEnds
        readaloud.preview(true)
        val id = session.previewTypography(typography) ?: run {
            if (bound === session) readaloud.preview(false)
            return null
        }
        if (bound !== session) return id
        newestPreview = maxOf(newestPreview, id)
        // Ended while Rust answered.
        if (ends != previewEnds) endedPreviews = maxOf(endedPreviews, id)
        return id
    }

    /**
     * Ends a text-settings preview without saving, putting the reader back on
     * the page and layout it had. Called after saving (the save's relayout
     * drops the preview), when the saved value turned out unchanged, and when
     * the Text page closes, so the reader is never left in a preview. After a
     * save ([saved]) its image stays until the new layout's page is there.
     */
    fun endPreview(saved: Boolean = false) {
        previewEnds++
        endedPreviews = newestPreview
        val state = _state.value
        if (saved && state.textPreview != null) {
            heldPreviewGeneration = state.layout?.generation
        } else {
            dropTextPreview()
        }
        val session = bound ?: return
        // Saved settings first: their layout ends the preview by itself.
        session.settingsChanged()
        session.endPreview()
        readaloud.preview(false)
    }

    private fun dropTextPreview() {
        heldPreviewGeneration = null
        _state.update { if (it.textPreview == null) it else it.copy(textPreview = null) }
    }

    private fun editSettings(transform: (PhoneSettings) -> PhoneSettings) {
        if (_state.value.layout?.fixed == true) return
        viewModelScope.launch {
            settingsStore.edit { current ->
                if (_state.value.layout?.fixed == true) current else transform(current)
            }
        }
    }

    fun dismissFailure() {
        _state.update { it.copy(failure = null) }
    }

    fun turn(forward: Boolean, initialProgress: Float = 0f) {
        val session = bound ?: return
        if (leaving || session.layout.value == null) return
        dropWaitingTap()
        // Decided before the answer, so narration can't move the page meanwhile.
        // A turn past either end leaves it following.
        val from = slide?.to?.page ?: current?.page
        val pastEnd = from != null && if (forward) from.atEnd else from.page == 0 && from.part == 0
        if (!pastEnd) readaloud.browse(from)
        // A turn ends the search trip: the slim bar closes with it.
        if (_state.value.search?.view == ReaderSearchView.Bar) closeSearch()
        annotationController.onTurnStarted()
        pendingLinkTap = null
        closeFinish()
        val current = _state.value
        if (current.barsVisible || current.footnote != null) {
            _state.update { it.copy(barsVisible = false, footnote = null) }
            updateCovered()
        }
        pendingTurns.addLast(
            TurnRequest(
                forward = forward,
                initialProgress = initialProgress.coerceIn(0f, 1f),
                tapMark = TimeSource.Monotonic.markNow(),
            ),
        )
        // A tap during a slide finishes it at once; the next slide starts from its target.
        if (slide != null) snapshotSlide()
        if (turnJob?.isActive != true) {
            val job = viewModelScope.launch { processTurns(session) }
            turnJob = job
        }
    }

    private suspend fun processTurns(session: ReaderSession) {
        val thisJob = coroutineContext[Job]
        try {
            while (pendingTurns.isNotEmpty() && bound === session) {
                val request = pendingTurns.removeFirst()
                if (slide != null) snapshotSlide()
                val before = (slide?.to?.page ?: current?.page)?.let(::keyOf)
                val waiter = CompletableDeferred<Unit>()
                turnWaiter = waiter
                turnWaiterBefore = before
                activeTurn = request
                val moved = session.turn(request.forward)
                if (bound !== session) return
                if (!moved) {
                    if (turnWaiter === waiter) {
                        turnWaiter = null
                        turnWaiterBefore = null
                    }
                    activeTurn = null
                    presentIfSettled()
                    continue
                }
                try {
                    waiter.await()
                } finally {
                    if (turnWaiter === waiter) {
                        turnWaiter = null
                        turnWaiterBefore = null
                    }
                    activeTurn = null
                }
            }
        } finally {
            if (turnJob === thisJob) turnJob = null
        }
    }

    fun goToProgress(progress: Int) {
        val session = prepareJump() ?: return
        session.goToProgress(progress.coerceIn(0, 10_000))
    }

    /** Moves to the 1-based [page] in the active numbering; false when it isn't valid. */
    fun goToPage(page: Int): Boolean {
        val layout = _state.value.layout ?: return false
        val total = layout.numberedPages
        if (total <= 0 || page !in 1..total) return false
        val session = prepareJump() ?: return false
        session.goToNumberedPage(page)
        finishJump()
        return true
    }

    /** Moves to a 1-based page typed by the user; false when it isn't valid. */
    fun goToPage(input: String): Boolean = input.trim().toIntOrNull()?.let(::goToPage) ?: false

    /** Moves to [percent] (0..100) of the book; false outside that range. */
    fun goToPercent(percent: Int): Boolean {
        if (_state.value.layout == null) return false
        if (percent !in 0..100) return false
        val session = prepareJump() ?: return false
        session.goToProgress(percent * 100)
        finishJump()
        return true
    }

    /** Moves to a percentage typed by the user; false when it isn't valid. */
    fun goToPercent(input: String): Boolean = input.trim().toIntOrNull()?.let(::goToPercent) ?: false

    /** Jumps to a contents entry by position, or by page when it has none, and closes the sheet. */
    fun selectContentsEntry(entry: ContentsEntry) {
        val session = prepareJump() ?: return
        if (entry.position.isNotEmpty()) {
            session.jumpToPosition(entry.position, ReaderJump.Seek)
        } else {
            session.goToPage(entry.page.coerceAtLeast(0))
        }
        finishJump()
    }

    /** Folds a contents row that has children, or unfolds it again. */
    fun toggleContentsGroup(index: Int) {
        val contents = _state.value.contents ?: return
        if (contents.entries.getOrNull(index)?.hasChildren != true) return
        _state.update {
            val expanded = it.contentsExpanded
            it.copy(contentsExpanded = if (index in expanded) expanded - index else expanded + index)
        }
    }

    /**
     * Leaves [entry] out of progress, or counts it in again, saving it with
     * the book. A refusal or an entry that can't be left out is shown in the
     * sheet; Rust's events carry the new state when it takes.
     */
    fun setContentsLeftOut(entry: ContentsEntry, leftOut: Boolean) {
        val session = bound ?: return
        if (leaving) return
        viewModelScope.launch {
            val result = session.setSectionLeftOut(entry.position, entry.level, leftOut)
            if (bound === session) applyExclusionResult(result)
        }
    }

    /**
     * Sets this book's leave-notes-out switch, saving it with the book. A
     * refusal is shown in the sheet; Rust's events carry the new state when it
     * takes.
     */
    fun setContentsHideNotes(on: Boolean) {
        val session = bound ?: return
        if (leaving) return
        viewModelScope.launch {
            val result = session.setHideNotes(on)
            if (bound === session) applyExclusionResult(result)
        }
    }

    /** Shows or clears the Contents sheet's exclusion message for a change's result. */
    private fun applyExclusionResult(result: ExclusionChange) {
        val error = when (result) {
            ExclusionChange.Changed, ExclusionChange.Unchanged -> null
            ExclusionChange.RefusedLast -> ReaderExclusionError.RefusedLast
            ExclusionChange.Unavailable -> ReaderExclusionError.Unavailable
        }
        if (error != null || _state.value.exclusionError != null) {
            _state.update { it.copy(exclusionError = error) }
        }
    }

    private fun followPlayer(player: AudioPlayer) {
        viewModelScope.launch {
            // Only the controls tell what stopped the narration, so they show once nothing covers the page.
            readaloud.state.map { it?.playback?.problem }.distinctUntilChanged().collectLatest { problem ->
                if (problem == null) return@collectLatest
                combine(_state, annotationController.ui, ::pageIsBare).first { it }
                showControls()
            }
        }
        viewModelScope.launch {
            // The controls alone leave the page free to follow.
            combine(_state, annotationController.ui) { state, annotations ->
                state.search != null || state.sheet != null || coversPage(state, annotations)
            }.distinctUntilChanged().collect(readaloud::hold)
        }
        viewModelScope.launch {
            // Heard to the end over its own pages, a book shows its finish here, not in the player.
            player.finished.filterNotNull().collect { finish ->
                val session = bound?.takeIf { it.bookId == finish.bookId && _state.value.visible } ?: return@collect
                player.dismissFinish()
                if (_state.value.finish == null) openFinish(session, notesFollow = false)
            }
        }
    }

    /** Leaves the finish screen for the page it was opened from. */
    fun closeFinish() {
        if (_state.value.finish == null) return
        endFinish()
        _state.update { it.copy(finish = null) }
        updateCovered()
    }

    /**
     * Opens the finish page for a forward move past the end. The flush and the
     * two reads wait for it: the finish and its sessions are still in the
     * reader's writers, and the stats files and the library both read them.
     */
    private fun openFinish(session: ReaderSession, notesFollow: Boolean) {
        val coverKey = core.library.librarySnapshot.value?.books?.firstOrNull { it.id == session.bookId }?.coverKey
        _state.update { it.copy(finish = ReaderFinish(notesFollow, coverKey = coverKey)) }
        updateCovered()
        finishLoadToken++
        val token = finishLoadToken
        finishReadJob?.cancel()
        viewModelScope.launch {
            session.background()
            if (bound !== session || token != finishLoadToken || _state.value.finish == null) {
                // The page closed while the flush wrote: reading goes on.
                session.foreground()
                return@launch
            }
            finishBackgrounded = session
            refreshFinishRead()
            val next = core.library.nextBook(session.bookId)
            if (bound !== session || token != finishLoadToken) return@launch
            _state.update { state ->
                val finish = state.finish ?: return@update state
                state.copy(finish = finish.copy(next = next, nextLoaded = true))
            }
        }
    }

    /**
     * Asks again for the open finish page's figures after a reset changed the
     * book's reading. The page stays; the answer replaces its read.
     */
    private fun refreshFinishRead() {
        val session = finishBackgrounded ?: return
        if (_state.value.finish == null) return
        finishReadJob?.cancel()
        finishReadJob = viewModelScope.launch {
            val read = core.stats.thisRead(session.bookId)
            if (bound === session) setFinishRead(read)
        }
    }

    private fun setFinishRead(read: StatsRead?) {
        _state.update { state ->
            val finish = state.finish ?: return@update state
            state.copy(finish = finish.copy(read = read?.let(::finishRead), readLoaded = true))
        }
    }

    /** The finish page is closing: reading goes on, and its pending load stops writing. */
    private fun endFinish() {
        finishLoadToken++
        finishReadJob?.cancel()
        finishBackgrounded?.let { it.foreground() }
        finishBackgrounded = null
    }

    /** Reads on from the finish screen into the pages left out of progress. */
    fun continueToNotes() {
        val session = prepareJump() ?: return
        session.continueToNotes()
        finishJump()
    }

    /** Takes back the open book's latest finish and goes back to its last page. */
    fun undoFinish() {
        val session = bound ?: return
        closeFinish()
        viewModelScope.launch {
            if (session.undoFinish() && bound === session) showNotice(ReaderMessage.FinishUndone)
        }
    }

    /** Home's notice about [finishNotice] was shown and is gone. */
    fun dismissFinishNotice() {
        _finishNotice.value = null
    }

    private fun prepareJump(): ReaderSession? {
        val session = bound ?: return null
        if (leaving) return null
        dropWaitingTap()
        readaloud.browse(slide?.to?.page ?: current?.page)
        closeFinish()
        cancelTurnWork()
        chapterStep = null
        pendingLongPress = null
        pendingLinkTap = null
        if (_state.value.footnote != null) dismissFootnote()
        return session
    }

    private fun cancelTurnWork() {
        pendingTurns.clear()
        turnJob?.cancel()
        turnJob = null
        turnWaiter = null
        turnWaiterBefore = null
        activeTurn = null
        if (slide != null) snapshotSlide()
        presented = null
    }

    /** Returns to the page with the bars and any sheet hidden. */
    private fun finishJump() {
        _state.update { it.copy(sheet = null, barsVisible = false) }
        updateCovered()
    }

    fun onSlideFrame(id: Long) {
        val timing = slideTiming ?: return
        if (slide?.id != id) return
        if (timing.firstFrameNanos == null) {
            timing.firstFrameNanos = timing.tapMark.elapsedNow().inWholeNanoseconds
        }
    }

    fun onSlideFinished(id: Long) {
        val active = slide ?: return
        if (active.id != id) return
        val timing = slideTiming
        slide = null
        slideTiming = null
        current = active.to
        publishState()
        timing?.let(::logTurn)
        presentIfSettled()
    }

    /**
     * A frame with [page] at rest was drawn and handed over, so copying a neighbour, which uploads
     * it, delays nothing. One at a time: the screen draws, and so reports, again when the neighbours
     * are known and when a copy arrives.
     */
    fun onPageRested(page: ReaderPageImage) {
        // An older page's report, or the still frame between a slide cut short and the turn that cut it.
        if (page != current) return
        if (_state.value.neighboursDropped) {
            if (!platform.hidden.value) {
                _state.update { it.copy(neighboursDropped = false) }
                bound?.keepNeighbours(true)
            }
            return
        }
        copyNeighbour(if (turnedForward) listOf(neighbourNext, neighbourPrev) else listOf(neighbourPrev, neighbourNext))
    }

    /**
     * A finger drags towards a neighbour that has no picture yet, as in a swipe begun during a slide.
     * The page would not come in under the finger, so it is copied without waiting for rest.
     */
    fun onNeighbourDragged(forward: Boolean) = copyNeighbour(listOf(if (forward) neighbourNext else neighbourPrev))

    /** Copies the first of [pages] that has no picture yet; the next one only if that fails. */
    private fun copyNeighbour(pages: List<ReaderPage?>) {
        val session = bound ?: return
        if (slide != null || turnJob?.isActive == true || prefetchJob?.isActive == true) return
        val waiting = pages.filterNotNull().filter { cachedFrame(it) == null }
        if (waiting.isEmpty()) return
        val token = prefetchToken
        prefetchJob = viewModelScope.launch {
            for (page in waiting) {
                val loaded = loadPageImage(session, page)
                if (bound !== session || token != prefetchToken) return@launch
                if (loaded == null) {
                    // A turn that began meanwhile may slide by now.
                    if (slide != null || turnJob?.isActive == true) return@launch
                    continue
                }
                cache[keyOf(page)] = loaded
                publishNeighbours()
                return@launch
            }
        }
    }

    private fun snapshotSlide() {
        val active = slide ?: return
        slide = null
        slideTiming = null
        current = active.to
        publishState()
    }

    private fun logTurn(timing: SlideTiming) {
        val settled = timing.tapMark.elapsedNow().inWholeNanoseconds
        val first = timing.firstFrameNanos?.let(::ms) ?: "n/a"
        platform.logDebug(
            "ReaderPerf",
            "turn page=${timing.page.page} first=${first}ms settle=${ms(settled)}ms " +
                "copy=${ms(timing.copyNanos)}ms decode=${ms(timing.decodeNanos)}ms",
        )
    }

    private fun ms(nanos: Long): String {
        val tenths = (nanos.coerceAtLeast(0) + 50_000) / 100_000
        return "${tenths / 10}.${tenths % 10}"
    }

    private fun bindSession(
        session: ReaderSession,
        openedScreen: ReaderScreen? = null,
        openedAppDark: Boolean? = null,
        browsing: Boolean = false,
    ) {
        if (bound === session) {
            if (browsing) readaloud.browse(slide?.to?.page ?: current?.page)
            if (!_state.value.visible) _state.update { it.copy(visible = true) }
            resizeBoundToLatest(session)
            applyPendingOrLatestAppDark(session)
            return
        }
        teardownSession()
        bound = session
        // Also on: the session may have been left off by a screen that is gone.
        session.keepNeighbours(!_state.value.neighboursDropped)
        // One already open may still show the page it had before its jump.
        if (browsing) readaloud.browse(session.page.value)
        annotationController.bind(session)
        leaving = false
        sessionOpenedScreen = openedScreen
        sessionAppDark = openedAppDark
        _state.update {
            it.copy(
                visible = true,
                barsVisible = false,
                sheet = null,
                chrome = null,
                appDark = openedAppDark ?: latestAppDark ?: it.appDark,
            )
        }
        updateCovered()
        if (_state.value.settings == null) viewModelScope.launch { settingsStore.load() }
        resizeBoundToLatest(session)
        applyPendingOrLatestAppDark(session)
        sessionJobs += viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            session.narration.collect { narration ->
                if (bound !== session) return@collect
                if (narration != null) readaloud.open(session, narration) else readaloud.withdraw(session)
            }
        }
        sessionJobs += viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            session.layout.collect { layout ->
                if (layout != null && bound === session) onLayout(session, layout)
            }
        }
        val pages = Channel<ReaderPage>(Channel.UNLIMITED)
        sessionJobs += viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            for (page in pages) {
                if (bound === session) handlePage(session, page)
            }
        }
        sessionJobs += viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            session.page.collect { page ->
                if (page != null && bound === session) pages.trySend(page)
            }
        }
        sessionJobs += viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            session.contents.collect { contents ->
                if (bound !== session) return@collect
                _state.update {
                    // The sheet was opened before a big book's contents were read.
                    val arrived = (it.sheet == ReaderSheet.Contents || it.sheet == ReaderSheet.Annotations) &&
                        it.contents?.entries.isNullOrEmpty()
                    it.copy(
                        contents = contents,
                        contentsExpanded = if (arrived) {
                            initialContentsExpanded(contents, it.page?.page)
                        } else {
                            it.contentsExpanded
                        },
                    )
                }
            }
        }
        sessionJobs += viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            session.events.collect { event ->
                if (bound === session) onEvent(session, event)
            }
        }
        sessionJobs += viewModelScope.launch {
            combine(core.companions.pairs, core.library.librarySnapshot) { _, _ -> }.collectLatest {
                val info = core.companions.companion(session.bookId, CompanionConsumer.Reader) ?: return@collectLatest
                val audiobook = info.companion?.book?.takeIf { it.available }?.id
                val previous = _state.value.audiobook
                if (previous != null && previous != audiobook) dismissHandoff()
                _state.update { it.copy(audiobook = audiobook) }
            }
        }
        // Adopt any history kept by a live session across activity recreation.
        refreshReturnHistory(session)
    }

    private fun resizeBoundToLatest(session: ReaderSession) {
        val screen = latestScreen ?: return
        if (sessionOpenedScreen == screen) return
        sessionOpenedScreen = screen
        session.resize(screen)
    }

    private fun applyPendingOrLatestAppDark(session: ReaderSession) {
        val dark = latestAppDark ?: return
        if (sessionAppDark == dark) return
        if (themeChangeBlocked()) {
            pendingAppDark = dark
            return
        }
        applyAppDark(session, dark)
    }

    private fun teardownSession() {
        endFinish()
        dropWaitingTap()
        readaloud.close()
        bound = null
        activeSearchId = null
        highestSearchId = 0
        newestPreview = 0L
        endedPreviews = 0L
        heldPreviewGeneration = null
        pendingLongPress = null
        pendingLinkTap = null
        covered = false
        noteEditorCovered = false
        viewerToken++
        resetLookup()
        returnHistoryToken++
        releaseViewer(_state.value.viewer)
        annotationController.unbind()
        sessionJobs.forEach { it.cancel() }
        sessionJobs.clear()
        turnJob?.cancel()
        turnJob = null
        turnWaiter = null
        turnWaiterBefore = null
        activeTurn = null
        pendingTurns.clear()
        prefetchJob?.cancel()
        prefetchJob = null
        prefetchToken++
        slide = null
        slideTiming = null
        current = null
        sessionOpenedScreen = null
        sessionAppDark = null
        pendingAppDark = null
        fontsLanguage = null
        settingsStore.setBookLanguage(null)
        saveFailureReported = false
        cache.clear()
        platform.dropKept()
        neighbourPrev = null
        neighbourNext = null
        turnedForward = true
        presented = null
        handoffJob?.cancel()
        handoffAsk = null
        handoffPage = null
        dropFixedPlace()
        publishNeighbours()
        _state.update {
            it.copy(
                layout = null,
                chrome = null,
                fixedViewport = null,
                fixedZoom = null,
                page = null,
                pageText = null,
                pageWords = null,
                slide = null,
                barsVisible = false,
                sheet = null,
                search = null,
                canGoBack = false,
                returnHistory = ReturnHistory(),
                footnote = null,
                lookup = null,
                externalLink = null,
                viewer = null,
                finish = null,
                contents = null,
                notice = null,
                textPreview = null,
                syncOffer = null,
                handoff = null,
                audiobook = null,
            )
        }
    }

    private fun onEvent(session: ReaderSession, event: ReaderEvent) {
        when (event) {
            is ReaderEvent.Chrome -> _state.update {
                if (it.layout == null || event.chrome.generation == it.layout.generation) {
                    it.copy(chrome = event.chrome)
                } else {
                    it
                }
            }
            is ReaderEvent.NeighbourReady -> {
                val target = slide?.to?.page ?: current?.page ?: return
                // A lookup may have found it already.
                if (event.page == neighbourPrev || event.page == neighbourNext) return
                if (event.page.generation == target.generation) requestNeighbours(session, target, drawnLater = true)
            }
            is ReaderEvent.CueLocated -> readaloud.located(event)
            is ReaderEvent.PageCues -> readaloud.pageCues(event)
            is ReaderEvent.PageTextReady -> _state.update {
                if (event.text.matches(it.page?.page)) {
                    it.copy(pageText = event.text)
                } else {
                    it
                }
            }
            is ReaderEvent.PageWordsReady -> _state.update {
                val shown = it.page?.page
                if (shown != null && event.words.generation == shown.generation && event.words.page == shown.page) {
                    it.copy(pageWords = event.words)
                } else {
                    it
                }
            }
            is ReaderEvent.Preview -> onTextPreview(session, event)
            is ReaderEvent.OpenFailed -> {
                platform.logDebug("Reader", "open failed: ${event.reason} (${event.detail})")
                activeSearchId = null
                val oldViewer = _state.value.viewer
                _state.update {
                    it.copy(
                        visible = false,
                        failure = event.reason,
                        barsVisible = false,
                        sheet = null,
                        search = null,
                        canGoBack = false,
                        footnote = null,
                        externalLink = null,
                        viewer = null,
                        contents = null,
                    )
                }
                pendingLinkTap = null
                pendingLongPress = null
                covered = false
                noteEditorCovered = false
                viewerToken++
                releaseViewer(oldViewer)
                session.requestClose()
            }
            is ReaderEvent.FixedViewport -> {
                // The layout comes by a flow of its own, which may lag behind.
                val layout = session.layout.value
                if (layout?.generation == event.viewport.generation &&
                    _state.value.layout?.generation != layout.generation
                ) {
                    onLayout(session, layout)
                }
                if (event.viewport.generation == _state.value.layout?.generation) {
                    _state.update { it.copy(fixedViewport = event.viewport) }
                    if (event.viewport.continuous) fixedPlace.onViewport(event.viewport)
                }
            }
            is ReaderEvent.FixedArea -> {
                if (event.area.generation == session.layout.value?.generation) fixedAreas.load(session, event.area)
            }
            is ReaderEvent.FixedViewStep -> {
                showNotice(
                    ReaderMessage.FixedViewStep,
                    mapOf(
                        "page" to event.page.toString(),
                        "view" to event.view.toString(),
                        "views" to event.views.toString(),
                    ),
                )
            }
            is ReaderEvent.EndReached -> openFinish(session, event.notesFollow)
            is ReaderEvent.Failed -> {
                platform.logDebug("Reader", "reader failed: ${event.detail}")
                chapterStep = null
                if (heldPreviewGeneration != null) dropTextPreview()
                releaseTurnWaiter()
                showNotice(ReaderMessage.Failed)
            }
            is ReaderEvent.PageFailed -> {
                platform.logDebug("Reader", "page ${event.page} failed: ${event.detail}")
                chapterStep = null
                if (heldPreviewGeneration != null) dropTextPreview()
                releaseTurnWaiter()
                showNotice(ReaderMessage.PageFailed)
            }
            is ReaderEvent.SaveFailed -> {
                platform.logDebug("Reader", "save failed: ${event.detail}")
                if (!saveFailureReported) {
                    saveFailureReported = true
                    showNotice(ReaderMessage.SaveFailed)
                }
            }
            ReaderEvent.SaveRecovered -> saveFailureReported = false
            is ReaderEvent.Annotations -> annotationController.onEvent(event)
            is ReaderEvent.Selection -> {
                annotationController.onEvent(event)
                // A new layout dropped the passage: the palette has nothing left to save.
                if (event.selection == null && _state.value.sheet == ReaderSheet.HighlightPalette) dismissSheet()
            }
            is ReaderEvent.Search -> onSearchSnapshot(event.search)
            is ReaderEvent.SearchHit -> onSearchHitMark(event.hit)
            is ReaderEvent.HighlightAdjust -> annotationController.onEvent(event)
            is ReaderEvent.Footnote -> onFootnote(event.footnote)
            is ReaderEvent.ExternalLink -> onExternalLink(event.url)
            is ReaderEvent.LinkJump -> onLinkJump()
            is ReaderEvent.SyncOffer -> onSyncOffer(session, event.offer)
            is ReaderEvent.Back -> {
                if (!event.canGoBack) {
                    _state.update {
                        it.copy(canGoBack = false, returnHistory = ReturnHistory())
                    }
                } else {
                    _state.update { it.copy(canGoBack = true) }
                    refreshReturnHistory(session)
                }
            }
            is ReaderEvent.Image -> onImage(session, event.image)
            is ReaderEvent.ImageFailed -> {
                platform.logDebug("Reader", "image failed: " + event.detail)
                if (_state.value.viewer != null) {
                    closeViewer()
                    showNotice(ReaderMessage.ImageFailed)
                }
            }
            is ReaderEvent.AnnotationsLoadFailed -> {
                platform.logDebug("Reader", "annotations load failed: ${event.detail}")
                annotationController.onAnnotationsLoadFailed()
                showNotice(ReaderMessage.AnnotationsLoadFailed)
            }
            is ReaderEvent.AnnotationsSaveFailed -> {
                platform.logDebug("Reader", "annotations save failed: ${event.detail}")
                showNotice(ReaderMessage.AnnotationsSaveFailed)
            }
            is ReaderEvent.BookmarkFailed -> {
                platform.logDebug("Reader", "bookmark failed: ${event.detail}")
                showNotice(ReaderMessage.BookmarkFailed)
            }
            is ReaderEvent.AnnotationsExported -> annotationController.onExported(event.path)
            is ReaderEvent.AnnotationsExportFailed -> {
                platform.logDebug("Reader", "annotations export failed: ${event.detail}")
                annotationController.onExportFailed()
                showNotice(ReaderMessage.ExportFailed)
            }
            is ReaderEvent.Closed -> {}
            ReaderEvent.WorkerGone -> {
                platform.logDebug("Reader", "reader worker gone")
                releaseTurnWaiter()
            }
        }
    }

    private fun onFootnote(footnote: ReaderFootnote) {
        val anchor = pendingLinkTap ?: latestScreen?.let { it.width / 2 to it.height / 2 } ?: (0 to 0)
        pendingLinkTap = null
        _state.update {
            it.copy(footnote = ReaderFootnoteUi(footnote, anchor.first, anchor.second), barsVisible = false)
        }
        updateCovered()
    }

    private fun onExternalLink(url: String) {
        pendingLinkTap = null
        _state.update { it.copy(externalLink = url) }
        updateCovered()
    }

    private fun onLinkJump() {
        pendingLinkTap = null
        pendingLongPress = null
        cancelTurnWork()
        if (_state.value.search?.view == ReaderSearchView.Bar) closeSearch()
        val current = _state.value
        if (current.barsVisible || current.sheet != null || current.footnote != null) {
            _state.update { it.copy(barsVisible = false, sheet = null, footnote = null) }
            updateCovered()
        }
    }

    /**
     * A preview image from the book thread. Only the newest request's image is
     * shown: an older one arriving after a save, a cancel or a newer request
     * must never replace it.
     */
    private fun onTextPreview(session: ReaderSession, event: ReaderEvent.Preview) {
        val id = event.requestId
        if (id <= endedPreviews) return
        viewModelScope.launch {
            val decoded = try {
                platform.decodePreview(event.pixels)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "decoding a text preview failed: $e")
                null
            }
            // Ended, or a newer image was decoded first.
            if (bound !== session || id <= endedPreviews) return@launch
            if (id <= (_state.value.textPreview?.requestId ?: 0L)) return@launch
            heldPreviewGeneration = null
            _state.update { it.copy(textPreview = ReaderTextPreview(id, decoded?.bitmap)) }
        }
    }

    private fun onImage(session: ReaderSession, image: ReaderImage) {
        if (_state.value.viewer == null) return
        val token = viewerToken
        viewModelScope.launch {
            val decoded = try {
                platform.decodeImage(image)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                platform.logDebug("Reader", "decoding an image failed: $e")
                null
            }
            if (bound !== session || token != viewerToken || _state.value.viewer == null) {
                if (decoded != null) platform.releaseImage(decoded.bitmap)
                return@launch
            }
            if (decoded == null) {
                closeViewer()
                showNotice(ReaderMessage.ImageFailed)
            } else {
                _state.update { it.copy(viewer = ReaderImageViewer.Shown(decoded.bitmap)) }
            }
        }
    }

    private fun releaseTurnWaiter() {
        val waiter = turnWaiter ?: return
        turnWaiter = null
        turnWaiterBefore = null
        activeTurn = null
        waiter.complete(Unit)
    }

    private fun showNotice(
        message: ReaderMessage,
        args: Map<String, String> = emptyMap(),
        action: ReaderNoticeAction? = null,
    ) {
        _state.update { it.copy(notice = ReaderNotice(++noticeSequence, message, args, action)) }
    }

    fun noticeShown(id: Long) {
        _state.update { if (it.notice?.id == id) it.copy(notice = null) else it }
    }

    private fun onLayout(session: ReaderSession, layout: ReaderLayout) {
        val previous = _state.value.layout
        if (previous?.generation != layout.generation) {
            readaloud.layout(layout.generation)
            annotationController.onLayoutChanged(layout.generation)
            pendingLinkTap = null
            pendingLongPress = null
            viewerToken++
            val search = _state.value.search
            val staleSearch = search != null &&
                search.snapshot != null &&
                search.snapshot.generation != layout.generation
            if (staleSearch) closeSearchFromRust()
            // A relayout clears the search in Rust, unless the search caused it
            // (two columns becoming one) and has already answered for it.
            if (search?.snapshot?.generation != layout.generation) activeSearchId = null
            pendingTurns.clear()
            turnJob?.cancel()
            turnJob = null
            turnWaiter = null
            turnWaiterBefore = null
            activeTurn = null
            prefetchJob?.cancel()
            prefetchJob = null
            prefetchToken++
            slide = null
            slideTiming = null
            cache.clear()
            neighbourPrev = null
            neighbourNext = null
            presented = null
            // A preview belongs to the layout it was asked for; a real layout
            // (a save, a cancel or Rust ending it on leave) drops it. A saved
            // one's image stays until this layout's page is there.
            endedPreviews = newestPreview
            publishNeighbours()
            _state.update {
                it.copy(
                    layout = layout,
                    fixedViewport = if (layout.fixed) it.fixedViewport?.takeIf { v -> v.generation == layout.generation } else null,
                    slide = null,
                    footnote = null,
                    // A shown picture doesn't depend on the layout. Rust drops one still loading.
                    viewer = it.viewer as? ReaderImageViewer.Shown,
                    textPreview = it.textPreview.takeIf { heldPreviewGeneration != null },
                )
            }
            updateCovered()
        } else {
            _state.update { it.copy(layout = layout) }
        }
        val language = layout.language.trim().ifEmpty { null }
        if (language != fontsLanguage) {
            fontsLanguage = language
            settingsStore.setBookLanguage(language)
            refreshFonts()
        } else if (settingsStore.fonts.value.isEmpty()) {
            refreshFonts()
        }
    }

    private suspend fun handlePage(session: ReaderSession, page: ReaderPage) {
        if (bound !== session) return
        val layoutNow = session.layout.value ?: return
        if (layoutNow.generation != page.generation) return
        if (_state.value.layout?.generation != layoutNow.generation) onLayout(session, layoutNow)
        val key = keyOf(page)
        chapterStep = null
        if (layoutNow.continuous) {
            // The drawn area shows it; the page before stays until there is one.
            cache.clear()
            platform.dropKept()
            prefetchJob?.cancel()
            prefetchToken++
            neighbourPrev = null
            neighbourNext = null
            slide = null
            slideTiming = null
            current = ReaderPageImage(page, current?.bitmap.takeIf { fixedPlace.shown == null })
            publishState()
            publishNeighbours()
            releaseTurnWaiter()
            return
        }
        // Drawn again since, as while a zoomed page is moved: Rust gives only the newest picture, and
        // tells of it after this one.
        val latest = session.page.value
        if (latest != null && keyOf(latest) == key && latest.revision > page.revision) return
        // A slide's own target updates in place; the slide goes on.
        val shown = listOfNotNull(current, slide?.to).firstOrNull { keyOf(it.page) == key }
        if (shown != null) {
            // A jump back to the page a slide is leaving, as to the audio's place: the slide ends there.
            val undone = slide?.takeIf {
                turnWaiter == null && keyOf(it.from.page) == key && keyOf(it.to.page) != key
            }
            if (undone != null) {
                slide = null
                slideTiming = null
                current = undone.from
                publishState()
                requestNeighbours(session, page, left = keyOf(undone.to.page))
            }
            if (shown.page.revision == page.revision) {
                if (shown.page != page) {
                    if (current?.page?.let(::keyOf) == key) current = shown.copy(page = page)
                    if (slide != null) {
                        slide = slide?.let {
                            it.copy(
                                from = if (keyOf(it.from.page) == key) it.from.copy(page = page) else it.from,
                                to = if (keyOf(it.to.page) == key) it.to.copy(page = page) else it.to,
                            )
                        }
                    }
                    publishState()
                }
                if (undone != null) presentIfSettled()
                return
            }
            val loaded = loadPageImage(session, page) { return }
            if (bound !== session) return
            if (loaded == null) {
                platform.logDebug("Reader", "no new picture of page ${page.page}")
                if (turnWaiterBefore == key) releaseTurnWaiter()
                showNotice(ReaderMessage.PageFailed)
                return
            }
            cache[key] = loaded
            if (current != null && keyOf(current!!.page) == key) current = loaded.frame
            if (slide != null) {
                slide = slide?.let {
                    it.copy(
                        from = if (keyOf(it.from.page) == key) loaded.frame else it.from,
                        to = if (keyOf(it.to.page) == key) loaded.frame else it.to,
                    )
                }
            }
            publishState()
            publishNeighbours()
            presentIfSettled()
            if (turnWaiterBefore == key) releaseTurnWaiter()
            return
        }
        // It may be the neighbour being copied right now; another one's copy would go first anyway.
        prefetchJob?.join()
        if (bound !== session || session.layout.value?.generation != page.generation) return
        val loaded = loadPageImage(session, page) {
            // Rust draws the page again and tells of it, or fails: a turn waits for that.
            if (bound === session) platform.logDebug("Reader", "page ${page.page} is drawn again")
            return
        }
        if (bound !== session) return
        if (loaded == null) {
            platform.logDebug("Reader", "no picture of page ${page.page} of generation ${page.generation}")
            releaseTurnWaiter()
            showNotice(ReaderMessage.PageFailed)
            return
        }
        val waiter = turnWaiter
        val completingTurn = waiter != null && turnWaiterBefore != key
        if (completingTurn) {
            val request = activeTurn
            turnedForward = request?.forward ?: true
            val from = current
            if (from == null) {
                cache.clear()
                cache[key] = loaded
                current = loaded.frame
                slide = null
                slideTiming = null
                publishState()
                presentIfSettled()
                requestNeighbours(session, page)
            } else {
                evictExcept(setOf(key, keyOf(from.page)))
                cache[key] = loaded
                if (slide != null) snapshotSlide()
                val fromImage = current ?: from
                if (pageAnimationEnabled()) {
                    val id = ++slideSequence
                    slide = ReaderSlide(
                        id = id,
                        from = fromImage,
                        to = loaded.frame,
                        forward = request?.forward ?: true,
                        initialProgress = request?.initialProgress ?: 0f,
                    )
                    slideTiming = SlideTiming(
                        tapMark = request?.tapMark ?: TimeSource.Monotonic.markNow(),
                        copyNanos = loaded.copyNanos,
                        decodeNanos = loaded.decodeNanos,
                        page = page,
                    )
                    current = fromImage
                    publishState()
                    requestNeighbours(session, page)
                } else {
                    // Animation off: the turned page is current at once, with no slide to settle.
                    slide = null
                    slideTiming = null
                    current = loaded.frame
                    publishState()
                    presentIfSettled()
                    requestNeighbours(session, page, left = keyOf(fromImage.page))
                }
            }
            turnWaiter = null
            turnWaiterBefore = null
            waiter.complete(Unit)
        } else {
            // The page left may be beside this one, as when a readaloud goes on to the next page: Rust
            // would have to draw it again.
            val left = (slide?.to ?: current)?.page?.let(::keyOf)
            evictExcept(setOfNotNull(key, left))
            cache[key] = loaded
            slide = null
            slideTiming = null
            current = loaded.frame
            publishState()
            presentIfSettled()
            requestNeighbours(session, page, left = left)
        }
    }

    /**
     * Copies [page]'s picture, unless it was copied already; null when that failed. [onRedrawn]: Rust
     * has no pixels of it to give now ([ReaderSession.pixels]), which is no failure.
     */
    private suspend inline fun loadPageImage(
        session: ReaderSession,
        page: ReaderPage,
        onRedrawn: () -> Unit = {},
    ): CachedFrame? {
        cachedFrame(page)?.let { return it }
        val copyStart = TimeSource.Monotonic.markNow()
        val pixels: LentPixels? = try {
            session.pixels(page)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            platform.logDebug("Reader", "page pixels failed: $e")
            return null
        }
        val copyNanos = copyStart.elapsedNow().inWholeNanoseconds
        if (pixels == null) {
            onRedrawn()
            return null
        }
        val decodeStart = TimeSource.Monotonic.markNow()
        val decoded: PageBitmap? = try {
            pixels.use { platform.loadPage(it) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            platform.logDebug("Reader", "page decode failed: $e")
            null
        }
        val decodeNanos = decodeStart.elapsedNow().inWholeNanoseconds
        if (decoded == null) return null
        return CachedFrame(ReaderPageImage(page, decoded.bitmap), page.revision, copyNanos, decodeNanos)
    }

    /** The page's picture, if it was copied since the page last changed. */
    private fun cachedFrame(page: ReaderPage): CachedFrame? =
        cache[keyOf(page)]?.takeIf { it.revision == page.revision && it.frame.page.generation == page.generation }

    /**
     * The app went out of sight: only what the screen shows stays, with both pages of a slide. The
     * neighbours come back once the page was drawn again ([onPageRested]).
     */
    private fun dropNeighbours() {
        prefetchJob?.cancel()
        prefetchToken++
        neighbourPrev = null
        neighbourNext = null
        evictExcept(listOfNotNull(current, slide?.to).map { keyOf(it.page) }.toSet())
        publishNeighbours()
        _state.update { it.copy(neighboursDropped = true) }
        fixedAreas.trim()
        bound?.trimMemory()
        bound?.keepNeighbours(false)
    }

    /**
     * Looks up the neighbours; [onPageRested] copies them, so that no upload lands inside a slide.
     * With [drawnLater], one of the same [target]'s was drawn only now: the other keeps its picture,
     * which a finger may be dragging in, and a copy under way. The picture of [left], the page before
     * [target], stays until it is known whether that is a neighbour.
     */
    private fun requestNeighbours(
        session: ReaderSession,
        target: ReaderPage,
        drawnLater: Boolean = false,
        left: PageKey? = null,
    ) {
        if (bound !== session) return
        val targetKey = keyOf(target)
        val copying = prefetchJob.takeIf { drawnLater }
        if (!drawnLater) {
            val displayed = current?.let { keyOf(it.page) }?.takeIf { it.generation == target.generation }
            evictExcept(setOfNotNull(targetKey, displayed, left.takeUnless { _state.value.neighboursDropped }))
            neighbourPrev = null
            neighbourNext = null
            publishNeighbours()
            prefetchJob?.cancel()
            prefetchToken++
        }
        val token = prefetchToken
        if (_state.value.neighboursDropped) return
        prefetchJob = viewModelScope.launch {
            copying?.join()
            if (token != prefetchToken) return@launch
            val prev = neighbourOf(session, false)
            val next = neighbourOf(session, true)
            if (bound !== session || token != prefetchToken) return@launch
            neighbourPrev = prev
            neighbourNext = next
            evictExcept(setOfNotNull(targetKey, prev?.let(::keyOf), next?.let(::keyOf)))
            publishNeighbours()
        }
    }

    private suspend fun neighbourOf(session: ReaderSession, forward: Boolean): ReaderPage? = try {
        session.neighbour(forward)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        null
    }

    private fun evictExcept(keep: Set<PageKey>) {
        val iterator = cache.keys.iterator()
        while (iterator.hasNext()) {
            if (iterator.next() !in keep) iterator.remove()
        }
    }

    private fun publishState() {
        current?.page?.let(readaloud::page)
        val held = heldPreviewGeneration
        if (held != null && current?.page?.generation?.let { it != held } == true) dropTextPreview()
        _state.update {
            val freshPageText = it.pageText?.takeIf { text -> text.matches(current?.page) }
            val freshPageWords = it.pageWords?.takeIf { words ->
                words.generation == current?.page?.generation && words.page == current?.page?.page
            }
            it.copy(
                page = current,
                slide = slide,
                pageText = freshPageText,
                pageWords = freshPageWords,
                // Out of Continuous, the area stays until the page's own bitmap is there.
                fixedZoom = it.fixedZoom?.takeIf { _ ->
                    it.layout?.continuous == true || current != null && current?.bitmap == null
                },
            )
        }
        // A rotation while Select text is open drops its words: ask for the new page's.
        val shown = current?.page?.let { it.generation to it.page }
        if (_state.value.sheet == ReaderSheet.SelectText && shown != null && shown != pageWordsFor) {
            pageWordsFor = shown
            bound?.requestPageWords()
        }
        if (_state.value.fixedZoom == null && _state.value.layout?.continuous != true) dropFixedPlace()
    }

    private fun dropFixedPlace() {
        fixedAreas.clear()
        fixedPlace.clear()
        savingOnTheWay?.cancel()
        shownPlace = null
        drawnPlace = null
        shownPlacePage = null
    }

    private fun publishNeighbours() {
        neighbours.show(previous = neighbourImage(neighbourPrev), next = neighbourImage(neighbourNext))
    }

    /** A neighbour while the layout is still its own; without a picture until it is copied. */
    private fun neighbourImage(page: ReaderPage?): ReaderPageImage? =
        page?.takeIf { it.generation == _state.value.layout?.generation }
            ?.let { cachedFrame(it)?.frame ?: ReaderPageImage(it, null) }

    private fun presentIfSettled() {
        if (appScreenCovered) return
        val session = bound ?: return
        if (slide != null) return
        val frame = current ?: return
        val layout = session.layout.value ?: return
        if (layout.continuous) {
            shownPlace?.let { presentPlace(it, settled = fixedPlace.atRest) }
            return
        }
        val page = frame.page
        if (page.generation != layout.generation) return
        val key = keyOf(page)
        val latest = session.page.value
        if (latest != null && keyOf(latest) != key) return
        // Not between quick turns, nor while the next one is awaited.
        if (pendingTurns.isEmpty() && (turnWaiter == null || turnWaiterBefore != key)) readaloud.rested()
        val stamp = key to page.revision
        if (presented == stamp) return
        presented = stamp
        session.presented(page)
        onPagePresented(session, key)
        refreshReturnHistory(session)
    }

    private fun keyOf(page: ReaderPage) = PageKey(page.generation, page.page, page.part)

    override fun onCleared() {
        // A cancelled view-model scope must still let the app-scoped book close.
        (bound ?: core.reader.value)?.requestClose()
        releaseViewer(_state.value.viewer)
        retiredViewerImages.forEach(platform::releaseImage)
        retiredViewerImages.clear()
        super.onCleared()
    }
}
