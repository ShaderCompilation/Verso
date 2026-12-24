package app.versoreader.shared.library

import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.LibraryGroup

/**
 * What a long press on a Library tile does. The tiles hold these across state changes, so that they
 * can be skipped: each call reads the state as it is then.
 */
internal class LibraryTileActions(
    private val library: LibraryViewModel,
    private val actions: BookActionsViewModel,
) {
    fun book(book: BookItem) {
        val state = library.state.value
        actions.openBookMenu(book = book, collectionId = state.currentCollectionId, folderPath = state.actionFolder)
    }

    fun group(group: LibraryGroup) {
        val state = library.state.value
        actions.openGroupMenu(group = group, browse = state.browse, path = state.path)
    }
}
