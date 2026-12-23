package app.versoreader.shared.reader

import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.AnnotationsSnapshot
import app.versoreader.shared.core.BookmarkToggle
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightMark
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.SelectionAdjust
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.Sharing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlin.math.abs

/** How far a long press may move and still select a single word. */
internal const val SELECTION_DRAG_SLOP_DP = 12

/** How soon after a step a tap still counts as one meant for the menu. */
private const val STEP_HOLD_MS = 700L

/** What a note editor saves: a new highlight from a selection, or an existing annotation's note. */
sealed interface ReaderNoteTarget {
    /** The selection is copied so a relayout can clear it while the note stays. */
    data class NewHighlight(
        val startPosition: String,
        val endPosition: String,
        val quotation: String,
        val startPage: Int,
    ) : ReaderNoteTarget

    data class Existing(
        val id: String,
        val quotation: String,
        val kind: AnnotationKind,
        val startPosition: String,
        val endPosition: String,
        /** 0-based page for a bookmark's editor, when known. */
        val page: Int? = null,
        val chapter: String = "",
    ) : ReaderNoteTarget
}

data class ReaderNoteEditor(
    val target: ReaderNoteTarget,
    val text: String,
    val saving: Boolean = false,
    val error: ReaderMessage? = null,
    /** The most characters the note keeps (Rust's limit); the field takes no more. */
    val limit: Int = Int.MAX_VALUE,
    /** The note the editor opened with; a different draft needs keeping before it goes. */
    val original: String = "",
)

/** The style and colour the palette is showing; picking one changes the shared default. */
data class ReaderHighlightPalette(
    val style: HighlightStyle,
    val color: HighlightColor,
)

/** A highlight's menu, anchored at the page pixel where it was tapped. */
data class ReaderHighlightMenu(
    val id: String,
    val startPosition: String,
    val endPosition: String,
    val anchorX: Int,
    val anchorY: Int,
)

/** Selection, annotations, their menus and the note editor over the reader page. */
data class ReaderAnnotationUi(
    val selection: ReaderSelection? = null,
    val annotations: AnnotationsSnapshot? = null,
    val selectionMenu: Boolean = false,
    val highlightMenu: ReaderHighlightMenu? = null,
    val noteEditor: ReaderNoteEditor? = null,
    /** A changed note draft is about to be dropped; ask whether to keep editing. */
    val discardConfirm: Boolean = false,
    /** The highlight palette over the selection; null while it is closed. */
    val palette: ReaderHighlightPalette? = null,
    /** The saved highlight whose range is being adjusted. */
    val adjusting: String? = null,
    /** A page bookmark with a note is about to be removed; ask first. */
    val bookmarkConfirm: Boolean = false,
    /** The notes on the bookmarks being removed, for the confirmation. */
    val bookmarkConfirmNotes: List<String> = emptyList(),
    val annotationsLoadFailed: Boolean = false,
    /** A Markdown export is being written. */
    val exporting: Boolean = false,
    /** The last export failed; the sheet shows it where the export button is. */
    val exportFailed: Boolean = false,
)

/**
 * Selection touches, menus, bookmarks, note editing and export over one
 * [ReaderSession]. The view model forwards session events here; nothing
 * touches engine or disk directly. The selection's rectangles and handle
 * geometry come from Rust, and the session clears it on turns and relayouts.
 */
internal class ReaderAnnotationsController(
    private val sharing: Sharing,
    private val scope: CoroutineScope,
    private val onNoteEditorCovered: (Boolean) -> Unit,
    private val onNotice: (ReaderMessage, ReaderNoticeAction?) -> Unit,
    /** A long press lifted without a drag selected one word: the lookup card opens instead of the menu. */
    private val onWordSelected: (ReaderSelection) -> Unit,
    /** The selection moved, adjusted, continued, started or cancelled: drop any stale lookup card. */
    private val onSelectionMoved: () -> Unit = {},
    /** How far in page pixels a long press may move and still count as a single word. */
    private val dragSlop: () -> Int,
    /** The style and colour a new highlight saves with, from the shared settings. */
    private val defaultMark: () -> HighlightMark = { HighlightMark() },
    /** A pick in the palette or on a saved highlight: remember it for the next Highlight. */
    private val onMarkPicked: (HighlightStyle, HighlightColor) -> Unit = { _, _ -> },
) {
    private val _ui = MutableStateFlow(ReaderAnnotationUi())
    val ui: StateFlow<ReaderAnnotationUi> = _ui.asStateFlow()

    private var session: ReaderSession? = null
    private var touchActive = false
    private var showMenuOnRelease = false
    private var touchStart: Pair<Int, Int>? = null
    private var stepHold: Job? = null
    private var dragged = false
    /** The selection lands after the touch ended: open the card for it instead of the menu. */
    private var lookupOnRelease = false
    private var bookmarkConfirmPage: Int? = null
    /** The page whose new bookmark should offer Add note once it arrives. */
    private var pendingBookmarkPage: Int? = null

    fun bind(session: ReaderSession) {
        this.session = session
        touchActive = false
        showMenuOnRelease = false
        lookupOnRelease = false
        bookmarkConfirmPage = null
        pendingBookmarkPage = null
        _ui.value = ReaderAnnotationUi()
    }

    fun unbind() {
        val editorOpen = _ui.value.noteEditor != null
        session = null
        touchActive = false
        showMenuOnRelease = false
        lookupOnRelease = false
        bookmarkConfirmPage = null
        pendingBookmarkPage = null
        _ui.value = ReaderAnnotationUi()
        if (editorOpen) onNoteEditorCovered(false)
    }

    fun onEvent(event: ReaderEvent) {
        when (event) {
            is ReaderEvent.Selection -> onSelection(event.selection)
            is ReaderEvent.Annotations -> onAnnotations(event.annotations)
            is ReaderEvent.HighlightAdjust -> onHighlightAdjust(event.id)
            is ReaderEvent.BookmarkFailed -> pendingBookmarkPage = null
            else -> {}
        }
    }

    private fun onHighlightAdjust(id: String?) {
        _ui.update { it.copy(adjusting = id, selectionMenu = if (id == null) false else it.selectionMenu) }
    }

    fun onAnnotationsLoadFailed() {
        _ui.update { it.copy(annotationsLoadFailed = true) }
    }

    fun onExported(path: String) {
        _ui.update { it.copy(exporting = false, exportFailed = false) }
        sharing.shareFile(path)
    }

    fun onExportFailed() {
        _ui.update { it.copy(exporting = false, exportFailed = true) }
    }

    fun onLayoutChanged(generation: Long) {
        // Rust drops a bookmark asked for in the old layout, and pages count anew.
        pendingBookmarkPage = null
        val current = _ui.value
        val staleSelection = current.selection != null && current.selection.generation != generation
        val confirm = current.bookmarkConfirm
        if (staleSelection || current.highlightMenu != null || confirm) {
            if (staleSelection && (current.selectionMenu || current.adjusting != null)) {
                // Keep the menu ready when a two-to-one selection fallback restores the selection.
                showMenuOnRelease = true
            }
            if (confirm) bookmarkConfirmPage = null
            _ui.value = current.copy(
                selection = if (staleSelection) null else current.selection,
                selectionMenu = if (staleSelection) false else current.selectionMenu,
                highlightMenu = null,
                bookmarkConfirm = false,
                bookmarkConfirmNotes = emptyList(),
            )
        }
    }

    private fun onSelection(selection: ReaderSelection?) {
        val current = _ui.value
        var next = current.copy(selection = selection)
        if (selection == null) {
            next = next.copy(selectionMenu = false)
        } else if (!touchActive && showMenuOnRelease) {
            showMenuOnRelease = false
            if (lookupOnRelease) {
                lookupOnRelease = false
                _ui.value = next
                onWordSelected(selection)
                return
            }
            next = next.copy(selectionMenu = true)
        }
        _ui.value = next
    }

    private fun onAnnotations(annotations: AnnotationsSnapshot) {
        val current = _ui.value
        val menu = current.highlightMenu
        var nextMenu = menu
        if (menu != null) {
            val item = annotations.items.firstOrNull { it.id == menu.id }
                ?: annotations.items.firstOrNull {
                    it.kind == AnnotationKind.Highlight &&
                        it.startPosition == menu.startPosition &&
                        it.endPosition == menu.endPosition
                }
            nextMenu = item?.let { menu.copy(id = it.id) }
        }
        _ui.value = current.copy(
            annotations = annotations,
            highlightMenu = nextMenu,
            annotationsLoadFailed = if (annotations.ready) false else current.annotationsLoadFailed,
        )
        offerBookmarkNote()
    }

    /** Offers a note for the bookmark just asked for, once it arrived. */
    private fun offerBookmarkNote() {
        val item = bookmarkOn(pendingBookmarkPage ?: return) ?: return
        pendingBookmarkPage = null
        onNotice(ReaderMessage.BookmarkAdded, ReaderNoticeAction.AddBookmarkNote(item.startPosition))
    }

    /** Starts a long-press selection touch at page pixel (x, y). */
    fun startSelectionTouch(x: Int, y: Int) {
        val active = session ?: return
        touchActive = true
        showMenuOnRelease = false
        lookupOnRelease = false
        touchStart = x to y
        dragged = false
        onSelectionMoved()
        _ui.update { it.copy(selectionMenu = false, highlightMenu = null) }
        active.startSelection(x, y)
    }

    /** Starts dragging a handle of the active selection. */
    fun beginHandleDrag(handle: SelectionHandle) {
        val active = session ?: return
        touchActive = true
        showMenuOnRelease = false
        lookupOnRelease = false
        touchStart = null
        dragged = true
        onSelectionMoved()
        _ui.update { it.copy(selectionMenu = false, highlightMenu = null) }
        active.beginHandleDrag(handle)
    }

    /** Moves the dragged end while a selection touch is active. */
    fun dragSelection(x: Int, y: Int) {
        if (!touchActive) return
        val start = touchStart
        if (start != null && !dragged) {
            val slop = dragSlop()
            if (abs(x - start.first) <= slop && abs(y - start.second) <= slop) return
            dragged = true
            onSelectionMoved()
        }
        session?.dragSelection(x, y)
    }

    /** Cancels an active selection touch (pointercancel), restoring or clearing cleanly. */
    fun cancelSelectionTouch() {
        val wasActive = touchActive
        touchActive = false
        // A cancelled handle drag puts the passage back, and its menu with it.
        showMenuOnRelease = wasActive && touchStart == null
        lookupOnRelease = false
        touchStart = null
        dragged = false
        onSelectionMoved()
        if (wasActive) session?.cancelSelectionDrag()
    }

    /** Turns one page forward or backward while keeping the selection anchor. */
    fun continueSelectionPage(forward: Boolean) {
        val active = session ?: return
        onSelectionMoved()
        if (touchActive) {
            // Lifting now ends a passage, not a single word to look up.
            dragged = true
        } else {
            showMenuOnRelease = true
            lookupOnRelease = false
            _ui.update { it.copy(selectionMenu = false) }
        }
        active.continueSelectionPage(forward)
    }

    /** Applies a precise adjustment action on the active selection, whose menu stays for the next one. */
    fun adjustSelection(action: SelectionAdjust) {
        val active = session ?: return
        onSelectionMoved()
        showMenuOnRelease = false
        lookupOnRelease = false
        _ui.update { it.copy(selectionMenu = true) }
        active.adjustSelection(action)
        holdForNextStep()
    }

    /** Until this ends, a touch on the page is taken for a tap on a step whose menu just moved away. */
    private fun holdForNextStep() {
        stepHold?.cancel()
        stepHold = scope.launch { delay(STEP_HOLD_MS) }
    }

    /** A touch on the page outside the selection's handles. */
    fun onTouchOutside() {
        if (stepHold?.isActive == true && _ui.value.selection != null) holdForNextStep() else dismissSelection()
    }

    /** Selects the [index]-th word on the page (More → Select text), opening lookup just like hold-and-lift. */
    fun selectPageWord(index: Int) {
        val active = session ?: return
        touchActive = false
        dragged = false
        touchStart = null
        showMenuOnRelease = true
        lookupOnRelease = true
        onSelectionMoved()
        _ui.update { it.copy(selectionMenu = false, highlightMenu = null) }
        active.selectPageWord(index)
    }

    /** Ends the touch holding the selection and shows its menu once released. */
    fun endSelectionTouch() {
        if (!touchActive) return
        touchActive = false
        session?.endHandleDrag()
        val selection = _ui.value.selection
        val single = !dragged
        if (selection != null) {
            showMenuOnRelease = false
            if (single) onWordSelected(selection) else _ui.update { it.copy(selectionMenu = true) }
        } else {
            showMenuOnRelease = true
            lookupOnRelease = single
        }
    }

    /** Shows the selection's menu, after a sheet or card over it closed too. */
    fun restoreSelectionMenu() {
        _ui.update { if (it.selection != null) it.copy(selectionMenu = true) else it }
    }

    /** Hides menus when a sheet opens or the page turns; Rust clears the selection. */
    fun closeMenus() {
        _ui.update { it.copy(selectionMenu = false, highlightMenu = null) }
    }

    fun onTurnStarted() = closeMenus()

    /** Clears the active selection (a tap outside it, Back, or after Copy and Share); ends an adjustment. */
    fun dismissSelection() {
        val current = _ui.value
        if (current.adjusting != null) {
            cancelHighlightAdjust()
            return
        }
        val hadSelection = current.selection != null || current.selectionMenu
        onSelectionMoved()
        _ui.value = current.copy(selection = null, selectionMenu = false, highlightMenu = null)
        if (hadSelection) session?.clearSelection()
    }

    fun highlightSelection() {
        val active = session ?: return
        val selection = _ui.value.selection ?: return
        if (!selection.canSave) return
        val mark = defaultMark()
        _ui.update { it.copy(selectionMenu = false) }
        scope.launch {
            val id = active.highlightSelection(mark.style, mark.color, null)
            if (id == null) onNotice(ReaderMessage.HighlightNotSaved, null)
        }
    }

    /** Opens the palette over the selection, showing the remembered style and colour. */
    fun openHighlightPalette() {
        if (_ui.value.selection == null) return
        val mark = defaultMark()
        _ui.update {
            it.copy(palette = ReaderHighlightPalette(mark.style, mark.color), selectionMenu = false)
        }
    }

    /** Closes the palette without saving: back to the selection and its menu. */
    fun closeHighlightPalette() {
        if (_ui.value.palette == null) return
        _ui.update { it.copy(palette = null) }
        restoreSelectionMenu()
    }

    fun pickPaletteStyle(style: HighlightStyle) {
        val current = _ui.value.palette ?: return
        val next = current.copy(style = style)
        _ui.update { it.copy(palette = next) }
        onMarkPicked(next.style, next.color)
    }

    fun pickPaletteColor(color: HighlightColor) {
        val current = _ui.value.palette ?: return
        val next = current.copy(color = color)
        _ui.update { it.copy(palette = next) }
        onMarkPicked(next.style, next.color)
    }

    /** Saves the selection with the palette's pick, closing the palette. */
    fun paletteHighlight() {
        val active = session ?: return
        val selection = _ui.value.selection ?: return
        val palette = _ui.value.palette ?: return
        if (!selection.canSave) return
        _ui.update { it.copy(palette = null, selectionMenu = false) }
        scope.launch {
            val id = active.highlightSelection(palette.style, palette.color, null)
            if (id == null) onNotice(ReaderMessage.HighlightNotSaved, null)
        }
    }

    fun copySelection() {
        val selection = _ui.value.selection ?: return
        sharing.copyText(selection.text)
        onNotice(ReaderMessage.Copied, null)
        dismissSelection()
    }

    fun shareSelection() {
        val selection = _ui.value.selection ?: return
        sharing.shareText(selection.text)
        dismissSelection()
    }

    fun openSelectionNote() {
        val selection = _ui.value.selection ?: return
        val editor = ReaderNoteEditor(
            target = ReaderNoteTarget.NewHighlight(
                startPosition = selection.startPosition,
                endPosition = selection.endPosition,
                quotation = selection.text,
                startPage = selection.startPage,
            ),
            text = "",
            limit = session?.noteLimit ?: Int.MAX_VALUE,
        )
        _ui.update { it.copy(noteEditor = editor) }
        onNoteEditorCovered(true)
    }

    fun openHighlightMenu(id: String, anchorX: Int, anchorY: Int) {
        val item = _ui.value.annotations?.items?.firstOrNull {
            it.id == id && it.kind == AnnotationKind.Highlight
        } ?: return
        _ui.value = _ui.value.copy(
            selectionMenu = false,
            highlightMenu = ReaderHighlightMenu(
                id = item.id,
                startPosition = item.startPosition,
                endPosition = item.endPosition,
                anchorX = anchorX,
                anchorY = anchorY,
            ),
        )
    }

    fun closeHighlightMenu() {
        _ui.update { if (it.highlightMenu != null) it.copy(highlightMenu = null) else it }
    }

    fun highlightMenuItem(): AnnotationItem? {
        val menu = _ui.value.highlightMenu ?: return null
        val items = _ui.value.annotations?.items.orEmpty()
        return items.firstOrNull { it.id == menu.id }
            ?: items.firstOrNull {
                it.kind == AnnotationKind.Highlight &&
                    it.startPosition == menu.startPosition &&
                    it.endPosition == menu.endPosition
            }
    }

    fun changeHighlightStyle(style: HighlightStyle) {
        val active = session ?: return
        val item = highlightMenuItem() ?: return
        if (item.style == style) return
        val color = item.color
        scope.launch { applyHighlightStyle(active, item, style, color) }
    }

    fun changeHighlightColor(color: HighlightColor) {
        val active = session ?: return
        val item = highlightMenuItem() ?: return
        if (item.color == color) return
        val style = item.style
        scope.launch { applyHighlightStyle(active, item, style, color) }
    }

    private suspend fun applyHighlightStyle(
        active: ReaderSession,
        item: AnnotationItem,
        style: HighlightStyle,
        color: HighlightColor,
    ) {
        var newId = active.setHighlightStyle(item.id, style, color)
        if (newId == null) {
            val current = findCurrent(item.id, item.kind, item.startPosition, item.endPosition)
            if (current != null && current.id != item.id) {
                newId = active.setHighlightStyle(current.id, style, color)
            }
        }
        if (newId != null) {
            updateMenuId(item, newId)
            onMarkPicked(style, color)
        } else {
            onNotice(ReaderMessage.StyleNotSaved, null)
        }
    }

    private fun updateMenuId(item: AnnotationItem, newId: String) {
        _ui.update { current ->
            val menu = current.highlightMenu ?: return@update current
            val matches = menu.id == item.id ||
                (menu.startPosition == item.startPosition && menu.endPosition == item.endPosition)
            if (matches) current.copy(highlightMenu = menu.copy(id = newId)) else current
        }
    }

    private fun findCurrent(
        id: String,
        kind: AnnotationKind,
        startPosition: String,
        endPosition: String,
    ): AnnotationItem? {
        val items = _ui.value.annotations?.items.orEmpty()
        return items.firstOrNull { it.id == id }
            ?: items.firstOrNull {
                it.kind == kind &&
                    it.startPosition == startPosition &&
                    it.endPosition == endPosition
            }
    }

    fun copyHighlight() {
        val item = highlightMenuItem() ?: return
        sharing.copyText(item.quotation)
        closeHighlightMenu()
    }

    fun shareHighlight() {
        val item = highlightMenuItem() ?: return
        sharing.shareText(item.quotation)
        closeHighlightMenu()
    }

    fun deleteHighlight() {
        val item = highlightMenuItem() ?: return
        session?.deleteAnnotation(item.id)
        closeHighlightMenu()
    }

    fun openHighlightNote() {
        val item = highlightMenuItem() ?: return
        openAnnotationNote(item)
    }

    /** Opens the note editor for a row in the highlights list. */
    fun openAnnotationNote(item: AnnotationItem) {
        val editor = ReaderNoteEditor(
            target = ReaderNoteTarget.Existing(
                id = item.id,
                quotation = item.quotation,
                kind = item.kind,
                startPosition = item.startPosition,
                endPosition = item.endPosition,
                page = item.page,
                chapter = item.chapter,
            ),
            text = item.note.orEmpty(),
            original = item.note.orEmpty(),
            limit = session?.noteLimit ?: Int.MAX_VALUE,
        )
        _ui.update { it.copy(noteEditor = editor) }
        onNoteEditorCovered(true)
    }

    /** Starts adjusting the highlighted text of the menu's highlight, keeping its note. */
    fun startHighlightAdjust() {
        val active = session ?: return
        val item = highlightMenuItem() ?: return
        closeHighlightMenu()
        showMenuOnRelease = true
        scope.launch {
            if (!active.beginHighlightAdjust(item.id)) {
                showMenuOnRelease = false
                onNotice(ReaderMessage.HighlightNotAdjusted, null)
            }
        }
    }

    /** Saves the adjusted range (the note, style and colour stay). */
    fun saveHighlightAdjust() {
        val active = session ?: return
        _ui.update { it.copy(selectionMenu = false) }
        scope.launch {
            if (active.saveHighlightAdjust()) {
                onNotice(ReaderMessage.HighlightUpdated, null)
            } else {
                onNotice(ReaderMessage.HighlightNotSaved, null)
                // The edit stays open, so its menu has to come back.
                if (_ui.value.adjusting != null) restoreSelectionMenu()
            }
        }
    }

    /** Ends the range adjustment, putting the highlight back as it was. */
    fun cancelHighlightAdjust() {
        val active = session ?: return
        _ui.update { it.copy(selectionMenu = false) }
        scope.launch { active.cancelHighlightAdjust() }
    }

    fun shareAnnotation(item: AnnotationItem) {
        sharing.shareText(item.quotation.ifBlank { item.chapter })
    }

    fun deleteAnnotation(item: AnnotationItem) {
        session?.deleteAnnotation(item.id)
    }

    /** Writes the Markdown export; its path is shared when the export event arrives. */
    fun exportAnnotations() {
        val active = session ?: return
        val snapshot = _ui.value.annotations ?: return
        if (!snapshot.canExport || _ui.value.exporting) return
        _ui.update { it.copy(exporting = true, exportFailed = false) }
        scope.launch {
            if (!active.exportAnnotations()) {
                _ui.update { it.copy(exporting = false, exportFailed = true) }
                onNotice(ReaderMessage.ExportFailed, null)
            }
        }
    }

    /** Toggles the bookmark on [page]; asks first when a bookmark there has a note. */
    fun toggleBookmark(page: Int) {
        val active = session ?: return
        scope.launch {
            handleBookmarkToggle(page, active.toggleBookmark(page, confirmed = false))
        }
    }

    /** Removes the bookmarked page after the reader confirmed dropping its note. */
    fun confirmBookmarkRemoval() {
        val active = session ?: return
        if (!_ui.value.bookmarkConfirm) return
        val page = bookmarkConfirmPage ?: return
        _ui.update { it.copy(bookmarkConfirm = false, bookmarkConfirmNotes = emptyList()) }
        scope.launch {
            handleBookmarkToggle(page, active.toggleBookmark(page, confirmed = true))
        }
    }

    /** Opens the note editor for the noted bookmark the confirmation names. */
    fun editBookmarkConfirmNote() {
        val page = bookmarkConfirmPage ?: return
        val item = bookmarkOn(page) { !it.note.isNullOrBlank() } ?: return
        dismissBookmarkConfirm()
        openAnnotationNote(item)
    }

    fun dismissBookmarkConfirm() {
        bookmarkConfirmPage = null
        _ui.update { it.copy(bookmarkConfirm = false, bookmarkConfirmNotes = emptyList()) }
    }

    /** Puts back the bookmarks the last plain removal took. */
    fun restoreRemovedBookmark() {
        val active = session ?: return
        scope.launch { active.restoreRemovedBookmark() }
    }

    /** Opens the note editor for the bookmark at [startPosition], for the Add note notice. */
    fun openBookmarkNote(startPosition: String) {
        // A draft already open isn't replaced.
        if (_ui.value.noteEditor != null) return
        val item = _ui.value.annotations?.items.orEmpty().firstOrNull {
            it.kind == AnnotationKind.Bookmark && it.startPosition == startPosition
        } ?: return
        openAnnotationNote(item)
    }

    private fun bookmarkOn(page: Int, matches: (AnnotationItem) -> Boolean = { true }): AnnotationItem? =
        _ui.value.annotations?.items.orEmpty().firstOrNull { item ->
            item.kind == AnnotationKind.Bookmark &&
                item.page != null &&
                page in item.page..(item.lastPage ?: item.page) &&
                matches(item)
        }

    private fun handleBookmarkToggle(page: Int, result: BookmarkToggle) {
        when (result) {
            BookmarkToggle.Requested -> {
                pendingBookmarkPage = page
                // It may have arrived before this answer did.
                offerBookmarkNote()
            }
            BookmarkToggle.Removed -> {
                bookmarkConfirmPage = null
                onNotice(ReaderMessage.BookmarkRemoved, ReaderNoticeAction.UndoBookmarkRemoval)
            }
            BookmarkToggle.ConfirmNote -> {
                bookmarkConfirmPage = page
                val notes = _ui.value.annotations?.items.orEmpty()
                    .filter { item ->
                        item.kind == AnnotationKind.Bookmark &&
                            item.page != null &&
                            page in item.page..(item.lastPage ?: item.page)
                    }
                    .mapNotNull { it.note?.takeIf(String::isNotBlank) }
                _ui.update { it.copy(bookmarkConfirm = true, bookmarkConfirmNotes = notes) }
            }
            BookmarkToggle.NotReady -> onNotice(ReaderMessage.BookmarkFailed, null)
        }
    }

    /** Cuts [text] to [limit] UTF-16 units (never more characters than Rust counts), not inside a pair. */
    private fun capNote(text: String, limit: Int): String {
        if (text.length <= limit) return text
        val end = if (limit > 0 && text[limit - 1].isHighSurrogate()) limit - 1 else limit
        return text.substring(0, end)
    }

    fun updateNoteDraft(text: String) {
        _ui.update { current ->
            val editor = current.noteEditor ?: return@update current
            if (editor.saving) return@update current
            current.copy(noteEditor = editor.copy(text = capNote(text, editor.limit), error = null))
        }
    }

    fun saveNote() {
        val editor = _ui.value.noteEditor ?: return
        if (editor.saving) return
        val active = session ?: return
        val note = editor.text.ifEmpty { null }
        _ui.update { it.copy(noteEditor = editor.copy(saving = true, error = null)) }
        scope.launch {
            val saved = when (val target = editor.target) {
                is ReaderNoteTarget.NewHighlight -> saveNewHighlight(active, target, note)
                is ReaderNoteTarget.Existing -> saveExistingNote(active, target, note)
            }
            val current = _ui.value.noteEditor
            if (current == null || current.target != editor.target) return@launch
            if (saved) {
                closeNoteEditor()
            } else {
                val message = when (editor.target) {
                    is ReaderNoteTarget.NewHighlight -> ReaderMessage.HighlightNotSaved
                    is ReaderNoteTarget.Existing -> ReaderMessage.NoteNotSaved
                }
                _ui.update { it.copy(noteEditor = current.copy(saving = false, error = message)) }
            }
        }
    }

    private suspend fun saveNewHighlight(
        active: ReaderSession,
        target: ReaderNoteTarget.NewHighlight,
        note: String?,
    ): Boolean {
        val mark = defaultMark()
        val selection = _ui.value.selection
        if (selection != null &&
            selection.startPosition == target.startPosition &&
            selection.endPosition == target.endPosition &&
            selection.canSave
        ) {
            _ui.update { it.copy(selectionMenu = false) }
            active.highlightSelection(mark.style, mark.color, note)?.let { return true }
        }
        return active.addHighlight(
            startPosition = target.startPosition,
            endPosition = target.endPosition,
            quotation = target.quotation,
            startPage = target.startPage,
            style = mark.style,
            color = mark.color,
            note = note,
        ) != null
    }

    private suspend fun saveExistingNote(
        active: ReaderSession,
        target: ReaderNoteTarget.Existing,
        note: String?,
    ): Boolean {
        active.setAnnotationNote(target.id, note)?.let { return true }
        val current = findCurrent(target.id, target.kind, target.startPosition, target.endPosition)
        if (current != null && current.id != target.id) {
            return active.setAnnotationNote(current.id, note) != null
        }
        return false
    }

    /**
     * Closes the note editor, or asks first when the draft was changed: an
     * accidental dismissal or Back must not lose it.
     */
    fun cancelNote() {
        val editor = _ui.value.noteEditor ?: return
        if (editor.saving) return
        if (editor.text != editor.original) {
            _ui.update { it.copy(discardConfirm = true) }
        } else {
            closeNoteEditor()
        }
    }

    /** Drops the changed draft and closes the editor. */
    fun discardNote() {
        _ui.update { it.copy(discardConfirm = false) }
        closeNoteEditor()
    }

    /** Keeps the editor open with the draft. */
    fun keepEditingNote() {
        _ui.update { if (it.discardConfirm) it.copy(discardConfirm = false) else it }
    }

    private fun closeNoteEditor() {
        val had = _ui.value.noteEditor != null
        _ui.update { it.copy(noteEditor = null, discardConfirm = false) }
        if (had) onNoteEditorCovered(false)
    }
}
