package app.versoreader.shared.reader

import app.versoreader.shared.core.ContentsEntry
import app.versoreader.shared.core.TapZone

/** What a tap on the page decides. */
internal enum class ReaderTapAction { Back, Forward, Menu }

/**
 * The tap action at [x] and [y], fractions of the page area from its
 * left and top edges. The middle box shows the controls on every layout.
 * Edges and Halves put Back on the left in a left-to-right book and swap
 * for a right-to-left one; Left-handed mirrors a tap layout independently
 * of the book's direction; Swipe only never turns on a tap.
 */
internal fun readerTapAction(x: Float, y: Float, rtl: Boolean, tapZone: TapZone): ReaderTapAction {
    if (tapZone == TapZone.SwipeOnly) return ReaderTapAction.Menu
    if (x >= 0.3f && x <= 0.7f && y >= 0.3f && y <= 0.7f) return ReaderTapAction.Menu
    val back = when (tapZone) {
        TapZone.Standard -> if (rtl) x > 0.7f else x < 0.3f
        TapZone.Mirrored -> if (rtl) x < 0.3f else x > 0.7f
        TapZone.Halves -> if (rtl) x > 0.5f else x < 0.5f
        TapZone.SwipeOnly -> false
    }
    return if (back) ReaderTapAction.Back else ReaderTapAction.Forward
}

/** Whether a horizontal swipe of [totalDx] turns forward in this book's direction. */
internal fun swipeTurnsForward(totalDx: Float, rtl: Boolean): Boolean = if (rtl) totalDx > 0 else totalDx < 0

/** The volume button pressed over the reader. Down turns forward and Up goes back. */
internal enum class ReaderVolumeKey { Up, Down }

/** What the app does with a volume key event. */
internal enum class VolumeKeyAction { System, Consume, TurnForward, TurnBack }

/**
 * The volume-button rule for the reader. While the reader is on top and
 * volume page turns are enabled, the first press turns once and every other
 * event (held auto-repeat and release) is consumed without turning. Outside
 * that state the key belongs to the system.
 */
internal fun volumeKeyAction(
    key: ReaderVolumeKey,
    down: Boolean,
    repeat: Boolean,
    enabled: Boolean,
    readerTopmost: Boolean,
): VolumeKeyAction {
    if (!enabled || !readerTopmost) return VolumeKeyAction.System
    if (!down || repeat) return VolumeKeyAction.Consume
    return when (key) {
        ReaderVolumeKey.Down -> VolumeKeyAction.TurnForward
        ReaderVolumeKey.Up -> VolumeKeyAction.TurnBack
    }
}

/** The previous or next contents entry from [page]; null at the edges or without contents. */
internal fun chapterTarget(entries: List<ContentsEntry>, page: Int, forward: Boolean): ContentsEntry? {
    if (entries.isEmpty()) return null
    val section = entries.indexOfLast { it.page <= page }
    return if (forward) {
        entries.getOrNull(section + 1)
    } else if (section == 0) {
        entries.first().takeIf { it.page < page }
    } else {
        // Entries sharing this page would go nowhere.
        entries.take(section.coerceAtLeast(0)).lastOrNull { it.page < page }
    }
}

/** Whether a sheet, popup, picture, finish page, note editor or selection sits over the page. */
internal fun coversPage(state: ReaderUiState, annotations: ReaderAnnotationUi): Boolean =
    state.sheet != null || state.footnote != null || state.lookup != null || state.externalLink != null ||
        state.viewer != null || state.finish != null || annotations.selection != null || annotations.selectionMenu ||
        annotations.highlightMenu != null || annotations.noteEditor != null || annotations.bookmarkConfirm ||
        annotations.discardConfirm

/** Whether the volume buttons may turn: the page is in view, on its own or behind the search bar. */
internal fun volumeButtonsTurn(state: ReaderUiState, annotations: ReaderAnnotationUi): Boolean =
    state.search?.view != ReaderSearchView.Results && !coversPage(state, annotations)
