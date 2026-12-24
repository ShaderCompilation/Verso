package app.versoreader.shared.core

import androidx.compose.ui.graphics.ImageBitmap
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

/**
 * One open book, over Rust's session. Calls run on the bridge dispatcher in
 * the order they are made. Page numbers count from 0 and belong to a layout
 * generation, so [page] and [contents] go with a [layout] of the same one.
 * Once [close] has answered, or [ReaderEvent.Closed] came, calls do nothing.
 */
interface ReaderSession {
    val bookId: String

    /** How many characters a note keeps; Rust cuts anything longer. */
    val noteLimit: Int

    /** The latest layout; null until the book is laid out. */
    val layout: StateFlow<ReaderLayout?>

    /** The latest table of contents. */
    val contents: StateFlow<ReaderContents?>

    /** The page to show: turns and jumps set it once it is drawn; `revision` changes when it is redrawn. */
    val page: StateFlow<ReaderPage?>

    /** Everything else, kept in order for one collector; ends after [ReaderEvent.Closed]. */
    val events: Flow<ReaderEvent>

    /**
     * The finish this session marked while the finish screen hasn't been asked
     * for since; null otherwise. Still there once the book is closed.
     */
    val unseenFinish: StateFlow<FinishUndo?>

    /**
     * Turns one page, or one part of a PDF page; false at either end of the book or while it is
     * laid out. Forward from the end brings [ReaderEvent.EndReached].
     */
    suspend fun turn(forward: Boolean): Boolean

    /** Reads on into the pages after the last counted one; does nothing when there are none. */
    fun continueToNotes()

    /**
     * Takes back the book's latest finish, keeping earlier reads, sessions, the pin and the place.
     * False when it isn't finished or the book is closed ([BookActions.undoFinish] then).
     */
    suspend fun undoFinish(): Boolean

    /**
     * Reads this finished book again from its beginning: the book opens, or goes back, to its
     * first page, and the re-read is recorded once that page reaches the screen. Nothing is
     * written before then, so a failed open changes nothing.
     */
    fun startReread()

    /** Chooses this book's reading direction and saves it; a new layout follows. */
    fun setReadingDirection(direction: ReadingDirection)

    /**
     * Chooses this book's dictionary group, or null to let its language
     * decide again; lookups use it from the next one.
     */
    fun setDictionarySet(setId: String?)

    /** This book's dictionary group, or null while its language decides. */
    suspend fun dictionarySet(): String?

    /** The book's languages for Wikipedia and translation; null before it is open. */
    suspend fun onlineLanguages(): ReaderOnlineLanguages?

    /** Chooses this book's Wikipedia and saves it. */
    fun setWikipediaLanguage(code: String)

    /** Saves a per-book view override for this PDF or comic; a new layout follows. */
    fun setFixedView(view: FixedPageView) {}

    /** Removes this PDF or comic's per-book override so it follows the shared defaults again. */
    fun resetFixedView() {}

    /** Current viewport geometry and fractional pan for the open fixed-page book. */
    suspend fun fixedViewport(): FixedViewport? = null

    /** Updates fractional pan (0..1) on the current fixed page without a relayout. */
    fun setFixedPan(panX: Float, panY: Float) {}

    /** Updates fit, zoom (100..500) and fractional pan (0..1) without a relayout. */
    fun setFixedZoomPan(fit: FixedFit, zoom: Int, panX: Float, panY: Float) {}

    /** Applies the double-tap zoom/fit toggle at viewport pixels ([tapX], [tapY]). */
    fun doubleTapFixed(tapX: Float, tapY: Float) {}

    /** Commits a pinch gesture keeping ([fromX], [fromY]) anchored at ([toX], [toY]) while scaling by [factor]. */
    fun commitFixedPinch(fromX: Float, fromY: Float, toX: Float, toY: Float, factor: Float) {}

    /**
     * The screen moved the place it has as [placeId] to [page] at ([panX], [panY]), by ([dx], [dy])
     * pixels since the last time, positive down and forward. Ignored once Rust set another place.
     */
    fun moveFixedPlace(placeId: Long, page: Int, panX: Float, panY: Float, dx: Float, dy: Float) {}

    /** A pull past the end of a Continuous book, made from rest there, which opens Finish. */
    fun pullPastEnd() {}

    /**
     * Takes the pixels of the drawn area [area], once; close them as soon as they are copied. Null
     * when a newer area is on its way instead. A caller cancelled before it has them needs to close
     * nothing.
     */
    suspend fun areaPixels(area: Long): LentPixels? = null

    /**
     * The screen showed this place of [area]: [page] leading, at ([panX], [panY]). In Continuous it
     * takes the place of [presented], and only such a place is saved or counted. False when part of
     * what it shows isn't drawn.
     */
    suspend fun presentedPlace(area: Long, page: Int, panX: Float, panY: Float, settled: Boolean): Boolean = false

    /** The system asks for memory back: frees what no page needs right now. */
    fun trimMemory() {}

    /**
     * Sets this book's leave-notes-out-of-progress switch, saving it with the
     * book. Refused when it would leave no page counting toward progress; fixed
     * pages and books with no marked notes are unavailable.
     */
    suspend fun setHideNotes(on: Boolean): ExclusionChange

    /**
     * Leaves a contents entry out of progress ([leftOut]), or counts it in
     * again, saving the book's list. Refused when leaving it out would leave
     * no page counting toward progress; fixed pages and unresolved entries are
     * unavailable.
     */
    suspend fun setSectionLeftOut(position: String, level: Int, leftOut: Boolean): ExclusionChange

    /** The page a turn would land on, once it is drawn. */
    suspend fun neighbour(forward: Boolean): ReaderPage?

    /**
     * Lends a drawn page's pixels; close them as soon as they are copied. Null when the page isn't
     * kept any more. A caller cancelled before it has them needs to close nothing.
     */
    suspend fun pixels(page: ReaderPage): LentPixels?

    fun goToPage(page: Int)

    /** Jumps to [page] (1-based) in the selected page numbering (screen or book pages). */
    fun goToNumberedPage(page: Int)

    /** Jumps to a share of the book, in basis points (0..10000). */
    fun goToProgress(progress: Int)

    /** Jumps to a position, such as a [ContentsEntry]'s. */
    fun goToPosition(position: String)

    /** Jumps to a position for [why], which decides how the return history keeps the place left. */
    fun jumpToPosition(position: String, why: ReaderJump)

    /** The return history for the Return button: places, newest page and label, and turns since jumping. */
    suspend fun returnHistory(): ReturnHistory

    /** Clears the return history. */
    suspend fun clearReturnHistory(): Boolean

    /**
     * [page] reached the screen and settled there. Only this saves the
     * reading place; a page of an old layout saves nothing.
     */
    fun presented(page: ReaderPage)

    /** Bars, a sheet or a dialog cover the page, so reading time stops. */
    fun setCovered(covered: Boolean)

    /** The app left the screen: saves everything; true once it is written, even if the caller is cancelled. */
    suspend fun background(): Boolean

    /** The page is read again after [background]. [appReturned]: the app came back to the front, so sync checks again. */
    fun foreground(appReturned: Boolean = false)

    /**
     * The screen was touched, whatever for: another device's position that arrives after this
     * comes as a pill, never as a card or a move.
     */
    fun touched()

    /** Goes to the position offered ([ReaderEvent.SyncOffer]), keeping the way back; false when it is gone. */
    suspend fun acceptSyncOffer(): Boolean

    /** Stays here, so it isn't offered again; also closes the notice of a move. */
    suspend fun dismissSyncOffer(): Boolean

    /** The saved settings changed: a new [layout] follows when they touch the page. */
    fun settingsChanged()

    /**
     * Lays the current passage out with unsaved text settings and returns the
     * request id the [ReaderEvent.Preview] carrying its pixels will have; the
     * newest request wins. Null on fixed pages, before the first page, or when
     * the book can't lay out in part: the caller then saves without a preview.
     * Nothing of a preview is presented, cached or saved.
     */
    suspend fun previewTypography(typography: TypographySettings): Long?

    /**
     * Ends a preview without saving, leaving the reader on the page and layout
     * it had. Saving the settings instead relayouts at the same anchor.
     */
    fun endPreview()

    /** The app switched between light and dark (including black) mode without saving settings. */
    fun setAppDark(dark: Boolean)

    /** The page area has a new size; a new [layout] follows. */
    fun resize(screen: ReaderScreen)

    /** Saves and closes the book, even if the caller is cancelled; true once its place is written. */
    suspend fun close(): Boolean

    /**
     * Closes the book now without waiting; [close] waits for that close.
     * A cancelled view-model scope can still call this.
     */
    fun requestClose()

    /** Starts a word selection at page pixel (x, y); the [ReaderEvent.Selection] event carries it. */
    fun startSelection(x: Int, y: Int)

    /** Starts dragging [handle] of the active selection. */
    fun beginHandleDrag(handle: SelectionHandle)

    /** Moves the dragged end to page pixel (x, y); updates coalesce while a request is in flight. */
    fun dragSelection(x: Int, y: Int)

    /** Ends the touch holding the selection (a handle drag or the long-press extension). */
    fun endHandleDrag()

    /** Cancels an active selection drag (e.g. pointercancel), restoring or clearing cleanly. */
    fun cancelSelectionDrag()

    /** Turns one page forward or backward while keeping the selection anchor. */
    fun continueSelectionPage(forward: Boolean)

    /** Applies a precise adjustment to the active selection. */
    fun adjustSelection(action: SelectionAdjust)

    /** Requests selectable words on the displayed page (for More → Select text). */
    fun requestPageWords()

    /** Selects the [index]-th word on the displayed page (matching [ReaderEvent.PageWordsReady]). */
    fun selectPageWord(index: Int)

    /** Clears the active selection; [ReaderEvent.Selection] follows when one was active. */
    fun clearSelection()

    /** Saves the active selection as a highlight and clears it on success; null when it can't save. */
    suspend fun highlightSelection(style: HighlightStyle, color: HighlightColor, note: String?): String?

    /** Creates a highlight from an explicit range and quotation; null when it can't save. */
    @Suppress("LongParameterList")
    suspend fun addHighlight(
        startPosition: String,
        endPosition: String,
        quotation: String,
        startPage: Int,
        style: HighlightStyle,
        color: HighlightColor,
        note: String?,
    ): String?

    /**
     * Decides one tap on page pixel (x, y) of the displayed page: a
     * highlight under it, a link (whose event follows) or the page's zones.
     */
    suspend fun tap(x: Int, y: Int): ReaderTap

    /** Returns to where the last jump left; false when there is nowhere to go. */
    suspend fun goBack(): Boolean

    /** Asks the engine for the picture under page pixel (x, y); [ReaderEvent.Image] or [ReaderEvent.ImageFailed] follows. */
    suspend fun inspectImage(x: Int, y: Int): Boolean

    /** Starts a new in-book search, replacing any running one; [ReaderEvent.Search] snapshots follow. */
    fun search(query: String)

    /** Stops any running search and clears its matches and state. */
    fun clearSearch()

    /** Jumps to match [index] of search [searchId], with its way back; true when it moved. */
    suspend fun goToSearchHit(searchId: Long, index: Int): Boolean

    /**
     * The footer's page label for each saved passage in [positions] (its start
     * position), when the open book's numbering can name it (screen pages,
     * publisher pages or generated book pages). Null for a position that isn't
     * a saved entry here or hasn't resolved yet.
     */
    suspend fun pageLabels(positions: List<String>): List<String?>

    /** Replaces the note on annotation [id] (blank removes it); returns the replacement id. */
    suspend fun setAnnotationNote(id: String, note: String?): String?

    /** Sets the style and colour on highlight [id]; returns the replacement id. */
    suspend fun setHighlightStyle(id: String, style: HighlightStyle, color: HighlightColor): String?

    /** Deletes annotation [id] (a highlight or bookmark). */
    fun deleteAnnotation(id: String)

    /** Starts adjusting saved highlight [id]'s range; false when it can't start now. */
    suspend fun beginHighlightAdjust(id: String): Boolean

    /**
     * Saves the adjusted range as a new record (note, style, colour and
     * creation date stay). False when there is no selection or saving can't
     * start; the edit stays open so the selection isn't lost.
     */
    suspend fun saveHighlightAdjust(): Boolean

    /** Ends the range adjustment without saving, showing the paint again. */
    suspend fun cancelHighlightAdjust(): Boolean

    /** Puts back the bookmarks the last plain removal took. False when there is nothing to restore. */
    suspend fun restoreRemovedBookmark(): Boolean

    /**
     * Toggles the bookmark on [page] (or the displayed page), or removes every
     * bookmark on it; asks for confirmation when one has a note.
     */
    suspend fun toggleBookmark(page: Int?, confirmed: Boolean): BookmarkToggle

    /** Starts writing the Markdown export; `AnnotationsExported` or `AnnotationsExportFailed` follows. */
    suspend fun exportAnnotations(): Boolean
}

/**
 * The page area in pixels and its density. With [headerOutside] the header is drawn above
 * the page area, beside the camera, and pages are laid out as if it were off.
 */
data class ReaderScreen(val width: Int, val height: Int, val dpi: Int, val headerOutside: Boolean = false)

/** The result of [VersoCore.openReader]. */
sealed interface OpenReaderResult {
    /** The book is opening; one that can't be read says so in [ReaderEvent.OpenFailed]. */
    data class Opened(val session: ReaderSession) : OpenReaderResult

    /** The library isn't ready yet or the app is closing. */
    data object NotReady : OpenReaderResult
    data object UnknownBook : OpenReaderResult

    /** [bookId] is still open; close it first. */
    data class AlreadyOpen(val bookId: String) : OpenReaderResult
    data class Failed(val detail: String) : OpenReaderResult
}

/** This book's reading direction. Automatic follows the book's own direction. */
enum class ReadingDirection { Automatic, LeftToRight, RightToLeft }

/** The book as laid out now. */
data class ReaderLayout(
    val generation: Long,
    val title: String,
    val authors: String,
    val pages: Int,
    /** Book pages side by side on each page. */
    val columns: Int,
    /** A PDF or comic: text settings and themes don't apply. */
    val fixed: Boolean,
    /** Active view settings for a fixed-page book; null for reflowable books. */
    val fixedView: FixedPageView? = null,
    /** True when this fixed-page book has its own saved override instead of following defaults. */
    val fixedCustomized: Boolean = false,
    /** The book turns pages right to left now: its direction choice or its own direction. */
    val rtl: Boolean,
    /** The reading direction chosen for this book. */
    val direction: ReadingDirection = ReadingDirection.Automatic,
    /** The book's own right-to-left direction when [direction] is Automatic. */
    val autoRtl: Boolean = false,
    /** The book's language tag: metadata or detection, empty when unknown. */
    val language: String = "",
    /** The book carries its own fonts, so Publisher font applies to it. */
    val publisherFonts: Boolean = false,
    /** The colours pages are drawn in, as 0xAARRGGBB. */
    val textColor: Long,
    val backgroundColor: Long,
    /** Pages that count toward progress in this layout. */
    val mainPages: Int = pages,
    /** Total pages in the selected page numbering (screen or book pages). */
    val numberedPages: Int = pages,
)

/** Values for the phone's reading furniture: header, footer, progress and time left. */
data class ReaderChrome(
    val generation: Long,
    val title: String,
    val authors: String,
    val chapter: String,
    /** Current raw screen page (0-based) and the layout's page count. */
    val page: Int,
    val pages: Int,
    /** The current page's number in the active numbering, and page and total. */
    val pageLabel: String,
    val pageTotalLabel: String,
    /** Place in the current chapter and its main page count. */
    val chapterPage: Int,
    val chapterPages: Int,
    /** Pages left in the chapter and book after this page. */
    val pagesLeftChapter: Int,
    val pagesLeftBook: Int,
    /** Minutes left in the chapter and book. */
    val chapterMinutes: Int,
    val bookMinutes: Int,
    val percent: Int,
    /** Progress fractions in basis points. */
    val bookProgress: Int,
    val chapterProgress: Int,
    /** Chapter starts along the book in basis points. */
    val ticks: List<Int>,
)

data class ContentsEntry(
    val title: String,
    val level: Int,
    val page: Int,
    val position: String,
    val parent: Int? = null,
    val hasChildren: Boolean = false,
    val label: String = (page + 1).toString(),
    val leftOut: Boolean = false,
    val counted: Boolean = true,
)

data class ReaderContents(
    val generation: Long,
    /** A huge book's contents are still being worked out and follow. */
    val pending: Boolean,
    val entries: List<ContentsEntry>,
    val mainPages: Int = 0,
    val hideNotes: Boolean = false,
    val hideNotesAvailable: Boolean = false,
)

/** Why the reader jumps to a position, deciding what the return history keeps of the place it leaves. */
enum class ReaderJump { Seek, Link, Reference, Passage, Sync }

/**
 * The return history of the open book, for the Return button. [label] names the newest place's page; it is
 * null only with no places or while a new layout is finding the page again.
 */
data class ReturnHistory(
    val places: Int = 0,
    val page: Int? = null,
    val label: String? = null,
    val turns: Int = 0,
)

/** How another device's newer position reaches the reader. */
enum class SyncOfferForm {
    /** It came before the reader did anything: a card asks. */
    Card,

    /** It came later: a small pill offers it. */
    Pill,

    /** The reader was moved there; [ReaderSession.goBack] returns. */
    Moved,
}

/** Another device's newer position in the open book. */
data class ReaderSyncOffer(
    val form: SyncOfferForm,
    /** May be empty. */
    val device: String,
    /** Unix seconds by the server's clock; 0 when it gave no time. */
    val leftAt: Long,
    /** Where its page is in the book, in basis points. */
    val progress: Int,
    /** Its page in the reader's numbering; null while it isn't known. */
    val label: String?,
    /** The page shown here, or after a move the page it left. */
    val fromLabel: String?,
)

/** What changing what counts toward progress did. */
enum class ExclusionChange {
    /** The book's state changed; `Contents`, `Layout` and `Page` events follow. */
    Changed,

    /** It already was that way, or nothing changed. */
    Unchanged,

    /** The change would leave no page counting toward progress. */
    RefusedLast,

    /** Fixed pages have no exclusions, the entry doesn't resolve, or the book has no marked notes. */
    Unavailable,
}

/** A drawn page, without its pixels. */
data class ReaderPage(
    val generation: Long,
    /** Grows whenever this page's pixels are drawn again, such as a new contrast or annotation paint. */
    val revision: Long,
    val page: Int,
    /** The part of a PDF page, of [parts]; books have one. */
    val part: Int,
    val parts: Int,
    /** Progress in basis points (0..10000). */
    val progress: Int,
    /** The percentage to show. */
    val percent: Int,
    /** The page number shown: `"12 / 340"`, or `"[1 / 5]"` on an excluded page; blank while generated pages wait. */
    val label: String = "",
    /** True when this page is left out of progress. */
    val excluded: Boolean = false,
    /** The last page that counts, or the book's last: a forward turn brings [ReaderEvent.EndReached], not a page. */
    val atEnd: Boolean = false,
)

/** One finish made while reading, enough to take back just that one. */
data class FinishUndo(
    val bookId: String,
    /** When the book was marked finished (Unix seconds). */
    val finishedAt: Long,
    /** The earlier finish of the re-read this one ended; null for a first read. */
    val rereadSince: Long? = null,
)

/** Extractable text of the displayed page in logical reading order, for screen readers. */
data class ReaderPageText(
    val generation: Long,
    val page: Int,
    val part: Int,
    /** True when the page's progression is right to left. */
    val rtl: Boolean,
    /** Paragraph-separated text in logical reading order; empty when unavailable. */
    val text: String,
    /** True when the page holds at least one image (distinguishes image-only pages from blank ones). */
    val hasImages: Boolean,
    /** True when this is a fixed-layout page (PDF or comic). */
    val fixed: Boolean,
    /** True when the text was cut at the extraction bound. */
    val truncated: Boolean,
)

/** A text preview's opaque RGBA pixels, without row padding. */
class PagePixels(val width: Int, val height: Int, val rgba: ByteArray)

/** What a tap on the displayed page hit, in the order taps are handled. */
sealed interface ReaderTap {
    /** A painted highlight under the tap; open its menu. */
    data class Highlight(val id: String) : ReaderTap

    /** A link under the tap; its event follows. */
    data object Link : ReaderTap

    /** Neither: the tap belongs to the page's zones. */
    data object None : ReaderTap
}

/** A book footnote to show over the page its marker is on. */
data class ReaderFootnote(
    /** The marker's text without brackets: "12", "*", or a linked phrase. */
    val label: String,
    /** The note's text, one entry per paragraph. */
    val paragraphs: List<String>,
    /** Where the note sits in the book, for [ReaderSession.goToPosition]. */
    val targetPosition: String,
)

/** A decoded page image, opaque RGBA without row padding. */
class ReaderImage(val width: Int, val height: Int, val rgba: ByteArray)

/** A rectangle on the page in page pixels (0, 0 at the page's top-left). */
data class SelectionRect(val x: Int, val y: Int, val width: Int, val height: Int)

/** Which end of a selection a handle drag moves. */
enum class SelectionHandle { Start, End }

/** A precise adjustment action on the active selection. */
enum class SelectionAdjust {
    ExtendWord,
    ShortenWord,
    SelectSentence,
    ShowStart,
    ShowEnd,
    ContinueNextPage,
}

/** Selectable words on the displayed page for More → Select text. */
data class ReaderPageWords(
    val generation: Long,
    val page: Int,
    val words: List<String>,
)

/** Where a selection handle attaches to its line, in page pixels. */
data class SelectionHandleGeometry(
    /** The point on the line a drag adjusts. */
    val anchorX: Int,
    val anchorY: Int,
    /** The logical edge x where the handle's dot sits. */
    val edgeX: Int,
    val edgeY: Int,
    /** True for the start handle above its line; false for the end below it. */
    val above: Boolean,
    /** False when the handle's endpoint is on another page. */
    val visible: Boolean,
    /** Whether the endpoint was laid out right to left. */
    val rtl: Boolean,
)

/** The active temporary selection on the current page, in page pixels. */
data class ReaderSelection(
    val generation: Long,
    /** The page whose coordinates [rects] and handles use. */
    val page: Int,
    val text: String,
    /** The selected line rectangles on [page], in reading order. */
    val rects: List<SelectionRect>,
    val startVisible: Boolean,
    val endVisible: Boolean,
    val startRtl: Boolean,
    val endRtl: Boolean,
    val startPosition: String,
    val endPosition: String,
    /** Where the selection starts, which may be an earlier page. */
    val startPage: Int,
    /** Where the selection ends (inclusive), which may be a later page. */
    val endPage: Int = startPage,
    /** Whether [SelectionAdjust.ShortenWord] can shorten the selection. */
    val canShorten: Boolean = false,
    val startHandle: SelectionHandleGeometry,
    val endHandle: SelectionHandleGeometry,
    /** Whether [ReaderSession.highlightSelection] can save it as a highlight now. */
    val canSave: Boolean,
)

/** One match from book search, with the text around it in the same block. */
data class SearchMatch(
    /** 0-based page in the search's layout. */
    val page: Int,
    /** The chapter the page is in, or empty when the book has no contents entry. */
    val chapter: String,
    val before: String,
    val matched: String,
    val after: String,
    val startPosition: String,
    val endPosition: String,
    /** The page number shown in results. */
    val label: String = (page + 1).toString(),
    /** True when the hit's page is left out of progress. */
    val excluded: Boolean = false,
)

/** A search's state after the latest batch (or when it started or was cleared). */
data class SearchSnapshot(
    /** Grows with each search or clear; replies for an older id are dropped. */
    val id: Long,
    /** The layout generation the hits belong to. */
    val generation: Long,
    val query: String,
    /** All matches found so far, in reading order. */
    val matches: List<SearchMatch>,
    val searching: Boolean,
    /** The search ended (finished, hit its limit, failed or was cleared). */
    val done: Boolean,
    /** Stopped at the engine's hit limit. */
    val limited: Boolean,
    val searchedPages: Int,
    val pages: Int,
    val error: String?,
)

/** The opened search hit's line rectangles on its page. */
data class SearchHitMark(
    val searchId: Long,
    val index: Int,
    val generation: Long,
    val page: Int,
    /** The part of a PDF page, 0 for books. */
    val part: Int,
    val rects: List<SelectionRect>,
    /** [rects] are in 10,000ths of the page's width and height, not in screen pixels, as in Continuous. */
    val ofPage: Boolean = false,
)

/** How a highlight marks its text. */
enum class HighlightStyle { Highlight, Underline, Strikethrough }

/** A highlight's colour. */
enum class HighlightColor { Yellow, Orange, Blue, Pink, Green }

/** Whether a saved annotation is a highlight or a page bookmark. */
enum class AnnotationKind { Highlight, Bookmark }

/** One highlight or page bookmark in the open book's list. */
data class AnnotationItem(
    val id: String,
    val kind: AnnotationKind,
    val style: HighlightStyle,
    val color: HighlightColor,
    /** Highlighted text, or a bookmark's opening words (empty on a textless page). */
    val quotation: String,
    val note: String?,
    val chapter: String,
    /** Creation time converted to local wall-clock time, to the minute. */
    val created: String,
    /** 0-based start page in the current layout, or null while resolving / unresolved. */
    val page: Int?,
    /** 0-based last page covered by a multi-page highlight, or null while resolving / unresolved. */
    val lastPage: Int?,
    /**
     * The start page's number as the footer shows it in the active numbering
     * (screen pages, publisher pages or generated book pages); null until the
     * entry resolves or when the numbering can't name the page yet.
     */
    val pageLabel: String? = null,
    /** The same for [lastPage], when it is another page and its label is known. */
    val lastPageLabel: String? = null,
    val startPosition: String,
    val endPosition: String,
)

/** The open book's highlights and bookmarks in reading order (unresolved last). */
data class AnnotationsSnapshot(
    val generation: Long,
    val ready: Boolean,
    val resolving: Boolean,
    val items: List<AnnotationItem>,
    /** Sorted, deduplicated 0-based pages with a bookmark in the current layout. */
    val bookmarkedPages: List<Int>,
    val canExport: Boolean,
)

/** What toggling a page bookmark did or needs. */
enum class BookmarkToggle {
    /** Asked for the page's opening words; the bookmark arrives in an [ReaderEvent.Annotations] event. */
    Requested,

    /** Removed every bookmark on the page. */
    Removed,

    /** A bookmark on the page has a note: ask the reader, then call again with `confirmed = true`. */
    ConfirmNote,

    /** Annotations or the layout aren't ready, or a save is still running. */
    NotReady,
}

/** Why a book didn't open. */
enum class ReaderFailure {
    Drm, Password, Missing, Damaged, StateUnreadable, Engine,
    LinkedMissing, LinkedAccess, LinkedChanged, LinkedUnavailable, LinkedNoSpace,
}

/** Current viewport geometry and fractional pan for a fixed-page book. */
data class FixedViewport(
    val generation: Long,
    val page: Int,
    val baseScale: Float,
    val scale: Float,
    val pageWidth: Float,
    val pageHeight: Float,
    val travelX: Float,
    val travelY: Float,
    val panX: Float,
    val panY: Float,
    val cols: Int,
    val rows: Int,
    val viewIndex: Int,
    val viewCount: Int,
    val zoom: Int,
    val canFitWidth: Boolean,
    val drawX: Int,
    val drawY: Int,
    val drawWidth: Int,
    val drawHeight: Int,
    val continuous: Boolean = false,
    val slotHeight: Float = pageHeight,
    /** In Continuous, names the place: a new one replaces the screen's own. */
    val placeId: Long = 0,
    /** The zoom this place belongs to; only a [FixedArea] of the same one can show it. */
    val zoomId: Long = 0,
)

/**
 * What is drawn of a Continuous fixed-page book: a stretch of its pages larger than the screen, in
 * one bitmap. Another place inside it only moves the bitmap.
 */
data class FixedArea(
    val id: Long,
    val generation: Long,
    val zoomId: Long,
    val width: Int,
    val height: Int,
    /** The part of the screen the pages show in, between the bars. */
    val viewLeft: Int,
    val viewTop: Int,
    val viewWidth: Int,
    val viewHeight: Int,
    /** ARGB: outside that part, and between and beside the pages in it. */
    val marginColor: Long,
    val gapColor: Long,
    val bookPages: Int,
    /** The drawn pages in order, and one more at either end. */
    val pages: List<FixedAreaPage>,
)

/** One page of a [FixedArea], in its pixels; its drawn part starts at the bitmap's left edge. */
data class FixedAreaPage(
    val page: Int,
    /** The page's top from the bitmap's first row; negative above it. */
    val top: Float,
    /** From this page's top to the next one's. */
    val slotHeight: Float,
    val width: Float,
    val height: Float,
    /** How far the page moves sideways. */
    val travelX: Float,
    /** How far into the page's width its drawn part starts. */
    val drawnX: Int,
    val drawnTop: Int,
    val drawnWidth: Int,
    /** 0 when none of the page is drawn. */
    val drawnHeight: Int,
)

/**
 * A drawn page's or area's pixels, in memory the next one is drawn into once this is closed. They
 * stay as they are until then, also when the book closes first.
 */
interface LentPixels : AutoCloseable {
    val width: Int
    val height: Int

    /** Copies the rows from [firstRow] on into [bitmap], as many as it has and as wide as this. */
    fun copyTo(bitmap: ImageBitmap, firstRow: Int)
}

sealed interface ReaderEvent {
    /** The current page's reading furniture values changed. */
    data class Chrome(val chrome: ReaderChrome) : ReaderEvent

    /** Updated zoom/pan/stop geometry for the displayed fixed page. */
    data class FixedViewport(val viewport: app.versoreader.shared.core.FixedViewport) : ReaderEvent

    /** More of a Continuous book is drawn; [ReaderSession.areaPixels] gives its pixels. */
    data class FixedArea(val area: app.versoreader.shared.core.FixedArea) : ReaderEvent

    /** Feedback after stepping between overlapping views within one fixed page. */
    data class FixedViewStep(val page: Int, val view: Int, val views: Int) : ReaderEvent

    /**
     * The reader went forward from the end of the book, so the finish screen should open; once for
     * each such turn or pull. [notesFollow]: [ReaderSession.continueToNotes] has pages to show.
     */
    data class EndReached(val notesFollow: Boolean) : ReaderEvent

    /**
     * The current passage laid out with unsaved text settings, in answer to
     * [ReaderSession.previewTypography] and carrying its [requestId]. A preview
     * is never presented, cached or saved: it changes nothing of the reader.
     */
    data class Preview(val requestId: Long, val pixels: PagePixels) : ReaderEvent

    /** A page beside the shown one is drawn. */
    data class NeighbourReady(val page: ReaderPage) : ReaderEvent

    /** Accessible text for the displayed page, fresh for `(generation, page, part)`. */
    data class PageTextReady(val text: ReaderPageText) : ReaderEvent

    /** The book didn't open; [Closed] follows. */
    data class OpenFailed(val reason: ReaderFailure, val detail: String) : ReaderEvent

    /** A layout or jump failed; the book stays open. */
    data class Failed(val detail: String) : ReaderEvent
    data class PageFailed(val page: Int, val detail: String) : ReaderEvent

    /** The place couldn't be saved; it is tried again. */
    data class SaveFailed(val detail: String) : ReaderEvent
    data object SaveRecovered : ReaderEvent

    /** The book's highlights and bookmarks loaded, resolved, or changed. */
    data class Annotations(val annotations: AnnotationsSnapshot) : ReaderEvent

    /** The temporary selection was made, changed, or cleared. */
    data class Selection(val selection: ReaderSelection?) : ReaderEvent

    /** A saved highlight's range is being adjusted ([id] set), or the edit ended. */
    data class HighlightAdjust(val id: String?) : ReaderEvent

    /** Selectable words for the displayed page (for More → Select text). */
    data class PageWordsReady(val words: ReaderPageWords) : ReaderEvent

    /** Search state changed: started, a batch arrived, finished or was cleared. */
    data class Search(val search: SearchSnapshot) : ReaderEvent

    /** The opened search hit's rectangles on its page are ready to mark. */
    data class SearchHit(val hit: SearchHitMark) : ReaderEvent

    /** A tapped link points at a footnote; show it over the page. */
    data class Footnote(val footnote: ReaderFootnote) : ReaderEvent

    /** A tapped link leaves the book; ask the reader before opening [url]. */
    data class ExternalLink(val url: String) : ReaderEvent

    /** A tapped link jumps inside the book; a page event follows at [position]. */
    data class LinkJump(val position: String) : ReaderEvent

    /** What another device's newer position is now; null once it was answered or doesn't count any more. */
    data class SyncOffer(val offer: ReaderSyncOffer?) : ReaderEvent

    /** The back stack changed: [ReaderSession.goBack] can return to where a jump left. */
    data class Back(val canGoBack: Boolean) : ReaderEvent

    /** An inspected page image decoded to opaque RGBA pixels. */
    data class Image(val image: ReaderImage) : ReaderEvent

    /** The image couldn't be decoded. */
    data class ImageFailed(val detail: String) : ReaderEvent

    /** Loading the book's annotations failed; nothing can be saved. */
    data class AnnotationsLoadFailed(val detail: String) : ReaderEvent

    /** Saving annotations failed; the snapshot stays pending for retry or flush. */
    data class AnnotationsSaveFailed(val detail: String) : ReaderEvent

    /** Reading the page's opening words for a new bookmark failed. */
    data class BookmarkFailed(val detail: String) : ReaderEvent

    /** Markdown export wrote the file at [path]. */
    data class AnnotationsExported(val path: String) : ReaderEvent

    /** Markdown export failed. */
    data class AnnotationsExportFailed(val detail: String) : ReaderEvent

    /** The session ended and another book can open. */
    data class Closed(val saved: Boolean) : ReaderEvent

    /** The reader's engine stopped; [Closed] follows. */
    data object WorkerGone : ReaderEvent
}
